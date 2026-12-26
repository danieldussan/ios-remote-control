//! Whether a secret may be typed. In memory: every start asks again.

use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::Duration,
};

use tokio::{
    sync::oneshot,
    time::{Instant, timeout},
};

use super::state::{Pending, Secrets, Shared};
use crate::viewer::random_token;

const ANSWER_WITHIN: Duration = Duration::from_secs(55);
/// The owner's decision for a passcode prompt.
const CONFIRM_WITHIN: Duration = Duration::from_secs(30);
/// How long a refused name is not asked about again.
const DENIED_FOR: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    Denied,
    NoAnswer,
    Busy,
    NoApp,
}

/// A secret name and a device id: allowed on one iPhone says nothing of another.
type Key = (String, String);

struct Waiting {
    asked: Pending,
    answer: oneshot::Sender<bool>,
}

#[derive(Default)]
struct Inner {
    /// Whether the desktop app holds our stdin: nobody else can approve.
    owner: bool,
    bypass: bool,
    /// The owner switched the bypass in this run.
    chosen: bool,
    unsaved: u32,
    approved: HashSet<Key>,
    denied: HashMap<Key, Instant>,
    /// Devices whose last passcode confirmation was not allowed.
    refused: HashMap<String, Instant>,
    pending: Option<Waiting>,
}

pub struct Approvals {
    inner: Mutex<Inner>,
    shared: Arc<Shared>,
}

/// Withdraws the request if its caller goes away.
struct Withdraw<'a> {
    approvals: &'a Approvals,
    id: String,
}

impl Drop for Withdraw<'_> {
    fn drop(&mut self) {
        let mut inner = self.approvals.lock();
        if inner
            .pending
            .as_ref()
            .is_some_and(|w| w.asked.id == self.id)
        {
            inner.pending = None;
            self.approvals.publish(&inner);
        }
    }
}

impl Approvals {
    pub fn new(shared: Arc<Shared>, owner: bool) -> Approvals {
        let inner = Inner {
            owner,
            ..Inner::default()
        };
        let approvals = Approvals {
            inner: Mutex::new(inner),
            shared,
        };
        approvals.publish(&approvals.lock());
        approvals
    }

    pub fn log(&self, line: &str) {
        self.shared.log(line);
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Called with the lock held, so that snapshots keep the order of the changes.
    fn publish(&self, inner: &Inner) {
        self.shared.set_secrets(Secrets {
            owner: inner.owner,
            bypass: inner.bypass,
            unsaved: inner.unsaved,
            pending: inner.pending.as_ref().map(|w| w.asked.clone()),
        });
    }

    pub async fn ask(
        &self,
        name: &str,
        device: &str,
        device_name: Option<String>,
    ) -> Result<(), Refusal> {
        let (id, answer) = {
            let mut inner = self.lock();
            if !inner.owner {
                return Err(Refusal::NoApp);
            }
            let key = (name.to_string(), device.to_string());
            if inner.bypass || inner.approved.contains(&key) {
                return Ok(());
            }
            let denied = inner.denied.get(&key);
            if denied.is_some_and(|at| at.elapsed() < DENIED_FOR) {
                return Err(Refusal::Denied);
            }
            self.queue(&mut inner, name, device, device_name, false)?
        };
        self.answered(id, answer, ANSWER_WITHIN).await
    }

    /// One passcode confirmation: never remembered, and the bypass does not answer it.
    pub async fn confirm(&self, device: &str, device_name: Option<String>) -> Result<(), Refusal> {
        let (id, answer) = {
            let mut inner = self.lock();
            if !inner.owner {
                return Err(Refusal::NoApp);
            }
            let refused = inner.refused.get(device);
            if refused.is_some_and(|at| at.elapsed() < DENIED_FOR) {
                return Err(Refusal::Denied);
            }
            self.queue(&mut inner, "PIN", device, device_name, true)?
        };
        let done = self.answered(id, answer, CONFIRM_WITHIN).await;
        // Asking again at once is a chance to allow by mistake.
        if done.is_err() {
            let mut inner = self.lock();
            inner.refused.insert(device.to_string(), Instant::now());
        }
        done
    }

    /// One question at a time.
    fn queue(
        &self,
        inner: &mut Inner,
        name: &str,
        device: &str,
        device_name: Option<String>,
        prompt: bool,
    ) -> Result<(String, oneshot::Receiver<bool>), Refusal> {
        if inner.pending.is_some() {
            return Err(Refusal::Busy);
        }
        let id = random_token();
        let (sender, answer) = oneshot::channel();
        inner.pending = Some(Waiting {
            asked: Pending {
                id: id.clone(),
                name: name.to_string(),
                device: Some(device.to_string()),
                device_name,
                prompt,
            },
            answer: sender,
        });
        self.publish(inner);
        Ok((id, answer))
    }

    async fn answered(
        &self,
        id: String,
        answer: oneshot::Receiver<bool>,
        within: Duration,
    ) -> Result<(), Refusal> {
        let _withdraw = Withdraw {
            approvals: self,
            id,
        };
        match timeout(within, answer).await {
            Ok(Ok(true)) => Ok(()),
            Ok(_) => Err(Refusal::Denied),
            Err(_) => Err(Refusal::NoAnswer),
        }
    }

    pub fn decide(&self, id: &str, allow: bool) {
        let mut inner = self.lock();
        if !inner.owner {
            return;
        }
        let Some(waiting) = inner.pending.take_if(|w| w.asked.id == id) else {
            return;
        };
        let prompt = waiting.asked.prompt;
        let key = (waiting.asked.name, waiting.asked.device.unwrap_or_default());
        if prompt {
        } else if allow {
            inner.denied.remove(&key);
            inner.approved.insert(key);
        } else {
            inner.denied.insert(key, Instant::now());
        }
        self.publish(&inner);
        let _ = waiting.answer.send(allow);
    }

    pub fn set_bypass(&self, on: bool) {
        let mut inner = self.lock();
        if !inner.owner {
            return;
        }
        inner.bypass = on;
        inner.chosen = true;
        let through = match on {
            true => inner.pending.take_if(|w| !w.asked.prompt),
            false => None,
        };
        self.publish(&inner);
        if let Some(waiting) = through {
            let _ = waiting.answer.send(true);
        }
    }

    /// Whether the last switch of the bypass reached the key store. Only an "off" that did
    /// not is worth telling: the next run would turn it on again.
    pub fn kept(&self, on: bool, saved: bool) {
        let mut inner = self.lock();
        inner.unsaved = if on || saved { 0 } else { inner.unsaved + 1 };
        self.publish(&inner);
    }

    /// The bypass was left on in an earlier run. Ignored once the owner has switched it.
    pub fn restore(&self) {
        let mut inner = self.lock();
        if inner.owner && !inner.chosen {
            inner.bypass = true;
            self.publish(&inner);
        }
    }

    /// Saved or deleted: the approval was for the value before.
    pub fn forget(&self, name: &str) {
        let mut inner = self.lock();
        inner.approved.retain(|(secret, _)| secret != name);
        // Dropping the sender refuses.
        let waits = |w: &mut Waiting| !w.asked.prompt && w.asked.name == name;
        if inner.pending.take_if(waits).is_some() {
            self.publish(&inner);
        }
    }

    /// The iPhone was removed.
    pub fn drop_device(&self, id: &str) {
        let mut inner = self.lock();
        inner.approved.retain(|(_, device)| device != id);
        inner.denied.retain(|(_, device), _| device != id);
        inner.refused.remove(id);
        let waits = |w: &mut Waiting| w.asked.device.as_deref() == Some(id);
        if inner.pending.take_if(waits).is_some() {
            self.publish(&inner);
        }
    }

    /// The account closed. The bypass is the owner's to turn off.
    pub fn reset(&self) {
        let mut inner = self.lock();
        inner.approved.clear();
        inner.denied.clear();
        inner.refused.clear();
        inner.pending = None;
        self.publish(&inner);
    }
}

#[cfg(test)]
mod tests {
    use std::{sync::Arc, time::Duration};

    use tokio::{task::JoinHandle, time::sleep};

    use super::*;
    use crate::agent::state::Shared;

    fn approvals(owner: bool) -> (Arc<Approvals>, Arc<Shared>) {
        let shared = Arc::new(Shared::new());
        (Arc::new(Approvals::new(shared.clone(), owner)), shared)
    }

    fn pending(shared: &Shared) -> Option<String> {
        Some(shared.snapshot().secrets?.pending?.id)
    }

    async fn asking(
        approvals: &Arc<Approvals>,
        shared: &Shared,
        name: &'static str,
    ) -> (JoinHandle<Result<(), Refusal>>, String) {
        let approvals = approvals.clone();
        let asked = tokio::spawn(async move { approvals.ask(name, "d1", None).await });
        sleep(Duration::from_millis(1)).await;
        (asked, pending(shared).expect("nothing waits"))
    }

    #[tokio::test(start_paused = true)]
    async fn allowed_once_per_name_denied_for_a_minute_or_no_answer() {
        let (approvals, shared) = approvals(true);
        let (asked, id) = asking(&approvals, &shared, "A").await;
        assert_eq!(approvals.ask("B", "d1", None).await, Err(Refusal::Busy));
        approvals.decide("another", true);
        approvals.decide(&id, true);
        assert_eq!(asked.await.unwrap(), Ok(()));
        assert_eq!(pending(&shared), None);
        assert_eq!(approvals.ask("A", "d1", None).await, Ok(()));

        let (asked, next) = asking(&approvals, &shared, "B").await;
        assert_ne!(id, next);
        approvals.decide(&id, true);
        assert_eq!(pending(&shared), Some(next.clone()), "an old id");
        approvals.decide(&next, false);
        assert_eq!(asked.await.unwrap(), Err(Refusal::Denied));
        assert_eq!(approvals.ask("B", "d1", None).await, Err(Refusal::Denied));
        sleep(Duration::from_secs(60)).await;
        assert_eq!(approvals.ask("B", "d1", None).await, Err(Refusal::NoAnswer));
        assert_eq!(pending(&shared), None);
    }

    #[tokio::test(start_paused = true)]
    async fn a_passcode_confirmation_is_asked_every_time_also_with_the_bypass() {
        let (approvals, shared) = approvals(true);
        approvals.set_bypass(true);
        for _ in 0..2 {
            let asking = approvals.clone();
            let asked = tokio::spawn(async move { asking.confirm("d1", None).await });
            sleep(Duration::from_millis(1)).await;
            approvals.set_bypass(true);
            let id = pending(&shared).expect("nothing waits");
            approvals.decide(&id, true);
            assert_eq!(asked.await.unwrap(), Ok(()));
        }
        let start = tokio::time::Instant::now();
        let unanswered = approvals.confirm("d1", None).await;
        assert_eq!(unanswered, Err(Refusal::NoAnswer));
        assert_eq!(start.elapsed().as_secs(), 30);
        // Not allowed: nothing is asked again for a minute.
        let again = approvals.confirm("d1", None).await;
        assert_eq!(again, Err(Refusal::Denied));
        sleep(Duration::from_secs(60)).await;
        let again = approvals.confirm("d1", None).await;
        assert_eq!(again, Err(Refusal::NoAnswer));
    }

    #[tokio::test(start_paused = true)]
    async fn a_caller_that_goes_away_withdraws_its_request() {
        let (approvals, shared) = approvals(true);
        let (asked, id) = asking(&approvals, &shared, "A").await;
        asked.abort();
        assert!(asked.await.is_err());
        assert_eq!(pending(&shared), None);
        approvals.decide(&id, true);
        assert_eq!(approvals.ask("A", "d1", None).await, Err(Refusal::NoAnswer));
    }

    #[tokio::test(start_paused = true)]
    async fn forget_and_reset_refuse_whoever_waits() {
        let (approvals, shared) = approvals(true);
        let (asked, _) = asking(&approvals, &shared, "A").await;
        approvals.forget("A");
        assert_eq!(asked.await.unwrap(), Err(Refusal::Denied));

        let (asked, id) = asking(&approvals, &shared, "B").await;
        approvals.decide(&id, true);
        asked.await.unwrap().unwrap();
        approvals.forget("B");
        let (asked, _) = asking(&approvals, &shared, "B").await;
        approvals.reset();
        assert_eq!(asked.await.unwrap(), Err(Refusal::Denied));
        assert_eq!(pending(&shared), None);
    }

    #[tokio::test(start_paused = true)]
    async fn the_bypass_stays_on_through_a_reset_and_is_not_remembered() {
        let (approvals, shared) = approvals(true);
        let (asked, _) = asking(&approvals, &shared, "A").await;
        approvals.set_bypass(true);
        assert_eq!(asked.await.unwrap(), Ok(()));
        approvals.reset();
        assert!(shared.snapshot().secrets.unwrap().bypass);
        assert_eq!(approvals.ask("B", "d1", None).await, Ok(()));
        approvals.set_bypass(false);
        assert_eq!(approvals.ask("A", "d1", None).await, Err(Refusal::NoAnswer));
    }

    #[tokio::test(start_paused = true)]
    async fn a_late_read_of_the_kept_bypass_does_not_undo_the_user() {
        let (approvals, shared) = approvals(true);
        approvals.restore();
        assert!(shared.snapshot().secrets.unwrap().bypass);
        approvals.set_bypass(false);
        approvals.restore();
        assert!(!shared.snapshot().secrets.unwrap().bypass);
    }

    #[tokio::test]
    async fn without_an_owner_nothing_is_ever_allowed() {
        let (approvals, shared) = approvals(false);
        approvals.set_bypass(true);
        approvals.restore();
        approvals.decide("x", true);
        assert_eq!(approvals.ask("A", "d1", None).await, Err(Refusal::NoApp));
        let secrets = shared.snapshot().secrets.unwrap();
        assert!(!secrets.owner && !secrets.bypass);
    }
}
