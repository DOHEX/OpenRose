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
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

use nsh_core::prelude::*;
use rose_platform::{ActiveTransport, DeviceHandle, DeviceId, Platform};
use rose_proto::ModelSpec;
use rose_session::{CommandError, DeviceState, LogEntry, Phase, SessionHandle, WriteOutcome};
use tokio::sync::{broadcast, watch};
use tokio::task::JoinHandle;

use crate::command::{CommandArg, CommandKind, next_noise_mode};
use crate::names::{Cap, LinkState, NoiseModeName, WriteResult};
use crate::view::{
    HandoffView, LogLine, LogView, ScanDevice, ScanView, Snapshot, model_by_key, scan_model_key,
    seen_via,
};

/// How many log lines the UI keeps.
const LOG_LINES: usize = 400;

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
    device: Option<DeviceId>,
    model: Option<&'static ModelSpec>,
    transport: Option<ActiveTransport>,
    last_state: Option<DeviceState>,
    active: Option<Active>,
    scan: ScanView,
    scanned: Vec<(DeviceId, Option<&'static ModelSpec>)>,
    log_start: Instant,
    log_total: u32,
    log_rev: u32,
    log: VecDeque<LogLine>,
    /// Addresses whose connection notification is on (Android: a companion association);
    /// `None` where the platform has none.
    companions: Option<Vec<String>>,
    /// Whether the battery saver may freeze the app in the background (see
    /// `Snapshot::battery_restricted`); `None` where the system does not.
    battery_restricted: Option<bool>,
    /// Whether OpenRose's LSPosed module is enabled (see `Snapshot::lsposed`); `None` off
    /// Android.
    lsposed: Option<bool>,
    /// What the system shows of the connection notification beyond the plain one (see
    /// `Snapshot::island`); `None` where nothing.
    island: Option<bool>,
    /// Handoff on this host, once it started (`crate::handoff`).
    handoff: Option<HandoffView>,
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
}

impl WriteReport {
    fn of(result: WriteResult) -> Self {
        Self { result, message: None, min_firmware: None, current_firmware: None }
    }

    pub(crate) fn failed(result: WriteResult, message: impl Into<String>) -> Self {
        Self { message: Some(message.into()), ..Self::of(result) }
    }

    pub(crate) fn from_outcome(outcome: Result<WriteOutcome, CommandError>) -> Self {
        match outcome {
            Ok(WriteOutcome::Confirmed) => Self::of(WriteResult::Confirmed),
            Ok(WriteOutcome::Mismatch) => Self::of(WriteResult::Mismatch),
            Ok(WriteOutcome::Unconfirmed) => Self::of(WriteResult::Unconfirmed),
            Err(CommandError::Encode(e)) => Self::failed(WriteResult::Invalid, e.to_string()),
            Err(CommandError::Firmware { min_firmware, current }) => Self {
                min_firmware: Some(min_firmware),
                current_firmware: current,
                ..Self::of(WriteResult::Firmware)
            },
            Err(CommandError::Transport(e)) => Self::failed(WriteResult::Transport, e.to_string()),
            Err(CommandError::Closed) => Self::of(WriteResult::Closed),
        }
    }
}

// Not a `LazyLock`: the Sandbox picks the backend at run time (`simulate`).
static HUB: OnceLock<Hub> = OnceLock::new();

pub(crate) fn hub() -> &'static Hub {
    HUB.get_or_init(|| Hub::new(Platform::native()))
}

/// Whether the app's hub runs on simulated headphones ([`simulate`]).
#[cfg(not(target_os = "android"))]
static SIMULATED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

#[cfg(not(target_os = "android"))]
pub(crate) fn simulated() -> bool {
    SIMULATED.load(std::sync::atomic::Ordering::Relaxed)
}

/// Starts the app's hub on simulated headphones, one of each model the fake backend speaks,
/// instead of this host's Bluetooth: for the Sandbox. Again on a simulated hub it does nothing;
/// fails once the hub runs on Bluetooth.
#[cfg(not(target_os = "android"))]
pub(crate) fn simulate() -> Result<(), String> {
    use rose_platform::{FakeHeadphone, FakeWorld};
    HUB.get_or_init(|| {
        let world = FakeWorld::new();
        let models = rose_registry::MODELS.iter().filter(|m| FakeWorld::simulates(m));
        for (n, model) in (0u8..).zip(models) {
            world.add(FakeHeadphone::new(
                model,
                rose_session::Mac([0xD1, 0x02, 0x03, 0x04, 0x00, n]),
            ));
        }
        SIMULATED.store(true, std::sync::atomic::Ordering::Relaxed);
        Hub::new(Platform::fake(&world))
    });
    if simulated() {
        Ok(())
    } else {
        Err("the session already runs on this host's Bluetooth".to_owned())
    }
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
            epoch: 0,
            snapshot_rev: 0,
            link: LinkState::Idle,
            error: None,
            address: None,
            device: None,
            model: None,
            transport: None,
            last_state: None,
            active: None,
            scan: ScanView::default(),
            scanned: Vec::new(),
            log_start: Instant::now(),
            log_total: 0,
            log_rev: 0,
            log: VecDeque::new(),
            companions: None,
            battery_restricted: None,
            lsposed: None,
            island: None,
            handoff: None,
        };
        Hub {
            runtime,
            platform,
            snapshot: watch::Sender::new(compose_snapshot(&inner, 0)),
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
        self.lock().device.clone()
    }

    /// Every snapshot from now on, for Rust observers (the Android host).
    #[cfg_attr(not(target_os = "android"), allow(dead_code))]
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
        self.snapshot.send_replace(compose_snapshot(inner, inner.snapshot_rev));
    }

    fn publish_scan(&self, inner: &mut Inner) {
        inner.scan.rev += 1;
        self.scan.send_replace(inner.scan.clone());
    }

    fn publish_log(&self, inner: &mut Inner) {
        inner.log_rev += 1;
        self.log.send_replace(log_view(inner));
    }

    /// The addresses whose connection notification is on; the platform host reports them.
    #[cfg_attr(not(target_os = "android"), allow(dead_code))]
    pub(crate) fn set_companions(&self, addresses: Vec<String>) {
        let mut inner = self.lock();
        inner.companions = Some(addresses);
        self.publish_snapshot(&mut inner);
    }

    /// Whether the battery saver may freeze the app; the platform host reports it.
    #[cfg_attr(not(target_os = "android"), allow(dead_code))]
    pub(crate) fn set_battery_restricted(&self, restricted: bool) {
        let mut inner = self.lock();
        inner.battery_restricted = Some(restricted);
        self.publish_snapshot(&mut inner);
    }

    /// Whether OpenRose's LSPosed module is enabled; the Android host reports it.
    #[cfg_attr(not(target_os = "android"), allow(dead_code))]
    pub(crate) fn set_lsposed(&self, enabled: bool) {
        let mut inner = self.lock();
        inner.lsposed = Some(enabled);
        self.publish_snapshot(&mut inner);
    }

    /// The system's focus notification protocol (HyperOS `notification_focus_protocol`: 2 focus
    /// notifications, 3 also the super island); the platform host reports it once.
    #[cfg_attr(not(target_os = "android"), allow(dead_code))]
    pub(crate) fn set_focus_protocol(&self, protocol: i32) {
        let mut inner = self.lock();
        inner.island = match protocol {
            2 => Some(false),
            p if p >= 3 => Some(true),
            _ => None,
        };
        self.publish_snapshot(&mut inner);
    }

    /// Handoff's state changed (`crate::handoff`).
    pub(crate) fn set_handoff(&self, view: HandoffView) {
        let mut inner = self.lock();
        inner.handoff = Some(view);
        self.publish_snapshot(&mut inner);
    }

    // ---------------------------------------------------------------- scan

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

    // ------------------------------------------------------------- connect

    /// Connects to a device of the last scan and starts its session.
    pub(crate) async fn connect(&'static self, address: String) -> Result<(), String> {
        let (device, model) = {
            let inner = self.lock();
            match inner.scanned.iter().find(|(d, _)| d.control == address) {
                None => return Err(format!("{address} is not in the last scan; scan first")),
                Some((_, None)) => return Err(format!("{address} is not a registered ROSE model")),
                Some((device, Some(model))) => (device.clone(), *model),
            }
        };
        self.connect_device(device, model).await
    }

    /// Connects to `address`, known to be `model`, and starts its session. Already
    /// connecting or connected to it, does nothing.
    #[cfg_attr(not(target_os = "android"), allow(dead_code))]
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
        {
            let inner = self.lock();
            let busy = matches!(inner.link, LinkState::Connecting | LinkState::Connected);
            let same = inner.device.as_ref().is_some_and(|cur| {
                cur.control.eq_ignore_ascii_case(&device.control)
                    || (device.audio.is_some() && cur.audio == device.audio)
            });
            if busy && same {
                return Ok(());
            }
        }
        self.disconnect().await;
        let epoch = {
            let mut inner = self.lock();
            inner.epoch += 1;
            inner.link = LinkState::Connecting;
            inner.error = None;
            inner.address = Some(device.control.clone());
            inner.device = Some(device.clone());
            inner.model = Some(model);
            inner.transport = None;
            inner.last_state = None;
            inner.log.clear();
            inner.log_total = 0;
            inner.log_start = Instant::now();
            self.publish_snapshot(&mut inner);
            self.publish_log(&mut inner);
            inner.epoch
        };

        let settling = Settling::start(self);
        let connected = match self.platform.open(&device, model).await {
            Ok(connected) => connected,
            Err(e) => return self.fail(epoch, e.to_string()),
        };
        let rose_platform::Connected { transport, link, handle, .. } = connected;

        let (session, log) = rose_session::start(model, link);
        tokio::spawn(watch_state(self, epoch, session.state()));
        tokio::spawn(watch_log(self, epoch, log));

        let current = {
            let mut inner = self.lock();
            let current = inner.epoch == epoch;
            if current {
                inner.link = LinkState::Connected;
                inner.transport = Some(transport);
                inner.active = Some(Active { session: session.clone(), handle });
                self.publish_snapshot(&mut inner);
                None
            } else {
                Some(handle)
            }
        };
        if current.is_none() {
            crate::handoff::remember(&device, model);
        }
        match current {
            None => Ok(()),
            Some(handle) => {
                // Disconnected (or reconnected elsewhere) while the platform was working.
                session.close().await;
                handle.disconnect().await;
                drop(settling);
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
        let active = {
            let mut inner = self.lock();
            inner.epoch += 1;
            let active = inner.active.take();
            if active.is_some() || inner.link != LinkState::Idle {
                inner.link = LinkState::Idle;
                inner.error = None;
                inner.address = None;
                inner.device = None;
                inner.model = None;
                inner.transport = None;
                inner.last_state = None;
                self.publish_snapshot(&mut inner);
            }
            active
        };
        if let Some(active) = active {
            active.session.close().await;
            active.handle.disconnect().await;
        }
    }

    /// Returns once no platform connect is in flight, a superseded one included.
    pub(crate) async fn settled(&self) {
        let _ = self.connecting.subscribe().wait_for(|n| *n == 0).await;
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

    /// Switches to the next noise mode ([`next_noise_mode`]): the Android notification's button.
    #[cfg_attr(not(target_os = "android"), allow(dead_code))]
    pub(crate) async fn cycle_noise(&self) -> WriteReport {
        let snapshot = self.snapshot();
        let modes: Vec<NoiseModeName> = snapshot
            .model_key
            .as_deref()
            .and_then(model_by_key)
            .map(|spec| spec.noise_modes.iter().map(|m| (*m).into()).collect())
            .unwrap_or_default();
        let current = snapshot.values.noise_mode;
        let Some(mode) = next_noise_mode(current, snapshot.values.anc_cycle.as_deref(), &modes)
        else {
            return WriteReport::failed(WriteResult::Invalid, "no other noise mode to switch to");
        };
        self.send(CommandArg {
            kind: Some(CommandKind::SetNoiseMode),
            mode: Some(mode),
            ..CommandArg::default()
        })
        .await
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
/// before Bluetooth is used; already granted, it answers without a prompt. On the
/// engine thread: the TSX entry points ask before handing work to the hub.
#[cfg(target_os = "android")]
pub(crate) async fn bluetooth_permission() -> Result<(), String> {
    use nsh::permissions::{Permission, request};
    const NEEDED: [&str; 2] =
        ["android.permission.BLUETOOTH_SCAN", "android.permission.BLUETOOTH_CONNECT"];
    let answers = request(&NEEDED).await.map_err(|e| format!("Bluetooth permission: {e}"))?;
    if answers.iter().all(|a| *a == Permission::Granted) {
        Ok(())
    } else {
        Err("the nearby devices (Bluetooth) permission was not granted".to_owned())
    }
}

#[cfg(not(target_os = "android"))]
pub(crate) async fn bluetooth_permission() -> Result<(), String> {
    Ok(())
}

fn compose_snapshot(inner: &Inner, rev: u32) -> Snapshot {
    let (address, error) = (inner.address.as_deref(), inner.error.as_deref());
    let mut snapshot = match (&inner.last_state, inner.link) {
        (Some(state), LinkState::Connected | LinkState::Lost) => {
            Snapshot::of_session(rev, inner.link, address, error, state)
        }
        _ => Snapshot::link_only(rev, inner.link, address, inner.model, error),
    };
    snapshot.transport = inner.transport.map(Into::into);
    snapshot.companion = match (&inner.companions, address) {
        (Some(companions), Some(address)) => {
            Some(companions.iter().any(|c| c.eq_ignore_ascii_case(address)))
        }
        _ => None,
    };
    snapshot.battery_restricted = inner.battery_restricted;
    snapshot.lsposed = inner.lsposed;
    snapshot.island = inner.island;
    snapshot.handoff = inner.handoff.clone();
    snapshot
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

// Both initialisers are `const`; clippy 0.1.100 still reports them for Android's
// thread-local expansion.
thread_local! {
    #[cfg_attr(target_os = "android", allow(clippy::missing_const_for_thread_local))]
    static LISTENERS: RefCell<Listeners> = const {
        RefCell::new(Listeners { next: 0, state: Vec::new(), scan: Vec::new(), log: Vec::new() })
    };
    /// This engine thread runs a pump.
    #[cfg_attr(target_os = "android", allow(clippy::missing_const_for_thread_local))]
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
    // The surface ending drops this future; the next surface on the thread follows again.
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
    use crate::names::DevicePhase;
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

    const FAKE_I5: rose_session::Mac = rose_session::Mac([0xD1, 0x02, 0x03, 0x04, 0x14, 0x87]);

    /// A hub on a fake world with one i5: `'static`, like the app's own [`hub`].
    static FAKE_HUB: LazyLock<Hub> = LazyLock::new(|| {
        let world = rose_platform::FakeWorld::new();
        let i5 = rose_registry::by_key("EARFREE_I5", None).unwrap();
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
    fn write_outcomes_map_to_results() {
        let report = |o| WriteReport::from_outcome(o).result;
        assert_eq!(report(Ok(WriteOutcome::Confirmed)), WriteResult::Confirmed);
        assert_eq!(report(Ok(WriteOutcome::Mismatch)), WriteResult::Mismatch);
        assert_eq!(report(Ok(WriteOutcome::Unconfirmed)), WriteResult::Unconfirmed);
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

    #[test]
    fn model_key_is_used_for_link_only_snapshots() {
        let spec = rose_registry::by_key("EARFREE_I5", None).unwrap();
        let snapshot = Snapshot::link_only(1, LinkState::Connecting, Some("AA"), Some(spec), None);
        assert_eq!(snapshot.model_key.as_deref(), Some(crate::view::model_key(spec).as_str()));
        assert!(snapshot.phase.is_none());
    }
}
