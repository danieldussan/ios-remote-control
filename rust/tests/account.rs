//! Sign-in, renewal and lease handling against a local fake service.

use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{Arc, Mutex},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use axum::{
    Form, Json, Router,
    extract::State as Ctx,
    http::{HeaderMap, StatusCode},
    routing::{get, post},
};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD as B64};
use ed25519_dalek::{Signer, SigningKey};
use ios_viewer::{
    account::{Account, Settings, State, lease},
    agent::{gate, state::Shared},
};
use percent_encoding::percent_decode_str;
use serde_json::{Value, json};

const VECTOR_KEY: &str = "6kpsY-KcUgq-9VB7Ey7F-ZVHdq6-vnuSQh7qaRRG0iw";
const VECTOR: &str = "eyJ2IjoxLCJvcmciOiIzMzMzMzMzMy0zMzMzLTQzMzMtODMzMy0zMzMzMzMzMzMzMzMiLCJ1c3IiOiIyMjIyMjIyMi0yMjIyLTQyMjItODIyMi0yMjIyMjIyMjIyMjIiLCJpYXQiOjE4MDAwMDAwMDAsImV4cCI6MTgwMDI1OTIwMH0.n44b1piAp8lYWGHkEcdBZhKbsZTgCgpMYuEOsnHDCi8x8hLxzSdfN4Kezbw1suDTLBSUn6Fxkbxi_sia03zhDA";
const IAT: u64 = 1_800_000_000;
const EXP: u64 = 1_800_259_200;

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs()
}

fn signed(iat: u64, exp: u64) -> String {
    let payload = B64.encode(json!({"v":1,"org":"o","usr":"u","iat":iat,"exp":exp}).to_string());
    let signature = SigningKey::from_bytes(&[7; 32])
        .sign(format!("ares-connect-lease-v1\n{payload}").as_bytes());
    format!("{payload}.{}", B64.encode(signature.to_bytes()))
}

#[test]
fn lease_vector_and_rejections() {
    let keys = [VECTOR_KEY.to_string()];
    let ok = lease::verify(VECTOR, &keys, IAT).expect("vector");
    assert_eq!((ok.iat, ok.exp), (IAT, EXP));
    assert_eq!(signed(IAT, EXP).split('.').count(), 2);

    let (payload, signature) = VECTOR.split_once('.').unwrap();
    let altered = format!(
        "{}.{signature}",
        B64.encode(json!({"v":1,"org":"o","usr":"u","iat":IAT,"exp":EXP * 2}).to_string())
    );
    assert!(lease::verify(&altered, &keys, IAT).is_none());
    assert!(lease::verify(payload, &keys, IAT).is_none());
    let other = B64.encode(SigningKey::from_bytes(&[8; 32]).verifying_key().to_bytes());
    assert!(lease::verify(VECTOR, std::slice::from_ref(&other), IAT).is_none());
    // A list of keys, for rotation.
    assert!(lease::verify(VECTOR, &[other, VECTOR_KEY.into()], IAT).is_some());
    assert!(lease::verify(VECTOR, &keys, EXP).is_none(), "expired");
    assert!(lease::verify(VECTOR, &keys, IAT - 3601).is_none(), "future");
    assert!(lease::verify(VECTOR, &keys, IAT - 3600).is_some());
}

#[derive(Default)]
struct Service {
    /// The only access token `/v1/session` accepts.
    access: String,
    session: (u16, Value),
    token: (u16, Value),
    token_forms: Vec<HashMap<String, String>>,
    registrations: Vec<Value>,
    revoked: Vec<HashMap<String, String>>,
    sessions: usize,
}

type Fakes = Arc<Mutex<Service>>;

struct Fake {
    service: Fakes,
    settings: Settings,
    dir: PathBuf,
}

impl Drop for Fake {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn status(code: u16) -> StatusCode {
    StatusCode::from_u16(code).unwrap()
}

async fn fake() -> Fake {
    let service = Fakes::default();
    {
        let mut s = service.lock().unwrap();
        s.access = "access-2".into();
        s.token = (
            200,
            json!({"access_token":"access-2","refresh_token":"refresh-2","expires_in":3600}),
        );
        s.session = entitled();
    }
    let router = Router::new()
        .route(
            "/oauth/register",
            post(|Ctx(s): Ctx<Fakes>, Json(body): Json<Value>| async move {
                s.lock().unwrap().registrations.push(body);
                (status(201), Json(json!({"client_id":"client-new"})))
            }),
        )
        .route(
            "/oauth/token",
            post(
                |Ctx(s): Ctx<Fakes>, Form(form): Form<HashMap<String, String>>| async move {
                    // Long enough for a second process to find the lock taken.
                    tokio::time::sleep(Duration::from_millis(300)).await;
                    let mut s = s.lock().unwrap();
                    s.token_forms.push(form);
                    (status(s.token.0), Json(s.token.1.clone()))
                },
            ),
        )
        .route(
            "/oauth/revoke",
            post(
                |Ctx(s): Ctx<Fakes>, Form(form): Form<HashMap<String, String>>| async move {
                    s.lock().unwrap().revoked.push(form);
                },
            ),
        )
        .route(
            "/v1/session",
            get(|Ctx(s): Ctx<Fakes>, headers: HeaderMap| async move {
                let mut s = s.lock().unwrap();
                s.sessions += 1;
                let bearer = format!("Bearer {}", s.access);
                if headers.get("authorization").and_then(|v| v.to_str().ok()) != Some(&bearer) {
                    return (status(401), Json(json!({"error":"unauthorized"})));
                }
                (status(s.session.0), Json(s.session.1.clone()))
            }),
        )
        .with_state(service.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let dir = std::env::temp_dir().join(format!("iosrc-account-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let settings = Settings {
        issuer: base.clone(),
        service: format!("{base}/v1"),
        keys: vec![B64.encode(SigningKey::from_bytes(&[7; 32]).verifying_key().to_bytes())],
        path: dir.join("account.json"),
    };
    Fake {
        service,
        settings,
        dir,
    }
}

fn entitled() -> (u16, Value) {
    (
        200,
        json!({"organization_id":"o","role":"owner","entitled":true,
               "contact_url":"https://example.test/contact",
               "lease":signed(now(), now() + 259_200)}),
    )
}

impl Fake {
    fn account(&self) -> Account {
        Account::new(self.settings.clone())
    }

    fn seed(&self, access: &str, expires: u64, lease: Option<String>) {
        let file = json!({"client_id":"client-1","access_token":access,
            "refresh_token":"refresh-1","access_expires":expires,"lease":lease});
        std::fs::write(&self.settings.path, file.to_string()).unwrap();
    }

    fn stored(&self) -> Value {
        std::fs::read(&self.settings.path)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    fn set(&self, change: impl FnOnce(&mut Service)) {
        change(&mut self.service.lock().unwrap());
    }

    fn renewals(&self) -> usize {
        self.service.lock().unwrap().token_forms.len()
    }
}

fn active() -> State {
    State::Active { grace_until: None }
}

#[tokio::test]
async fn no_file_or_an_unreadable_one_is_signed_out() {
    let fake = fake().await;
    let account = fake.account();
    assert_eq!(account.status().state, State::SignedOut);
    assert_eq!(account.check().await.state, State::SignedOut);
    std::fs::write(&fake.settings.path, "not json").unwrap();
    assert_eq!(account.ensure().await.state, State::SignedOut);
    assert_eq!(fake.service.lock().unwrap().sessions, 0);
}

#[tokio::test]
async fn a_failed_read_keeps_the_last_status() {
    let fake = fake().await;
    fake.seed("access-2", now() + 3600, Some(signed(now(), now() + 1000)));
    let account = fake.account();
    assert_eq!(account.status().state, active());

    // A folder in its place: reading fails, but not with "not found".
    std::fs::remove_file(&fake.settings.path).unwrap();
    std::fs::create_dir(&fake.settings.path).unwrap();
    assert_eq!(account.status().state, active());
    assert_eq!(account.ensure().await.state, active());
    assert_eq!(account.check().await.state, active());
    // Nothing read yet: closed, but not signed out.
    assert_eq!(fake.account().status().state, State::Checking);
    assert_eq!(fake.service.lock().unwrap().sessions, 0);

    std::fs::remove_dir(&fake.settings.path).unwrap();
    assert_eq!(account.status().state, State::SignedOut);
}

#[tokio::test]
async fn entitled_saves_the_lease_even_with_a_wrong_clock() {
    let fake = fake().await;
    // Signed for a time far from the local clock.
    let lease = signed(now() + 90_000, now() + 300_000);
    fake.set(|s| s.session.1["lease"] = lease.clone().into());
    fake.seed("access-2", now() + 3600, None);
    let account = fake.account();
    assert_eq!(account.status().state, State::Checking);
    let answer = account.check().await;
    assert_eq!(answer.state, active());
    assert_eq!(
        answer.contact_url.as_deref(),
        Some("https://example.test/contact")
    );
    assert_eq!(account.status().state, active());
    assert_eq!(fake.stored()["lease"], lease.as_str());
    assert_eq!(fake.renewals(), 0);
}

#[tokio::test]
async fn not_entitled_and_suspended_delete_the_lease() {
    let fake = fake().await;
    for (reply, expected) in [
        (
            (200, json!({"entitled":false,"lease":null,"contact_url":""})),
            State::Inactive,
        ),
        ((403, json!({"error":"org_suspended"})), State::Suspended),
    ] {
        fake.set(|s| s.session = reply);
        fake.seed("access-2", now() + 3600, Some(signed(now(), now() + 1000)));
        let account = fake.account();
        assert_eq!(account.check().await.state, expected);
        assert_eq!(fake.stored()["lease"], Value::Null);
        assert_eq!(fake.stored()["refresh_token"], "refresh-1");
        // Remembered by the next process, without network.
        assert_eq!(fake.account().status().state, expected);
    }
}

#[tokio::test]
async fn a_401_renews_once_and_repeats() {
    let fake = fake().await;
    fake.seed("access-1", now() + 3600, None);
    assert_eq!(fake.account().check().await.state, active());
    assert_eq!(fake.stored()["refresh_token"], "refresh-2");
    let form = fake.service.lock().unwrap().token_forms[0].clone();
    assert_eq!(form["grant_type"], "refresh_token");
    assert_eq!(form["refresh_token"], "refresh-1");
    assert_eq!(form["client_id"], "client-1");
    assert_eq!(form["resource"], fake.settings.service);
    assert_eq!(fake.renewals(), 1);
}

#[tokio::test]
async fn a_second_401_signs_out() {
    let fake = fake().await;
    fake.set(|s| s.access = "never".into());
    fake.seed("access-1", now() + 3600, Some(signed(now(), now() + 1000)));
    assert_eq!(fake.account().check().await.state, State::SignedOut);
    assert_eq!(fake.renewals(), 1);
    assert_eq!(fake.service.lock().unwrap().sessions, 2);
    let stored = fake.stored();
    for field in ["access_token", "refresh_token", "lease"] {
        assert_eq!(stored[field], Value::Null, "{field}");
    }
}

#[tokio::test]
async fn a_rejected_renewal_signs_out() {
    let fake = fake().await;
    for error in ["invalid_grant", "invalid_client", "invalid_target"] {
        fake.set(|s| s.token = (400, json!({"error":error})));
        fake.seed("access-1", 0, Some(signed(now(), now() + 1000)));
        assert_eq!(fake.account().check().await.state, State::SignedOut);
        assert_eq!(fake.stored()["refresh_token"], Value::Null, "{error}");
    }
}

#[tokio::test]
async fn an_unclear_answer_changes_nothing() {
    let fake = fake().await;
    let exp = now() + 1000;
    for reply in [
        (429, json!({})),
        (503, json!({"error":"auth_unavailable"})),
        (403, json!({"error":"something_else"})),
        (200, json!("garbage")),
        (200, json!({"entitled":true,"lease":null})),
    ] {
        fake.set(|s| s.session = reply.clone());
        fake.seed("access-2", now() + 3600, Some(signed(now(), exp)));
        let before = fake.stored();
        let state = fake.account().check().await.state;
        assert_eq!(
            state,
            State::Active {
                grace_until: Some(exp)
            },
            "{reply:?}"
        );
        assert_eq!(fake.stored(), before);

        fake.seed("access-2", now() + 3600, None);
        assert_eq!(fake.account().check().await.state, State::Offline);
    }
    // A renewal that fails with a server error keeps the tokens.
    fake.set(|s| s.token = (500, json!({"error":"server_error"})));
    fake.seed("access-1", 0, None);
    assert_eq!(fake.account().check().await.state, State::Offline);
    assert_eq!(fake.stored()["refresh_token"], "refresh-1");
    assert_eq!(fake.renewals(), 1, "no retry loop");
}

#[tokio::test]
async fn clock_moved_back_while_offline_is_offline() {
    let fake = fake().await;
    fake.seed(
        "access-2",
        now() + 3600,
        Some(signed(now() + 7200, now() + 100_000)),
    );
    let mut settings = fake.settings.clone();
    settings.service = "http://127.0.0.1:9/v1".into();
    let account = Account::new(settings);
    assert_eq!(account.ensure().await.state, State::Offline);
}

#[tokio::test]
async fn ensure_uses_a_young_lease_without_network_and_waits_on_an_old_one() {
    let fake = fake().await;
    fake.seed("access-2", now() + 3600, Some(signed(now(), now() + 1000)));
    assert_eq!(fake.account().ensure().await.state, active());
    assert_eq!(fake.service.lock().unwrap().sessions, 0);

    // The subscription ended: the old lease must not allow one more action.
    fake.set(|s| s.session = (200, json!({"entitled":false,"lease":null})));
    fake.seed(
        "access-2",
        now() + 3600,
        Some(signed(now() - 1000, now() + 1000)),
    );
    assert_eq!(fake.account().ensure().await.state, State::Inactive);
    assert_eq!(fake.service.lock().unwrap().sessions, 1);
}

#[tokio::test]
async fn ensure_falls_back_to_the_lease_without_a_clear_answer() {
    let fake = fake().await;
    fake.set(|s| s.session = (503, json!({})));
    let exp = now() + 1000;
    fake.seed("access-2", now() + 3600, Some(signed(now() - 1000, exp)));
    let account = fake.account();
    let grace = State::Active {
        grace_until: Some(exp),
    };
    // Calls at once share one question, and none answers before it does.
    let (a, b) = tokio::join!(account.ensure(), account.ensure());
    assert_eq!((a.state, b.state), (grace, grace));
    // Then not again right away.
    assert_eq!(account.ensure().await.state, grace);
    assert_eq!(fake.service.lock().unwrap().sessions, 1);
}

// Paused time only advances while nothing is in flight, so no real waiting.
#[tokio::test(start_paused = true)]
async fn an_unclear_answer_is_asked_again_within_a_minute() {
    let fake = fake().await;
    fake.set(|s| s.session = (503, json!({})));
    fake.seed("access-2", now() + 3600, None);
    let shared = Arc::new(Shared::new());
    let watching = tokio::spawn(gate::watch(fake.account(), shared.clone()));
    let mut account = shared.watch_account();
    account
        .wait_for(|status| status.state == State::Offline)
        .await
        .unwrap();
    fake.set(|s| s.session = entitled());
    let back = account.wait_for(gate::is_open);
    tokio::time::timeout(Duration::from_secs(70), back)
        .await
        .expect("no early retry")
        .unwrap();
    assert_eq!(fake.service.lock().unwrap().sessions, 2);
    watching.abort();
}

#[tokio::test]
async fn logout_revokes_and_always_deletes_the_file() {
    let fake = fake().await;
    fake.seed("access-2", now() + 3600, None);
    assert_eq!(fake.account().logout().await.state, State::SignedOut);
    assert!(!fake.settings.path.exists());
    let form = fake.service.lock().unwrap().revoked[0].clone();
    assert_eq!(
        (form["token"].as_str(), form["client_id"].as_str()),
        ("refresh-1", "client-1")
    );

    fake.seed("access-2", now() + 3600, None);
    let mut settings = fake.settings.clone();
    settings.issuer = "http://127.0.0.1:9".into();
    Account::new(settings).logout().await;
    assert!(!fake.settings.path.exists());
}

fn query(url: &str) -> HashMap<String, String> {
    url.split_once('?')
        .unwrap()
        .1
        .split('&')
        .filter_map(|pair| pair.split_once('='))
        .map(|(k, v)| {
            (
                k.to_string(),
                percent_decode_str(v).decode_utf8_lossy().into_owned(),
            )
        })
        .collect()
}

async fn visit(url: String) -> (u16, String) {
    tokio::task::spawn_blocking(move || {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .build()
            .into();
        let mut reply = agent.get(&url).call().unwrap();
        (
            reply.status().as_u16(),
            reply.body_mut().read_to_string().unwrap(),
        )
    })
    .await
    .unwrap()
}

#[tokio::test]
async fn login_checks_state_and_issuer_then_stores_private_tokens() {
    let fake = fake().await;
    let account = fake.account();
    let pending = account.login().await.unwrap();
    assert_eq!(account.status().state, State::SigningIn);
    let url = pending.url.clone();
    assert!(url.starts_with(&format!("{}/oauth/authorize?", fake.settings.issuer)));
    let q = query(&url);
    let registration = fake.service.lock().unwrap().registrations[0].clone();
    assert_eq!(registration["client_name"], "Ares Connect");
    assert_eq!(registration["redirect_uris"][0], q["redirect_uri"].as_str());
    assert!(q["redirect_uri"].starts_with("http://127.0.0.1:"));
    assert_eq!(q["client_id"], "client-new");
    assert_eq!(q["response_type"], "code");
    assert_eq!(q["code_challenge_method"], "S256");
    assert_eq!(q["resource"], fake.settings.service);
    let waiting = tokio::spawn(pending.wait());

    let callback = q["redirect_uri"].clone();
    let iss = fake.settings.issuer.clone();
    let state = q["state"].clone();
    for bad in [
        format!("{callback}?code=c&state=wrong&iss={iss}"),
        format!("{callback}?code=c&state={state}&iss=https://evil.test"),
        format!("{callback}?code=c&state={state}"),
        format!("{callback}/x?code=c&state={state}&iss={iss}"),
    ] {
        assert!(visit(bad).await.0 >= 400);
    }
    assert_eq!(fake.renewals(), 0);
    let (code, page) = visit(format!("{callback}?code=the-code&state={state}&iss={iss}")).await;
    assert_eq!(code, 200);
    assert!(page.contains("Listo. Ya puedes volver a Ares Connect."));
    assert_eq!(waiting.await.unwrap().unwrap().state, active());

    let form = fake.service.lock().unwrap().token_forms[0].clone();
    assert_eq!(form["grant_type"], "authorization_code");
    assert_eq!(form["code"], "the-code");
    assert_eq!(form["redirect_uri"], callback);
    let challenge = {
        use sha2::Digest;
        B64.encode(sha2::Sha256::digest(form["code_verifier"].as_bytes()))
    };
    assert_eq!(challenge, q["code_challenge"]);
    assert_eq!(fake.stored()["refresh_token"], "refresh-2");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&fake.settings.path)
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600);
    }
}

#[tokio::test]
async fn denied_or_replaced_sign_in_is_a_cancel() {
    let fake = fake().await;
    let account = fake.account();
    let first = account.login().await.unwrap();
    let first = tokio::spawn(first.wait());
    let second = account.login().await.unwrap();
    assert_eq!(first.await.unwrap().unwrap().state, State::SigningIn);

    let q = query(&second.url);
    let second = tokio::spawn(second.wait());
    visit(format!(
        "{}?error=access_denied&state={}&iss={}",
        q["redirect_uri"], q["state"], fake.settings.issuer
    ))
    .await;
    assert_eq!(second.await.unwrap().unwrap().state, State::SignedOut);
    assert!(!fake.settings.path.exists());
}

// Each `Account` opens the lock file itself, as another process would. This one
// runs in release too.
#[tokio::test(flavor = "multi_thread")]
async fn two_accounts_at_once_make_exactly_one_renewal() {
    let fake = fake().await;
    fake.seed("access-1", 0, None);
    let (a, b) = (fake.account(), fake.account());
    let (a, b) = tokio::join!(a.check(), b.check());
    assert_eq!((a.state, b.state), (active(), active()));
    assert_eq!(fake.renewals(), 1);
}

// A release build ignores the `IOSRC_*` overrides: it would call the real servers.
#[cfg_attr(not(debug_assertions), ignore)]
#[tokio::test(flavor = "multi_thread")]
async fn two_processes_make_exactly_one_renewal() {
    let fake = fake().await;
    fake.seed("access-1", 0, None);
    let run = || {
        tokio::process::Command::new(env!("CARGO_BIN_EXE_ares-connect-agent"))
            .arg("account")
            .env("IOSRC_CONFIG", fake.dir.join("agent.json"))
            .env("IOSRC_ACCOUNT_ISSUER", &fake.settings.issuer)
            .env("IOSRC_ACCOUNT_SERVICE", &fake.settings.service)
            .env("IOSRC_LEASE_KEYS", fake.settings.keys.join(","))
            .kill_on_drop(true)
            .output()
    };
    let (a, b) = tokio::join!(run(), run());
    for output in [a.unwrap(), b.unwrap()] {
        let text = String::from_utf8(output.stdout).unwrap();
        assert!(text.contains(r#""state":"active""#), "{text}");
        for secret in ["access-", "refresh-"] {
            assert!(!text.contains(secret));
        }
    }
    assert_eq!(fake.renewals(), 1);
}

#[test]
fn the_built_in_lease_keys_are_valid() {
    for key in Settings::from_env().keys {
        let bytes: [u8; 32] = B64.decode(key).unwrap().try_into().unwrap();
        ed25519_dalek::VerifyingKey::from_bytes(&bytes).unwrap();
    }
}
