//! `openrose`: scan for ROSE headphones, read their state, change settings.
//!
//! Progress goes to stderr; results go to stdout (JSON with `--json`).

mod values;

use std::error::Error;
use std::process::ExitCode;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use clap::{Args, Parser, Subcommand, ValueEnum};
use rose_platform::{
    ActiveTransport, Advert, ControlTransport, DeviceHandle, DeviceId, Platform, Source,
};
use rose_proto::adv::hex;
use rose_proto::{Command, ModelSpec, NoiseMode};
use rose_session::{LogEntry, Mac, Phase, SessionHandle, WriteOutcome};
use serde_json::{Value, json};
use tokio::sync::broadcast::error::RecvError;
use tokio::task::JoinHandle;
use tokio::time::timeout;

type Res<T> = Result<T, Box<dyn Error>>;

#[derive(Parser)]
#[command(name = "openrose", version = env!("OPENROSE_VERSION"), about = "Control ROSE headphones from the command line")]
struct Cli {
    /// Machine-readable JSON on stdout.
    #[arg(long, global = true)]
    json: bool,
    /// Include the raw TX/RX frame log.
    #[arg(long, global = true)]
    log: bool,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// List nearby and paired ROSE headphones.
    Scan {
        /// Scan duration in seconds.
        #[arg(long, default_value_t = 6)]
        secs: u64,
        /// Also list devices that are not ROSE headphones.
        #[arg(long)]
        all: bool,
    },
    /// Connect, read the device state, print it, disconnect.
    Read(Target),
    /// Connect, send one setting, report whether the device confirmed it.
    Set {
        #[command(flatten)]
        target: Target,
        #[command(subcommand)]
        what: SetCmd,
    },
    /// Show, connect, or release this host's Classic audio link (A2DP / HFP)
    /// to a paired device; the LE control link is left alone.
    Audio {
        action: AudioCmd,
        /// The headphone's Classic address (AA:BB:CC:DD:EE:FF).
        address: Mac,
    },
}

#[derive(Clone, Copy, ValueEnum)]
enum AudioCmd {
    /// Whether this host holds the audio link.
    Status,
    /// Bring the audio link up to this host.
    Connect,
    /// Pause playback, then take the audio link down.
    Release,
}

#[derive(Clone, Copy, Default, ValueEnum)]
enum TransportArg {
    /// BLE GATT first; fall back to SPP when the model and platform allow it.
    #[default]
    Auto,
    /// BLE GATT only.
    Gatt,
    /// Classic RFCOMM / SPP only.
    Spp,
}

impl From<TransportArg> for ControlTransport {
    fn from(value: TransportArg) -> Self {
        match value {
            TransportArg::Auto => Self::Auto,
            TransportArg::Gatt => Self::Gatt,
            TransportArg::Spp => Self::Spp,
        }
    }
}

fn transport_name(t: ActiveTransport) -> &'static str {
    match t {
        ActiveTransport::Gatt => "gatt",
        ActiveTransport::Spp => "spp",
    }
}

#[derive(Args)]
struct Target {
    /// Device address (AA:BB:CC:DD:EE:FF), or `auto` for the first ROSE
    /// headphone found.
    #[arg(value_name = "ADDRESS|auto")]
    address: String,
    /// Registry model for a device the scan cannot identify: `ID` or
    /// `ID:branch` (e.g. EARFREE_I5).
    #[arg(long)]
    model: Option<String>,
    /// Control transport to use (auto: GATT first, SPP fallback).
    #[arg(long, value_enum, default_value_t = TransportArg::Auto)]
    transport: TransportArg,
    /// Seconds to scan when looking the device up.
    #[arg(long, default_value_t = 8)]
    scan_secs: u64,
    /// Seconds to wait for the device state to finish loading.
    #[arg(long, default_value_t = 15)]
    timeout: u64,
}
#[derive(Clone, Copy, ValueEnum)]
enum OnOff {
    On,
    Off,
}

impl OnOff {
    fn get(self) -> bool {
        matches!(self, Self::On)
    }
}

#[derive(Clone, Copy, ValueEnum)]
enum NoiseArg {
    Anc,
    #[value(alias = "off")]
    Normal,
    Transparency,
    Wind,
    AutoAnc,
    DeepAnc,
    DynamicAnc,
}

impl From<NoiseArg> for NoiseMode {
    fn from(n: NoiseArg) -> Self {
        match n {
            NoiseArg::Anc => Self::Anc,
            NoiseArg::Normal => Self::Normal,
            NoiseArg::Transparency => Self::Transparency,
            NoiseArg::Wind => Self::Wind,
            NoiseArg::AutoAnc => Self::AutoAnc,
            NoiseArg::DeepAnc => Self::DeepAnc,
            NoiseArg::DynamicAnc => Self::DynamicAnc,
        }
    }
}

#[derive(Subcommand)]
enum SetCmd {
    /// Noise control mode.
    Noise { mode: NoiseArg },
    /// ANC strength (RoseLink UI level, see the model's levels).
    AncLevel { level: u8 },
    /// Transparency strength (RoseLink UI level).
    TransparencyLevel { level: u8 },
    /// EQ preset (RoseLink app value).
    Eq { preset: u8 },
    /// Low-latency game mode.
    GameMode { state: OnOff },
    /// Bass boost level.
    BassBoost { level: u8 },
    /// Multipoint connection.
    Multipoint { state: OnOff },
    /// In-ear detection.
    EarDetection { state: OnOff },
    /// Voice prompt volume.
    PromptVolume { level: u8 },
    /// Spatial audio.
    SpatialAudio { state: OnOff },
}

impl SetCmd {
    /// The command, and the `values::Row` name the device reports it back in.
    fn command(&self) -> (Command, &'static str) {
        match *self {
            Self::Noise { mode } => (Command::SetNoiseMode(mode.into()), "noise_mode"),
            Self::AncLevel { level } => (Command::SetAncLevel(level), "anc_level"),
            Self::TransparencyLevel { level } => {
                (Command::SetTransparencyLevel(level), "transparency_level")
            }
            Self::Eq { preset } => (Command::SetEqPreset(preset), "eq_preset"),
            Self::GameMode { state } => (Command::SetGameMode(state.get()), "game_mode"),
            Self::BassBoost { level } => (Command::SetBassBoost(level), "bass_boost"),
            Self::Multipoint { state } => (Command::SetMultipoint(state.get()), "multipoint"),
            Self::EarDetection { state } => {
                (Command::SetEarDetection(state.get()), "ear_detection")
            }
            Self::PromptVolume { level } => (Command::SetPromptVolume(level), "prompt_volume"),
            Self::SpatialAudio { state } => {
                (Command::SetSpatialAudio(state.get()), "spatial_audio")
            }
        }
    }
}

// ------------------------------------------------------------ resolution

fn parse_model(spec: &str) -> Res<&'static ModelSpec> {
    let (id, branch) = match spec.split_once(':') {
        Some((id, b)) => (id, Some(b)),
        None => (spec, None),
    };
    let id = id.to_ascii_uppercase();
    if let Some(m) = rose_registry::by_key(&id, branch) {
        return Ok(m);
    }
    match rose_registry::by_id(&id) {
        [] => Err(format!("unknown model {id}").into()),
        many => {
            let branches: Vec<_> = many.iter().filter_map(|m| m.branch).collect();
            Err(format!("{id} has branches; use {id}:<branch>, one of {branches:?}").into())
        }
    }
}

async fn resolve(t: &Target) -> Res<(DeviceId, &'static ModelSpec)> {
    let forced = t.model.as_deref().map(parse_model).transpose()?;
    let auto = t.address.eq_ignore_ascii_case("auto");
    if let (Some(model), false) = (forced, auto) {
        return Ok((DeviceId::from_address(t.address.clone()), model));
    }
    eprintln!("scanning for {} s…", t.scan_secs);
    let adverts = Platform::native().scan(Duration::from_secs(t.scan_secs)).await?;
    let matches_target = |a: &Advert| {
        auto || a.device.control.eq_ignore_ascii_case(&t.address)
            || a.device.audio.is_some_and(|m| m.to_string().eq_ignore_ascii_case(&t.address))
    };
    let pick = adverts.iter().find(|a| {
        matches_target(a)
            && a.model.is_some()
            && forced.is_none_or(|f| a.model.is_some_and(|m| m == f))
    });
    match pick {
        Some(a) => Ok((a.device.clone(), a.model.expect("filtered on model"))),
        None if auto => {
            Err("no ROSE headphones found: take them out of the case, or pair them first".into())
        }
        None => match adverts.iter().find(|a| matches_target(a)) {
            Some(a) => Err(format!(
                "{} ({}) is not a known ROSE model; pass --model <ID> to force one",
                a.device.control,
                a.name.as_deref().unwrap_or("unnamed")
            )
            .into()),
            None => Err(format!(
                "{} not seen in {} s; pass --model <ID> to skip the scan",
                t.address, t.scan_secs
            )
            .into()),
        },
    }
}

// --------------------------------------------------------------- session

struct Up {
    address: String,
    model: &'static ModelSpec,
    transport: ActiveTransport,
    session: SessionHandle,
    handle: DeviceHandle,
    t0: Instant,
    logs: Arc<Mutex<Vec<LogEntry>>>,
    lagged: Arc<AtomicU64>,
    collector: JoinHandle<()>,
}

async fn bring_up(t: &Target) -> Res<Up> {
    let (device, model) = resolve(t).await?;
    let address = device.control.clone();
    eprintln!("connecting to {address} ({})…", model.display_name);
    let connected = Platform::native().open_with(&device, model, t.transport.into()).await?;
    let rose_platform::Connected { transport, link, handle, .. } = connected;

    let t0 = Instant::now();
    let (session, mut rx) = rose_session::start(model, link);
    let logs = Arc::new(Mutex::new(Vec::new()));
    let lagged = Arc::new(AtomicU64::new(0));
    let (sink, miss) = (logs.clone(), lagged.clone());
    let collector = tokio::spawn(async move {
        loop {
            match rx.recv().await {
                Ok(entry) => sink.lock().unwrap().push(entry),
                Err(RecvError::Lagged(n)) => {
                    miss.fetch_add(n, Ordering::Relaxed);
                }
                Err(RecvError::Closed) => break,
            }
        }
    });
    Ok(Up { address, model, transport, session, handle, t0, logs, lagged, collector })
}

impl Up {
    /// Waits for `Loaded` (or `Closed`) for at most `secs`; returns the phase.
    async fn wait_loaded(&self, secs: u64) -> Phase {
        let mut state = self.session.state();
        let _ = timeout(
            Duration::from_secs(secs),
            state.wait_for(|s| matches!(s.phase, Phase::Loaded | Phase::Closed)),
        )
        .await;
        state.borrow().phase
    }

    async fn shutdown(self) {
        self.session.close().await;
        self.handle.disconnect().await;
        self.collector.abort();
    }

    fn log_entries(&self) -> Vec<LogEntry> {
        self.logs.lock().unwrap().clone()
    }
}

// ---------------------------------------------------------------- output

fn log_line(t0: Instant, e: &LogEntry) -> (f64, &'static str, String) {
    let t = |at: Instant| at.saturating_duration_since(t0).as_secs_f64();
    match e {
        LogEntry::Tx { at, frame } => (t(*at), "tx", hex(frame)),
        LogEntry::Rx { at, chunk } => (t(*at), "rx", hex(chunk)),
        LogEntry::Undecoded { at, event } => (t(*at), "undecoded", format!("{event:?}")),
    }
}

fn log_json(t0: Instant, entries: &[LogEntry], only_undecoded: bool) -> Vec<Value> {
    entries
        .iter()
        .map(|e| log_line(t0, e))
        .filter(|(_, kind, _)| !only_undecoded || *kind == "undecoded")
        .map(|(t, kind, data)| json!({ "t": t, "kind": kind, "data": data }))
        .collect()
}

fn print_log_text(t0: Instant, entries: &[LogEntry], only_undecoded: bool) {
    for (t, kind, data) in entries.iter().map(|e| log_line(t0, e)) {
        if !only_undecoded || kind == "undecoded" {
            println!("  +{t:7.3}s  {kind:<9} {data}");
        }
    }
}

fn phase_name(p: Phase) -> &'static str {
    match p {
        Phase::Handshaking => "Handshaking",
        Phase::Responding => "Responding",
        Phase::Loaded => "Loaded",
        Phase::Closed => "Closed",
    }
}

fn model_json(m: &ModelSpec) -> Value {
    json!({ "id": m.id, "branch": m.branch, "display_name": m.display_name })
}

fn print_scan(adverts: &[Advert], all: bool, json: bool) {
    let shown: Vec<&Advert> = adverts.iter().filter(|a| all || a.model.is_some()).collect();
    if json {
        let list: Vec<Value> = shown
            .iter()
            .map(|a| {
                json!({
                    "address": a.device.control,
                    "audio_address": a.device.audio.map(|m| m.to_string()),
                    "name": a.name,
                    "rssi": a.rssi,
                    "manufacturer_hex": a.manufacturer_hex,
                    "model": a.model.map(model_json),
                    "source": match a.source { Source::Advertisement => "advertisement", Source::Cache => "cache" },
                })
            })
            .collect();
        println!("{}", Value::Array(list));
        return;
    }
    if shown.is_empty() {
        eprintln!("no ROSE headphones found (use --all to list every device)");
        return;
    }
    println!("{:<18} {:>5}  {:<6} {:<28} NAME", "ADDRESS", "RSSI", "SOURCE", "MODEL");
    for a in shown {
        let rssi = a.rssi.map_or("-".to_owned(), |r| r.to_string());
        let source = match a.source {
            Source::Advertisement => "adv",
            Source::Cache => "cache",
        };
        let model = a.model.map_or("-".to_owned(), |m| format!("{} ({})", m.id, m.display_name));
        println!(
            "{:<18} {:>5}  {:<6} {:<28} {}",
            a.device.control,
            rssi,
            source,
            model,
            a.name.as_deref().unwrap_or("")
        );
    }
}

fn print_read(up: &Up, phase: Phase, timed_out: bool, show_log: bool, json: bool) {
    let state = up.session.state();
    let state = state.borrow();
    let rows = values::rows(&state.values);
    let entries = up.log_entries();
    let lagged = up.lagged.load(Ordering::Relaxed);
    if json {
        let values: serde_json::Map<String, Value> =
            rows.iter().map(|r| (r.name.to_owned(), r.json.clone())).collect();
        let mut out = json!({
            "model": model_json(up.model),
            "address": up.address,
            "transport": transport_name(up.transport),
            "phase": phase_name(phase),
            "timed_out": timed_out,
            "pending": state.pending.iter().map(|c| format!("{c:?}")).collect::<Vec<_>>(),
            "values": values,
            "undecoded": log_json(up.t0, &entries, true),
        });
        if show_log {
            out["log"] = Value::Array(log_json(up.t0, &entries, false));
            out["log_lagged"] = json!(lagged);
        }
        println!("{out}");
        return;
    }
    println!("model:     {} ({})", up.model.display_name, up.model.id);
    println!("address:   {}", up.address);
    println!("transport: {}", transport_name(up.transport));
    let note = if timed_out { " (timed out before every value arrived)" } else { "" };
    println!("phase:     {}{note}", phase_name(phase));
    println!("values:");
    if rows.is_empty() {
        println!("  (none reported)");
    }
    for r in &rows {
        println!("  {:<22} {}", r.name, r.text);
    }
    println!("undecoded:");
    print_log_text(up.t0, &entries, true);
    if entries.iter().all(|e| !matches!(e, LogEntry::Undecoded { .. })) {
        println!("  (none)");
    }
    if show_log {
        println!("log:");
        print_log_text(up.t0, &entries, false);
        if lagged > 0 {
            println!("  ({lagged} entries dropped: log receiver lagged)");
        }
    }
}

// ------------------------------------------------------------------- run

async fn cmd_read(t: &Target, show_log: bool, json: bool) -> Res<ExitCode> {
    let up = bring_up(t).await?;
    let result = tokio::select! {
        phase = up.wait_loaded(t.timeout) => {
            let timed_out = phase != Phase::Loaded;
            print_read(&up, phase, timed_out, show_log, json);
            Ok(ExitCode::SUCCESS)
        }
        _ = tokio::signal::ctrl_c() => Err("interrupted".into()),
    };
    up.shutdown().await;
    result
}

async fn cmd_set(t: &Target, what: &SetCmd, show_log: bool, json: bool) -> Res<ExitCode> {
    let up = bring_up(t).await?;
    let result = tokio::select! {
        r = set_on(&up, t, what, show_log, json) => r,
        _ = tokio::signal::ctrl_c() => Err("interrupted".into()),
    };
    up.shutdown().await;
    result
}

async fn set_on(up: &Up, t: &Target, what: &SetCmd, show_log: bool, json: bool) -> Res<ExitCode> {
    // The session needs the firmware version to gate commands, so let the
    // initial state load first.
    let phase = up.wait_loaded(t.timeout).await;
    if phase == Phase::Closed {
        return Err("link closed before the state loaded".into());
    }
    if phase != Phase::Loaded {
        eprintln!("warning: state not fully loaded after {} s; sending anyway", t.timeout);
    }
    let (command, row) = what.command();
    eprintln!("sending {command:?}…");
    let outcome = up.session.send(command.clone()).await;

    let (outcome_name, code) = match &outcome {
        Ok(WriteOutcome::Confirmed) => ("confirmed", ExitCode::SUCCESS),
        Ok(WriteOutcome::Mismatch) => ("mismatch", ExitCode::from(2)),
        Ok(WriteOutcome::Unconfirmed) => ("unconfirmed", ExitCode::from(3)),
        Err(_) => ("error", ExitCode::FAILURE),
    };
    let error = match &outcome {
        Err(e) => Some(e.to_string()),
        Ok(_) => None,
    };
    let reported =
        values::rows(&up.session.state().borrow().values).into_iter().find(|r| r.name == row);
    let entries = up.log_entries();
    if json {
        let mut out = json!({
            "model": model_json(up.model),
            "address": up.address,
            "transport": transport_name(up.transport),
            "command": format!("{command:?}"),
            "outcome": outcome_name,
            "error": error,
            "reported": reported.as_ref().map(|r| json!({ "name": r.name, "value": r.json })),
        });
        if show_log {
            out["log"] = Value::Array(log_json(up.t0, &entries, false));
        }
        println!("{out}");
    } else {
        println!("transport: {}", transport_name(up.transport));
        println!("command:   {command:?}");
        println!("outcome:   {outcome_name}");
        if let Some(e) = &error {
            println!("error:   {e}");
        }
        match &reported {
            Some(r) => println!("device reports {}: {}", r.name, r.text),
            None => println!("device has not reported {row}"),
        }
        if show_log {
            println!("log:");
            print_log_text(up.t0, &entries, false);
        }
    }
    Ok(code)
}

async fn run(cli: Cli) -> Res<ExitCode> {
    match &cli.cmd {
        Cmd::Scan { secs, all } => {
            let adverts = Platform::native().scan(Duration::from_secs(*secs)).await?;
            print_scan(&adverts, *all, cli.json);
            Ok(ExitCode::SUCCESS)
        }
        Cmd::Read(t) => cmd_read(t, cli.log, cli.json).await,
        Cmd::Set { target, what } => cmd_set(target, what, cli.log, cli.json).await,
        Cmd::Audio { action, address } => cmd_audio(*action, *address, cli.json).await,
    }
}

async fn cmd_audio(action: AudioCmd, address: Mac, json: bool) -> Res<ExitCode> {
    let platform = Platform::native();
    let started = Instant::now();
    let mut paused = None;
    let mut routed = None;
    match action {
        AudioCmd::Status => {}
        AudioCmd::Connect => {
            platform.connect_audio(address).await?;
            let linked = started.elapsed().as_millis();
            routed = Some((platform.route_audio_output(address).await?, linked));
        }
        AudioCmd::Release => {
            paused = Some(platform.pause_playback().await?);
            platform.disconnect_audio(address).await?;
        }
    }
    let ms = started.elapsed().as_millis();
    let connected = platform.audio_connected(address).await?;
    if json {
        let out = json!({
            "address": address.to_string(),
            "connected": connected,
            "paused": paused,
            "routed": routed.map(|(r, _)| r),
            "link_ms": routed.map(|(_, l)| l),
            "ms": ms,
        });
        println!("{out}");
    } else {
        if let Some(n) = paused {
            eprintln!("paused {n} player(s)");
        }
        if let Some((routed, linked)) = routed {
            eprintln!("link up after {linked} ms");
            let note =
                if routed { "made it the default output" } else { "no audio output appeared" };
            eprintln!("{note}");
        }
        if !matches!(action, AudioCmd::Status) {
            eprintln!("took {ms} ms");
        }
        println!("{address}: audio {}", if connected { "connected" } else { "disconnected" });
    }
    Ok(ExitCode::SUCCESS)
}

// A current-thread runtime is deliberate: see `bring_up`.
#[tokio::main]
async fn main() -> ExitCode {
    let cli = Cli::parse();
    let json = cli.json;
    match run(cli).await {
        Ok(code) => code,
        Err(e) => {
            if json {
                println!("{}", json!({ "error": e.to_string() }));
            } else {
                eprintln!("error: {e}");
            }
            ExitCode::FAILURE
        }
    }
}
