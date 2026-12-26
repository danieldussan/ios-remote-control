//! The statistics of one iPhone. From memory: nothing is asked of the iPhone.

use std::sync::Arc;

use axum::{
    Json,
    extract::{Path, Query, State},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde::Deserialize;

use super::{api::Api, device_api::refused, state::DeviceState, tile_api::find};
use crate::{
    activity::Link,
    stats::{Stats, report::Report},
    turn::now_ms,
};

#[derive(Deserialize)]
pub struct Period {
    /// As text, so that a wrong one gets our code and not axum's answer.
    minutes: Option<String>,
}

/// What the open session adds to what was measured.
async fn live(api: &Api, id: &str, device: &DeviceState, report: &mut Report) {
    report.video.state = match (report.link.connected_at, device.video()) {
        (None, _) => "off",
        (Some(_), true) => "live",
        (Some(_), false) => "idle",
    };
    if report.video.state != "live" {
        report.video.fps = 0;
    }
    report.video.codec = device.codec().and_then(|codec| match codec.get(..4) {
        Some("hev1") => Some("hevc"),
        Some("avc1") => Some("h264"),
        _ => None,
    });
    report.video.level = device.kept.level();
    report.video.auto = device.kept.auto();
    let lag = device.kept.lag().filter(|_| report.video.state == "live");
    report.video.lag_ms = lag.map(|lag| lag.as_millis() as u64);
    let entries = api.registry.list();
    let host = entries.into_iter().find(|entry| entry.id == id);
    if report.link.route == Some(Link::Network)
        && let Some(host) = host.and_then(|entry| entry.host)
    {
        report.link.path = device.path(&host).await;
    }
}

pub async fn stats(
    State(api): State<Arc<Api>>,
    Path(id): Path<String>,
    Query(period): Query<Period>,
) -> Response {
    let device = match find(&api, &id) {
        Ok(device) => device,
        Err(response) => return *response,
    };
    let minutes = match period.minutes.as_deref() {
        Some("5") => 5,
        Some("30") => 30,
        Some("60") => 60,
        _ => {
            let detail = "minutes: 5, 30 o 60";
            return refused(StatusCode::BAD_REQUEST, "bad_minutes", detail);
        }
    };
    let report = match device {
        Some(device) => {
            let mut report = device.kept.stats().report(minutes, now_ms());
            live(&api, &id, &device, &mut report).await;
            report
        }
        None => Stats::default().report(minutes, now_ms()),
    };
    Json(report).into_response()
}
