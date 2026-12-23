//! The built panel, inside the binary. Empty when the panel was not built.

use axum::{
    http::{StatusCode, Uri, header},
    response::{IntoResponse, Response},
};
use rust_embed::RustEmbed;

use super::api::error;

#[derive(RustEmbed)]
#[folder = "../panel/build"]
#[allow_missing = true]
struct Panel;

pub async fn file(uri: Uri) -> Response {
    let path = uri.path().trim_start_matches('/');
    let path = match path {
        "" => "index.html",
        path => path,
    };
    let found = (!path.starts_with("api/"))
        .then(|| Panel::get(path).or_else(|| Panel::get(&format!("{path}/index.html"))))
        .flatten();
    match found {
        Some(file) => (
            [(header::CONTENT_TYPE, file.metadata.mimetype().to_string())],
            file.data,
        )
            .into_response(),
        None => error(StatusCode::NOT_FOUND, "Not Found"),
    }
}
