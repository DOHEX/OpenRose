//! The one owner of the connection: scan results, the platform link, the
//! session and the raw log live here, in Rust.
//!
//! Tokio tasks (the session's watchers, the platform calls) send [`Update`]s
//! down a channel; a task on NSH's engine thread (the *pump*) writes them into
//! signals, which TSX reads as accessors. TSX never polls: it reacts when the
//! pump sets a signal.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

use nsh_core::prelude::*;
use rose_platform::DeviceHandle;
use rose_proto::ModelSpec;
use rose_session::{CommandError, DeviceState, LogEntry, Phase, SessionHandle, WriteOutcome};
use tokio::sync::{broadcast, mpsc, watch};

use crate::command::CommandArg;
use crate::names::{Cap, LinkState, WriteResult};
use crate::view::{LogLine, LogView, ScanDevice, ScanView, Snapshot, scan_model_key, seen_via};

/// How many log lines the UI keeps.
const LOG_LINES: usize = 400;

/// A change the pump writes into a signal.
pub(crate) enum Update {
    Snapshot(Box<Snapshot>),
    Scan(ScanView),
    Log(LogView),
}

struct Active {
    session: SessionHandle,
    handle: DeviceHandle,
}

struct Inner {
    /// Bumped on every connect and disconnect; watchers of an older one stop reporting.
    epoch: u64,
    snapshot_rev: u32,
    link: LinkState,
    error: Option<String>,
    address: Option<String>,
    model: Option<&'static ModelSpec>,
    last_state: Option<DeviceState>,
    active: Option<Active>,
    scan: ScanView,
    scanned: Vec<(String, Option<&'static ModelSpec>)>,
    log_start: Instant,
    log_total: u32,
    log_rev: u32,
    log: VecDeque<LogLine>,
}

pub(crate) struct Hub {
    updates: mpsc::UnboundedSender<Update>,
    pump: Mutex<Option<mpsc::UnboundedReceiver<Update>>>,
    inner: Mutex<Inner>,
}

/// What `Rose.send` resolves with.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct WriteReport {
    /// How the write ended.
    pub result: WriteResult,
    /// What went wrong, for the results that are not an outcome.
    pub message: Option<String>,
    /// The firmware the command needs, for `firmware`.
    pub min_firmware: Option<u32>,
    /// The firmware the device reported, if it has.
    pub current_firmware: Option<u32>,
}

impl WriteReport {
    fn of(result: WriteResult) -> Self {
        Self {
            result,
            message: None,
            min_firmware: None,
            current_firmware: None,
        }
    }

    fn failed(result: WriteResult, message: impl Into<String>) -> Self {
        Self {
            message: Some(message.into()),
            ..Self::of(result)
        }
    }

    pub(crate) fn from_outcome(outcome: Result<WriteOutcome, CommandError>) -> Self {
        match outcome {
            Ok(WriteOutcome::Confirmed) => Self::of(WriteResult::Confirmed),
            Ok(WriteOutcome::Mismatch) => Self::of(WriteResult::Mismatch),
            Ok(WriteOutcome::Unconfirmed) => Self::of(WriteResult::Unconfirmed),
            Err(CommandError::Encode(e)) => Self::failed(WriteResult::Invalid, e.to_string()),
            Err(CommandError::Firmware {
                min_firmware,
                current,
            }) => Self {
                min_firmware: Some(min_firmware),
                current_firmware: current,
                ..Self::of(WriteResult::Firmware)
            },
            Err(CommandError::Transport(e)) => Self::failed(WriteResult::Transport, e.to_string()),
            Err(CommandError::Closed) => Self::of(WriteResult::Closed),
        }
    }
}

pub(crate) fn hub() -> &'static Hub {
    static HUB: OnceLock<Hub> = OnceLock::new();
    HUB.get_or_init(|| {
        let (updates, pump) = mpsc::unbounded_channel();
        Hub {
            updates,
            pump: Mutex::new(Some(pump)),
            inner: Mutex::new(Inner {
                epoch: 0,
                snapshot_rev: 0,
                link: LinkState::Idle,
                error: None,
                address: None,
                model: None,
                last_state: None,
                active: None,
                scan: ScanView::default(),
                scanned: Vec::new(),
                log_start: Instant::now(),
                log_total: 0,
                log_rev: 0,
                log: VecDeque::new(),
            }),
        }
    })
}

impl Hub {
    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner
            .lock()
            .expect("hub state is never held across a panic")
    }

    /// Starts the task on the engine thread that hands updates to the TSX listeners (once).
    /// Every entry point that can change state (`scan`, `connect`, `disconnect`) calls it first,
    /// so updates are never produced before a pump exists.
    fn ensure_pump(&'static self) {
        let Some(mut updates) = self.pump.lock().expect("pump slot").take() else {
            return;
        };
        spawn(async move {
            while let Some(first) = updates.recv().await {
                // Coalesce a burst (a notification storm) into the latest value of each feed.
                let (mut s, mut c, mut l) = (None, None, None);
                let mut put = |update| match update {
                    Update::Snapshot(v) => s = Some(*v),
                    Update::Scan(v) => c = Some(v),
                    Update::Log(v) => l = Some(v),
                };
                put(first);
                while let Ok(next) = updates.try_recv() {
                    put(next);
                }
                LISTENERS.with(|listeners| {
                    let listeners = listeners.borrow();
                    if let Some(v) = s {
                        listeners
                            .state
                            .iter()
                            .for_each(|(_, cb)| cb.post(v.clone()));
                    }
                    if let Some(v) = c {
                        listeners.scan.iter().for_each(|(_, cb)| cb.post(v.clone()));
                    }
                    if let Some(v) = l {
                        listeners.log.iter().for_each(|(_, cb)| cb.post(v.clone()));
                    }
                });
            }
        });
    }

    /// The current snapshot, for TSX to read at start and after each call.
    pub(crate) fn snapshot(&self) -> Snapshot {
        let inner = self.lock();
        compose_snapshot(&inner, inner.snapshot_rev)
    }

    /// The current scan state.
    pub(crate) fn scan_view(&self) -> ScanView {
        self.lock().scan.clone()
    }

    /// The current log.
    pub(crate) fn log_view(&self) -> LogView {
        log_view(&self.lock())
    }

    fn publish_snapshot(&self, inner: &mut Inner) {
        inner.snapshot_rev += 1;
        let _ = self
            .updates
            .send(Update::Snapshot(Box::new(compose_snapshot(
                inner,
                inner.snapshot_rev,
            ))));
    }

    fn publish_scan(&self, inner: &mut Inner) {
        inner.scan.rev += 1;
        let _ = self.updates.send(Update::Scan(inner.scan.clone()));
    }

    fn publish_log(&self, inner: &mut Inner) {
        inner.log_rev += 1;
        let _ = self.updates.send(Update::Log(log_view(inner)));
    }

    // ---------------------------------------------------------------- scan

    /// Scans for `duration`; the result lands in the scan feed.
    pub(crate) async fn scan(&'static self, duration: Duration) {
        self.ensure_pump();
        {
            let mut inner = self.lock();
            if inner.scan.scanning {
                return;
            }
            inner.scan.scanning = true;
            inner.scan.error = None;
            self.publish_scan(&mut inner);
        }
        if let Err(e) = bluetooth_permission().await {
            let mut inner = self.lock();
            inner.scan.scanning = false;
            inner.scan.error = Some(e);
            self.publish_scan(&mut inner);
            return;
        }
        let result = background(rose_platform::scan(duration)).await;
        let mut inner = self.lock();
        inner.scan.scanning = false;
        match result {
            Ok(Ok(found)) => {
                inner.scanned = found.iter().map(|a| (a.address.clone(), a.model)).collect();
                inner.scan.devices = found
                    .into_iter()
                    .map(|a| ScanDevice {
                        address: a.address,
                        name: a.name,
                        rssi: a.rssi.map(i32::from),
                        seen_via: seen_via(a.source),
                        model_key: scan_model_key(a.model),
                    })
                    .collect();
                inner.scan.scans += 1;
            }
            Ok(Err(e)) => inner.scan.error = Some(e.to_string()),
            Err(e) => inner.scan.error = Some(format!("scan task: {e}")),
        }
        self.publish_scan(&mut inner);
    }

    // ------------------------------------------------------------- connect

    /// Connects to a device of the last scan and starts its session.
    pub(crate) async fn connect(&'static self, address: String) -> Result<(), String> {
        self.ensure_pump();
        let model = {
            let inner = self.lock();
            match inner.scanned.iter().find(|(a, _)| *a == address) {
                None => return Err(format!("{address} is not in the last scan; scan first")),
                Some((_, None)) => return Err(format!("{address} is not a registered ROSE model")),
                Some((_, Some(model))) => *model,
            }
        };
        bluetooth_permission().await?;
        self.disconnect().await;

        let epoch = {
            let mut inner = self.lock();
            inner.epoch += 1;
            inner.link = LinkState::Connecting;
            inner.error = None;
            inner.address = Some(address.clone());
            inner.model = Some(model);
            inner.last_state = None;
            inner.log.clear();
            inner.log_total = 0;
            inner.log_start = Instant::now();
            self.publish_snapshot(&mut inner);
            self.publish_log(&mut inner);
            inner.epoch
        };

        let target = address.clone();
        let connected =
            match background(async move { rose_platform::connect(&target, model).await }).await {
                Ok(Ok(connected)) => connected,
                Ok(Err(e)) => return self.fail(epoch, e.to_string()),
                Err(e) => return self.fail(epoch, format!("connect task: {e}")),
            };
        let rose_platform::Connected { link, handle, .. } = connected;

        // `start` and the watchers need the Tokio runtime, so they are made on it.
        let hub: &'static Hub = self;
        let session = background(async move {
            let (session, log) = rose_session::start(model, link);
            tokio::spawn(watch_state(hub, epoch, session.state()));
            tokio::spawn(watch_log(hub, epoch, log));
            session
        })
        .await
        .map_err(|e| format!("session task: {e}"))?;

        let current = {
            let mut inner = self.lock();
            let current = inner.epoch == epoch;
            if current {
                inner.link = LinkState::Connected;
                inner.active = Some(Active {
                    session: session.clone(),
                    handle,
                });
                self.publish_snapshot(&mut inner);
                None
            } else {
                Some(handle)
            }
        };
        match current {
            None => Ok(()),
            Some(handle) => {
                // Disconnected (or reconnected elsewhere) while the platform was working.
                session.close().await;
                handle.disconnect().await;
                Err("superseded by another connect or disconnect".to_owned())
            }
        }
    }

    fn fail(&self, epoch: u64, message: String) -> Result<(), String> {
        let mut inner = self.lock();
        if inner.epoch == epoch {
            inner.link = LinkState::Failed;
            inner.error = Some(message.clone());
            self.publish_snapshot(&mut inner);
        }
        Err(message)
    }

    /// Ends the session and the link; a no-op when nothing is connected.
    pub(crate) async fn disconnect(&'static self) {
        self.ensure_pump();
        let active = {
            let mut inner = self.lock();
            inner.epoch += 1;
            let active = inner.active.take();
            if active.is_some() || inner.link != LinkState::Idle {
                inner.link = LinkState::Idle;
                inner.error = None;
                inner.address = None;
                inner.model = None;
                inner.last_state = None;
                self.publish_snapshot(&mut inner);
            }
            active
        };
        if let Some(active) = active {
            active.session.close().await;
            let _ = background(async move { active.handle.disconnect().await }).await;
        }
    }

    // ------------------------------------------------------------ commands

    /// Sends a command and resolves with the session's outcome.
    pub(crate) async fn send(&self, arg: CommandArg) -> WriteReport {
        let command = match arg.to_command() {
            Ok(command) => command,
            Err(message) => return WriteReport::failed(WriteResult::Invalid, message),
        };
        let Some(session) = self.lock().active.as_ref().map(|a| a.session.clone()) else {
            return WriteReport::failed(WriteResult::Closed, "no device connected");
        };
        WriteReport::from_outcome(session.send(command).await)
    }

    /// Queues read queries for `capabilities`.
    pub(crate) async fn refresh(&self, capabilities: Vec<Cap>) -> Result<(), String> {
        let Some(session) = self.lock().active.as_ref().map(|a| a.session.clone()) else {
            return Err("no device connected".to_owned());
        };
        session
            .refresh(capabilities.into_iter().map(Into::into).collect())
            .await
            .map_err(|e| e.to_string())
    }

    // ------------------------------------------------------- session events

    fn on_state(&self, epoch: u64, state: DeviceState) {
        let mut inner = self.lock();
        if inner.epoch != epoch {
            return;
        }
        inner.last_state = Some(state);
        self.publish_snapshot(&mut inner);
    }

    /// The session ended on its own: the link dropped.
    async fn on_session_end(&'static self, epoch: u64) {
        let handle = {
            let mut inner = self.lock();
            if inner.epoch != epoch {
                return;
            }
            inner.link = LinkState::Lost;
            inner.error = Some("link closed".to_owned());
            let handle = inner.active.take().map(|a| a.handle);
            self.publish_snapshot(&mut inner);
            handle
        };
        if let Some(handle) = handle {
            handle.disconnect().await;
        }
    }

    fn on_log(&self, epoch: u64, entry: &LogEntry) {
        let mut inner = self.lock();
        if inner.epoch != epoch {
            return;
        }
        inner.log_total += 1;
        let line = LogLine::of(inner.log_total, inner.log_start, entry);
        inner.log.push_front(line);
        inner.log.truncate(LOG_LINES);
        self.publish_log(&mut inner);
    }
}

/// Android 12+ asks for the nearby-devices permissions (with the activity in front)
/// before Bluetooth is used; already granted, it answers without a prompt.
#[cfg(target_os = "android")]
async fn bluetooth_permission() -> Result<(), String> {
    use nsh::permissions::{Permission, request};
    const NEEDED: [&str; 2] = [
        "android.permission.BLUETOOTH_SCAN",
        "android.permission.BLUETOOTH_CONNECT",
    ];
    let answers = request(&NEEDED)
        .await
        .map_err(|e| format!("Bluetooth permission: {e}"))?;
    if answers.iter().all(|a| *a == Permission::Granted) {
        Ok(())
    } else {
        Err("the nearby devices (Bluetooth) permission was not granted".to_owned())
    }
}

#[cfg(not(target_os = "android"))]
async fn bluetooth_permission() -> Result<(), String> {
    Ok(())
}

fn compose_snapshot(inner: &Inner, rev: u32) -> Snapshot {
    let (address, error) = (inner.address.as_deref(), inner.error.as_deref());
    match (&inner.last_state, inner.link) {
        (Some(state), LinkState::Connected | LinkState::Lost) => {
            Snapshot::of_session(rev, inner.link, address, error, state)
        }
        _ => Snapshot::link_only(rev, inner.link, address, inner.model, error),
    }
}

fn log_view(inner: &Inner) -> LogView {
    LogView {
        rev: inner.log_rev,
        total: inner.log_total,
        lines: inner.log.iter().cloned().collect(),
    }
}

/// The TSX listeners; they are JS functions, so they live on the engine thread only.
#[derive(Default)]
struct Listeners {
    next: u64,
    state: Vec<(u64, Callback<Snapshot>)>,
    scan: Vec<(u64, Callback<ScanView>)>,
    log: Vec<(u64, Callback<LogView>)>,
}

thread_local! {
    static LISTENERS: RefCell<Listeners> = RefCell::new(Listeners::default());
}

/// Picks one feed's listeners.
type Feed<T> = fn(&mut Listeners) -> &mut Vec<(u64, Callback<T>)>;

/// Registers a listener in one of the feeds; the returned `Stop` removes it.
fn listen<T: 'static>(callback: Callback<T>, feed: Feed<T>) -> Stop {
    let id = LISTENERS.with(|listeners| {
        let mut listeners = listeners.borrow_mut();
        listeners.next += 1;
        let id = listeners.next;
        feed(&mut listeners).push((id, callback));
        id
    });
    Stop::new(move || {
        LISTENERS
            .with(|listeners| feed(&mut listeners.borrow_mut()).retain(|(entry, _)| *entry != id));
    })
}

pub(crate) fn listen_state(callback: Callback<Snapshot>) -> Stop {
    listen(callback, |l| &mut l.state)
}

pub(crate) fn listen_scan(callback: Callback<ScanView>) -> Stop {
    listen(callback, |l| &mut l.scan)
}

pub(crate) fn listen_log(callback: Callback<LogView>) -> Stop {
    listen(callback, |l| &mut l.log)
}

async fn watch_state(hub: &'static Hub, epoch: u64, mut state: watch::Receiver<DeviceState>) {
    loop {
        let current = state.borrow_and_update().clone();
        let closed = current.phase == Phase::Closed;
        hub.on_state(epoch, current);
        if closed || state.changed().await.is_err() {
            break;
        }
    }
    hub.on_session_end(epoch).await;
}

async fn watch_log(hub: &'static Hub, epoch: u64, mut log: broadcast::Receiver<LogEntry>) {
    loop {
        match log.recv().await {
            Ok(entry) => hub.on_log(epoch, &entry),
            Err(broadcast::error::RecvError::Lagged(_)) => continue,
            Err(broadcast::error::RecvError::Closed) => break,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn write_outcomes_map_to_results() {
        let report = |o| WriteReport::from_outcome(o).result;
        assert_eq!(report(Ok(WriteOutcome::Confirmed)), WriteResult::Confirmed);
        assert_eq!(report(Ok(WriteOutcome::Mismatch)), WriteResult::Mismatch);
        assert_eq!(
            report(Ok(WriteOutcome::Unconfirmed)),
            WriteResult::Unconfirmed
        );
        assert_eq!(report(Err(CommandError::Closed)), WriteResult::Closed);
        let firmware = WriteReport::from_outcome(Err(CommandError::Firmware {
            min_firmware: 304,
            current: Some(125),
        }));
        assert_eq!(
            (
                firmware.result,
                firmware.min_firmware,
                firmware.current_firmware
            ),
            (WriteResult::Firmware, Some(304), Some(125))
        );
    }

    #[test]
    fn model_key_is_used_for_link_only_snapshots() {
        let spec = rose_registry::by_key("EARFREE_I5", None).unwrap();
        let snapshot = Snapshot::link_only(1, LinkState::Connecting, Some("AA"), Some(spec), None);
        assert_eq!(
            snapshot.model_key.as_deref(),
            Some(crate::view::model_key(spec).as_str())
        );
        assert!(snapshot.phase.is_none());
    }
}
