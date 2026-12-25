//! `/ws/decoder`: an open socket means the panel can decode. One picture at a time.

use std::{sync::Arc, time::Duration};

use axum::{
    extract::{
        State, WebSocketUpgrade,
        ws::{Message, WebSocket},
    },
    response::Response,
};
use serde::Deserialize;
use tokio::time::timeout;

use super::api::Api;
use crate::viewer::decoder::{Decoders, Job, MAX_ANSWER, is_jpeg, pack, unpack};

/// Silence this long and the app is not decoding.
const ANSWER_WITHIN: Duration = Duration::from_secs(5);

#[derive(Deserialize)]
struct Hello {
    hevc: bool,
}

pub async fn socket(State(api): State<Arc<Api>>, upgrade: WebSocketUpgrade) -> Response {
    let decoders = api.shared.decoders.clone();
    upgrade
        .max_message_size(MAX_ANSWER)
        .max_frame_size(MAX_ANSWER)
        .on_upgrade(move |socket| serve(socket, decoders))
}

/// Returning closes the socket, and drops whatever still waited for it.
async fn serve(mut socket: WebSocket, decoders: Decoders) {
    let Ok(Some(Ok(Message::Text(hello)))) = timeout(ANSWER_WITHIN, socket.recv()).await else {
        return;
    };
    let Ok(Hello { hevc }) = serde_json::from_str(&hello) else {
        return;
    };
    let mut jobs = decoders.connect(hevc);
    let mut id = 0u32;
    loop {
        tokio::select! {
            job = jobs.recv() => {
                let Some(job) = job else { return };
                if job.reply.is_closed() {
                    continue;
                }
                id = id.wrapping_add(1);
                let Some(jpeg) = ask(&mut socket, id, &job).await else { return };
                let _ = job.reply.send(jpeg);
            }
            // Nothing is expected now: a late answer is ignored.
            received = socket.recv() => if matches!(received, None | Some(Err(_) | Ok(Message::Close(_)))) {
                return;
            },
        }
    }
}

/// `None` when it cannot decode, or does not answer with a JPEG in time.
async fn ask(socket: &mut WebSocket, id: u32, job: &Job) -> Option<Vec<u8>> {
    let answered = async {
        let asked = pack(id, &job.picture, job.screen);
        socket.send(Message::Binary(asked.into())).await.ok()?;
        loop {
            match socket.recv().await?.ok()? {
                Message::Binary(answer) => {
                    if let Some((_, jpeg)) = unpack(&answer).filter(|(got, _)| *got == id) {
                        return is_jpeg(jpeg).then(|| jpeg.to_vec());
                    }
                }
                Message::Close(_) => return None,
                _ => {}
            }
        }
    };
    timeout(ANSWER_WITHIN, answered).await.ok()?
}
