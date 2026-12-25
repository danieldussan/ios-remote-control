use std::{future::pending, sync::atomic::Ordering, time::Duration};

use tokio::{io::AsyncReadExt, time::timeout};

use super::*;

const T: u64 = 1_766_689_000_000;
const UDP: u8 = 17;
const TCP: u8 = 6;

fn packet(next: u8, payload: usize) -> Vec<u8> {
    let mut packet = vec![0; 40];
    packet[0] = 0x60;
    packet[4..6].copy_from_slice(&(payload as u16).to_be_bytes());
    packet[6] = next;
    packet.resize(40 + payload, 0xAA);
    packet
}

/// Video, captures and rest after reading `data` in cuts of `cut` bytes.
async fn split(data: &[u8], cut: usize, capturing: bool) -> [u64; 3] {
    let stats = Stats::default();
    let meter = stats.meter();
    let _capturing = capturing.then(|| meter.capture());
    let mut stream = meter.wrap(data);
    let mut buffer = vec![0; cut];
    while stream.read(&mut buffer).await.unwrap() > 0 {}
    stats.traffic.totals()
}

#[tokio::test]
async fn mixed_packets_add_up_the_same_however_the_reads_cut_them() {
    let data = [
        packet(TCP, 100),
        packet(UDP, 1200),
        packet(TCP, 0),
        packet(UDP, 3),
    ]
    .concat();
    for cut in [data.len(), 1, 7] {
        assert_eq!(split(&data, cut, false).await, [1283, 0, 180], "{cut}");
        assert_eq!(split(&data, cut, true).await, [1283, 180, 0], "{cut}");
    }
}

#[tokio::test]
async fn each_connection_counts_its_own_bytes() {
    let stats = Stats::default();
    let (one, other) = (stats.meter(), stats.meter());
    let data = packet(TCP, 100);
    let mut stream = one.wrap(data.as_slice());
    let mut buffer = [0; 64];
    while stream.read(&mut buffer).await.unwrap() > 0 {}
    assert_eq!((one.received(), other.received()), (140, 0));
}

#[tokio::test]
async fn what_is_not_ipv6_counts_as_rest_from_then_on() {
    let data = [packet(UDP, 10), vec![0x45; 60], packet(UDP, 10)].concat();
    for cut in [data.len(), 7] {
        assert_eq!(split(&data, cut, true).await, [50, 0, 110], "{cut}");
    }
}

#[tokio::test(start_paused = true)]
async fn a_cancelled_capture_leaves_capturing_off() {
    let meter = Stats::default().meter();
    let capture = async {
        let _capturing = meter.capture();
        assert!(meter.capturing.load(Ordering::Relaxed));
        pending::<()>().await
    };
    assert!(timeout(Duration::from_secs(1), capture).await.is_err());
    assert!(!meter.capturing.load(Ordering::Relaxed));
}

#[test]
fn a_gap_in_the_connection_marks_the_step_down() {
    let stats = Stats::default();
    let down = || stats.lock().samples.back().unwrap().1.down;
    stats.sample(T);
    assert!(down(), "not connected yet");
    stats.connected(Link::Usb, T);
    stats.sample(T);
    assert!(down(), "connected during the step only");
    stats.sample(T + 5000);
    assert!(!down());
    // Down and up again between two samples.
    stats.dropped(T + 6000);
    stats.connected(Link::Usb, T + 7000);
    stats.sample(T + 10_000);
    assert!(down());
    stats.sample(T + 15_000);
    assert!(!down());
}

#[test]
fn a_sample_takes_what_arrived_since_the_last_one() {
    let stats = Stats::default();
    stats.replayed(500);
    (0..300).for_each(|_| stats.picture());
    stats.sample(T);
    stats.sample(T + 5000);
    let inner = stats.lock();
    let video: Vec<u64> = inner.samples.iter().map(|s| s.1.video).collect();
    assert_eq!(video, [500, 0]);
    assert_eq!(inner.fps, 0);
    assert_eq!(inner.last_contact, Some(T));
}

#[test]
fn the_ring_keeps_one_hour() {
    let stats = Stats::default();
    for step in 0..800 {
        stats.replayed(step);
        stats.sample(T + step as u64 * 5000);
    }
    let inner = stats.lock();
    assert_eq!(inner.samples.len(), 720);
    assert_eq!(inner.samples.front().unwrap().1.video, 80);
}

#[test]
fn an_old_latency_is_unknown() {
    let stats = Stats::default();
    assert_eq!(stats.latency_ms(T), None);
    stats.latency(Duration::from_millis(18), T);
    assert_eq!(stats.latency_ms(T + 45_000), Some(18));
    assert_eq!(stats.latency_ms(T + 45_001), None);
}

#[test]
fn an_outage_is_told_once_and_then_how_long_it_lasted() {
    let stats = Stats::default();
    stats.connected(Link::Network, T);
    stats.dropped(T + 1000);
    for n in 0..5 {
        stats.unreachable(T + 2000 + n * 1000);
    }
    stats.connected(Link::Network, T + 10_500);
    let kinds: Vec<What> = stats.lock().events.iter().map(|e| e.what).collect();
    assert_eq!(
        kinds,
        [
            What::Reconnected { seconds: 9 },
            What::Unreachable,
            What::Dropped,
            What::Connected {
                link: Link::Network
            },
        ]
    );
}

#[test]
fn captures_keep_the_last_good_ones_the_totals_and_why_they_failed() {
    let stats = Stats::default();
    for n in 0..25 {
        stats.capture(Duration::from_millis(n), Ok(n as usize), T);
    }
    stats.capture(Duration::from_secs(30), Err(Reason::Stalled), T);
    stats.input_lost(T);
    for _ in 0..60 {
        stats.input_lost(T + 1);
    }
    let inner = stats.lock();
    assert_eq!(inner.good.len(), 20);
    assert_eq!(inner.good.front(), Some(&(5, 5)));
    assert_eq!((inner.failed, inner.captured), (1, 26));
    assert_eq!(inner.inputs_lost, 61);
    assert_eq!(inner.events.len(), 50);
}

#[test]
fn thirty_and_sixty_minutes_add_up_to_the_same_bytes_as_the_samples() {
    let stats = Stats::default();
    for step in 0..100 {
        stats.replayed(step);
        stats.sample(T);
    }
    for (minutes, measured) in [(30, 17), (60, 9)] {
        let report = stats.report(minutes, T);
        assert_eq!((report.points.len(), report.step), (60, minutes));
        assert_eq!(report.points.iter().flatten().count(), measured);
        assert!(report.points[0].is_none(), "not measuring yet");
        let video: u64 = report.points.iter().flatten().map(|p| p.video).sum();
        assert_eq!(video, (0..100).sum::<usize>() as u64);
    }
    // Five minutes are the last 60 samples.
    let report = stats.report(5, T);
    let video: u64 = report.points.iter().flatten().map(|p| p.video).sum();
    assert_eq!(video, (40..100).sum::<usize>() as u64);
}

#[test]
fn what_is_unknown_is_null_and_the_captures_are_their_median() {
    let stats = Stats::default();
    let empty = serde_json::to_value(stats.report(5, T)).unwrap();
    assert_eq!(
        empty["link"],
        serde_json::json!({"route": null, "path": null, "latency_ms": null,
            "connected_at": null, "last_contact": null})
    );
    assert_eq!(empty["captures"]["typical_ms"], serde_json::Value::Null);
    assert_eq!(empty["video"]["state"], "off");
    for (ms, bytes) in [(900, 30), (100, 10), (500, 20)] {
        stats.capture(Duration::from_millis(ms), Ok(bytes), T);
    }
    stats.capture(Duration::from_secs(30), Err(Reason::Stalled), T + 1);
    let report = serde_json::to_value(stats.report(5, T + 1)).unwrap();
    assert_eq!(
        report["captures"],
        serde_json::json!({"typical_ms": 500, "typical_bytes": 20, "failed": 1, "total": 4})
    );
    assert_eq!(
        report["events"],
        serde_json::json!([{"at": T + 1, "kind": "capture_failed", "reason": "stalled"}])
    );
}

#[test]
fn what_is_old_is_shown_where_it_happened_and_never_as_now() {
    let stats = Stats::default();
    let bytes = |minutes, now| {
        let report = stats.report(minutes, now);
        let points = report.points.iter();
        points.map(|p| p.map(|p| p.video)).collect::<Vec<_>>()
    };
    let at = |step: u64| T + step * 5000;
    for step in 0..60 {
        stats.replayed(1);
        stats.sample(at(step));
    }
    // The computer slept for an hour: the timer did not run.
    let woke = at(59) + 3_600_000;
    assert!(bytes(5, woke).iter().all(Option::is_none));
    stats.replayed(7);
    stats.sample(woke);
    let five = bytes(5, woke);
    assert_eq!(five[59], Some(7));
    assert!(five[..59].iter().all(Option::is_none));
    // An hour ago is off the chart of the hour, which ends with what is measured now.
    let hour = bytes(60, woke);
    assert_eq!(hour.iter().flatten().sum::<u64>(), 7);
    // Half an hour after that, it sits in the middle of the chart.
    let later = bytes(60, woke + 1_800_000);
    assert_eq!(later[29], Some(7));
    assert_eq!(later.iter().flatten().count(), 1);
}

#[test]
fn a_capture_replaces_the_screen_the_iphone_said_not_the_other_way_round() {
    let mut png = std::io::Cursor::new(Vec::new());
    image::RgbImage::new(3, 7)
        .write_to(&mut png, image::ImageFormat::Png)
        .unwrap();
    let stats = Stats::default();
    stats.screen_hint((10, 20));
    assert_eq!(stats.screen_size(), Some((10, 20)));
    stats.screen(png.get_ref());
    stats.screen_hint((10, 20));
    assert_eq!(stats.screen_size(), Some((3, 7)));
}
