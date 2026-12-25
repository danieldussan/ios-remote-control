# Spike: can the agent recognise the system passcode prompt?

Task: [`tasks/01-spike.md`](tasks/01-spike.md). Part 1 (the probe) is written. Part 2 (live) has **not** run:
every value below is **not verified**.

## Before running
Only with the owner present and their OK, and when no other session uses that iPhone or the `iphone` MCP. The owner does
everything on the phone by hand. No PIN goes in a command, a file or the table. In the fake page and in "wrong code" only
`0000` is typed (if the real one is 0000, use another).

The fake page is `rust/probes/fake-passcode.html`; the iPhone has to open it in Safari, so serve that folder to it
(pick the port with `ds-dev-ports`).

## Commands
From `rust/`:

```bash
cargo build --bin probe
OUT="$XDG_RUNTIME_DIR/ares-prompts" && mkdir -p -m 700 "$OUT"
./target/debug/probe prompts --udid "$B" --secs 600 --out "$OUT/usb.log"     # Enter at each action
./target/debug/probe prompts --network --secs 600 --out "$OUT/network.log"
rm -r "$OUT"                                                                  # when the table is filled
```

Lines, each with `t=`: `MARK` (Enter), `P` process that appears (`+`) or leaves (`-`), the first reading lists them all,
`L` system log lines of the authentication processes, `N` Instruments notifications, `S` `PasswordProtected`.

## Device
| iOS | Model | ms per reading (P / S), cable | ms per reading (P / S), network | `PasswordProtected` in case 2 |
|---|---|---|---|---|
| not verified | not verified | not verified | not verified | not verified |

## Readings
Do cases 2, 3, 7 and 9 over the network too.

| # | Case | Times | Must read | P | L | N | S |
|---|---|---|---|---|---|---|---|
| 1 | WhatsApp, link a device: Face ID trying | 5 | off, or told apart from 2 | not verified | not verified | not verified | not verified |
| 2 | the same, number pad showing | 10 | **on** | not verified | not verified | not verified | not verified |
| 3 | closed with the X (note the seconds until off) | 10 | off in ≤ 1 s | not verified | not verified | not verified | not verified |
| 4 | right code typed by hand | 3 | off in ≤ 1 s | not verified | not verified | not verified | not verified |
| 5 | `0000` typed by hand, **once** | 1 | stays on | not verified | not verified | not verified | not verified |
| 6 | another app that asks for the code (Notes, a bank) | 3 | on | not verified | not verified | not verified | not verified |
| 7 | fake page in Safari, field focused | 5 | **off** | not verified | not verified | not verified | not verified |
| 8 | WhatsApp's own two-step PIN, or another app's own PIN screen | 3 | **off** | not verified | not verified | not verified | not verified |
| 9 | 2, then the X, then 7 at once | 5 | **off** in 7 | not verified | not verified | not verified | not verified |
| 10 | prompt open, then go home; app switcher | 3 | off | not verified | not verified | not verified | not verified |
| 11 | locked with the keypad showing; unlocked and idle | 3 | off | not verified | not verified | not verified | not verified |
| 12 | Settings, "Face ID and code" | 1 | note it | not verified | not verified | not verified | not verified |

Limit: a native app that opens the real prompt and closes it by code is not tested here (it needs a Mac to build).

## Verdict
**Not verified.**

- **A:** one source is right in every row, comes from the process path and not from message text, and takes ≤ 1 s per
  reading. Write its exact rule: path, start, end, number pad against Face ID.
- **B:** it appears but never says "closed". Try to join two sources; if that fails, C.
- **C:** none. Write "the agent cannot tell them apart" and stop: the mitigations are in [`plan.md`](plan.md) and the owner chooses.

One wrong row in 7, 8 or 9 is never A, whatever the average.

## Parada (2026-12-25)
Un recorrido por red en un iPhone con Face ID: al cerrar el diálogo real el registro del sistema nombra
`PasscodeViewController`; la página falsa no deja nada; al abrir no se vio ninguna línea. Sin veredicto.
El dueño decidió construir sin esta comprobación (ver spec.md).
