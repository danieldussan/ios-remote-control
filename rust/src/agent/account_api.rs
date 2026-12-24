//! The account routes, and the two checks in front of other routes.

use std::{net::IpAddr, sync::Arc};

use axum::{
    Json,
    extract::{Request, State},
    http::{HeaderMap, StatusCode, header},
    middleware::Next,
    response::{IntoResponse, Response},
};
use serde::Serialize;
use serde_json::json;

use super::{api::Api, gate};
use crate::account::Status;

type Ctx = State<Arc<Api>>;

fn refused(code: &str, detail: &str) -> Response {
    let body = json!({ "detail": detail, "code": code });
    (StatusCode::FORBIDDEN, Json(body)).into_response()
}

/// Whether the request came from this computer, not through remote access.
fn is_local(headers: &HeaderMap) -> bool {
    let forwarded = ["x-forwarded-proto", "x-forwarded-for"]
        .iter()
        .any(|name| headers.contains_key(*name));
    let host = headers
        .get(header::HOST)
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default();
    let name = match host.strip_prefix('[') {
        Some(rest) => rest.split(']').next(),
        None => host.split(':').next(),
    }
    .unwrap_or_default();
    let loopback = name.eq_ignore_ascii_case("localhost")
        || name.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback());
    !forwarded && loopback
}

pub async fn local_only(request: Request, next: Next) -> Response {
    if !is_local(request.headers()) {
        return refused("local_only", "solo desde el equipo de la app");
    }
    next.run(request).await
}

pub async fn open_only(State(api): Ctx, request: Request, next: Next) -> Response {
    if let Some(detail) = gate::refusal(&api.shared.account()) {
        return refused("account_required", &detail);
    }
    next.run(request).await
}

#[derive(Serialize)]
struct Body {
    #[serde(flatten)]
    status: Status,
    local: bool,
}

fn body(api: &Api, headers: &HeaderMap) -> Response {
    api.shared.set_account(api.account.status());
    let status = api.shared.account();
    let local = is_local(headers);
    Json(Body { status, local }).into_response()
}

pub async fn status(State(api): Ctx, headers: HeaderMap) -> Response {
    body(&api, &headers)
}

pub async fn login(State(api): Ctx) -> Response {
    let pending = match api.account.login().await {
        Ok(pending) => pending,
        Err(error) => {
            api.shared.log(&format!("sign-in: {error:#}"));
            let detail = "no se pudo iniciar sesión; revisa la conexión";
            return super::api::error(StatusCode::BAD_GATEWAY, detail);
        }
    };
    api.shared.set_account(api.account.status());
    let url = pending.url.clone();
    (api.open_browser)(&url);
    let api = api.clone();
    tokio::spawn(async move {
        if let Err(error) = pending.wait().await {
            api.shared.log(&format!("sign-in: {error:#}"));
        }
        api.shared.set_account(api.account.status());
    });
    Json(json!({ "url": url })).into_response()
}

pub async fn logout(State(api): Ctx, headers: HeaderMap) -> Response {
    api.account.logout().await;
    body(&api, &headers)
}

pub async fn check(State(api): Ctx, headers: HeaderMap) -> Response {
    api.account.check().await;
    body(&api, &headers)
}
