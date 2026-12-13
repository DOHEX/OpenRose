//! The session task through `start`: the live i5 capture end to end, and the
//! driver's own behavior (requests served during a write, disconnect, close),
//! against an in-memory link and Tokio's paused clock. The rules themselves are
//! tested on the Session core.

use std::collections::{BTreeMap, VecDeque};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use rose_proto::adv::unhex;
use rose_proto::models::by_id;
use rose_proto::{Capability, Command, Gesture, ModelSpec, NoiseMode, Side, TouchSlot, codec_for};
use rose_session::{
    CommandError, FrameWriter, Link, Phase, SessionHandle, TouchSlotKey, TransportError,
    WriteFuture, WriteOutcome, start,
};
use tokio::sync::mpsc;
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
        let (handle, _log) = start(model, Link { writer, notifications }, None);
        Self { model, handle, writes, script, feed }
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
    unhex(s).expect("hex")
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

async fn loaded_i5() -> Rig {
    let rig = Rig::new("EARFREE_I5");
    sleep(ms(2000)).await;
    rig.feed_all(&I5_LIVE_RX).await;
    assert_eq!(rig.phase(), Phase::Loaded);
    rig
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

    sleep(Duration::from_secs(30)).await;
    assert_eq!(rig.frames().len(), 13);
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
    assert!(s.values.battery.is_some());
}

#[tokio::test(start_paused = true)]
async fn close_ends_the_session_and_fails_queued_requests() {
    let rig = Rig::new("EARFREE_I5");
    let (outcome, ()) = tokio::join!(rig.handle.send(Command::SetGameMode(true)), async {
        sleep(ms(150)).await;
        rig.handle.close().await;
    });
    assert_eq!(outcome, Err(CommandError::Closed));
    sleep(ms(10)).await;
    assert_eq!(rig.phase(), Phase::Closed);
    assert!(rig.frames().len() < 13);
}
