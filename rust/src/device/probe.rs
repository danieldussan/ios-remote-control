//! The round trip of the tunnel while it carries video: one question after another over a
//! lockdown connection opened beforehand. Opening a port would not do: the tunnel's only
//! task waits for the SYN-ACK itself, and moves no video and no input meanwhile.

use std::{io, time::Duration};

use idevice::lockdown::LockdownClient;
use tokio::{
    sync::{mpsc, oneshot},
    time::Instant,
};

pub struct Probe(mpsc::UnboundedSender<oneshot::Sender<()>>);

impl Probe {
    pub fn new(mut client: LockdownClient) -> Probe {
        let (questions, mut asked) = mpsc::unbounded_channel::<oneshot::Sender<()>>();
        // A task of its own: a question given up halfway would leave its answer to be read
        // as the next one.
        tokio::spawn(async move {
            while let Some(reply) = asked.recv().await {
                if reply.is_closed() {
                    continue;
                }
                if client
                    .get_value(Some("PasswordProtected"), None)
                    .await
                    .is_err()
                {
                    break;
                }
                let _ = reply.send(());
            }
        });
        Probe(questions)
    }

    /// False once the connection has failed.
    pub fn alive(&self) -> bool {
        !self.0.is_closed()
    }

    /// The answer comes behind whatever video is queued, so the time says how late the
    /// video is.
    pub fn ask(&self) -> impl Future<Output = io::Result<Duration>> + Send + use<> {
        let (reply, answer) = oneshot::channel();
        let start = Instant::now();
        let _ = self.0.send(reply);
        async move {
            answer.await.map_err(|_| io::ErrorKind::BrokenPipe)?;
            Ok(start.elapsed())
        }
    }
}

#[cfg(test)]
mod tests {
    use idevice::RsdService;

    use super::*;
    use crate::device::fake;

    const TRIP: Duration = Duration::from_millis(600);

    #[tokio::test]
    async fn a_slow_answer_holds_back_neither_video_nor_input() {
        let (mut adapter, mut peer) = fake::tunnel(TRIP);
        let video = adapter.bind_udp(0).await.unwrap();
        let stream = adapter.connect(fake::PORT).await.unwrap();
        let client = <LockdownClient as RsdService>::from_stream(Box::new(stream));
        let probe = Probe::new(client.await.unwrap());

        let port = video.local_port();
        let asked = Instant::now();
        let answer = probe.ask();
        let flow = async {
            let mut longest = Duration::ZERO;
            let mut last = Instant::now();
            for _ in 0..40 {
                tokio::time::sleep(Duration::from_millis(20)).await;
                peer.datagram(port, vec![1]);
                video.recv().await.unwrap();
                longest = longest.max(last.elapsed());
                last = Instant::now();
                let sent = Instant::now();
                video.send_to(50001, vec![2]).await.unwrap();
                let heard = peer.heard.recv().await.unwrap();
                longest = longest.max(heard - sent);
            }
            longest
        };
        let (taken, longest) = tokio::join!(answer, flow);
        let taken = taken.unwrap();
        assert!(taken >= TRIP && taken >= asked.elapsed() / 2, "{taken:?}");
        assert!(longest < TRIP / 3, "video or input waited {longest:?}");
        assert!(probe.alive());
    }
}
