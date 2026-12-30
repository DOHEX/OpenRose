//! The one owner of the connection: scan results, the platform link, the
//! session and the raw log live here, in Rust, once per process.
//!
//! The hub runs on its own Tokio runtime, not on a surface's: on Android the
//! session outlives the activity that started it (the foreground service keeps
//! it), and the main screen and the quick panel, each an NshView with its own
//! engine, read and drive the same session. State changes go into three
//! `watch` feeds; each engine thread that has listeners runs a *pump* that
//! posts the latest value of a feed to its TSX listeners. TSX never polls.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::sync::{LazyLock, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use nsh_core::prelude::*;
use rose_handoff::{Executed, Outcome};
use rose_platform::{ActiveTransport, ControlTransport, DeviceHandle, DeviceId, Platform, Trace};
use rose_proto::ModelSpec;
use rose_session::{CommandError, DeviceState, LogEntry, Mac, Phase, SessionHandle, WriteOutcome};
use tokio::sync::{broadcast, watch};
use tokio::task::JoinHandle;

use crate::case_battery;
use crate::command::CommandArg;
use crate::connection::Connection;
use crate::names::{LogKind, WriteResult};
use crate::view::{
    HandoffView, HostFacts, LogLine, LogView, ScanDevice, ScanView, Snapshot, now_wall_ms,
    scan_model_key, seen_via,
};

/// How many log lines the UI keeps.
const LOG_LINES: usize = 1000;

struct Active {
    session: SessionHandle,
    handle: DeviceHandle,
    /// The session's log feed, to subscribe to afresh: a remote write sends back the lines it
    /// caused, which the session logs before the write resolves.
    log: broadcast::Receiver<LogEntry>,
}

struct Inner {
    connection: Connection,
    snapshot_rev: u32,
    active: Option<Active>,
    scan: ScanView,
    scanned: Vec<(DeviceId, Option<&'static ModelSpec>)>,
    log_start: Option<Instant>,
    log_total: u32,
    log_rev: u32,
    log: VecDeque<LogLine>,
    facts: HostFacts,
}

pub(crate) struct Hub {
    runtime: tokio::runtime::Runtime,
    /// This host's Bluetooth; handoff's audio link goes through it too.
    platform: Platform,
    snapshot: watch::Sender<Snapshot>,
    scan: watch::Sender<ScanView>,
    log: watch::Sender<LogView>,
    /// Platform connects in flight. A superseded one still brings the link up before it
    /// takes it down again ([`Hub::settled`]).
    connecting: watch::Sender<u32>,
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
    /// For a write another device ran (`Rose.handoffSend`): the lines its session logged
    /// during the write, newest first.
    pub log: Option<Vec<LogLine>>,
}

impl WriteReport {
    fn of(result: WriteResult) -> Self {
        Self { result, message: None, min_firmware: None, current_firmware: None, log: None }
    }

    pub(crate) fn failed(result: WriteResult, message: impl Into<String>) -> Self {
        Self { message: Some(message.into()), ..Self::of(result) }
    }

    pub(crate) fn from_outcome(outcome: Result<WriteOutcome, CommandError>) -> Self {
        match outcome {
            Ok(WriteOutcome::Confirmed) => Self::of(WriteResult::Confirmed),
            Ok(WriteOutcome::Mismatch) => Self::of(WriteResult::Mismatch),
            Ok(WriteOutcome::Unconfirmed) => Self::of(WriteResult::Unconfirmed),
            Ok(WriteOutcome::Written | WriteOutcome::Superseded) => Self::of(WriteResult::Written),
            Err(
                e @ (CommandError::NotOffered(_)
                | CommandError::NotAnOption(_)
                | CommandError::Encode(_)),
            ) => Self::failed(WriteResult::Invalid, e.to_string()),
            Err(CommandError::Firmware { min_firmware, current }) => Self {
                min_firmware: Some(min_firmware),
                current_firmware: current,
                ..Self::of(WriteResult::Firmware)
            },
            Err(CommandError::Transport(e)) => Self::failed(WriteResult::Transport, e.to_string()),
            Err(CommandError::Closed) => Self::of(WriteResult::Closed),
        }
    }

    /// How the device holding the headphone ended a write sent to it, with its log lines.
    pub(crate) fn from_remote(Executed { outcome, log }: Executed) -> Self {
        let report = match outcome {
            Outcome::Confirmed => Self::of(WriteResult::Confirmed),
            Outcome::Mismatch => Self::of(WriteResult::Mismatch),
            Outcome::Unconfirmed => Self::of(WriteResult::Unconfirmed),
            Outcome::Written => Self::of(WriteResult::Written),
            Outcome::Invalid(message) => Self::failed(WriteResult::Invalid, message),
            Outcome::Firmware { min_firmware, current } => Self {
                min_firmware: Some(min_firmware),
                current_firmware: current,
                ..Self::of(WriteResult::Firmware)
            },
            Outcome::Transport(message) => Self::failed(WriteResult::Transport, message),
            Outcome::Closed => Self::of(WriteResult::Closed),
        };
        let mut lines: Vec<LogLine> =
            log.iter().zip(1..).map(|(r, seq)| LogLine::of_record(seq, r)).collect();
        lines.reverse();
        Self { log: Some(lines), ..report }
    }
}

static HUB: LazyLock<Hub> = LazyLock::new(|| Hub::new(Platform::native()));

pub(crate) fn hub() -> &'static Hub {
    &HUB
}

impl Hub {
    /// A hub on `platform` with a runtime of its own. The app has one ([`hub`]); tests make
    /// others on the fake backend.
    fn new(platform: Platform) -> Self {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("openrose-hub")
            .enable_all()
            .build()
            .expect("the hub's runtime starts");
        let inner = Inner {
            connection: Connection::default(),
            snapshot_rev: 0,
            active: None,
            scan: ScanView::default(),
            scanned: Vec::new(),
            log_start: None,
            log_total: 0,
            log_rev: 0,
            log: VecDeque::new(),
            facts: HostFacts { spp: platform.capabilities().spp, ..HostFacts::default() },
        };
        Hub {
            runtime,
            platform,
            snapshot: watch::Sender::new(inner.connection.snapshot(0, &inner.facts)),
            scan: watch::Sender::new(inner.scan.clone()),
            log: watch::Sender::new(log_view(&inner)),
            connecting: watch::Sender::new(0),
            inner: Mutex::new(inner),
        }
    }
}

impl Hub {
    pub(crate) fn platform(&self) -> &Platform {
        &self.platform
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().expect("hub state is never held across a panic")
    }

    /// Runs `work` on the hub's runtime; await the handle from any executor.
    pub(crate) fn run<F>(&self, work: F) -> JoinHandle<F::Output>
    where
        F: Future + Send + 'static,
        F::Output: Send + 'static,
    {
        self.runtime.spawn(work)
    }

    /// The current snapshot, for TSX to read at start and after each call.
    pub(crate) fn snapshot(&self) -> Snapshot {
        self.snapshot.borrow().clone()
    }

    /// The active (or connecting) device's full identity, including its Classic MAC when known.
    pub(crate) fn active_device(&self) -> Option<DeviceId> {
        self.lock().connection.device().cloned()
    }

    /// Every snapshot from now on, for Rust observers (the Android host).
    #[cfg(any(target_os = "android", test))]
    pub(crate) fn watch_snapshot(&self) -> watch::Receiver<Snapshot> {
        self.snapshot.subscribe()
    }

    /// The current scan state.
    pub(crate) fn scan_view(&self) -> ScanView {
        self.scan.borrow().clone()
    }

    /// The current log.
    pub(crate) fn log_view(&self) -> LogView {
        self.log.borrow().clone()
    }

    fn publish_snapshot(&self, inner: &mut Inner) {
        inner.snapshot_rev += 1;
        self.snapshot.send_replace(inner.connection.snapshot(inner.snapshot_rev, &inner.facts));
    }

    fn publish_scan(&self, inner: &mut Inner) {
        inner.scan.rev += 1;
        self.scan.send_replace(inner.scan.clone());
    }

    fn publish_log(&self, inner: &mut Inner) {
        inner.log_rev += 1;
        self.log.send_replace(log_view(inner));
    }

    /// Clears the diagnostic log buffer and resets its counter.
    pub(crate) fn clear_log(&self) {
        let mut inner = self.lock();
        inner.log.clear();
        inner.log_total = 0;
        self.publish_log(&mut inner);
    }

    /// Logs a key handoff move or failure into the diagnostic log.
    pub(crate) fn note_handoff(&self, note: String) {
        let mut inner = self.lock();
        inner.log_total += 1;
        let at_ms = inner
            .log_start
            .map(|start| u32::try_from(start.elapsed().as_millis()).unwrap_or(u32::MAX));
        let line = LogLine {
            seq: inner.log_total,
            at_ms,
            wall_ms: now_wall_ms(),
            kind: LogKind::Handoff,
            hex: String::new(),
            note: Some(note),
            session_start: None,
        };
        inner.log.push_front(line);
        inner.log.truncate(LOG_LINES);
        self.publish_log(&mut inner);
    }

    /// The addresses whose connection notification is on; the platform host reports them.
    #[cfg(target_os = "android")]
    pub(crate) fn set_companions(&self, addresses: Vec<String>) {
        let mut inner = self.lock();
        inner.facts.companions = Some(addresses);
        self.publish_snapshot(&mut inner);
    }

    /// Whether the battery saver may freeze the app; the platform host reports it.
    #[cfg(target_os = "android")]
    pub(crate) fn set_battery_restricted(&self, restricted: bool) {
        let mut inner = self.lock();
        inner.facts.battery_restricted = Some(restricted);
        self.publish_snapshot(&mut inner);
    }

    /// Whether OpenRose's LSPosed module is enabled; the Android host reports it.
    #[cfg(target_os = "android")]
    pub(crate) fn set_lsposed(&self, enabled: bool) {
        let mut inner = self.lock();
        inner.facts.lsposed = Some(enabled);
        self.publish_snapshot(&mut inner);
    }

    /// The system's focus notification protocol (HyperOS `notification_focus_protocol`: 2 focus
    /// notifications, 3 also the super island); the platform host reports it once.
    #[cfg(target_os = "android")]
    pub(crate) fn set_focus_protocol(&self, protocol: i32) {
        let mut inner = self.lock();
        inner.facts.island = match protocol {
            2 => Some(false),
            p if p >= 3 => Some(true),
            _ => None,
        };
        self.publish_snapshot(&mut inner);
    }

    /// Handoff's state changed (`crate::handoff`).
    pub(crate) fn set_handoff(&self, view: HandoffView) {
        let mut inner = self.lock();
        inner.facts.handoff = Some(view);
        self.publish_snapshot(&mut inner);
    }

    /// Scans for `duration`; the result lands in the scan feed.
    pub(crate) async fn scan(&'static self, duration: Duration) {
        {
            let mut inner = self.lock();
            if inner.scan.scanning {
                return;
            }
            inner.scan.scanning = true;
            inner.scan.error = None;
            self.publish_scan(&mut inner);
        }
        let result = self.platform.scan(duration).await;
        let mut inner = self.lock();
        inner.scan.scanning = false;
        match result {
            Ok(found) => {
                inner.scanned = found.iter().map(|a| (a.device.clone(), a.model)).collect();
                inner.scan.devices = found
                    .into_iter()
                    .map(|a| ScanDevice {
                        address: a.device.control,
                        name: a.name,
                        rssi: a.rssi.map(i32::from),
                        seen_via: seen_via(a.source),
                        model_key: scan_model_key(a.model),
                    })
                    .collect();
                inner.scan.scans += 1;
            }
            Err(e) => inner.scan.error = Some(e.to_string()),
        }
        self.publish_scan(&mut inner);
    }

    /// A scan that could not start: the platform refused Bluetooth.
    pub(crate) fn scan_refused(&self, reason: String) {
        let mut inner = self.lock();
        inner.scan.error = Some(reason);
        self.publish_scan(&mut inner);
    }

    /// Connects to a device of the last scan, or again to the device of a lost or failed
    /// connection (one the Android host or handoff made without a scan), and starts its session.
    pub(crate) async fn connect(&'static self, address: String) -> Result<(), String> {
        let (device, model) = self.known(&address)?;
        self.connect_device(device, model).await
    }

    /// Connects again to a device [`Self::connect`] knows, over `transport` only, even when
    /// connected to it now: the diagnostics page's reconnect over BLE or SPP, which leaves
    /// both tries in the raw log.
    pub(crate) async fn reconnect(
        &'static self,
        address: String,
        transport: ControlTransport,
    ) -> Result<(), String> {
        let (device, model) = self.known(&address)?;
        self.open_session(device, model, transport).await
    }

    fn known(&self, address: &str) -> Result<(DeviceId, &'static ModelSpec), String> {
        let inner = self.lock();
        match inner.scanned.iter().find(|(d, _)| d.control == address) {
            Some((device, Some(model))) => Ok((device.clone(), *model)),
            Some((_, None)) => Err(format!("{address} is not a registered ROSE model")),
            None => match inner.connection.target().filter(|(d, _)| d.control == address) {
                Some((device, model)) => Ok((device.clone(), model)),
                None => Err(format!("{address} is not in the last scan; scan first")),
            },
        }
    }

    /// Connects to `address`, known to be `model`, and starts its session. Already
    /// connecting or connected to it, does nothing.
    #[cfg(target_os = "android")]
    pub(crate) async fn connect_model(
        &'static self,
        address: String,
        model: &'static ModelSpec,
    ) -> Result<(), String> {
        self.connect_device(DeviceId::from_address(address), model).await
    }

    /// Connects to `device`, known to be `model`, and starts its session. Already
    /// connecting or connected to the same device, does nothing.
    pub(crate) async fn connect_device(
        &'static self,
        device: DeviceId,
        model: &'static ModelSpec,
    ) -> Result<(), String> {
        if self.lock().connection.holds(&device) {
            return Ok(());
        }
        self.open_session(device, model, ControlTransport::Auto).await
    }

    async fn open_session(
        &'static self,
        device: DeviceId,
        model: &'static ModelSpec,
        transport: ControlTransport,
    ) -> Result<(), String> {
        self.disconnect().await;
        let epoch = {
            let mut inner = self.lock();
            let epoch = inner.connection.begin(device.clone(), model);
            inner.log_start = Some(Instant::now());
            inner.log_total += 1;
            let start_note = match transport {
                ControlTransport::Auto => {
                    format!("Connecting {} ({})", model.internal_name, device.control)
                }
                ControlTransport::Gatt => {
                    format!("Reconnecting {} over BLE ({})", model.internal_name, device.control)
                }
                ControlTransport::Spp => {
                    format!("Reconnecting {} over SPP ({})", model.internal_name, device.control)
                }
            };
            let line = LogLine {
                seq: inner.log_total,
                at_ms: Some(0),
                wall_ms: now_wall_ms(),
                kind: LogKind::Link,
                hex: String::new(),
                note: Some(start_note),
                session_start: Some(true),
            };
            inner.log.push_front(line);
            inner.log.truncate(LOG_LINES);
            self.publish_snapshot(&mut inner);
            self.publish_log(&mut inner);
            epoch
        };

        let settling = Settling::start(self);
        let mut trace = Trace::default();
        let opened = self.platform.open_traced(&device, model, transport, &mut trace).await;
        self.note_link(epoch, &trace);
        let connected = match opened {
            Ok(connected) => connected,
            Err(e) => return self.fail(epoch, e.to_string()),
        };
        let rose_platform::Connected { transport, link, handle, .. } = connected;

        let saved_case = model.keeps_case_battery().then(|| case_battery::load(&device.control));
        let (session, log) = rose_session::start(model, link, saved_case.flatten());
        tokio::spawn(watch_state(self, epoch, session.state()));
        let log_feed = log.resubscribe();
        tokio::spawn(watch_log(self, epoch, log));

        let superseded = {
            let mut inner = self.lock();
            if inner.connection.opened(epoch, transport) {
                inner.active = Some(Active { session: session.clone(), handle, log: log_feed });
                self.publish_snapshot(&mut inner);
                None
            } else {
                Some(handle)
            }
        };
        match superseded {
            None => {
                crate::handoff::remember(&device, model);
                Ok(())
            }
            Some(handle) => {
                session.close().await;
                handle.disconnect().await;
                drop(settling);
                Err("superseded by another connect or disconnect".to_owned())
            }
        }
    }

    fn fail(&self, epoch: u64, message: String) -> Result<(), String> {
        let mut inner = self.lock();
        if inner.connection.failed(epoch, message.clone()) {
            self.publish_snapshot(&mut inner);
        }
        Err(message)
    }

    /// Ends the session and the link; a no-op when nothing is connected.
    pub(crate) async fn disconnect(&'static self) {
        let active = {
            let mut inner = self.lock();
            let active = inner.active.take();
            if inner.connection.end() {
                self.publish_snapshot(&mut inner);
            }
            active
        };
        crate::handoff::session_changed();
        if let Some(active) = active {
            active.session.close().await;
            active.handle.disconnect().await;
        }
    }

    /// Returns once no platform connect is in flight, a superseded one included.
    pub(crate) async fn settled(&self) {
        let _ = self.connecting.subscribe().wait_for(|n| *n == 0).await;
    }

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

    /// The state of the session on the headphone whose Classic address is `mac`, when it runs
    /// here.
    pub(crate) fn session_state(&self, mac: Mac) -> Option<DeviceState> {
        let inner = self.lock();
        let active = inner.active.as_ref()?;
        let ours = inner.connection.device()?.audio == Some(mac);
        ours.then(|| active.session.state().borrow().clone())
    }

    /// Runs `command`, sent by the group member `from`, in the session on `mac`'s headphone:
    /// the log notes who sent it, and the lines logged during the write go back with the
    /// outcome. `None` when no session of `mac` runs here.
    pub(crate) async fn execute_remote(
        &self,
        from: &str,
        mac: Mac,
        command: rose_proto::Command,
    ) -> Option<Executed> {
        let (session, mut feed, start) = {
            let mut inner = self.lock();
            let ours = inner.connection.device().is_some_and(|d| d.audio == Some(mac));
            let active = inner.active.as_ref().filter(|_| ours)?;
            let (session, feed) = (active.session.clone(), active.log.resubscribe());
            inner.log_total += 1;
            let start = inner.log_start.unwrap_or_else(Instant::now);
            let at = start.elapsed().as_millis();
            let line = LogLine {
                seq: inner.log_total,
                at_ms: Some(u32::try_from(at).unwrap_or(u32::MAX)),
                wall_ms: now_wall_ms(),
                kind: LogKind::Remote,
                hex: String::new(),
                note: Some(format!("{from}: {command:?}")),
                session_start: None,
            };
            inner.log.push_front(line);
            inner.log.truncate(LOG_LINES);
            self.publish_log(&mut inner);
            (session, feed, start)
        };
        let outcome = Outcome::of(session.send(command).await);
        let mut log = Vec::new();
        loop {
            match feed.try_recv() {
                Ok(entry) => log.extend(LogLine::of(0, start, now_wall_ms(), &entry).record()),
                Err(broadcast::error::TryRecvError::Lagged(_)) => continue,
                Err(_) => break,
            }
        }
        log.drain(..log.len().saturating_sub(Executed::LOG_LINES));
        Some(Executed { outcome, log })
    }

    /// Asks the device to report again every capability it reports on request.
    pub(crate) async fn refresh(&self) -> Result<(), String> {
        let Some(session) = self.lock().active.as_ref().map(|a| a.session.clone()) else {
            return Err("no device connected".to_owned());
        };
        session.refresh().await.map_err(|e| e.to_string())
    }

    fn on_state(&self, epoch: u64, state: DeviceState) {
        let battery = state.values.battery.clone();
        let keeper = {
            let mut inner = self.lock();
            if !inner.connection.reported(epoch, state) {
                return;
            }
            self.publish_snapshot(&mut inner);
            inner.connection.case_keeper().map(str::to_owned)
        };
        if let (Some(device), Some(battery)) = (keeper, battery) {
            case_battery::save(&device, &battery);
        }
        crate::handoff::session_changed();
    }

    /// The session ended on its own: the link dropped.
    async fn on_session_end(&'static self, epoch: u64) {
        let handle = {
            let mut inner = self.lock();
            if !inner.connection.lost(epoch) {
                return;
            }
            let handle = inner.active.take().map(|a| a.handle);
            self.publish_snapshot(&mut inner);
            handle
        };
        crate::handoff::session_changed();
        if let Some(handle) = handle {
            handle.disconnect().await;
        }
    }

    /// Logs each transport `trace` tried, at the time it ended.
    fn note_link(&self, epoch: u64, trace: &Trace) {
        let mut inner = self.lock();
        if !inner.connection.current(epoch) {
            return;
        }
        let wall = now_wall_ms();
        for (at, note) in link_notes(trace) {
            inner.log_total += 1;
            let line = LogLine {
                seq: inner.log_total,
                at_ms: Some(u32::try_from(at.as_millis()).unwrap_or(u32::MAX)),
                wall_ms: wall,
                kind: LogKind::Link,
                hex: String::new(),
                note: Some(note),
                session_start: None,
            };
            inner.log.push_front(line);
        }
        inner.log.truncate(LOG_LINES);
        self.publish_log(&mut inner);
    }

    fn on_log(&self, epoch: u64, entry: &LogEntry) {
        let mut inner = self.lock();
        if !inner.connection.current(epoch) {
            return;
        }
        inner.log_total += 1;
        let start = inner.log_start.unwrap_or_else(Instant::now);
        let line = LogLine::of(inner.log_total, start, now_wall_ms(), entry);
        inner.log.push_front(line);
        inner.log.truncate(LOG_LINES);
        self.publish_log(&mut inner);
    }
}

/// The raw log's notes on how the control channel opened: each try with the time it ended
/// (counted from the first), and why the order was what it was.
fn link_notes(trace: &Trace) -> Vec<(Duration, String)> {
    let order = match trace.audio_connected {
        Some(true) => " (audio link up: SPP first)",
        Some(false) => " (audio link down: GATT first)",
        None => "",
    };
    let mut ended = Duration::ZERO;
    trace
        .attempts
        .iter()
        .enumerate()
        .map(|(i, attempt)| {
            ended += attempt.took;
            let transport = match attempt.transport {
                ActiveTransport::Gatt => "GATT",
                ActiveTransport::Spp => "SPP",
            };
            let took = attempt.took.as_millis();
            let outcome = match &attempt.failure {
                None => format!("{transport} connected in {took} ms"),
                Some(e) => format!("{transport} failed after {took} ms: {e}"),
            };
            (ended, if i == 0 { format!("{outcome}{order}") } else { outcome })
        })
        .collect()
}

/// Counts a platform connect as in flight until dropped (see [`Hub::connecting`]).
struct Settling(&'static Hub);

impl Settling {
    fn start(hub: &'static Hub) -> Self {
        hub.connecting.send_modify(|n| *n += 1);
        Self(hub)
    }
}

impl Drop for Settling {
    fn drop(&mut self) {
        self.0.connecting.send_modify(|n| *n -= 1);
    }
}

/// Android 12+ asks for the nearby-devices permissions (with the activity in front)
/// before Bluetooth or the local network is used: Bluetooth for the headphones, and
/// on Android 17+ the local network for handoff's direct links to the group's other
/// devices. One group, so one prompt; already granted, it answers without a prompt.
/// Android 16 and older have no local network permission and always refuse it.
/// On the engine thread: the TSX entry points ask before handing work to the hub.
#[cfg(target_os = "android")]
pub(crate) async fn nearby_devices_permission() -> Result<(), String> {
    use nsh::permissions::{Permission, request};
    const BLUETOOTH: [&str; 2] =
        ["android.permission.BLUETOOTH_SCAN", "android.permission.BLUETOOTH_CONNECT"];
    const LOCAL_NETWORK: &str = "android.permission.ACCESS_LOCAL_NETWORK";
    const LOCAL_NETWORK_SINCE_API: u16 = 37;
    let mut needed = BLUETOOTH.to_vec();
    if os_version().0 >= LOCAL_NETWORK_SINCE_API {
        needed.push(LOCAL_NETWORK);
    }
    let answers = request(&needed).await.map_err(|e| format!("Nearby devices permission: {e}"))?;
    if answers.iter().all(|a| *a == Permission::Granted) {
        Ok(())
    } else {
        Err("the nearby devices permission was not granted".to_owned())
    }
}

#[cfg(not(target_os = "android"))]
pub(crate) async fn nearby_devices_permission() -> Result<(), String> {
    Ok(())
}

fn log_view(inner: &Inner) -> LogView {
    LogView {
        rev: inner.log_rev,
        total: inner.log_total,
        lines: inner.log.iter().cloned().collect(),
    }
}

/// The TSX listeners; they are JS functions, so they live on their engine's thread.
struct Listeners {
    next: u64,
    state: Vec<(u64, Callback<Snapshot>)>,
    scan: Vec<(u64, Callback<ScanView>)>,
    log: Vec<(u64, Callback<LogView>)>,
}

thread_local! {
    #[cfg_attr(
        target_os = "android",
        expect(
            clippy::missing_const_for_thread_local,
            reason = "https://github.com/rust-lang/rust-clippy/issues/17566"
        )
    )]
    static LISTENERS: RefCell<Listeners> = const {
        RefCell::new(Listeners { next: 0, state: Vec::new(), scan: Vec::new(), log: Vec::new() })
    };
    /// This engine thread runs a pump.
    #[cfg_attr(
        target_os = "android",
        expect(
            clippy::missing_const_for_thread_local,
            reason = "https://github.com/rust-lang/rust-clippy/issues/17566"
        )
    )]
    static PUMPING: Cell<bool> = const { Cell::new(false) };
}

/// Picks one feed's listeners.
type Feed<T> = fn(&mut Listeners) -> &mut Vec<(u64, Callback<T>)>;

/// Registers a listener in one of the feeds; the returned `Stop` removes it. The values
/// reach it once this engine runs [`follow`].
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

/// This engine's pump, for the life of the surface: posts each new value of a feed to
/// the thread's listeners (a burst arrives as its latest value). Values from before it
/// started are not replayed: listeners read the getters after listening. An engine
/// already following returns at once. It runs as an async module call: that is where
/// the engine lets Rust post to JS, a synchronous call cannot start a task.
pub(crate) async fn follow() {
    if PUMPING.with(|p| p.replace(true)) {
        return;
    }
    struct Ended;
    impl Drop for Ended {
        fn drop(&mut self) {
            PUMPING.with(|p| p.set(false));
        }
    }
    let _ended = Ended;
    let hub = hub();
    let (mut state, mut scan, mut log) =
        (hub.snapshot.subscribe(), hub.scan.subscribe(), hub.log.subscribe());
    loop {
        tokio::select! {
            Ok(()) = state.changed() => post(|l| &mut l.state, state.borrow_and_update().clone()),
            Ok(()) = scan.changed() => post(|l| &mut l.scan, scan.borrow_and_update().clone()),
            Ok(()) = log.changed() => post(|l| &mut l.log, log.borrow_and_update().clone()),
            else => break,
        }
    }
}

fn post<T: JsValue + Clone + 'static>(feed: Feed<T>, value: T) {
    LISTENERS.with(|listeners| {
        feed(&mut listeners.borrow_mut()).iter().for_each(|(_, cb)| cb.post(value.clone()));
    });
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
    use crate::command::CommandKind;
    use crate::names::{DevicePhase, LinkState, NoiseModeName, TransportName};
    use std::sync::LazyLock;

    /// Waits up to 10 s for the snapshot to satisfy `done`.
    fn until(hub: &Hub, done: impl Fn(&Snapshot) -> bool) -> Snapshot {
        let mut rx = hub.watch_snapshot();
        let waited = hub.runtime.block_on(async {
            tokio::time::timeout(Duration::from_secs(10), rx.wait_for(|s| done(s)))
                .await
                .map(|r| r.map(|s| s.clone()))
        });
        match waited {
            Ok(Ok(snapshot)) => snapshot,
            _ => panic!("never got there: {:#?}", hub.snapshot()),
        }
    }

    const FAKE_I5: Mac = Mac([0xD1, 0x02, 0x03, 0x04, 0x14, 0x87]);

    /// A hub on a fake world with one i5: `'static`, like the app's own [`hub`].
    static FAKE_HUB: LazyLock<Hub> = LazyLock::new(|| {
        let world = rose_platform::FakeWorld::new();
        let i5 = rose_proto::models::by_key("EARFREE_I5", None).unwrap();
        world.add(rose_platform::FakeHeadphone::new(i5, FAKE_I5));
        Hub::new(Platform::fake(&world))
    });

    #[test]
    fn scan_connect_write_and_disconnect_on_a_simulated_i5() {
        let (hub, mac): (&'static Hub, _) = (&FAKE_HUB, FAKE_I5);

        hub.runtime.block_on(hub.scan(Duration::from_millis(100)));
        let found = hub.scan_view().devices;
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].address, mac.to_string());

        hub.runtime.block_on(hub.connect(mac.to_string())).unwrap();
        let loaded = until(hub, |s| s.phase == Some(DevicePhase::Loaded));
        assert_eq!(loaded.link, LinkState::Connected);
        assert_eq!(loaded.values.noise_mode, Some(NoiseModeName::Anc));

        let arg = CommandArg {
            kind: Some(CommandKind::SetNoiseMode),
            mode: Some(NoiseModeName::Transparency),
            ..CommandArg::default()
        };
        let report = hub.runtime.block_on(hub.send(arg));
        assert_eq!(report.result, WriteResult::Confirmed, "{report:?}");
        until(hub, |s| s.values.noise_mode == Some(NoiseModeName::Transparency));

        hub.runtime.block_on(hub.disconnect());
        until(hub, |s| s.link == LinkState::Idle);
    }

    #[test]
    fn reconnects_a_failed_connection_made_without_a_scan() {
        static LATE: LazyLock<(rose_platform::FakeWorld, Hub)> = LazyLock::new(|| {
            let world = rose_platform::FakeWorld::new();
            let hub = Hub::new(Platform::fake(&world));
            (world, hub)
        });
        let (world, hub): (_, &'static Hub) = (&LATE.0, &LATE.1);
        let i5 = rose_proto::models::by_key("EARFREE_I5", None).unwrap();
        let address = FAKE_I5.to_string();

        let device = DeviceId::from_address(address.clone());
        assert!(hub.runtime.block_on(hub.connect_device(device, i5)).is_err());
        assert_eq!(hub.snapshot().link, LinkState::Failed);

        world.add(rose_platform::FakeHeadphone::new(i5, FAKE_I5));
        hub.runtime.block_on(hub.connect(address)).unwrap();
        until(hub, |s| s.phase == Some(DevicePhase::Loaded));
    }

    #[test]
    fn a_member_s_command_runs_in_the_session_and_brings_its_log_back() {
        static REMOTE: LazyLock<Hub> = LazyLock::new(|| {
            let world = rose_platform::FakeWorld::new();
            let i5 = rose_proto::models::by_key("EARFREE_I5", None).unwrap();
            world.add(rose_platform::FakeHeadphone::new(i5, FAKE_I5));
            Hub::new(Platform::fake(&world))
        });
        let hub: &'static Hub = &REMOTE;
        let other = Mac([0xAA, 0, 0, 0, 0, 1]);
        let transparency = rose_proto::Command::SetNoiseMode(rose_proto::NoiseMode::Transparency);
        hub.runtime.block_on(hub.scan(Duration::from_millis(100)));
        hub.runtime.block_on(hub.connect(FAKE_I5.to_string())).unwrap();
        until(hub, |s| s.phase == Some(DevicePhase::Loaded));

        assert!(hub.session_state(other).is_none());
        let elsewhere = hub.execute_remote("Xiaomi 14", other, transparency.clone());
        assert!(hub.runtime.block_on(elsewhere).is_none());
        let executed = hub.runtime.block_on(hub.execute_remote("Xiaomi 14", FAKE_I5, transparency));

        let executed = executed.expect("the session runs here");
        assert_eq!(executed.outcome, Outcome::Confirmed);
        assert!(executed.log.iter().any(|r| r.kind == rose_handoff::LogKind::Tx), "{executed:?}");
        let noted = hub.log_view().lines.into_iter().find(|l| l.kind == LogKind::Remote);
        assert!(noted.and_then(|l| l.note).is_some_and(|n| n.starts_with("Xiaomi 14: ")));
        let state = hub.session_state(FAKE_I5).expect("the session runs here");
        let noise = state.values.noise_mode.map(|r| r.value);
        assert_eq!(noise, Some(rose_proto::NoiseMode::Transparency));

        let report = WriteReport::from_remote(executed.clone());
        assert_eq!(report.result, WriteResult::Confirmed);
        let lines = report.log.unwrap();
        assert_eq!(lines.len(), executed.log.len());
        assert_eq!(lines.first().map(|l| &l.hex), executed.log.last().map(|r| &r.hex));
    }

    #[test]
    fn opens_spp_while_holding_the_audio_link_and_reconnects_over_the_transport_asked() {
        const ZIRCON: Mac = Mac([0xD1, 0x02, 0x03, 0x04, 0x15, 0x01]);
        static LISTENING: LazyLock<Hub> = LazyLock::new(|| {
            let world = rose_platform::FakeWorld::new();
            let zircon = rose_proto::models::by_key("ZIRCON", None).unwrap();
            world.add(rose_platform::FakeHeadphone::new(zircon, ZIRCON));
            Hub::new(Platform::fake(&world))
        });
        let hub: &'static Hub = &LISTENING;
        let address = ZIRCON.to_string();
        let link_notes = |hub: &Hub| -> Vec<String> {
            let lines = hub.log_view().lines.into_iter();
            lines.filter(|l| l.kind == LogKind::Link).filter_map(|l| l.note).collect()
        };
        hub.runtime.block_on(hub.platform().connect_audio(ZIRCON)).unwrap();
        hub.runtime.block_on(hub.scan(Duration::from_millis(100)));

        hub.runtime.block_on(hub.connect(address.clone())).unwrap();
        let loaded = until(hub, |s| s.phase == Some(DevicePhase::Loaded));
        assert_eq!(loaded.transport, Some(TransportName::Spp));
        let notes = link_notes(hub);
        assert!(
            notes
                .iter()
                .any(|n| n.starts_with("SPP connected in ")
                    && n.ends_with("(audio link up: SPP first)")),
            "{notes:?}"
        );
        assert!(
            hub.log_view().lines.iter().any(|l| l.session_start == Some(true)),
            "new session logs a session boundary"
        );

        hub.runtime.block_on(hub.reconnect(address, ControlTransport::Gatt)).unwrap();
        let loaded = until(hub, |s| s.phase == Some(DevicePhase::Loaded));
        assert_eq!(loaded.transport, Some(TransportName::Gatt));
        let notes = link_notes(hub);
        assert!(notes.iter().any(|n| n.starts_with("GATT connected in ")), "{notes:?}");
        assert!(
            notes.iter().any(|n| n.starts_with("SPP connected in ")),
            "reconnecting keeps the previous session's link try: {notes:?}"
        );

        hub.note_handoff(
            "Switched here from Xiaomi 14 (release 200 ms, connect 450 ms)".to_owned(),
        );
        assert!(hub.log_view().lines.iter().any(|l| l.kind == LogKind::Handoff));

        hub.clear_log();
        assert_eq!(hub.log_view().total, 0);
        assert!(hub.log_view().lines.is_empty());
    }

    #[test]
    fn link_notes_end_each_try_where_the_one_before_left_off() {
        let trace = Trace {
            audio_connected: Some(false),
            attempts: vec![
                rose_platform::Attempt {
                    transport: ActiveTransport::Gatt,
                    took: Duration::from_millis(20_000),
                    failure: Some(rose_platform::Error::Timeout("LE connect (20 s)")),
                },
                rose_platform::Attempt {
                    transport: ActiveTransport::Spp,
                    took: Duration::from_millis(412),
                    failure: None,
                },
            ],
        };
        assert_eq!(
            link_notes(&trace),
            [
                (
                    Duration::from_millis(20_000),
                    "GATT failed after 20000 ms: timed out: LE connect (20 s) (audio link down: GATT first)"
                        .to_owned()
                ),
                (Duration::from_millis(20_412), "SPP connected in 412 ms".to_owned()),
            ]
        );
    }

    #[test]
    fn write_outcomes_map_to_results() {
        let report = |o| WriteReport::from_outcome(o).result;
        assert_eq!(report(Ok(WriteOutcome::Confirmed)), WriteResult::Confirmed);
        assert_eq!(report(Ok(WriteOutcome::Mismatch)), WriteResult::Mismatch);
        assert_eq!(report(Ok(WriteOutcome::Unconfirmed)), WriteResult::Unconfirmed);
        assert_eq!(report(Ok(WriteOutcome::Written)), WriteResult::Written);
        assert_eq!(report(Ok(WriteOutcome::Superseded)), WriteResult::Written);
        assert_eq!(report(Err(CommandError::Closed)), WriteResult::Closed);
        let firmware = WriteReport::from_outcome(Err(CommandError::Firmware {
            min_firmware: 304,
            current: Some(125),
        }));
        assert_eq!(
            (firmware.result, firmware.min_firmware, firmware.current_firmware),
            (WriteResult::Firmware, Some(304), Some(125))
        );
    }
}
