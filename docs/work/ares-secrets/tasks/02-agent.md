# 02: key store and approvals (part 1 of the agent unit)

Same implementer and branch as [02b-agent-api.md](02b-agent-api.md); do this file first. Needs 01 merged.

**Goal.** `serve` stores secrets in the system key store and decides, in memory, whether one may be typed.

**Owned paths (both parts).** `rust/src/vault.rs` (new), `rust/src/agent/`, `rust/src/mcp.rs`, `rust/src/phone.rs`,
`rust/src/phone/secret.rs` (new), `rust/src/viewer_client.rs`, `rust/tests/`, `rust/Cargo.toml`, `Cargo.lock`, `rust/src/lib.rs`.

**Out of scope.** `device/`, `viewer/`, `phone/input.rs`, panel, desktop. No CLI command.
Do not name any folder `secrets/`: permission rules block reading it.

## Owner decisions (2026-12-24, override anything below that says otherwise)
> Si a 1 y 3, el 2 sigue el bypass activa hasta que lo deshabilite el usuario, los riesgos se seguridad son de los usuarios no de nosotros, asi que no ya depende de ellos cuidarse, asi que no nos metemos en eso

- Q1 limits accepted, shown in the app and docs. Q3 only the app window approves.
- Q2 changed: the bypass **stays on until the user turns it off**, across app restarts and account sign-out.
  It is still switched only by the user in the app window (no HTTP, MCP or CLI path). `serve` keeps it in the
  system key store (not a settings file), reads it at start, and writes it only from the owner stdin line.
  `reset` (account closed) still drops approvals and the pending request, not the bypass.
- Do not add further hardening against same-user code.

## Rules that matter most

- An agent with a shell can read `access.key`, so nothing reachable by HTTP, WS, a file, an environment variable or the
  CLI may approve or enable the bypass. The only caller of `decide` and `set_bypass` is the stdin reader.
- A value is only in a `Secret` (from 01). Never format a key store error: `BadEncoding` holds the bytes. Map to fixed texts.

## Vault

1. `Cargo.toml` (upstream advises these crates over `keyring` for applications; all are MIT or Apache-2.0):

   ```toml
   keyring-core = "1"
   [target.'cfg(target_os = "linux")'.dependencies]
   zbus-secret-service-keyring-store = { version = "1", features = ["rt-tokio-crypto-rust"] }
   [target.'cfg(windows)'.dependencies]
   windows-native-keyring-store = { version = "1", default-features = false }
   [target.'cfg(target_os = "macos")'.dependencies]
   apple-native-keyring-store = { version = "1", features = ["keychain"] }
   ```

   Look up the docs of each crate first (Context7: `/websites/rs_keyring-core_keyring_core`). Confirm that the Linux store
   encrypts the D-Bus session and unlocks a locked collection; the plan did not verify either.
2. `vault.rs`:

   ```rust
   pub trait KeyStore: Send + Sync {
       fn set(&self, name: &str, value: &Secret) -> Result<(), Unusable>;
       fn get(&self, name: &str) -> Result<Option<Secret>, Unusable>;
       fn delete(&self, name: &str) -> Result<(), Unusable>;   // absent is Ok
   }
   pub struct Unusable;                    // no payload on purpose
   pub struct Vault { /* Box<dyn KeyStore>, names file, Mutex */ }
   // names() -> Vec<String>; save(name, Secret); remove(name); get(name)
   ```

   - The trait exists so that tests never touch the developer's real key store. No in-memory store in `src/`: a silent
     fallback would break "saving fails with a clear message".
   - `SystemStore` opens the platform store on each call (the keyring may start later), service `app.aresbot.connect`,
     user = name, with `set_secret` and `get_secret` (bytes). On Windows build with the modifier `persistence = "Local"`:
     the default, `Enterprise`, can roam to other computers of a domain.
   - `save`: `set`, then a fresh `get` that must be equal, else delete it and return `Unusable`. Then add the name.
   - Names live in `secret-names.json` next to `agent.json`, written with `config::write_private`. Names only.
     Ignore entries that are not valid names when reading.
   - `valid_name`: `^[A-Z][A-Z0-9_]{0,63}$`, by hand, no regex crate. Value: 1 to 1024 bytes.
3. Tests with a store over a `HashMap` and one that always fails: save, replace, delete; a store that loses writes makes
   `save` fail and adds no name; the names file never contains the value.
   Plus one `#[ignore]` test on the real store with service `app.aresbot.connect.test`, which deletes what it wrote.

## Approvals (`agent/approvals.rs`)

4. In memory, one `std::sync::Mutex<Inner>`: `owner`, `bypass`, `approved: HashSet<String>`,
   `denied: HashMap<String, Instant>`, `pending: Option<Pending { id, name, answer: oneshot::Sender<bool> }>`.
   After every change, publish `{owner, bypass, pending}` through `Shared` (part 2, step 1).

   ```rust
   pub enum Refusal { Denied, NoAnswer, Busy, NoApp }
   pub async fn ask(&self, name: &str) -> Result<(), Refusal>;  // waits up to 55 s
   pub fn decide(&self, id: &str, allow: bool);                 // ignored unless id is the pending one
   pub fn set_bypass(&self, on: bool);                          // on: lets the pending one through
   pub fn forget(&self, name: &str);                            // saved or deleted: drop approval, refuse pending
   pub fn reset(&self);                                         // account closed: drop all, bypass off
   ```

   - `ask` order: no owner -> `NoApp`; bypass -> ok, not remembered; approved -> ok; denied under 60 s ago -> `Denied`;
     someone waiting -> `Busy`; else wait.
   - The id is `viewer::random_token()`, new for each request.
   - A drop guard withdraws the pending request if the caller goes away, only if the id is still its own.
   - `set_bypass` and `decide` do nothing when `owner` is false.
5. Tests with paused time: allow, deny, timeout; an old id does not approve the next request; dropping `ask` clears
   `pending`; `forget` during the wait refuses; `reset` clears everything; without owner nothing is ever allowed.

## The app's voice (`agent/mod.rs`, `agent/owner.rs`)

6. `stop_signal` copies stdin to a sink when `IOSRC_EXIT_ON_STDIN_EOF` is set. Replace that with a line reader on the same plain
   thread, calling `owner::heard(line, &approvals)`. Keep the EOF behaviour.

   ```json
   {"secret":"decide","id":"<32 hex>","allow":true}
   {"secret":"bypass","on":true}
   ```

   Read at most 1024 bytes per line and skip the rest up to the newline; ignore what does not parse. Never log a line.
   `owner` is true exactly when that variable is set and not empty.
7. Tests: both messages; an over-long line followed by a valid one; garbage; invalid UTF-8 must not end the agent.

Continue with [02b-agent-api.md](02b-agent-api.md).
