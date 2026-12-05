//! Session behavior against an in-memory link and Tokio's paused clock.

use std::collections::{BTreeMap, VecDeque};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use rose_proto::{
    Capability, Command, EncodeError, Gesture, ModelSpec, NoiseMode, Side, TouchSlot, codec_for,
};
use rose_registry::by_id;
use rose_session::{
    CommandError, FrameWriter, Link, LogEntry, Phase, SessionHandle, TouchSlotKey, TransportError,
    WriteFuture, WriteOutcome, start,
};
use tokio::sync::{broadcast, mpsc};
use tokio::time::{Instant, sleep};

type Writes = Arc<Mutex<Vec<(Instant, Vec<u8>)>>>;
type Script = Arc<Mutex<VecDeque<Result<(), TransportError>>>>;

struct FakeWriter {
    writes: Writes,
    script: Script,
}

impl FrameWriter for FakeWriter {
    fn write<'a>(&'a mut self, frame: &'a [u8]) -> WriteFuture<'a> {
        self.writes.lock().unwrap().push((Instant::now(), frame.to_vec()));
        let result = self.script.lock().unwrap().pop_front().unwrap_or(Ok(()));
        Box::pin(async move { result })
    }
}

struct Rig {
    model: &'static ModelSpec,
    handle: SessionHandle,
    /// The receiver `start` returned.
    log: broadcast::Receiver<LogEntry>,
    writes: Writes,
    script: Script,
    feed: mpsc::Sender<Vec<u8>>,
}

impl Rig {
    fn new(id: &str) -> Self {
        let model = &by_id(id)[0];
        let writes = Writes::default();
        let script = Script::default();
        let (feed, notifications) = mpsc::channel(64);
        let writer = Box::new(FakeWriter { writes: writes.clone(), script: script.clone() });
        let (handle, log) = start(model, Link { writer, notifications });
        Self { model, handle, log, writes, script, feed }
    }

    fn frames(&self) -> Vec<Vec<u8>> {
        self.writes.lock().unwrap().iter().map(|(_, f)| f.clone()).collect()
    }

    fn times(&self) -> Vec<Instant> {
        self.writes.lock().unwrap().iter().map(|(t, _)| *t).collect()
    }

    fn phase(&self) -> Phase {
        self.handle.state().borrow().phase
    }

    async fn feed_hex(&self, hex: &str) {
        self.feed.send(h(hex)).await.unwrap();
        sleep(Duration::from_millis(1)).await;
    }

    async fn feed_all(&self, frames: &[&str]) {
        for f in frames {
            self.feed_hex(f).await;
        }
    }
}

fn h(s: &str) -> Vec<u8> {
    let digits: Vec<u8> = s.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    digits
        .chunks(2)
        .map(|p| u8::from_str_radix(std::str::from_utf8(p).unwrap(), 16).unwrap())
        .collect()
}

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

fn assert_gaps(times: &[Instant], at_least: Duration) {
    for pair in times.windows(2) {
        assert!(pair[1] - pair[0] >= at_least, "write gap {:?} < {at_least:?}", pair[1] - pair[0]);
    }
}

/// rose_reverse analysis/i5_live_read_2026-10-18.jsonl, RX lines in order
/// (the battery report arrived three times).
const I5_LIVE_RX: [&str; 15] = [
    "09ff00000101011100000164620000ffe2",
    "09ff00000101011100000164620000ffe2",
    "09ff00000106020e000000010020",
    "09ff00000102010b000118",
    "09ff00000106030b00011e",
    "09ff00000108010b00011e",
    "09ff00000101011100000164620000ffe2",
    "09ff0000010d010e00010205002d",
    "09ff00000104011200060502040605030746",
    "09ff0000010a010b00001f",
    "09ff00000106050e000101010126",
    "09ff0000010c010b000122",
    "09ff00000106070b000223",
    "09ff00000106040b00001e",
    "09ff0000010e030b000126",
];

const I5_NOISE_ANC: &str = "09ff00000106020e000100000020";
const I5_NOISE_NORMAL: &str = "09ff00000106020e000001000020";
const I5_NOISE_WIND: &str = "09ff00000106020e000000010020";
const I5_QUERY_NOISE: &str = "08ee00000006020a0008";

async fn loaded_i5() -> Rig {
    let rig = Rig::new("EARFREE_I5");
    sleep(ms(2000)).await; // handshake: 13 frames, 100 ms apart
    rig.feed_all(&I5_LIVE_RX).await;
    assert_eq!(rig.phase(), Phase::Loaded);
    rig
}

// ------------------------------------------------------------ handshake

#[tokio::test(start_paused = true)]
async fn i5_handshake_frames_in_order_with_write_gaps() {
    let rig = Rig::new("EARFREE_I5");
    sleep(ms(2000)).await;
    let expected: Vec<Vec<u8>> =
        codec_for(rig.model).init_sequence().into_iter().map(|s| s.frame).collect();
    assert_eq!(expected.len(), 13);
    assert_eq!(rig.frames(), expected);
    assert_gaps(&rig.times(), ms(100));
    assert_eq!(rig.phase(), Phase::Handshaking);
}

#[tokio::test(start_paused = true)]
async fn i5_live_frames_reach_loaded_with_the_recorded_values() {
    let rig = Rig::new("EARFREE_I5");
    sleep(ms(2000)).await;
    let mut state = rig.handle.state();

    rig.feed_hex(I5_LIVE_RX[0]).await;
    assert_eq!(rig.phase(), Phase::Responding);
    rig.feed_all(&I5_LIVE_RX[1..]).await;
    assert_eq!(rig.phase(), Phase::Loaded);
    assert!(state.has_changed().unwrap());

    let s = state.borrow_and_update().clone();
    let v = &s.values;
    let battery = &v.battery.as_ref().unwrap().value;
    assert_eq!(battery.left.unwrap().value.percent, Some(100));
    assert_eq!(battery.right.unwrap().value.percent, Some(98));
    assert_eq!(battery.case, None);
    assert_eq!(v.noise_mode.as_ref().unwrap().value, NoiseMode::Wind);
    assert_eq!(v.eq_preset.as_ref().unwrap().value, 1);
    assert!(!v.game_mode.as_ref().unwrap().value);
    assert_eq!(v.audio_mode.as_ref().unwrap().value, 1);
    assert!(!v.multipoint.as_ref().unwrap().value);
    let fw = &v.firmware.as_ref().unwrap().value;
    assert_eq!((fw.display.as_str(), fw.number), ("125", Some(125)));
    let slot = |side, gesture| TouchSlotKey::from(TouchSlot { side, gesture });
    let expected: BTreeMap<TouchSlotKey, u8> = [
        (slot(Side::Left, Gesture::Single), 6),
        (slot(Side::Left, Gesture::Double), 5),
        (slot(Side::Left, Gesture::Triple), 2),
        (slot(Side::Left, Gesture::Long), 4),
        (slot(Side::Right, Gesture::Single), 6),
        (slot(Side::Right, Gesture::Double), 5),
        (slot(Side::Right, Gesture::Triple), 3),
        (slot(Side::Right, Gesture::Long), 7),
    ]
    .into();
    assert_eq!(v.touch_actions.as_ref().unwrap().value, expected);
    assert!(v.touch_enabled.as_ref().unwrap().value);
    assert!(!v.ear_detection.as_ref().unwrap().value);
    assert_eq!(v.anc_level.as_ref().unwrap().value, 5);
    assert_eq!(v.transparency_level.as_ref().unwrap().value, 1);
    assert_eq!(v.prompt_volume.as_ref().unwrap().value, 2);
    let cycle = &v.anc_cycle.as_ref().unwrap().value;
    for mode in [NoiseMode::Anc, NoiseMode::Normal, NoiseMode::Transparency, NoiseMode::Wind] {
        assert!(cycle.contains(&mode), "{mode:?}");
    }
    assert!(s.pending.is_empty());

    // Loaded early: no re-query ever goes out.
    sleep(Duration::from_secs(30)).await;
    assert_eq!(rig.frames().len(), 13);
}

#[tokio::test(start_paused = true)]
async fn requery_asks_only_for_missing_and_stops_after_four_rounds() {
    let rig = Rig::new("EARFREE_I5");
    sleep(ms(2000)).await;
    rig.feed_hex(I5_LIVE_RX[0]).await; // battery only

    let model = rig.model;
    let mut missing: Vec<Capability> = model
        .capabilities
        .iter()
        .copied()
        .filter(|c| !matches!(c, Capability::Battery | Capability::FindDevice))
        .collect();
    missing.sort_by_key(|c| format!("{c:?}"));
    let round = codec_for(model).query(&missing).unwrap();
    assert_eq!(round.len(), 12); // multipoint and audio mode share one frame

    // Handshake writes end at 1.2 s; rounds at 3.0, 4.8, 6.6, 8.4 (the last
    // one written by 9.6 s); loaded at 10.2. Now is ~2.0 s.
    sleep(ms(8000)).await;
    assert_eq!(rig.phase(), Phase::Responding);
    let frames = rig.frames();
    assert_eq!(frames.len(), 13 + 4 * 12);
    for r in 0..4 {
        let mut got = frames[13 + r * 12..13 + (r + 1) * 12].to_vec();
        let mut want = round.clone();
        got.sort();
        want.sort();
        assert_eq!(got, want, "round {r}");
    }

    sleep(Duration::from_secs(1)).await;
    assert_eq!(rig.phase(), Phase::Loaded);
    sleep(Duration::from_secs(30)).await;
    assert_eq!(rig.frames().len(), 13 + 4 * 12);
    assert_gaps(&rig.times(), ms(100));
}

#[tokio::test(start_paused = true)]
async fn v2_i7_handshake_then_requery_of_missing_fields() {
    let rig = Rig::new("EARFEEL_I7");
    sleep(ms(500)).await;
    let init = codec_for(rig.model).init_sequence();
    assert_eq!(rig.frames(), init.iter().map(|s| s.frame.clone()).collect::<Vec<_>>());

    // firmware 3.0.4, noise mode ANC
    rig.feed_hex(&dd_frame("04 0d 03 00 04 02 09 01")).await;
    assert_eq!(rig.phase(), Phase::Responding);
    {
        let s = rig.handle.state().borrow().clone();
        assert_eq!(s.values.firmware.unwrap().value.number, Some(304));
        assert_eq!(s.values.noise_mode.unwrap().value, NoiseMode::Anc);
    }

    // Round 1, 1.8 s after the handshake write: one batch frame with the
    // field ids that are still missing.
    sleep(ms(1800)).await;
    let frames = rig.frames();
    assert_eq!(frames.len(), 2);
    let body_len = frames[1][2] as usize;
    let body = &frames[1][3..3 + body_len];
    assert_eq!(body[0], 0xfa);
    let ids = &body[1..];
    assert!(ids.contains(&0x0c), "battery missing: {ids:02x?}");
    assert!(ids.contains(&0x2a), "eq missing: {ids:02x?}");
    assert!(!ids.contains(&0x0d), "firmware was reported: {ids:02x?}");
    assert!(!ids.contains(&0x09), "noise mode was reported: {ids:02x?}");
}

/// `DD 00 <ltvs> CS AA` with the checksum over everything before it.
fn dd_frame(ltvs: &str) -> String {
    let mut f = vec![0xdd, 0x00];
    f.extend(h(ltvs));
    f.push(f.iter().fold(0u8, |a, b| a.wrapping_add(*b)));
    f.push(0xaa);
    f.iter().map(|b| format!("{b:02x}")).collect()
}

#[tokio::test(start_paused = true)]
async fn astro_x_gets_the_host_time_after_the_handshake() {
    let rig = Rig::new("ASTROX");
    sleep(ms(500)).await;
    let frames = rig.frames();
    assert_eq!(frames.len(), 2);
    // ff SS 08 35 <century> <yy> <month> <day> <hour> <minute> <second> CS aa
    assert_eq!(frames[1][2], 0x08);
    assert_eq!(frames[1][3], 0x35);
    assert_gaps(&rig.times(), ms(100));
}

// --------------------------------------------------------------- writes

#[tokio::test(start_paused = true)]
async fn set_noise_mode_confirmed_by_matching_report() {
    let rig = loaded_i5().await;
    let (outcome, ()) =
        tokio::join!(rig.handle.send(Command::SetNoiseMode(NoiseMode::Anc)), async {
            sleep(ms(50)).await;
            assert_eq!(rig.handle.state().borrow().pending, [Capability::NoiseMode]);
            rig.feed.send(h(I5_NOISE_ANC)).await.unwrap();
        });
    assert_eq!(outcome, Ok(WriteOutcome::Confirmed));
    let frames = rig.frames();
    assert_eq!(frames.len(), 14);
    assert_eq!(
        frames[13],
        codec_for(rig.model).encode(&Command::SetNoiseMode(NoiseMode::Anc)).unwrap()[0]
    );
    let s = rig.handle.state().borrow().clone();
    assert!(s.pending.is_empty());
    assert_eq!(s.values.noise_mode.unwrap().value, NoiseMode::Anc);
}

#[tokio::test(start_paused = true)]
async fn set_noise_mode_mismatch_when_the_device_reports_another_mode() {
    let rig = loaded_i5().await;
    let (outcome, ()) =
        tokio::join!(rig.handle.send(Command::SetNoiseMode(NoiseMode::Anc)), async {
            sleep(ms(50)).await;
            rig.feed.send(h(I5_NOISE_NORMAL)).await.unwrap();
        });
    assert_eq!(outcome, Ok(WriteOutcome::Mismatch));
    assert_eq!(rig.frames().len(), 14, "a report arrived, so no re-query");
    // The state shows what the device said, never what was asked for.
    assert_eq!(
        rig.handle.state().borrow().values.noise_mode.as_ref().unwrap().value,
        NoiseMode::Normal
    );
}

#[tokio::test(start_paused = true)]
async fn set_noise_mode_unconfirmed_when_silent_with_exactly_one_requery() {
    let rig = loaded_i5().await;
    let t0 = Instant::now();
    let outcome = rig.handle.send(Command::SetNoiseMode(NoiseMode::Anc)).await;
    assert_eq!(outcome, Ok(WriteOutcome::Unconfirmed));
    assert!(Instant::now() - t0 >= Duration::from_secs(2));
    let frames = rig.frames();
    assert_eq!(frames.len(), 15);
    assert_eq!(frames[14], h(I5_QUERY_NOISE));
    sleep(Duration::from_secs(30)).await;
    assert_eq!(rig.frames().len(), 15, "the setter is never resent");
    assert_eq!(
        rig.handle.state().borrow().values.noise_mode.as_ref().unwrap().value,
        NoiseMode::Wind
    );
}

#[tokio::test(start_paused = true)]
async fn the_requery_answer_can_confirm_a_silent_write() {
    let rig = loaded_i5().await;
    let (outcome, ()) =
        tokio::join!(rig.handle.send(Command::SetNoiseMode(NoiseMode::Anc)), async {
            sleep(ms(1500)).await;
            assert_eq!(rig.frames().len(), 15);
            rig.feed.send(h(I5_NOISE_ANC)).await.unwrap();
        });
    assert_eq!(outcome, Ok(WriteOutcome::Confirmed));
}

#[tokio::test(start_paused = true)]
async fn commands_without_read_back_resolve_unconfirmed_after_the_write() {
    let rig = loaded_i5().await;
    let t0 = Instant::now();
    let outcome = rig.handle.send(Command::FindDevice(rose_proto::FindTarget::Stop)).await;
    assert_eq!(outcome, Ok(WriteOutcome::Unconfirmed));
    assert!(Instant::now() - t0 < ms(100));
    assert_eq!(rig.frames().len(), 14);
}

#[tokio::test(start_paused = true)]
async fn not_offered_is_rejected_without_a_frame() {
    let rig = loaded_i5().await;
    let outcome = rig.handle.send(Command::SetBassBoost(1)).await;
    assert_eq!(outcome, Err(CommandError::Encode(EncodeError::NotOffered(Capability::BassBoost))));
    assert_eq!(rig.frames().len(), 13);
}

#[tokio::test(start_paused = true)]
async fn firmware_gate_uses_the_reported_version() {
    let rig = Rig::new("EARFEEL_I7");
    sleep(ms(500)).await;
    let ask = || rig.handle.send(Command::SetPromptVolume(0));

    // Version not read yet.
    assert_eq!(ask().await, Err(CommandError::Firmware { min_firmware: 304, current: None }));

    // 3.0.2 < 304.
    rig.feed_hex(&dd_frame("04 0d 03 00 02")).await;
    assert_eq!(ask().await, Err(CommandError::Firmware { min_firmware: 304, current: Some(302) }));
    assert_eq!(rig.frames().len(), 1);

    // Other values have no threshold.
    let other = tokio::time::timeout(ms(300), rig.handle.send(Command::SetPromptVolume(1))).await;
    assert!(other.is_err(), "accepted and waiting for its report");
    assert_eq!(rig.frames().len(), 2);

    // 3.0.4 passes.
    rig.feed_hex(&dd_frame("04 0d 03 00 04")).await;
    let ok = tokio::time::timeout(ms(300), ask()).await;
    assert!(ok.is_err(), "accepted and waiting for its report");
    assert_eq!(rig.frames().len(), 3);
}

#[tokio::test(start_paused = true)]
async fn concurrent_sends_are_written_in_order() {
    let rig = loaded_i5().await;
    let mut codec = codec_for(rig.model);
    let first = codec.encode(&Command::SetGameMode(true)).unwrap().remove(0);
    let second = codec.encode(&Command::SetEarDetection(true)).unwrap().remove(0);
    let (a, b) = tokio::join!(
        rig.handle.send(Command::SetGameMode(true)),
        rig.handle.send(Command::SetEarDetection(true)),
    );
    assert_eq!((a, b), (Ok(WriteOutcome::Unconfirmed), Ok(WriteOutcome::Unconfirmed)));
    let frames = rig.frames();
    assert_eq!(&frames[13..15], [first, second]);
    assert_gaps(&rig.times(), ms(100));
}

#[tokio::test(start_paused = true)]
async fn a_failed_write_fails_only_that_request() {
    let rig = loaded_i5().await;
    rig.script.lock().unwrap().push_back(Err(TransportError::Write("boom".into())));
    let failed = rig.handle.send(Command::SetGameMode(true)).await;
    assert_eq!(failed, Err(CommandError::Transport(TransportError::Write("boom".into()))));
    assert_eq!(rig.phase(), Phase::Loaded);
    assert!(rig.handle.state().borrow().pending.is_empty());

    let (outcome, ()) =
        tokio::join!(rig.handle.send(Command::SetNoiseMode(NoiseMode::Anc)), async {
            // The write waits out the 100 ms gap; reports before it do not count.
            sleep(ms(150)).await;
            rig.feed.send(h(I5_NOISE_ANC)).await.unwrap();
        });
    assert_eq!(outcome, Ok(WriteOutcome::Confirmed));
}

#[tokio::test(start_paused = true)]
async fn disconnected_write_ends_the_session() {
    let rig = loaded_i5().await;
    rig.script.lock().unwrap().push_back(Err(TransportError::Disconnected));
    let outcome = rig.handle.send(Command::SetGameMode(true)).await;
    assert_eq!(outcome, Err(CommandError::Closed));
    sleep(ms(10)).await;
    assert_eq!(rig.phase(), Phase::Closed);
    assert_eq!(rig.handle.send(Command::SetGameMode(true)).await, Err(CommandError::Closed));
}

#[tokio::test(start_paused = true)]
async fn dropped_link_fails_pending_requests_with_closed() {
    let rig = loaded_i5().await;
    let Rig { handle, feed, .. } = rig;
    let (outcome, ()) = tokio::join!(handle.send(Command::SetNoiseMode(NoiseMode::Anc)), async {
        sleep(ms(200)).await;
        assert_eq!(handle.state().borrow().pending, [Capability::NoiseMode]);
        drop(feed);
    });
    assert_eq!(outcome, Err(CommandError::Closed));
    let s = handle.state().borrow().clone();
    assert_eq!(s.phase, Phase::Closed);
    assert!(s.pending.is_empty());
    // The last snapshot stays.
    assert!(s.values.battery.is_some());
}

#[tokio::test(start_paused = true)]
async fn close_ends_the_session_and_fails_queued_requests() {
    let rig = Rig::new("EARFREE_I5");
    // Queued behind the handshake when the close arrives.
    let (outcome, ()) = tokio::join!(rig.handle.send(Command::SetGameMode(true)), async {
        sleep(ms(150)).await;
        rig.handle.close().await;
    });
    assert_eq!(outcome, Err(CommandError::Closed));
    sleep(ms(10)).await;
    assert_eq!(rig.phase(), Phase::Closed);
    assert!(rig.frames().len() < 13);
}

#[tokio::test(start_paused = true)]
async fn refresh_resolves_when_written_and_rejects_unqueryable() {
    let rig = loaded_i5().await;
    rig.handle.refresh(vec![Capability::NoiseMode, Capability::Battery]).await.unwrap();
    let want = codec_for(rig.model).query(&[Capability::NoiseMode, Capability::Battery]).unwrap();
    let frames = rig.frames();
    assert_eq!(&frames[13..], want.as_slice());
    assert_eq!(
        rig.handle.refresh(vec![Capability::BassBoost]).await,
        Err(CommandError::Encode(EncodeError::NotOffered(Capability::BassBoost)))
    );
}

// ------------------------------------------------------------------ log

#[tokio::test(start_paused = true)]
async fn log_carries_tx_rx_and_undecoded() {
    let mut rig = Rig::new("EARFREE_I5");
    sleep(ms(2000)).await;
    rig.feed_hex(I5_NOISE_WIND).await;
    rig.feed_hex("09ff0000019999 0b00 00 1e").await;

    let mut tx = 0;
    let mut rx = Vec::new();
    let mut undecoded = 0;
    while let Ok(entry) = rig.log.try_recv() {
        match entry {
            LogEntry::Tx { .. } => tx += 1,
            LogEntry::Rx { chunk, .. } => rx.push(chunk),
            LogEntry::Undecoded { .. } => undecoded += 1,
        }
    }
    assert_eq!(tx, 13);
    assert_eq!(rx, [h(I5_NOISE_WIND), h("09ff00000199990b00001e")]);
    assert_eq!(undecoded, 1);
}
