//! The unlock routes. The PIN comes in once, goes to the key store and leaves it
//! only for the iPhone: it is in no answer, log or file.

use std::{path::PathBuf, sync::Arc};

use axum::{
    Json,
    body::Bytes,
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
};
use serde_json::{Value, json};
use tokio::{
    sync::{mpsc, oneshot, watch},
    time::{Duration, timeout},
};

use super::{
    api::{Api, ok},
    device_api::refused,
    gate,
    secret_api::{field, in_vault},
    state::{DeviceState, Shared},
    unlock::{self, Failure, Sent, Steps},
};
use crate::{
    activity::{Actor, Kind},
    config::{self, Entry},
    device::model::{self, Way},
    registry::Registry,
    secret::Secret,
    turn::{Person, Turn},
    vault::{Unusable, Vault},
    viewer::{
        http::ACTOR,
        private::Hold,
        session::{Command, Request},
    },
};

const SEND_WITHIN: Duration = Duration::from_secs(15);

type Ctx = State<Arc<Api>>;

pub(super) fn answer(failure: Failure) -> (StatusCode, &'static str, &'static str) {
    use Failure as F;
    use StatusCode as S;
    match failure {
        F::Off => (
            S::CONFLICT,
            "locked",
            "el iPhone está bloqueado y el desbloqueo automático está desactivado: pide a la persona que lo desbloquee",
        ),
        F::Failed => (
            S::CONFLICT,
            "unlock_failed",
            "el PIN guardado no abrió el iPhone: pide a la persona que lo desbloquee a mano o cambie el PIN",
        ),
        F::NoKeypad => (
            S::BAD_GATEWAY,
            "no_keypad",
            "no se pudo llegar a escribir el PIN: pide a la persona que desbloquee el iPhone",
        ),
        F::LockUnknown => (
            S::SERVICE_UNAVAILABLE,
            "lock_unknown",
            "no se sabe si el iPhone está bloqueado",
        ),
        F::PersonControl => (
            S::CONFLICT,
            "person_control",
            "una persona está usando el iPhone",
        ),
        F::AiBusy => (S::LOCKED, "ai_busy", "otro asistente está usando el iPhone"),
        F::KeyStore => (
            S::INTERNAL_SERVER_ERROR,
            "key_store",
            "no se pudo usar el almacén de claves del sistema",
        ),
        F::Marker => (
            S::INTERNAL_SERVER_ERROR,
            "write",
            "no se pudo anotar el intento, así que no se escribió el PIN",
        ),
        F::AccountClosed => (
            S::FORBIDDEN,
            "account_required",
            "la cuenta ya no está activa",
        ),
        F::UnknownDevice => (S::NOT_FOUND, "unknown_device", "iPhone desconocido"),
        F::Unsupported => (
            S::CONFLICT,
            "unsupported_model",
            "este iPad no admite el desbloqueo automático (solo los que tienen botón de inicio y Touch ID): pide a la persona que lo desbloquee",
        ),
    }
}

fn respond(failure: Failure, model: Option<&str>) -> Response {
    let (status, code, mut detail) = answer(failure);
    if failure == Failure::Unsupported && model::kind(model) == "iPhone" {
        detail = "este iPhone tiene botón de inicio y no admite el desbloqueo automático: pide a la persona que lo desbloquee";
    }
    refused(status, code, model::wording(detail, model))
}

/// Who asks. The MCP already holds the iPhone's lock; the panel is the person.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Caller {
    Ai,
    Person,
    Other,
}

impl Caller {
    pub(super) fn from(headers: &HeaderMap) -> Caller {
        match headers.get(ACTOR) {
            Some(actor) if actor == "ai" => Caller::Ai,
            Some(actor) if actor == "person" => Caller::Person,
            _ => Caller::Other,
        }
    }

    pub(super) fn actor(self) -> Actor {
        match self {
            Caller::Ai => Actor::Ai,
            Caller::Person | Caller::Other => Actor::Person,
        }
    }
}

/// The real iPhone behind the sequence.
pub(super) struct Iphone<'a> {
    api: &'a Api,
    device: &'a DeviceState,
    caller: Caller,
    taken: watch::Receiver<()>,
    turn: Option<Turn>,
    /// No picture of the keypad is taken or kept while this lives.
    private: Option<Hold>,
    /// The video, open while this lives.
    screen: Option<mpsc::Receiver<Bytes>>,
    /// The option that allows typing: turned off midway, it stops only its own sequence.
    option: fn(&Entry) -> bool,
}

impl<'a> Iphone<'a> {
    pub(super) fn new(
        api: &'a Api,
        device: &'a DeviceState,
        caller: Caller,
        option: fn(&Entry) -> bool,
    ) -> Self {
        Iphone {
            api,
            device,
            caller,
            // Listening before looking: a `take` in between is not missed.
            taken: device.kept.person().taking(),
            turn: None,
            private: None,
            screen: None,
            option,
        }
    }

    fn person(&self) -> &Arc<Person> {
        self.device.kept.person()
    }

    fn entry_enabled(&self, id: &str) -> Option<bool> {
        let entries = self.api.registry.list();
        entries.iter().find(|e| e.id == id).map(self.option)
    }
}

impl Steps for Iphone<'_> {
    async fn locked(&mut self) -> Option<bool> {
        self.device.read_locked().await
    }

    async fn send(&mut self, command: Command) -> Sent {
        let Some(typist) = self.device.typist() else {
            return Sent::No;
        };
        let (done, answer) = oneshot::channel();
        if typist.try_send(Request { command, done }).is_err() {
            return Sent::No;
        }
        match timeout(SEND_WITHIN, answer).await {
            Ok(Ok(())) => Sent::Done,
            _ => Sent::Lost,
        }
    }

    fn watch(&mut self) {
        self.screen = self.device.watch_screen();
    }

    fn enabled(&self) -> bool {
        self.entry_enabled(&self.device.id()) == Some(true)
    }

    fn way(&self) -> Result<Way, Failure> {
        let model = self.device.model().ok_or(Failure::LockUnknown)?;
        model::way(&model).ok_or(Failure::Unsupported)
    }

    fn take_turn(&mut self) -> Result<(), Failure> {
        // Only from here on: every order of the MCP asks to unlock an open iPhone too.
        self.private = Some(self.device.kept.private().hold());
        if self.caller == Caller::Other {
            self.turn = self.person().turn().map_err(|_| Failure::AiBusy)?;
        }
        Ok(())
    }

    fn check(&mut self) -> Result<(), Failure> {
        if gate::refusal(&self.api.shared.account()).is_some() {
            return Err(Failure::AccountClosed);
        }
        match self.entry_enabled(&self.device.id()) {
            None => return Err(Failure::UnknownDevice),
            Some(false) => return Err(Failure::Off),
            Some(true) => {}
        }
        // The person's hold lasts 5 s: renewed here so no AI slips in.
        if self.caller == Caller::Person {
            return match self.person().act(None) {
                true => Ok(()),
                false => Err(Failure::AiBusy),
            };
        }
        if self.taken.has_changed().unwrap_or(true) || self.person().in_control() {
            return Err(Failure::PersonControl);
        }
        Ok(())
    }

    async fn pin(&mut self) -> Result<Secret, Failure> {
        let id = self.device.id();
        let pin = in_vault(self.api, move |vault| vault.pin(&id)).await;
        // Anything but digits would go through the pasteboard.
        pin.ok()
            .flatten()
            .filter(|pin| valid_pin(pin.expose()))
            .ok_or(Failure::KeyStore)
    }
}

/// The status follows the marker, also when the caller gives up half way.
pub(super) struct Synced<'a>(pub(super) &'a DeviceState);

impl Drop for Synced<'_> {
    fn drop(&mut self) {
        self.0.sync_marker();
    }
}

async fn run(api: &Api, device: &DeviceState, caller: Caller) -> Result<bool, Failure> {
    let marker = device.marker().ok_or(Failure::Marker)?;
    let _one = device.unlocking.lock().await;
    let _synced = Synced(device);
    let mut iphone = Iphone::new(api, device, caller, |entry| entry.auto_unlock);
    unlock::run(&mut iphone, &marker).await
}

fn registered(api: &Api, id: &str) -> bool {
    api.registry.list().iter().any(|entry| entry.id == id)
}

pub async fn unlock(State(api): Ctx, Path(id): Path<String>, headers: HeaderMap) -> Response {
    let caller = Caller::from(&headers);
    if !registered(&api, &id) {
        return respond(Failure::UnknownDevice, None);
    }
    let Some(device) = api.shared.device(&id) else {
        let detail = "el iPhone no está conectado";
        return refused(StatusCode::SERVICE_UNAVAILABLE, "not_connected", detail);
    };
    let by = caller.actor();
    // Whether this call is the one that typed: a refusal for an old attempt is no new one.
    let tried = |device: &DeviceState| device.marker().is_some_and(|m| m.exists());
    let before = tried(&device);
    match run(&api, &device, caller).await {
        Ok(was_locked) => {
            if was_locked {
                device.log("desbloqueado");
                device.record(Kind::Unlocked { by });
            }
            Json(json!({ "was_locked": was_locked })).into_response()
        }
        Err(failure) => {
            device.log(&format!("desbloqueo: {}", answer(failure).1));
            if failure == Failure::Failed && !before {
                device.record(Kind::UnlockFailed { by });
            }
            respond(failure, device.model().as_deref())
        }
    }
}

fn valid_pin(pin: &str) -> bool {
    matches!(pin.len(), 4 | 6) && pin.bytes().all(|b| b.is_ascii_digit())
}

/// Exists while the key store may hold the PIN of `id`.
fn pin_mark(shared: &Shared, id: &str) -> Option<PathBuf> {
    shared.marker(id).map(|tried| tried.with_extension("pin"))
}

/// The mark goes only once the PIN is gone: until then the next start tries again.
fn drop_pin(shared: &Shared, vault: &Vault, id: &str) -> Result<(), Unusable> {
    let mark = pin_mark(shared, id);
    if let Some(mark) = &mark {
        // A full disk must not keep the PIN from being deleted now.
        let _ = config::write_private(mark, b"");
    }
    vault.forget_pin(id)?;
    if let Some(mark) = &mark {
        let _ = std::fs::remove_file(mark);
    }
    Ok(())
}

/// Whether `id` may have a stored PIN that could not be deleted. Call it before
/// removing the entry.
pub(super) async fn forget_pin_of(api: &Api, id: &str, was_on: bool) -> bool {
    if !was_on && !pin_mark(&api.shared, id).is_some_and(|mark| mark.exists()) {
        return false;
    }
    let (shared, owned) = (api.shared.clone(), id.to_owned());
    in_vault(api, move |vault| drop_pin(&shared, vault, &owned))
        .await
        .is_err()
}

fn is_on(registry: &Registry, id: &str) -> bool {
    registry.list().iter().any(|e| e.id == id && e.auto_unlock)
}

/// At start: deletes every PIN whose option is off or whose iPhone is gone.
pub async fn forget_leftover_pins(shared: Arc<Shared>, registry: Arc<Registry>, vault: Arc<Vault>) {
    // The key store may show a prompt.
    let swept = tokio::task::spawn_blocking(move || {
        let folder = pin_mark(&shared, "any").and_then(|mark| mark.parent().map(PathBuf::from));
        let Some(marks) = folder.and_then(|folder| std::fs::read_dir(folder).ok()) else {
            return;
        };
        for mark in marks.flatten().map(|entry| entry.path()) {
            let id = mark.file_stem().and_then(|id| id.to_str());
            let pin = mark.extension().is_some_and(|e| e == "pin");
            let Some(id) = id.filter(|id| pin && config::valid_id(id)) else {
                continue;
            };
            if !is_on(&registry, id) && drop_pin(&shared, &vault, id).is_err() {
                shared.log("no se pudo borrar un PIN pendiente");
            }
        }
    });
    let _ = swept.await;
}

/// On: the PIN, then the flag, then another attempt is allowed. Off: the flag, then the PIN.
pub async fn set(State(api): Ctx, Path(id): Path<String>, body: Bytes) -> Response {
    // Its own task: a caller that hangs up must not let an unlock in half way.
    tokio::spawn(save(api, id, body))
        .await
        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
}

async fn save(api: Arc<Api>, id: String, body: Bytes) -> Response {
    if !registered(&api, &id) {
        return respond(Failure::UnknownDevice, None);
    }
    let model = api.shared.device(&id).and_then(|device| device.model());
    let failed = |failure| respond(failure, model.as_deref());
    // Parsed by hand: the errors of the `Json` extractor quote what was sent.
    let enabled = serde_json::from_slice::<Value>(&body)
        .ok()
        .and_then(|body| body.get("enabled").and_then(Value::as_bool));
    let Some(enabled) = enabled else {
        return refused(StatusCode::BAD_REQUEST, "bad_body", "petición no válida");
    };
    let unwritten = || {
        let status = StatusCode::INTERNAL_SERVER_ERROR;
        refused(status, "write", "no se pudo guardar")
    };
    let flag = |on| {
        let kept = api.registry.set_auto_unlock(&id, on);
        if kept.is_ok()
            && let Some(device) = api.shared.device(&id)
        {
            device.set_auto_unlock(on);
        }
        kept.map_err(|_| unwritten())
    };
    let owned = id.clone();
    if !enabled {
        if let Err(response) = flag(false) {
            return response;
        }
        if forget_pin_of(&api, &id, true).await {
            let detail = "desactivado, pero el PIN sigue guardado: se borrará al abrir la app";
            return refused(StatusCode::INTERNAL_SERVER_ERROR, "pin_left", detail);
        }
        return ok();
    }
    if model.as_deref().is_some_and(|m| model::way(m).is_none()) {
        return failed(Failure::Unsupported);
    }
    let pin = match field(&body, "pin") {
        Ok(pin) if valid_pin(&pin) => Secret::new(pin),
        _ => {
            let detail = "el PIN debe tener 4 o 6 dígitos";
            return refused(StatusCode::BAD_REQUEST, "bad_pin", detail);
        }
    };
    // An unlock under way would mark the new PIN as proven with what the old one did.
    let device = api.shared.device(&id);
    let _one = match &device {
        Some(device) => Some(device.unlocking.lock().await),
        None => None,
    };
    // The new PIN has opened nothing yet: gone before it is stored.
    if let Some(marker) = api.shared.marker(&id)
        && let Err(error) = std::fs::remove_file(unlock::proven(&marker))
        && error.kind() != std::io::ErrorKind::NotFound
    {
        return unwritten();
    }
    // Before storing: whatever happens next, the PIN can be found again.
    if let Some(mark) = pin_mark(&api.shared, &id)
        && config::write_private(&mark, b"").is_err()
    {
        return unwritten();
    }
    if in_vault(&api, move |vault| vault.keep_pin(&owned, &pin))
        .await
        .is_err()
    {
        return failed(Failure::KeyStore);
    }
    if let Err(response) = flag(true) {
        // Still on when only the PIN was being changed.
        if !is_on(&api.registry, &id) {
            forget_pin_of(&api, &id, true).await;
        }
        return response;
    }
    if let Some(marker) = api.shared.marker(&id) {
        let _ = std::fs::remove_file(marker);
    }
    if let Some(device) = api.shared.device(&id) {
        device.sync_marker();
    }
    ok()
}
