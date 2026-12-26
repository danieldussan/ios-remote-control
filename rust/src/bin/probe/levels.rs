//! `probe levels`: what each ceiling really sends, and how late that makes the video.

use std::time::{Duration, Instant};

use anyhow::{Context, bail};
use ios_viewer::device::{Device, Input, Probe, Stream};
use tokio::time::{MissedTickBehavior, interval, sleep, sleep_until, timeout};

const ROUND_TRIP_EVERY: Duration = Duration::from_secs(2);
/// What `connect` waits before giving up.
const GAVE_UP_MS: u64 = 8_000;
const MIDDLE: u16 = 32768;

struct Run {
    /// Kilobits per second; 0 is no ceiling.
    cap: u64,
    kbps: f64,
    fps: f64,
    kbit_per_frame: f64,
    first_bytes: usize,
    first_ms: u128,
    round_trips: Vec<u64>,
}

/// One stream per ceiling over one connection, in order and then once more.
pub async fn levels(
    device: &mut Device,
    caps: &[u64],
    secs: u64,
    swipe: bool,
) -> anyhow::Result<()> {
    let mut input = match swipe {
        true => Some(device.input().await?),
        false => None,
    };
    let mut runs = Vec::new();
    let mut stopped = Instant::now();
    for &cap in caps.iter().chain(caps) {
        device.bitrate_cap = (cap > 0).then(|| cap * 1000);
        let probe = device.probe().await?;
        let mut stream = super::start_stream(device).await?;
        let run = measure(&probe, &mut stream, input.as_mut(), cap, secs, stopped).await;
        // The end of the run may have cut a swipe in half: let go while the stream is open.
        if let Some(input) = input.as_mut() {
            input.touch(false, MIDDLE, MIDDLE).await?;
        }
        stopped = Instant::now();
        stream.stop().await;
        let run = run?;
        println!("{}", line(&run));
        runs.push(run);
    }
    println!("{}", lighter(caps, &runs));
    println!("{}", lag(&runs));
    Ok(())
}

async fn measure(
    probe: &Probe,
    stream: &mut Stream,
    input: Option<&mut Input>,
    cap: u64,
    secs: u64,
    stopped: Instant,
) -> anyhow::Result<Run> {
    let (mut frames, mut bytes, mut first) = (0u64, 0usize, None);
    let mut round_trips = Vec::new();
    let pictures = async {
        loop {
            let unit = stream.next().await?;
            // Counted from the first key picture, as `stream` does.
            if first.is_none() {
                if !unit.key {
                    stream.request_keyframe();
                    continue;
                }
                first = Some((Instant::now(), unit.annexb.len()));
            }
            frames += 1;
            bytes += unit.annexb.len();
        }
    };
    let pings = async {
        let mut tick = interval(ROUND_TRIP_EVERY);
        tick.set_missed_tick_behavior(MissedTickBehavior::Delay);
        loop {
            tick.tick().await;
            match timeout(Duration::from_millis(GAVE_UP_MS), probe.ask()).await {
                Ok(Ok(taken)) => round_trips.push(taken.as_millis() as u64),
                Err(_) => round_trips.push(GAVE_UP_MS),
                Ok(Err(error)) => return Err(anyhow::Error::from(error).context("round trip")),
            }
        }
    };
    let swipes = async {
        let Some(input) = input else {
            return std::future::pending().await;
        };
        // The HID gate opens once the stream is running.
        sleep(Duration::from_secs(2)).await;
        loop {
            for (from, to) in [(45000, 20000), (20000, 45000)] {
                swipe(input, from, to).await?;
                sleep(Duration::from_millis(500)).await;
            }
        }
    };
    let failed: anyhow::Result<()> = tokio::select! {
        ended = pictures => ended,
        ended = pings => ended,
        ended = swipes => ended,
        () = sleep_until(tokio::time::Instant::now() + Duration::from_secs(secs)) => Ok(()),
        _ = tokio::signal::ctrl_c() => bail!("interrupted"),
    };
    failed?;
    let (at, first_bytes) = first.with_context(|| format!("no key picture in {secs} s"))?;
    let span = at.elapsed().as_secs_f64().max(0.001);
    let kbit = bytes as f64 * 8.0 / 1000.0;
    round_trips.sort_unstable();
    Ok(Run {
        cap,
        kbps: kbit / span,
        fps: frames as f64 / span,
        kbit_per_frame: kbit / frames as f64,
        first_bytes,
        first_ms: (at - stopped).as_millis(),
        round_trips,
    })
}

async fn swipe(input: &mut Input, from: u16, to: u16) -> anyhow::Result<()> {
    for step in 0..=20 {
        let y = i32::from(from) + (i32::from(to) - i32::from(from)) * step / 20;
        input.touch(true, MIDDLE, y as u16).await?;
        sleep(Duration::from_millis(12)).await;
    }
    input.touch(false, MIDDLE, to).await
}

fn median(sorted: &[u64]) -> Option<u64> {
    sorted.get(sorted.len() / 2).copied()
}

fn line(run: &Run) -> String {
    let trips = &run.round_trips;
    let shown = |ms: Option<u64>| match ms {
        None => "-".into(),
        Some(ms) if ms >= GAVE_UP_MS => "8 s or more".into(),
        Some(ms) => format!("{ms} ms"),
    };
    format!(
        "cap {}: {:.0} kb/s, {:.1} fps, {:.1} kbit/frame, first key {} bytes after {} ms, round_trip {} / {} / {}",
        run.cap,
        run.kbps,
        run.fps,
        run.kbit_per_frame,
        run.first_bytes,
        run.first_ms,
        shown(trips.first().copied()),
        shown(median(trips)),
        shown(trips.last().copied()),
    )
}

/// Mean traffic of the runs of one ceiling.
fn sent(runs: &[Run], cap: u64) -> f64 {
    let kbps: Vec<f64> = runs
        .iter()
        .filter(|r| r.cap == cap)
        .map(|r| r.kbps)
        .collect();
    kbps.iter().sum::<f64>() / kbps.len().max(1) as f64
}

fn lighter(caps: &[u64], runs: &[Run]) -> String {
    let pairs: Vec<String> = caps
        .windows(2)
        .map(|pair| {
            let (before, after) = (sent(runs, pair[0]), sent(runs, pair[1]));
            let ok = if after <= before * 0.75 { "yes" } else { "NO" };
            let less = (1.0 - after / before.max(0.001)) * 100.0;
            format!("{} -> {}: {ok} ({less:.0} % less)", pair[0], pair[1])
        })
        .collect();
    format!(
        "at least 25 % less than the one before: {}",
        pairs.join(", ")
    )
}

/// The round trip with the most traffic against the one with the least.
fn lag(runs: &[Run]) -> String {
    let by_traffic = |a: &&Run, b: &&Run| a.kbps.total_cmp(&b.kbps);
    let typical = |run: Option<&Run>| run.and_then(|r| median(&r.round_trips));
    let most = typical(runs.iter().max_by(by_traffic));
    let least = typical(runs.iter().min_by(by_traffic));
    let (Some(most), Some(least)) = (most, least) else {
        return "round_trip rose with the traffic: not measured".into();
    };
    // Half as much again, and more than the noise of a wifi.
    let rose = most > least * 3 / 2 && most > least + 50;
    format!(
        "round_trip rose with the traffic: {} ({least} ms with the least, {most} ms with the most)",
        if rose { "yes" } else { "NO" }
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(cap: u64, kbps: f64, trip: u64) -> Run {
        Run {
            cap,
            kbps,
            fps: 0.0,
            kbit_per_frame: 0.0,
            first_bytes: 0,
            first_ms: 0,
            round_trips: vec![trip],
        }
    }

    #[test]
    fn a_ceiling_counts_only_if_it_sends_a_quarter_less() {
        let runs = [
            run(0, 1000.0, 1),
            run(600, 500.0, 1),
            run(300, 450.0, 1),
            run(0, 600.0, 1),
        ];
        let said = lighter(&[0, 600, 300], &runs);
        assert!(said.contains("0 -> 600: yes (38 % less)"), "{said}");
        assert!(said.contains("600 -> 300: NO (10 % less)"), "{said}");
    }

    #[test]
    fn lag_is_the_round_trip_growing_with_the_traffic() {
        assert!(lag(&[run(0, 900.0, 400), run(150, 100.0, 90)]).contains(": yes"));
        assert!(lag(&[run(0, 900.0, 100), run(150, 100.0, 90)]).contains(": NO"));
        assert!(lag(&[]).contains("not measured"));
    }
}
