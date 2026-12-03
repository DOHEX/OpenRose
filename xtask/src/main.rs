//! Repository automation.
//!
//! ```text
//! cargo run -p xtask -- gen-registry   [--source <rose_reverse>]
//! cargo run -p xtask -- gen-validation [--source <rose_reverse>]
//! cargo run -p xtask -- android        [<nsh package flags>]
//! cargo run -p xtask -- check
//! ```
//!
//! `gen-registry` rewrites `crates/rose-registry/src/generated.rs` from the
//! research repository. `gen-validation` creates / extends
//! `fixtures/validation.toml` and never lowers a verification level.
//! `android` builds `rose-host` with Gradle, then the APK with `nsh package`.
//! `check` runs clippy and the tests of the workspace, `app/ext/openrose`
//! (also clippy for `aarch64-linux-android`) and the TSX app.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use rose_proto::{BatterySlot, Capability, EarType, Family, Gesture, NoiseMode, Side};
use serde_json::Value;
use sha2::{Digest, Sha256};

type Result<T, E = Box<dyn std::error::Error>> = std::result::Result<T, E>;

macro_rules! bail {
    ($($t:tt)*) => { return Err(format!($($t)*).into()) };
}

mod tasks;

const USAGE: &str = "usage: cargo run -p xtask -- <gen-registry|gen-validation> [--source <rose_reverse path>]
       cargo run -p xtask -- android [<nsh package flags>]
       cargo run -p xtask -- check";
const DEFAULT_SOURCE: &str = "/home/dohex/Projects/rose_reverse";

/// Inputs, relative to the research repository root.
const SRC_386: &str = "docs/supported-devices-3.8.6.json";
const SRC_380: &str = "docs/supported-devices.json";
const SRC_V2: &str = "analysis/v2_capabilities.json";

const VERSION_380: &str = "3.8.0";
const VERSION_386: &str = "3.8.6";

/// `Capability` in declaration order; generated lists follow this order.
const CAPABILITY_ORDER: [Capability; 26] = [
    Capability::Battery,
    Capability::Firmware,
    Capability::NoiseMode,
    Capability::AncLevel,
    Capability::TransparencyLevel,
    Capability::AncCycle,
    Capability::EqPreset,
    Capability::CustomEq,
    Capability::BassBoost,
    Capability::GameMode,
    Capability::Multipoint,
    Capability::AudioMode,
    Capability::TouchEnabled,
    Capability::TouchActions,
    Capability::EarDetection,
    Capability::PromptVolume,
    Capability::PromptLanguage,
    Capability::FindDevice,
    Capability::GainLevel,
    Capability::HearingProtection,
    Capability::HideSearch,
    Capability::SpatialAudio,
    Capability::EarAdaptive,
    Capability::TapControl,
    Capability::IndependentMic,
    Capability::TimeSync,
];

/// RS Common V2 default `getInfo` field list (rose_reverse
/// `docs/families/rs-common-v2.md` "设置命令", `getInfo` row). Magician is the
/// only 3.8.0-only V2 model; its 3.8.0 initialization sends exactly this query
/// (`docs/models/magician-protocol.md` "初始化"), because it has no per-model
/// 3.8.6 `FA` list.
const V2_DEFAULT_GET_INFO: [u8; 29] = [
    0x01, 0x07, 0x08, 0x09, 0x0c, 0x0d, 0x0e, 0x12, 0x2a, 0x2b, 0x2c, 0x2d, 0x2e, 0x2f, 0x31,
    0x32, 0x33, 0x36, 0x37, 0x38, 0x39, 0x3a, 0x3b, 0x3c, 0x3d, 0x3f, 0x45, 0x46, 0x49,
];

/// EARFREE_I5 capabilities whose state was read from a live device on
/// 2026-10-18 (rose_reverse `analysis/i5_live_validation_2026-10-18.json`,
/// `analysis/i5_live_read_2026-10-18.jsonl`). Evidence per capability, by
/// reply tag: `0101` battery, `0d01` firmware, `0602` noise mode, `0607` /
/// `0604` ANC / transparency level, `0605` ANC cycle, `0201` EQ, `0603` game
/// mode, `0801` audio mode + multipoint flag, `0401` touch actions, `0a01`
/// touch enable, `0c01` ear detection, `0e03` prompt volume. Find device has no
/// read query, so it stays `static`.
const I5_READ: [Capability; 14] = [
    Capability::Battery,
    Capability::Firmware,
    Capability::NoiseMode,
    Capability::AncLevel,
    Capability::TransparencyLevel,
    Capability::AncCycle,
    Capability::EqPreset,
    Capability::GameMode,
    Capability::Multipoint,
    Capability::AudioMode,
    Capability::TouchEnabled,
    Capability::TouchActions,
    Capability::EarDetection,
    Capability::PromptVolume,
];

/// Configurations whose RoseLink multipoint widget passes
/// `useAudioModeNotMulDeviceMode: true` (the constructor default is false):
/// multipoint is a value of the audio-mode byte, not a setting of its own.
/// The research JSON does not carry widget arguments, so this list is read
/// from the `DeviceMulDevicePanelItemWidgetModel` call in each Blutter config
/// (rose_reverse `analysis/3.8.6/blutter/asm/roselink/rose_bluetooth/config/`
/// and `analysis/blutter/…` for 3.8.0): `zt/earfree_i5`, `zt/earfree_i3`,
/// `rs_common/sportfree`, `rs_common/openlink` (3.8.6), `rs_common/openfun`
/// (3.8.0), `rs_common/openfree`, `f8/ceramics_x`, `f8/ceramics_x_7034`,
/// `f8/explorer`. Every other config builds the widget without the argument.
const AUDIO_MULTIPOINT_COUPLED: [&str; 9] = [
    "EARFREE_I5",
    "EARFREE_I3",
    "SPORTFREE",
    "OPENLINK",
    "OPENFUN",
    "OPENFREE",
    "CERAMICS_X",
    "CERAMICS_X_7034",
    "EXPLORER",
];

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("xtask: {e}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let command = args.next().ok_or(USAGE)?;
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().expect("xtask sits in the repository");
    match command.as_str() {
        "android" => return tasks::android(root, args.collect()),
        "check" => {
            if let Some(arg) = args.next() {
                bail!("unknown argument `{arg}`\n{USAGE}");
            }
            return tasks::check(root);
        }
        _ => {}
    }
    let mut source = PathBuf::from(DEFAULT_SOURCE);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--source" => source = args.next().ok_or("--source needs a path")?.into(),
            _ => bail!("unknown argument `{arg}`\n{USAGE}"),
        }
    }
    match command.as_str() {
        "gen-registry" => {
            let src = Source::load(&source)?;
            let models = build_models(&src)?;
            let path = root.join("crates/rose-registry/src/generated.rs");
            std::fs::write(&path, render_registry(&models, &src.hashes))?;
            println!("wrote {} models to {}", models.len(), path.display());
        }
        "gen-validation" => {
            let src = Source::load(&source)?;
            let models = build_models(&src)?;
            let path = root.join("fixtures/validation.toml");
            let existing = match std::fs::read_to_string(&path) {
                Ok(text) => Some(text),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
                Err(e) => return Err(e.into()),
            };
            let text = render_validation(&models, existing.as_deref())?;
            std::fs::create_dir_all(path.parent().expect("fixtures dir"))?;
            std::fs::write(&path, text)?;
            println!("wrote {}", path.display());
        }
        _ => bail!("unknown command `{command}`\n{USAGE}"),
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Sources

struct Source {
    j386: Value,
    j380: Value,
    v2caps: Value,
    /// `(relative path, SHA-256 hex)` of every input file.
    hashes: Vec<(&'static str, String)>,
}

impl Source {
    fn load(root: &Path) -> Result<Source> {
        let mut hashes = Vec::new();
        let mut read = |rel: &'static str| -> Result<Value> {
            let bytes = std::fs::read(root.join(rel))
                .map_err(|e| format!("cannot read {}: {e}", root.join(rel).display()))?;
            let digest = Sha256::digest(&bytes);
            let mut hex = String::with_capacity(64);
            for b in digest.iter() {
                write!(hex, "{b:02x}").unwrap();
            }
            hashes.push((rel, hex));
            Ok(serde_json::from_slice(&bytes).map_err(|e| format!("{rel}: {e}"))?)
        };
        let j386 = read(SRC_386)?;
        let j380 = read(SRC_380)?;
        let v2caps = read(SRC_V2)?;
        Ok(Source { j386, j380, v2caps, hashes })
    }
}

// ---------------------------------------------------------------------------
// Model

#[derive(Clone, PartialEq, Eq)]
struct Opt {
    name: String,
    value: u8,
}

#[derive(Clone)]
struct Thr {
    capability: Capability,
    value: Option<u8>,
    min_firmware: u32,
}

#[derive(Clone)]
struct Model {
    id: String,
    display_name: String,
    internal_name: String,
    family: Family,
    ear_type: EarType,
    prefixes: Vec<String>,
    spp_allowed: bool,
    spp_uuid: Option<String>,
    battery_slots: Vec<BatterySlot>,
    single_battery: bool,
    capabilities: Vec<Capability>,
    noise_modes: Vec<NoiseMode>,
    anc_levels: Vec<u8>,
    transparency_levels: Vec<u8>,
    prompt_volume_levels: Vec<u8>,
    eq_presets: Vec<Opt>,
    audio_modes: Vec<Opt>,
    audio_multipoint_coupled: bool,
    /// Every (key group, gesture) slot the model offers; `Side::Left` is the
    /// first key group, `Side::Right` the second.
    touch_slots: Vec<(Side, Gesture)>,
    touch_actions: Vec<Opt>,
    thresholds: Vec<Thr>,
    init_query_ids: Vec<u8>,
    seen_in: Vec<&'static str>,
    branch: Option<String>,
    bass_boost_levels: Vec<u8>,
}

#[derive(Default)]
struct Caps(Vec<Capability>);

impl Caps {
    fn add(&mut self, c: Capability) {
        if !self.0.contains(&c) {
            self.0.push(c);
        }
    }
    fn has(&self, c: Capability) -> bool {
        self.0.contains(&c)
    }
    fn into_sorted(mut self) -> Vec<Capability> {
        self.0.sort_by_key(|c| CAPABILITY_ORDER.iter().position(|o| o == c).expect("capability in order table"));
        self.0
    }
}

// ---------------------------------------------------------------------------
// JSON helpers

fn str_of<'a>(v: &'a Value, key: &str) -> Result<&'a str> {
    v.get(key).and_then(Value::as_str).ok_or_else(|| format!("missing string `{key}`").into())
}

fn opt_str<'a>(v: &'a Value, key: &str) -> Option<&'a str> {
    v.get(key).and_then(Value::as_str)
}

fn parse_num(s: &str) -> Result<u64> {
    let n = match s.strip_prefix("0x") {
        Some(h) => u64::from_str_radix(h, 16),
        None => s.parse(),
    };
    n.map_err(|e| format!("bad number `{s}`: {e}").into())
}

fn to_u8(n: u64, what: &str) -> Result<u8> {
    u8::try_from(n).map_err(|_| format!("{what}: {n} does not fit u8").into())
}

/// Flattens the nested lists of one option-list key, dropping exact duplicates
/// but keeping first-seen order. Strings only (`BatteryType`, `NoiseType`, …).
fn list_strings(option_lists: &Value, key: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for inner in option_lists.get(key).and_then(Value::as_array).into_iter().flatten() {
        for item in inner.as_array().into_iter().flatten() {
            if let Some(s) = item.as_str()
                && !out.iter().any(|o| o == s)
            {
                out.push(s.to_owned());
            }
        }
    }
    out
}

/// Same for `{name, value}` lists (`DeviceEQTypeModel`, `DeviceAudioType`,
/// `IntValueModel`).
fn list_options(option_lists: &Value, key: &str) -> Result<Vec<Opt>> {
    let mut out: Vec<Opt> = Vec::new();
    for inner in option_lists.get(key).and_then(Value::as_array).into_iter().flatten() {
        for item in inner.as_array().into_iter().flatten() {
            let name = str_of(item, "name")?.to_owned();
            let value = item
                .get("value")
                .and_then(Value::as_u64)
                .ok_or_else(|| format!("{key}/{name}: missing value"))?;
            let opt = Opt { name, value: to_u8(value, key)? };
            if !out.contains(&opt) {
                out.push(opt);
            }
        }
    }
    Ok(out)
}

/// `v2_capabilities.json` entry key for a registry id (`astro_x` is the only
/// key that is not the lower-cased enum name).
fn v2caps_key(id: &str) -> String {
    if id == "ASTROX" { "astro_x".to_owned() } else { id.to_ascii_lowercase() }
}

fn v2_present(entry: &Value, key: &str) -> bool {
    entry["capabilities"][key]["present"].as_bool().unwrap_or(false)
}

/// `fields["10"]` of every `NoiseType` row in a v2 entry.
fn v2_noise(entry: &Value) -> Vec<String> {
    entry["NoiseType"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|r| r["fields"]["10"].as_str().map(str::to_owned))
        .collect()
}

/// `DeviceAudioType` rows of a v2 entry: name in field `10`, value in field `8`.
fn v2_audio(entry: &Value) -> Result<Vec<Opt>> {
    let mut out = Vec::new();
    for r in entry["DeviceAudioType"].as_array().into_iter().flatten() {
        let name = str_of(&r["fields"], "10")?.to_owned();
        let value = to_u8(parse_num(str_of(&r["fields"], "8")?)?, "audio value")?;
        out.push(Opt { name, value });
    }
    Ok(out)
}

fn v2_battery(entry: &Value) -> Vec<String> {
    entry["battery_types"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|b| b.as_str().map(str::to_owned))
        .collect()
}

fn parse_noise(s: &str) -> Result<NoiseMode> {
    Ok(match s {
        "anc" => NoiseMode::Anc,
        "normal" => NoiseMode::Normal,
        "trans" => NoiseMode::Transparency,
        "wind" => NoiseMode::Wind,
        _ => bail!("unknown NoiseType `{s}`"),
    })
}

fn parse_battery(s: &str) -> Result<BatterySlot> {
    Ok(match s {
        "left" => BatterySlot::Left,
        "right" => BatterySlot::Right,
        "charge" => BatterySlot::Case,
        _ => bail!("unknown BatteryType `{s}`"),
    })
}

fn parse_gesture(s: &str) -> Result<Gesture> {
    Ok(match s {
        "one" => Gesture::Single,
        "two" => Gesture::Double,
        "three" => Gesture::Triple,
        "long" => Gesture::Long,
        _ => bail!("unknown TouchCtlType `{s}`"),
    })
}

fn opt(name: &str, value: u8) -> Opt {
    Opt { name: name.to_owned(), value }
}

// ---------------------------------------------------------------------------
// Per-model data that the JSON catalogs do not carry. Each table names its
// source in rose_reverse.

/// Gaps in the 3.8.6 JSON `option_lists`, filled from the model docs. V2 models
/// with an entry in `v2_capabilities.json` are filled from it instead (see
/// callers); this only covers models without such an entry or with a doc
/// override.
fn battery_fallback(id: &str, v2: Option<&Value>) -> Option<Vec<String>> {
    let manual: Option<&[&str]> = match id {
        // docs/families/f8.md "控件与命令" (DisplayBar row): AGATE, AGATE X and
        // CERAMICS have left/right slots only; analysis/legacy_capabilities.md.
        "AGATE" | "AGATE_X" => Some(&["left", "right"]),
        // docs/models/sportfeel-8912f-protocol.md "电量": left, right and case.
        "SPORTFEEL_8912F" => Some(&["left", "right", "charge"]),
        _ => None,
    };
    match manual {
        Some(m) => Some(m.iter().map(|s| (*s).to_owned()).collect()),
        None => v2.map(v2_battery).filter(|b| !b.is_empty()),
    }
}

fn noise_fallback(id: &str, v2: Option<&Value>) -> Option<Vec<String>> {
    match id {
        // docs/families/rs-common-v2.md "控件与命令" (OnlyNoiseBar row) and
        // analysis/v2_capabilities.md: Coral has an ANC on/off switch only
        // (setNoiseModeAnc / setNoiseModeNormal), JSON NoiseType is empty.
        "CORAL" => Some(vec!["anc".to_owned(), "normal".to_owned()]),
        _ => v2.map(v2_noise).filter(|n| !n.is_empty()),
    }
}

fn audio_fallback(id: &str, v2: Option<&Value>) -> Result<Option<Vec<Opt>>> {
    Ok(match id {
        // docs/models/openfree-protocol.md "设置命令" audio row + receive table
        // (wire 4 -> app 7): AAC/SBC, LC3 and multi-device on every branch,
        // LDAC on 0b0a0a0b / 0b0a0a0d, LHDC on 0b0a0a0c / 0b0a0a0d. The
        // registry keeps the union; per-prefix variation is not expressible.
        "OPENFREE" => Some(vec![
            opt("aacSbc", 0),
            opt("ldac", 1),
            opt("lhdc", 2),
            opt("lc3", 3),
            opt("mulDevice", 7),
        ]),
        // docs/models/sportfeel-8912f-protocol.md audio row: AAC/SBC=0, LDAC=1.
        "SPORTFEEL_8912F" => Some(vec![opt("aacSbc", 0), opt("ldac", 1)]),
        _ => match v2 {
            Some(e) => Some(v2_audio(e)?).filter(|a| !a.is_empty()),
            None => None,
        },
    })
}

/// docs/models/earfree-i3-protocol.md (below the settings table): i3 offers six
/// touch actions; the JSON `IntValueModel` list is empty for it. Order follows
/// the i5 list (ZT action codes, docs/families/zt.md "触摸绑定").
fn touch_actions_fallback(id: &str) -> Option<Vec<Opt>> {
    match id {
        "EARFREE_I3" => Some(vec![
            opt("touch-none", 6),
            opt("touch-down-volume", 1),
            opt("touch-up-volume", 0),
            opt("touch-play-pause", 5),
            opt("touch-pre-music", 2),
            opt("touch-next-music", 3),
        ]),
        _ => None,
    }
}

/// ANC / transparency UI levels `(anc, transparency)`.
///
/// * F8 EXPLORER: `docs/models/explorer-protocol.md` (UI 1/3/5). CERAMICS-X and
///   its 7034 variant have no level control (`docs/families/f8.md`).
/// * ZT i5 and HeadFeel: UI 1/3/5 (`earfeel-i5-protocol.md`,
///   `headfeel-protocol.md`); i3 has no level control
///   (`analysis/legacy_capabilities.md` §6 flags).
/// * RS Common Cambrian / Cambrian S: transparency only, levels 1..3
///   (`cambrian-protocol.md`, `cambrian-s-protocol.md`). Others: none.
/// * RS Common V2: `noise_levels` in `v2_capabilities.json`; 3 allowed → UI
///   1/3/5 (low/mid/high, e.g. `earfeel-i7-protocol.md`), 2 allowed → 1/5
///   (`ceramics-u-protocol.md`). Models without that data (the four 3.8.6
///   additions) have the level controls switched off
///   (`earfeel-ie2-protocol.md`, `earfeel-ie-neo-protocol.md`).
fn noise_levels(id: &str, family: Family, v2: Option<&Value>) -> Result<(Vec<u8>, Vec<u8>)> {
    let tri = vec![1, 3, 5];
    Ok(match id {
        "EXPLORER" | "EARFREE_I5" | "HEADFREE" => (tri.clone(), tri),
        "CAMBRIAN" | "CAMBRIAN_S" => (vec![], vec![1, 2, 3]),
        _ if family == Family::RsCommonV2 => match v2.map(|e| &e["noise_levels"]) {
            Some(nl) if nl.is_object() => (
                levels_from_allowed(nl["anc_ui"].as_bool(), nl["anc_allowed"].as_u64(), id)?,
                levels_from_allowed(nl["trans_ui"].as_bool(), nl["trans_allowed"].as_u64(), id)?,
            ),
            _ => (vec![], vec![]),
        },
        _ => (vec![], vec![]),
    })
}

fn levels_from_allowed(ui: Option<bool>, allowed: Option<u64>, id: &str) -> Result<Vec<u8>> {
    if ui != Some(true) {
        return Ok(vec![]);
    }
    Ok(match allowed {
        Some(3) => vec![1, 3, 5],
        Some(2) => vec![1, 5],
        other => bail!("{id}: unsupported noise level count {other:?}"),
    })
}

/// Models whose prompt-volume control offers a "0" (off) option. Per-model docs
/// (`docs/models/*-protocol.md`, prompt-volume row): listed with 0..5 either
/// unconditionally or behind a firmware threshold (see [`thresholds`]). All
/// other models offer 1..5.
fn prompt_has_off(id: &str) -> bool {
    matches!(
        id,
        "EARFEEL_I7"
            | "CERAMICS_MK2"
            | "CERAMICS_MK2_8912F"
            | "CERAMICS_MK2_5736"
            | "CERAMICS_U"
            | "CERAMICS_U_HSC_2710"
            | "FIRST_ANGEL"
            | "OPENFEEL_L"
            | "OPENFEEL_MK2"
            | "SPEAKFEEL2"
            | "SPORTFEEL_8912F"
            | "BUDSFEEL_AE_NEO"
            | "EARFEEL_IE_NEO"
    )
}

/// Firmware thresholds (Smi already decoded). Sources: per-model docs, "固件门槛"
/// column; 3.8.6 changes from `docs/3.8.6-model-delta.md` (CERAMICS-MK2 8912F /
/// 5736 and CERAMICS-U HSC-2710 carry no threshold).
fn thresholds(id: &str, eq: &[Opt]) -> Result<Vec<Thr>> {
    let thr = |capability, value, min_firmware| Thr { capability, value, min_firmware };
    Ok(match id {
        "ASTROX" => vec![
            thr(Capability::GainLevel, None, 152),
            thr(Capability::HearingProtection, None, 152),
        ],
        "CERAMICS_MK2" => vec![
            thr(Capability::CustomEq, None, 154),
            thr(Capability::PromptVolume, Some(0), 153),
        ],
        "CERAMICS_U" => vec![
            thr(Capability::CustomEq, None, 33),
            thr(Capability::GainLevel, None, 33),
            thr(Capability::PromptVolume, Some(0), 33),
        ],
        "EARFEEL_I7" => {
            let eap = eq
                .iter()
                .find(|o| o.name == "eq_custom_EAP_i7")
                .ok_or("EARFEEL_I7: EAP preset missing from EQ list")?
                .value;
            vec![
                thr(Capability::EqPreset, Some(eap), 152),
                thr(Capability::GainLevel, None, 213),
                thr(Capability::HearingProtection, None, 213),
                thr(Capability::PromptVolume, Some(0), 304),
            ]
        }
        "FIRST_ANGEL" => vec![thr(Capability::PromptVolume, Some(0), 510)],
        "HEADFREE" => vec![
            thr(Capability::CustomEq, None, 130),
            thr(Capability::GainLevel, None, 130),
        ],
        _ => vec![],
    })
}

/// Custom EQ curve (RoseLink `hasCustom`). V2 models in
/// `v2_capabilities.json`: any `custom_eq` text other than "无显式启用" (the 3.8.6
/// 5736 branch keeps `hasCustom=true`, `3.8.6-model-delta.md`). Not in that
/// file: HeadFeel (`docs/families/zt.md`, `headfeel-protocol.md`) and the
/// 3.8.6 additions BudsFeel AE Neo / EarFeel iE Neo / iE2 (their models docs list
/// `setEqCustom`); SportFeel 8912F has none.
fn has_custom_eq(id: &str, v2: Option<&Value>) -> bool {
    match id {
        "HEADFREE" | "BUDSFEEL_AE_NEO" | "EARFEEL_IE_NEO" | "EARFEEL_IE2" => true,
        _ => v2
            .and_then(|e| e["custom_eq"].as_str())
            .is_some_and(|t| t != "无显式启用"),
    }
}

/// Bass-boost UI levels (1-based), by the per-model docs: BudsFeel MK2 5
/// (`budsfeel-mk2-protocol.md`), Coral 3 (`coral-protocol.md`), SpeakFeel2 2
/// (`speakfeel2-protocol.md`), OpenFeel MK2 3 (`openfeel-mk2-protocol.md`: the
/// "loudness boost" EQ preset sends `2A 05 level`, levels 1..3). Only these
/// models have a bass-boost control.
fn bass_levels(id: &str) -> Vec<u8> {
    let n: u8 = match id {
        "BUDSFEEL_MK2" => 5,
        "CORAL" | "OPENFEEL_MK2" => 3,
        "SPEAKFEEL2" => 2,
        _ => 0,
    };
    (1..=n).collect()
}

/// Touch slots: every key group (left = first, right = second) × the model's
/// `TouchCtlType` list, except HeadFeel, whose power key (first group) offers
/// single/double/triple but whose ANC key (second group) only double/triple
/// (`docs/models/headfeel-protocol.md`: `setRightTouchTwo` / `Three` only).
/// Swift 2's "function −/+" and Cambrian's "volume −/+" groups are plain
/// left/right slots (`swift2-protocol.md`, `cambrian-s-protocol.md`).
fn touch_slots(id: &str, gestures: &[Gesture]) -> Vec<(Side, Gesture)> {
    let mut out = Vec::new();
    for side in [Side::Left, Side::Right] {
        for g in gestures {
            if id == "HEADFREE" && side == Side::Right && *g == Gesture::Single {
                continue;
            }
            out.push((side, *g));
        }
    }
    out
}

fn options_of(list: &Value) -> Result<Vec<Opt>> {
    let mut out = Vec::new();
    for item in list.as_array().ok_or("option list is not an array")? {
        let value = item["value"].as_u64().ok_or("option without value")?;
        out.push(Opt { name: str_of(item, "name")?.to_owned(), value: to_u8(value, "option")? });
    }
    Ok(out)
}

/// Splits a configuration into one model per prefix branch where RoseLink
/// varies options by advertised prefix (`ModelSpec::branch`):
///
/// * OPENFREE (`docs/models/openfree-protocol.md`): LDAC on `0b0a0a0b` /
///   `0b0a0a0d`, LHDC on `0b0a0a0c` / `0b0a0a0d`; the "none" touch action only
///   on `0b0a0a0d` (the JSON carries both touch action lists, full first).
/// * OPENFUN (`docs/models/openfun-protocol.md`): the touch master switch is
///   rendered only for `0b0a0a10`.
fn branch_variants(base: Model, ol: &Value) -> Result<Vec<Model>> {
    let expect = |prefixes: &[&str]| -> Result<()> {
        if base.prefixes == prefixes {
            Ok(())
        } else {
            Err(format!("{}: prefixes {:?} differ from the documented branches", base.id, base.prefixes).into())
        }
    };
    let split = |p: &String| {
        let mut m = base.clone();
        m.prefixes = vec![p.clone()];
        m.branch = Some(p.clone());
        m
    };
    Ok(match base.id.as_str() {
        "OPENFREE" => {
            expect(&["0b0a0a0b", "0b0a0a0c", "0b0a0a0d"])?;
            let full = options_of(&ol["IntValueModel"][0])?;
            let no_none = options_of(&ol["IntValueModel"][1])?;
            base.prefixes
                .iter()
                .map(|p| {
                    let mut m = split(p);
                    let ldac = matches!(p.as_str(), "0b0a0a0b" | "0b0a0a0d");
                    let lhdc = matches!(p.as_str(), "0b0a0a0c" | "0b0a0a0d");
                    m.audio_modes.retain(|a| match a.name.as_str() {
                        "ldac" => ldac,
                        "lhdc" => lhdc,
                        _ => true,
                    });
                    m.touch_actions = if p == "0b0a0a0d" { full.clone() } else { no_none.clone() };
                    m
                })
                .collect()
        }
        "OPENFUN" => {
            expect(&["0b0a0a0e", "0b0a0a10"])?;
            base.prefixes
                .iter()
                .map(|p| {
                    let mut m = split(p);
                    if p != "0b0a0a10" {
                        m.capabilities.retain(|c| *c != Capability::TouchEnabled);
                    }
                    m
                })
                .collect()
        }
        _ => vec![base],
    })
}

// ---------------------------------------------------------------------------
// Widget table (docs/families/*.md "控件与命令")

/// Maps one widget class to capabilities (None = structural / out of scope:
/// option panel, display bar handled separately, OTA, Starburst, "more" entry,
/// personalization, Windows APO, group panel).
fn widget_caps(widget: &str) -> &'static [Capability] {
    match widget {
        "DeviceDetectionSwitchPanelItemWidgetModel" => &[Capability::EarDetection],
        "DeviceDingLevelPanelItemWidgetModel" => &[Capability::PromptVolume],
        "DeviceEqPanelItemWidgetModel" => &[Capability::EqPreset],
        "DeviceGamePanelItemWidgetModel" => &[Capability::GameMode],
        "DeviceMulDevicePanelItemWidgetModel" => &[Capability::Multipoint],
        "DeviceAudioPanelItemWidgetModel" => &[Capability::AudioMode],
        "DeviceAncLinePanelItemWidgetModel" => &[Capability::AncCycle],
        "DeviceSpatialSwitchPanelItemWidgetModel" | "RDeviceSpatialAudioBarWidgetModel" => {
            &[Capability::SpatialAudio]
        }
        "DeviceEarAdaptivePanelItemWidgetModel" => &[Capability::EarAdaptive],
        "DeviceIndependentMicModePanelItemWidgetModel" => &[Capability::IndependentMic],
        "RDeviceComponentNoiseBarWidgetModel" | "RDeviceComponentOnlyNoiseBarWidgetModel" => {
            &[Capability::NoiseMode]
        }
        "RDeviceEqBassPlusItemWidgetModel" => &[Capability::BassBoost],
        "RDeviceFindItemWidgetModel" => &[Capability::FindDevice],
        "RDeviceGainLevelItemWidgetModel" => &[Capability::GainLevel],
        "RDeviceHearingProtectionItemWidgetModel" => &[Capability::HearingProtection],
        "RDeviceHideSearchItemWidgetModel" => &[Capability::HideSearch],
        "RDeviceLangItemWidgetModel" => &[Capability::PromptLanguage],
        "RDeviceTapControlItemWidgetModel" => &[Capability::TapControl],
        "RDeviceTouchSettingItemWidgetModel" => &[Capability::TouchEnabled, Capability::TouchActions],
        _ => &[],
    }
}

/// Extra noise modes a widget adds on top of the `NoiseType` list.
fn widget_noise_mode(widget: &str) -> Option<NoiseMode> {
    match widget {
        "DeviceAutoNoiseAncPanelItemWidgetModel" => Some(NoiseMode::AutoAnc),
        "DeviceAutoNoiseAncDynamicPanelItemWidgetModel" => Some(NoiseMode::DynamicAnc),
        "DeviceLimitNoiseAncPanelItemWidgetModel" => Some(NoiseMode::DeepAnc),
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// Building

fn build_models(src: &Source) -> Result<Vec<Model>> {
    let v2: BTreeMap<&str, &Value> = src
        .v2caps
        .as_array()
        .ok_or("v2_capabilities.json: expected an array")?
        .iter()
        .map(|e| Ok((str_of(e, "key")?, e)))
        .collect::<Result<_>>()?;
    let names_380: BTreeSet<&str> = src.j380["models"]
        .as_array()
        .ok_or("supported-devices.json: models missing")?
        .iter()
        .filter_map(|m| opt_str(m, "enum_name"))
        .collect();

    let mut out = Vec::new();
    for m in src.j386["models"].as_array().ok_or("3.8.6 json: models missing")? {
        // Excludes UNKNOWN, RS_COMMON, RS_COMMON_V2 (kind generic), AURAMIC
        // (microphone) and RZ_200GT (usb_audio).
        if opt_str(m, "kind") != Some("earphone") {
            continue;
        }
        let id = str_of(m, "enum")?;
        let entry = v2.get(v2caps_key(id).as_str()).copied();
        out.extend(from_386(m, entry, names_380.contains(id))?);
    }

    let magician = src.j380["models"]
        .as_array()
        .and_then(|a| a.iter().find(|m| opt_str(m, "enum_name") == Some("MAGICIAN")))
        .ok_or("supported-devices.json: MAGICIAN missing")?;
    out.push(magician_model(magician, v2.get("magician").copied())?);

    let count = |f: Family| {
        out.iter().filter(|m| m.family == f).map(|m| m.id.as_str()).collect::<BTreeSet<_>>().len()
    };
    let counts = (count(Family::F8), count(Family::Zt), count(Family::RsCommon), count(Family::RsCommonV2));
    if counts != (6, 3, 8, 32) {
        bail!("unexpected family counts (F8, ZT, RS Common, V2) = {counts:?}, expected (6, 3, 8, 32)");
    }
    let mut seen = BTreeSet::new();
    for m in &out {
        if !seen.insert((m.id.as_str(), m.branch.as_deref())) {
            bail!("duplicate model {} / {:?}", m.id, m.branch);
        }
        check(m)?;
    }
    for id in AUDIO_MULTIPOINT_COUPLED {
        if !out.iter().any(|m| m.id == id) {
            bail!("AUDIO_MULTIPOINT_COUPLED names {id}, which the registry does not build");
        }
    }
    Ok(out)
}

fn from_386(m: &Value, v2: Option<&Value>, in_380: bool) -> Result<Vec<Model>> {
    let id = str_of(m, "enum")?.to_owned();
    let family = match str_of(m, "protocol_family")? {
        "f8" => Family::F8,
        "zt" => Family::Zt,
        "rs_common" => Family::RsCommon,
        "rs_common_v2" => Family::RsCommonV2,
        other => bail!("{id}: unknown protocol family {other}"),
    };
    let ear_type = match str_of(m, "app_type")? {
        "tws" => EarType::Tws,
        "head" => EarType::Head,
        other => bail!("{id}: unknown app_type {other}"),
    };
    let widgets: Vec<&str> = m["widgets"]
        .as_array()
        .ok_or_else(|| format!("{id}: widgets missing"))?
        .iter()
        .filter_map(Value::as_str)
        .collect();
    let has = |w: &str| widgets.contains(&w);
    let ol = &m["option_lists"];

    let mut caps = Caps::default();
    for w in &widgets {
        for c in widget_caps(w) {
            caps.add(*c);
        }
    }
    if !has("RDeviceComponentDisplayBarWidgetModel") {
        bail!("{id}: no battery display widget");
    }
    caps.add(Capability::Battery);
    // Every family queries firmware at init (F8 `getVersion`, ZT `0d01`, RS
    // Common / V2 `0D` in `getInfo`) except ZT i3: "没有 getVersion"
    // (docs/models/earfree-i3-protocol.md "初始化").
    if id != "EARFREE_I3" {
        caps.add(Capability::Firmware);
    }

    // Battery slots.
    let mut battery = list_strings(ol, "BatteryType");
    if battery.is_empty() {
        battery = battery_fallback(&id, v2).ok_or_else(|| format!("{id}: no battery slot data"))?;
    }
    let battery_slots: Vec<BatterySlot> =
        battery.iter().map(|b| parse_battery(b)).collect::<Result<_>>()?;

    // Noise modes.
    let mut noise_names = list_strings(ol, "NoiseType");
    if caps.has(Capability::NoiseMode) && noise_names.is_empty() {
        noise_names = noise_fallback(&id, v2).ok_or_else(|| format!("{id}: no noise mode data"))?;
    }
    let mut noise_modes: Vec<NoiseMode> =
        noise_names.iter().map(|n| parse_noise(n)).collect::<Result<_>>()?;
    for w in &widgets {
        if let Some(mode) = widget_noise_mode(w) {
            if !caps.has(Capability::NoiseMode) {
                bail!("{id}: {w} without a noise bar");
            }
            noise_modes.push(mode);
        }
    }
    let (anc_levels, transparency_levels) = noise_levels(&id, family, v2)?;
    if !anc_levels.is_empty() {
        caps.add(Capability::AncLevel);
    }
    if !transparency_levels.is_empty() {
        caps.add(Capability::TransparencyLevel);
    }

    // EQ.
    let eq_presets = if caps.has(Capability::EqPreset) {
        list_options(ol, "DeviceEQTypeModel")?
    } else {
        vec![]
    };
    if has_custom_eq(&id, v2) {
        if !caps.has(Capability::EqPreset) {
            bail!("{id}: custom EQ without an EQ panel");
        }
        caps.add(Capability::CustomEq);
    }

    // Audio modes.
    let audio_modes = if caps.has(Capability::AudioMode) {
        let mut a = list_options(ol, "DeviceAudioType")?;
        if a.is_empty() {
            a = audio_fallback(&id, v2)?.ok_or_else(|| format!("{id}: no audio mode data"))?;
        }
        a
    } else {
        vec![]
    };

    // Touch.
    let (touch_slots, touch_actions) = if caps.has(Capability::TouchActions) {
        let gestures: Vec<Gesture> = list_strings(ol, "TouchCtlType")
            .iter()
            .map(|g| parse_gesture(g))
            .collect::<Result<_>>()?;
        let mut actions = list_options(ol, "IntValueModel")?;
        if actions.is_empty() {
            actions = touch_actions_fallback(&id).ok_or_else(|| format!("{id}: no touch action data"))?;
        }
        (touch_slots(&id, &gestures), actions)
    } else {
        (vec![], vec![])
    };

    let init_query_ids = if family == Family::RsCommonV2 {
        let ids: Vec<u8> = m["get_info_query_ids"]
            .as_array()
            .ok_or_else(|| format!("{id}: V2 model without get_info_query_ids"))?
            .iter()
            .map(|s| {
                let s = s.as_str().ok_or("query id is not a string")?;
                to_u8(u64::from_str_radix(s, 16).map_err(|e| format!("query id `{s}`: {e}"))?, "query id")
            })
            .collect::<Result<_>>()?;
        // The touch master switch is hidden (and its `07` query removed from the
        // handshake) when the model does not expose it
        // (docs/3.8.6-model-delta.md "RS Common V2 的实际握手查询").
        if caps.has(Capability::TouchEnabled) && !ids.contains(&0x07) {
            caps.0.retain(|c| *c != Capability::TouchEnabled);
        }
        ids
    } else {
        vec![]
    };

    let prompt_volume_levels = if caps.has(Capability::PromptVolume) {
        let from = if prompt_has_off(&id) { 0 } else { 1 };
        (from..=5).collect()
    } else {
        vec![]
    };
    let bass_boost_levels = bass_levels(&id);
    if !bass_boost_levels.is_empty() {
        caps.add(Capability::BassBoost);
    }
    // The device expects host time after `getInfo` (docs/3.8.6-model-delta.md:
    // "Astro X 的初始化会在 getInfo 后发送时间").
    if id == "ASTROX" {
        caps.add(Capability::TimeSync);
    }
    let thresholds = thresholds(&id, &eq_presets)?;

    let mut seen_in = Vec::new();
    if in_380 {
        seen_in.push(VERSION_380);
    }
    seen_in.push(VERSION_386);

    let base = Model {
        branch: None,
        bass_boost_levels,
        display_name: str_of(m, "display_name")?.to_owned(),
        internal_name: str_of(m, "internal_name")?.to_owned(),
        prefixes: prefixes(m, "prefixes")?,
        spp_allowed: str_of(m, "spp_allowed")? == "true",
        spp_uuid: opt_str(m, "spp_control_uuid").map(str::to_owned),
        single_battery: battery_slots == [BatterySlot::Case],
        battery_slots,
        capabilities: caps.into_sorted(),
        noise_modes,
        anc_levels,
        transparency_levels,
        prompt_volume_levels,
        eq_presets,
        audio_modes,
        audio_multipoint_coupled: AUDIO_MULTIPOINT_COUPLED.contains(&id.as_str()),
        touch_slots,
        touch_actions,
        thresholds,
        init_query_ids,
        seen_in,
        family,
        ear_type,
        id,
    };
    branch_variants(base, ol)
}

fn prefixes(m: &Value, key: &str) -> Result<Vec<String>> {
    m[key]
        .as_array()
        .ok_or_else(|| format!("{key} missing"))?
        .iter()
        .map(|p| Ok(p.as_str().ok_or("prefix is not a string")?.to_ascii_lowercase()))
        .collect()
}

/// MAGICIAN exists only in the 3.8.0 data (removed in 3.8.6; OpenRose keeps it).
/// Fields come from `supported-devices.json` plus its `v2_capabilities.json`
/// entry.
fn magician_model(m: &Value, v2: Option<&Value>) -> Result<Model> {
    let id = "MAGICIAN";
    let e = v2.ok_or("v2_capabilities.json: magician entry missing")?;
    let mut caps = Caps::default();
    caps.add(Capability::Battery);
    caps.add(Capability::Firmware);
    // `v2_capabilities.json` capability key -> registry capability.
    let table: [(&str, Capability); 15] = [
        ("low_latency", Capability::GameMode),
        ("multipoint", Capability::Multipoint),
        ("ding", Capability::PromptVolume),
        ("wear", Capability::EarDetection),
        ("find", Capability::FindDevice),
        ("eq", Capability::EqPreset),
        ("bass", Capability::BassBoost),
        ("gain", Capability::GainLevel),
        ("hearing", Capability::HearingProtection),
        ("spatial", Capability::SpatialAudio),
        ("ear_adaptive", Capability::EarAdaptive),
        ("tap_control", Capability::TapControl),
        ("independent_mic", Capability::IndependentMic),
        ("lang", Capability::PromptLanguage),
        ("cycle_anc", Capability::AncCycle),
    ];
    for (key, cap) in table {
        if v2_present(e, key) {
            caps.add(cap);
        }
    }
    for key in ["anc", "only_anc", "touch", "auto_anc", "dynamic_anc", "deep_anc", "record"] {
        if v2_present(e, key) {
            bail!("MAGICIAN: unexpected `{key}` capability; extend magician_model");
        }
    }
    let audio_modes = v2_audio(e)?;
    if !audio_modes.is_empty() {
        caps.add(Capability::AudioMode);
    }
    let battery: Vec<BatterySlot> =
        v2_battery(e).iter().map(|b| parse_battery(b)).collect::<Result<_>>()?;
    let prompt_volume_levels = if caps.has(Capability::PromptVolume) { (1..=5).collect() } else { vec![] };
    Ok(Model {
        id: id.to_owned(),
        branch: None,
        bass_boost_levels: vec![],
        display_name: str_of(m, "display_name")?.to_owned(),
        internal_name: str_of(m, "ear_object_name")?.to_owned(),
        family: Family::RsCommonV2,
        ear_type: match str_of(m, "ear_type")? {
            "tws" => EarType::Tws,
            "head" => EarType::Head,
            other => bail!("MAGICIAN: unknown ear_type {other}"),
        },
        prefixes: prefixes(m, "device_identifiers")?,
        spp_allowed: str_of(m, "spp_support")? == "true",
        spp_uuid: opt_str(m, "spp_uuid").map(str::to_owned),
        single_battery: battery == [BatterySlot::Case],
        battery_slots: battery,
        capabilities: caps.into_sorted(),
        noise_modes: vec![],
        anc_levels: vec![],
        transparency_levels: vec![],
        prompt_volume_levels,
        eq_presets: vec![],
        audio_modes,
        audio_multipoint_coupled: false,
        touch_slots: vec![],
        touch_actions: vec![],
        thresholds: vec![],
        init_query_ids: V2_DEFAULT_GET_INFO.to_vec(),
        seen_in: vec![VERSION_380],
    })
}

/// Internal consistency of one built model; the registry tests repeat these
/// checks on the committed output.
fn check(m: &Model) -> Result<()> {
    let id = &m.id;
    let has = |c: Capability| m.capabilities.contains(&c);
    let need = |ok: bool, what: &str| -> Result<()> {
        if ok { Ok(()) } else { Err(format!("{id}: {what}").into()) }
    };
    need(m.prefixes.iter().all(|p| matches!(p.len(), 6 | 8 | 12)), "prefix length not 6/8/12")?;
    need(has(Capability::NoiseMode) == !m.noise_modes.is_empty(), "NoiseMode vs noise_modes")?;
    need(has(Capability::AncLevel) == !m.anc_levels.is_empty(), "AncLevel vs anc_levels")?;
    need(
        has(Capability::TransparencyLevel) == !m.transparency_levels.is_empty(),
        "TransparencyLevel vs transparency_levels",
    )?;
    need(has(Capability::EqPreset) == !m.eq_presets.is_empty(), "EqPreset vs eq_presets")?;
    need(!m.audio_multipoint_coupled || has(Capability::Multipoint), "coupled without Multipoint")?;
    need(has(Capability::AudioMode) == !m.audio_modes.is_empty(), "AudioMode vs audio_modes")?;
    need(
        has(Capability::TouchActions) == (!m.touch_actions.is_empty() && !m.touch_slots.is_empty()),
        "TouchActions vs touch lists",
    )?;
    need(has(Capability::BassBoost) == !m.bass_boost_levels.is_empty(), "BassBoost vs bass_boost_levels")?;
    need(has(Capability::PromptVolume) == !m.prompt_volume_levels.is_empty(), "PromptVolume vs levels")?;
    need(!m.battery_slots.is_empty(), "no battery slots")?;
    for t in &m.thresholds {
        need(has(t.capability), "threshold on a capability the model lacks")?;
    }
    need(
        (m.family == Family::RsCommonV2) == !m.init_query_ids.is_empty(),
        "init_query_ids must be set exactly for V2",
    )?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Rendering generated.rs

fn render_registry(models: &[Model], hashes: &[(&str, String)]) -> String {
    let mut o = String::new();
    o.push_str("// @generated by `cargo run -p xtask -- gen-registry`; do not edit.\n");
    o.push_str("//\n");
    o.push_str("// Source files (SHA-256) from the rose_reverse research repository:\n");
    for (path, hash) in hashes {
        writeln!(o, "//   {hash}  {path}").unwrap();
    }
    o.push('\n');
    o.push_str("use rose_proto::{\n");
    o.push_str("    BatterySlot, Capability, EarType, Family, Gesture, ModelSpec, NoiseMode, OptionValue, Side,\n");
    o.push_str("    Threshold, TouchSlot,\n");
    o.push_str("};\n\n");
    o.push_str("const fn left(gesture: Gesture) -> TouchSlot {\n");
    o.push_str("    TouchSlot { side: Side::Left, gesture }\n}\n\n");
    o.push_str("const fn right(gesture: Gesture) -> TouchSlot {\n");
    o.push_str("    TouchSlot { side: Side::Right, gesture }\n}\n\n");
    o.push_str("pub static MODELS: &[ModelSpec] = &[\n");
    for m in models {
        render_model(&mut o, m);
    }
    o.push_str("];\n");
    o
}

fn lit(s: &str) -> String {
    format!("{s:?}")
}

fn opt_lit(s: &Option<String>) -> String {
    match s {
        Some(s) => format!("Some({})", lit(s)),
        None => "None".to_owned(),
    }
}

fn opts(list: &[Opt]) -> Vec<String> {
    list.iter().map(|o| format!("OptionValue {{ name: {}, value: {} }}", lit(&o.name), o.value)).collect()
}

fn field(o: &mut String, name: &str, items: Vec<String>) {
    const IND: &str = "        ";
    const WIDTH: usize = 96;
    if items.is_empty() {
        writeln!(o, "{IND}{name}: &[],").unwrap();
        return;
    }
    let one_line = format!("{IND}{name}: &[{}],", items.join(", "));
    if one_line.len() <= WIDTH {
        writeln!(o, "{one_line}").unwrap();
        return;
    }
    writeln!(o, "{IND}{name}: &[").unwrap();
    if items.iter().all(|i| i.len() <= 40) {
        // Short items (query ids, touch slots): pack greedily.
        let mut line = String::new();
        for i in &items {
            if !line.is_empty() && IND.len() + 4 + line.len() + 1 + i.len() + 1 > WIDTH {
                writeln!(o, "{IND}    {line}").unwrap();
                line.clear();
            }
            if !line.is_empty() {
                line.push(' ');
            }
            line.push_str(i);
            line.push(',');
        }
        writeln!(o, "{IND}    {line}").unwrap();
    } else {
        for i in items {
            writeln!(o, "{IND}    {i},").unwrap();
        }
    }
    writeln!(o, "{IND}],").unwrap();
}

fn render_model(o: &mut String, m: &Model) {
    o.push_str("    ModelSpec {\n");
    writeln!(o, "        id: {},", lit(&m.id)).unwrap();
    writeln!(o, "        branch: {},", opt_lit(&m.branch)).unwrap();
    writeln!(o, "        display_name: {},", lit(&m.display_name)).unwrap();
    writeln!(o, "        internal_name: {},", lit(&m.internal_name)).unwrap();
    writeln!(o, "        family: Family::{:?},", m.family).unwrap();
    writeln!(o, "        ear_type: EarType::{:?},", m.ear_type).unwrap();
    field(o, "prefixes", m.prefixes.iter().map(|p| lit(p)).collect());
    writeln!(o, "        spp_allowed: {},", m.spp_allowed).unwrap();
    writeln!(o, "        spp_uuid: {},", opt_lit(&m.spp_uuid)).unwrap();
    field(o, "battery_slots", m.battery_slots.iter().map(|b| format!("BatterySlot::{b:?}")).collect());
    writeln!(o, "        single_battery: {},", m.single_battery).unwrap();
    field(o, "capabilities", m.capabilities.iter().map(|c| format!("Capability::{c:?}")).collect());
    field(o, "noise_modes", m.noise_modes.iter().map(|n| format!("NoiseMode::{n:?}")).collect());
    field(o, "anc_levels", m.anc_levels.iter().map(u8::to_string).collect());
    field(o, "transparency_levels", m.transparency_levels.iter().map(u8::to_string).collect());
    field(o, "prompt_volume_levels", m.prompt_volume_levels.iter().map(u8::to_string).collect());
    field(o, "bass_boost_levels", m.bass_boost_levels.iter().map(u8::to_string).collect());
    field(o, "eq_presets", opts(&m.eq_presets));
    field(o, "audio_modes", opts(&m.audio_modes));
    writeln!(o, "        audio_multipoint_coupled: {},", m.audio_multipoint_coupled).unwrap();
    field(
        o,
        "touch_slots",
        m.touch_slots
            .iter()
            .map(|(side, g)| {
                let ctor = if *side == Side::Left { "left" } else { "right" };
                format!("{ctor}(Gesture::{g:?})")
            })
            .collect(),
    );
    field(o, "touch_actions", opts(&m.touch_actions));
    field(
        o,
        "thresholds",
        m.thresholds
            .iter()
            .map(|t| {
                let value = t.value.map_or("None".to_owned(), |v| format!("Some({v})"));
                format!(
                    "Threshold {{ capability: Capability::{:?}, value: {value}, min_firmware: {} }}",
                    t.capability, t.min_firmware
                )
            })
            .collect(),
    );
    field(o, "init_query_ids", m.init_query_ids.iter().map(|b| format!("{b:#04x}")).collect());
    field(o, "seen_in", m.seen_in.iter().map(|s| lit(s)).collect());
    o.push_str("    },\n");
}

// ---------------------------------------------------------------------------
// fixtures/validation.toml

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Level {
    Static,
    Read,
    Written,
    Confirmed,
}

impl Level {
    fn parse(s: &str) -> Option<Level> {
        Some(match s {
            "static" => Level::Static,
            "read" => Level::Read,
            "written" => Level::Written,
            "confirmed" => Level::Confirmed,
            _ => return None,
        })
    }
    fn as_str(self) -> &'static str {
        match self {
            Level::Static => "static",
            Level::Read => "read",
            Level::Written => "written",
            Level::Confirmed => "confirmed",
        }
    }
}

/// Builds the file: every model × capability from the registry, at least the
/// default level (`read` for the i5 live reads, else `static`), never lower than
/// an existing entry. An existing entry above `static` for a capability that no
/// longer exists is an error rather than a silent drop.
fn render_validation(models: &[Model], existing: Option<&str>) -> Result<String> {
    let mut old: BTreeMap<String, BTreeMap<String, Level>> = BTreeMap::new();
    if let Some(text) = existing {
        let table: toml::Table = toml::from_str(text)?;
        for (model, caps) in table {
            let caps = caps.as_table().ok_or_else(|| format!("[{model}] is not a table"))?;
            for (cap, level) in caps {
                let level = level
                    .as_str()
                    .and_then(Level::parse)
                    .ok_or_else(|| format!("{model}.{cap}: level must be static|read|written|confirmed"))?;
                old.entry(model.clone()).or_default().insert(cap.clone(), level);
            }
        }
    }
    // One section per id; branches of one id share it (union of capabilities).
    let mut sections: Vec<(&Model, Vec<Capability>)> = Vec::new();
    for m in models {
        match sections.iter_mut().find(|(first, _)| first.id == m.id) {
            Some((_, caps)) => {
                for c in &m.capabilities {
                    if !caps.contains(c) {
                        caps.push(*c);
                    }
                }
            }
            None => sections.push((m, m.capabilities.clone())),
        }
    }
    for (_, caps) in &mut sections {
        caps.sort_by_key(|c| CAPABILITY_ORDER.iter().position(|o| o == c).expect("capability in order table"));
    }
    for (model, caps) in &old {
        let spec = sections.iter().find(|(m, _)| &m.id == model);
        for (cap, level) in caps {
            let alive = spec.is_some_and(|(_, cs)| cs.iter().any(|c| format!("{c:?}") == *cap));
            if !alive && *level > Level::Static {
                bail!("validation.toml: {model}.{cap} = {} but the registry no longer has it; resolve by hand", level.as_str());
            }
        }
    }

    let mut o = String::new();
    o.push_str("# Verification level per model x capability. See fixtures/README.md.\n");
    o.push_str("# Keys are `rose_proto::Capability` variant names. `cargo run -p xtask --\n");
    o.push_str("# gen-validation` adds new entries and never lowers an existing level; raise\n");
    o.push_str("# levels by hand (with evidence) after a hardware test. Branches of one model\n");
    o.push_str("# (OPENFREE, OPENFUN) share a section: the union of their capabilities.\n");
    for (m, caps) in &sections {
        writeln!(o, "\n# {} ({:?})", m.display_name, m.family).unwrap();
        if m.id == "EARFREE_I5" {
            o.push_str("# `read`: live Linux session 2026-10-18 (rose_reverse analysis/i5_live_validation_2026-10-18.json).\n");
        }
        writeln!(o, "[{}]", m.id).unwrap();
        for c in caps {
            let name = format!("{c:?}");
            let mut level = Level::Static;
            if m.id == "EARFREE_I5" && I5_READ.contains(c) {
                level = Level::Read;
            }
            if let Some(prev) = old.get(&m.id).and_then(|caps| caps.get(&name)) {
                level = level.max(*prev);
            }
            writeln!(o, "{name} = \"{}\"", level.as_str()).unwrap();
        }
    }
    Ok(o)
}
