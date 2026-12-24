//! Sign-in through the browser: authorization code with PKCE and a loopback redirect.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::Duration,
};

use anyhow::{Context, anyhow, bail};
use axum::{
    Router,
    extract::{Query, State as Ctx},
    http::StatusCode,
    response::Html,
    routing::get,
};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD as B64};
use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};
use sha2::{Digest, Sha256};
use tokio::{net::TcpListener, sync::oneshot, task::JoinHandle};
use uuid::Uuid;

use super::{Account, Status, http, now, store};
use crate::viewer::http::same;

const WAIT: Duration = Duration::from_secs(600);
const DONE: &str = "Listo. Ya puedes volver a Ares Connect.";
const CANCELLED: &str = "Inicio de sesión cancelado. Ya puedes volver a Ares Connect.";
const FAILED: &str = "No se pudo iniciar sesión. Vuelve a Ares Connect e inténtalo de nuevo.";

type Page = (StatusCode, Html<String>);
type Done = oneshot::Sender<anyhow::Result<()>>;

/// A sign-in waiting for the browser to come back.
pub struct Pending {
    /// What the browser has to open.
    pub url: String,
    account: Account,
    id: u64,
    done: oneshot::Receiver<anyhow::Result<()>>,
    server: JoinHandle<std::io::Result<()>>,
    stop: oneshot::Sender<()>,
}

struct Callback {
    account: Account,
    id: u64,
    client_id: String,
    redirect_uri: String,
    state: String,
    verifier: String,
    /// Taken by the first valid return: a code is exchanged only once.
    done: Mutex<Option<Done>>,
}

/// 244 random bits from the system generator.
fn random() -> String {
    format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple())
}

fn encode(text: &str) -> String {
    utf8_percent_encode(text, NON_ALPHANUMERIC).to_string()
}

fn page(status: StatusCode, message: &str) -> Page {
    let html = format!(
        "<!doctype html><html lang=\"es\"><meta charset=\"utf-8\">\
         <meta name=\"viewport\" content=\"width=device-width\"><title>Ares Connect</title>\
         <style>:root{{color-scheme:light dark}}\
         body{{font:1rem system-ui,sans-serif;display:grid;place-content:center;\
         min-height:90vh;padding:1rem;text-align:center}}</style><p>{message}</p>"
    );
    (status, Html(html))
}

async fn callback(
    Ctx(ctx): Ctx<Arc<Callback>>,
    Query(query): Query<HashMap<String, String>>,
) -> Page {
    let get = |name: &str| query.get(name).map(String::as_str).unwrap_or_default();
    // Anything that is not the server's own return is refused and the wait goes on.
    if !same(get("state"), &ctx.state) || get("iss") != ctx.account.settings().issuer {
        return page(StatusCode::BAD_REQUEST, FAILED);
    }
    let Some(done) = ctx.done.lock().unwrap().take() else {
        return page(StatusCode::BAD_REQUEST, FAILED);
    };
    let (answer, result) = match (get("error"), get("code")) {
        ("access_denied", _) => (page(StatusCode::OK, CANCELLED), Ok(())),
        ("", code) if !code.is_empty() => {
            let (ctx, code) = (ctx.clone(), code.to_owned());
            let exchanged = tokio::task::spawn_blocking(move || exchange(&ctx, &code))
                .await
                .unwrap_or_else(|_| Err(anyhow!("the exchange stopped")));
            match exchanged {
                Ok(()) => (page(StatusCode::OK, DONE), Ok(())),
                Err(error) => (page(StatusCode::BAD_GATEWAY, FAILED), Err(error)),
            }
        }
        _ => (
            page(StatusCode::BAD_REQUEST, FAILED),
            Err(anyhow!("the server refused the sign-in")),
        ),
    };
    let _ = done.send(result);
    answer
}

fn exchange(ctx: &Callback, code: &str) -> anyhow::Result<()> {
    let settings = ctx.account.settings();
    let grant = [
        ("grant_type", "authorization_code"),
        ("code", code),
        ("redirect_uri", &ctx.redirect_uri),
        ("code_verifier", &ctx.verifier),
    ];
    let tokens = http::token(settings, &ctx.client_id, &grant, now()).map_err(|e| match e {
        http::TokenError::Rejected => anyhow!("the server refused the code"),
        http::TokenError::Unclear(error) => error,
    })?;
    let _lock = store::lock(&settings.path)?;
    // Signed out, or a newer sign-in started, while this one was on its way.
    if !ctx.account.is_pending(ctx.id) {
        bail!("this sign-in was replaced");
    }
    let data = store::Data {
        tokens: Some(tokens),
        ..Default::default()
    };
    store::save(&settings.path, &data)
}

pub(super) async fn start(account: Account) -> anyhow::Result<Pending> {
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .context("cannot listen for the browser")?;
    let redirect_uri = format!(
        "http://127.0.0.1:{}/callback",
        listener.local_addr()?.port()
    );
    let settings = account.settings().clone();
    let (issuer, service) = (settings.issuer.clone(), settings.service.clone());
    let redirect = redirect_uri.clone();
    let client_id =
        tokio::task::spawn_blocking(move || http::register(&settings, &redirect)).await??;

    let (state, verifier) = (random(), random());
    let url = format!(
        "{issuer}/oauth/authorize?response_type=code&client_id={}&redirect_uri={}\
         &resource={}&state={state}&code_challenge={}&code_challenge_method=S256",
        encode(&client_id),
        encode(&redirect_uri),
        encode(&service),
        B64.encode(Sha256::digest(verifier.as_bytes())),
    );
    let id = account.begin_sign_in();
    let (done_sender, done) = oneshot::channel();
    let (stop, stopped) = oneshot::channel::<()>();
    let router = Router::new()
        .route("/callback", get(callback))
        .with_state(Arc::new(Callback {
            account: account.clone(),
            id,
            client_id,
            redirect_uri,
            state,
            verifier,
            done: Mutex::new(Some(done_sender)),
        }));
    let server = tokio::spawn(async move {
        axum::serve(listener, router)
            .with_graceful_shutdown(async {
                let _ = stopped.await;
            })
            .await
    });
    Ok(Pending {
        url,
        account,
        id,
        done,
        server,
        stop,
    })
}

impl Pending {
    /// The status once the browser comes back. A cancel or a newer sign-in is not an error.
    pub async fn wait(self) -> anyhow::Result<Status> {
        let Pending {
            account,
            id,
            done,
            mut server,
            stop,
            ..
        } = self;
        let result = tokio::select! {
            result = done => result.unwrap_or_else(|_| Err(anyhow!("the sign-in stopped"))),
            () = account.replaced(id) => Ok(()),
            () = tokio::time::sleep(WAIT) => Err(anyhow!("the sign-in took too long")),
        };
        let _ = stop.send(());
        // Lets the page reach the browser without waiting on an idle connection.
        if tokio::time::timeout(Duration::from_secs(2), &mut server)
            .await
            .is_err()
        {
            server.abort();
        }
        let replaced = !account.is_pending(id);
        account.end_sign_in(id);
        match result {
            Err(error) if !replaced => Err(error),
            _ if account.signed_in() => Ok(account.check().await),
            _ => Ok(account.status()),
        }
    }
}
