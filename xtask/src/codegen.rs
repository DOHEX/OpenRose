//! Registry (`crates/rose-registry/src/generated.rs`) and model catalog
//! (`fixtures/models.toml`) generators driven by the `rose_reverse` JSONs.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::Path;

use rose_proto::{BatterySlot, Capability, EarType, Family, Gesture, NoiseMode, Side};
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::Result;

/// Inputs, relative to the research repository root. The 3.8.7 registry is the
/// model source; the 3.8.6 and 3.8.0 registries only feed `seen_in` (and
/// MAGICIAN, which only 3.8.0 registers).
const SRC_387: &str = "docs/supported-devices-3.8.7.json";
const SRC_386: &str = "docs/supported-devices-3.8.6.json";
const SRC_380: &str = "docs/supported-devices.json";
const SRC_V2: &str = "analysis/v2_capabilities.json";

const VERSION_380: &str = "3.8.0";
const VERSION_386: &str = "3.8.6";
const VERSION_387: &str = "3.8.7";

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
/// `docs/families/rs-common-v2.md` "设置命令", `getInfo` row). RoseLink sends it
/// when a configuration does not build its `FA` list from its widgets: MAGICIAN
/// (3.8.0 only, `docs/models/magician-protocol.md` "初始化") and HYACINTH, whose
/// `queryInfoByFeatures` is overridden to false (3.8.7 registry
/// `query_info_by_features`, `analysis/3.8.7/tx-audit.md` §6).
const V2_DEFAULT_GET_INFO: [u8; 29] = [
    0x01, 0x07, 0x08, 0x09, 0x0c, 0x0d, 0x0e, 0x12, 0x2a, 0x2b, 0x2c, 0x2d, 0x2e, 0x2f, 0x31, 0x32,
    0x33, 0x36, 0x37, 0x38, 0x39, 0x3a, 0x3b, 0x3c, 0x3d, 0x3f, 0x45, 0x46, 0x49,
];

pub fn gen_registry(root: &Path, source: &Path) -> Result<()> {
    let src = Source::load(source)?;
    let models = build_models(&src)?;
    let path = root.join("crates/rose-registry/src/generated.rs");
    std::fs::write(&path, render_registry(&models, &src.hashes))?;
    println!("wrote {} models to {}", models.len(), path.display());
    let catalog = root.join("fixtures/models.toml");
    std::fs::write(&catalog, render_models(&models))?;
    println!("wrote {}", catalog.display());
    Ok(())
}

// ---------------------------------------------------------------------------
// Sources

struct Source {
    j387: Value,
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
            for b in &digest {
                write!(hex, "{b:02x}").unwrap();
            }
            hashes.push((rel, hex));
            Ok(serde_json::from_slice(&bytes).map_err(|e| format!("{rel}: {e}"))?)
        };
        let j387 = read(SRC_387)?;
        let j386 = read(SRC_386)?;
        let j380 = read(SRC_380)?;
        let v2caps = read(SRC_V2)?;
        Ok(Source { j387, j386, j380, v2caps, hashes })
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
        self.0.sort_by_key(|c| {
            CAPABILITY_ORDER.iter().position(|o| o == c).expect("capability in order table")
        });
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

fn v2_present(entry: &Value, key: &str) -> bool {
    entry["capabilities"][key]["present"].as_bool().unwrap_or(false)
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
        _ => bail!("unknown TouchIndex `{s}`"),
    })
}

fn opt(name: &str, value: u8) -> Opt {
    Opt { name: name.to_owned(), value }
}

// ---------------------------------------------------------------------------
// Per-model data. The registry's `controls` carries what RoseLink passes to each
// control widget (rose_reverse `analysis/roselink/registry.py`); the few lists
// RoseLink builds at run time are filled here, each naming its source.

/// Audio modes RoseLink picks per advertised prefix at run time, so the registry
/// cannot read them. OPENFREE (`docs/models/openfree-protocol.md` "设置命令" audio
/// row + receive table, wire 4 -> app 7): AAC/SBC, LC3 and multi-device on every
/// branch, LDAC on 0b0a0a0b / 0b0a0a0d, LHDC on 0b0a0a0c / 0b0a0a0d. The union is
/// listed; `branch_variants` narrows it per prefix.
fn runtime_audio_modes(id: &str) -> Option<Vec<Opt>> {
    match id {
        "OPENFREE" => Some(vec![
            opt("aacSbc", 0),
            opt("ldac", 1),
            opt("lhdc", 2),
            opt("lc3", 3),
            opt("mulDevice", 7),
        ]),
        _ => None,
    }
}

/// docs/models/earfree-i3-protocol.md (below the settings table): i3 offers six
/// touch actions; its `touchInfo` builds the list at run time, so the registry
/// has none. Order follows the i5 list (ZT action codes, docs/families/zt.md
/// "触摸绑定").
fn runtime_touch_actions(id: &str) -> Option<Vec<Opt>> {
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

/// UI levels for the `NoiseLevelType` names one noise-bar level list allows
/// (`controls.noise_levels`). RS Common (Cambrian) writes levels 1..3 directly;
/// every other family shows low/mid/high as UI 1/3/5 (e.g.
/// `earfeel-i7-protocol.md`; CERAMICS-U's two transparency levels are low and
/// high, `ceramics-u-protocol.md`).
fn noise_ui_levels(id: &str, family: Family, levels: &Value) -> Result<Vec<u8>> {
    let names = levels.as_array().ok_or_else(|| format!("{id}: noise levels are not a list"))?;
    names
        .iter()
        .map(|n| {
            Ok(match (n.as_str(), family) {
                (Some("low"), _) => 1,
                (Some("medium"), Family::RsCommon) => 2,
                (Some("high"), Family::RsCommon) => 3,
                (Some("medium"), _) => 3,
                (Some("high"), _) => 5,
                _ => bail!("{id}: unknown noise level {n}"),
            })
        })
        .collect()
}

fn min_firmware(v: &Value, what: &str) -> Result<Option<u32>> {
    match v {
        Value::Null => Ok(None),
        other => Ok(Some(
            other
                .as_u64()
                .and_then(|n| u32::try_from(n).ok())
                .ok_or_else(|| format!("{what}: bad firmware gate {other}"))?,
        )),
    }
}

/// Firmware thresholds from the registry: EQ presets with a version check, the
/// custom curve (`customSinceVersion`), gain and hearing protection (their
/// widgets' `sinceVersion`) and the prompt volume's off option.
fn thresholds(id: &str, c: &Value, ol: &Value) -> Result<Vec<Thr>> {
    let mut out: Vec<Thr> = Vec::new();
    for inner in ol["DeviceEQTypeModel"].as_array().into_iter().flatten() {
        for item in inner.as_array().into_iter().flatten() {
            if let Some(gate) = min_firmware(&item["min_firmware"], id)? {
                let value = to_u8(item["value"].as_u64().ok_or("EQ option without value")?, "EQ")?;
                if !out.iter().any(|t| t.value == Some(value)) {
                    out.push(Thr {
                        capability: Capability::EqPreset,
                        value: Some(value),
                        min_firmware: gate,
                    });
                }
            }
        }
    }
    for (capability, value, gate) in [
        (Capability::CustomEq, None, &c["eq"]["custom_min_firmware"]),
        (Capability::GainLevel, None, &c["gain_min_firmware"]),
        (Capability::HearingProtection, None, &c["hearing_protection_min_firmware"]),
        (Capability::PromptVolume, Some(0), &c["prompt_volume"]["off_min_firmware"]),
    ] {
        if let Some(min_firmware) = min_firmware(gate, id)? {
            out.push(Thr { capability, value, min_firmware });
        }
    }
    Ok(out)
}

/// The EQ preset value that selects the custom curve: the first write of
/// RoseLink's `setEqCustom` (V2 `2a 04`, ZT `02 81 03`). RoseLink's preset
/// lists leave it out, so the curve's own slot is added here and the picker
/// can show and pick it.
fn custom_eq_slot(id: &str, family: Family) -> Result<u8> {
    match family {
        Family::RsCommonV2 => Ok(4),
        Family::Zt => Ok(3),
        other => bail!("{id}: no custom EQ slot known for {other:?}"),
    }
}

/// Touch slots: every key group (left = first, right = second) × the model's
/// `TouchIndex` list. A model whose second key offers fewer gestures carries
/// them in `controls.touch_right_gestures` (HeadFeel's ANC key: double/triple
/// only). Swift 2's "function −/+" and Cambrian's "volume −/+" groups are plain
/// left/right slots (`swift2-protocol.md`, `cambrian-s-protocol.md`).
fn touch_slots(left: &[Gesture], right: Option<&[Gesture]>) -> Vec<(Side, Gesture)> {
    let mut out: Vec<(Side, Gesture)> = left.iter().map(|g| (Side::Left, *g)).collect();
    out.extend(right.unwrap_or(left).iter().map(|g| (Side::Right, *g)));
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
            Err(format!(
                "{}: prefixes {:?} differ from the documented branches",
                base.id, base.prefixes
            )
            .into())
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
        "RDeviceTouchSettingItemWidgetModel" => {
            &[Capability::TouchEnabled, Capability::TouchActions]
        }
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
    let names = |j: &Value, key: &str, file: &str| -> Result<BTreeSet<String>> {
        Ok(j["models"]
            .as_array()
            .ok_or_else(|| format!("{file}: models missing"))?
            .iter()
            .filter_map(|m| opt_str(m, key).map(str::to_owned))
            .collect())
    };
    let names_380 = names(&src.j380, "enum_name", SRC_380)?;
    let names_386 = names(&src.j386, "enum", SRC_386)?;

    let mut out = Vec::new();
    for m in src.j387["models"].as_array().ok_or("3.8.7 json: models missing")? {
        // Excludes UNKNOWN, RS_COMMON, RS_COMMON_V2 (kind generic), AURAMIC
        // (microphone) and RZ_200GT (usb_audio).
        if opt_str(m, "kind") != Some("earphone") {
            continue;
        }
        let id = str_of(m, "enum")?;
        let mut seen_in = Vec::new();
        if names_380.contains(id) {
            seen_in.push(VERSION_380);
        }
        if names_386.contains(id) {
            seen_in.push(VERSION_386);
        }
        seen_in.push(VERSION_387);
        out.extend(from_registry(m, seen_in)?);
    }

    let magician = src.j380["models"]
        .as_array()
        .and_then(|a| a.iter().find(|m| opt_str(m, "enum_name") == Some("MAGICIAN")))
        .ok_or("supported-devices.json: MAGICIAN missing")?;
    out.push(magician_model(magician, v2.get("magician").copied())?);

    let count = |f: Family| {
        out.iter().filter(|m| m.family == f).map(|m| m.id.as_str()).collect::<BTreeSet<_>>().len()
    };
    let counts =
        (count(Family::F8), count(Family::Zt), count(Family::RsCommon), count(Family::RsCommonV2));
    if counts != (6, 3, 8, 34) {
        bail!(
            "unexpected family counts (F8, ZT, RS Common, V2) = {counts:?}, expected (6, 3, 8, 34)"
        );
    }
    let mut seen = BTreeSet::new();
    for m in &out {
        if !seen.insert((m.id.as_str(), m.branch.as_deref())) {
            bail!("duplicate model {} / {:?}", m.id, m.branch);
        }
        check(m)?;
    }
    Ok(out)
}

fn from_registry(m: &Value, seen_in: Vec<&'static str>) -> Result<Vec<Model>> {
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
    let c = &m["controls"];
    // A control RoseLink only shows from some firmware on would need a threshold
    // the registry cannot express per panel.
    for (w, since) in c["gated_widgets"].as_object().into_iter().flatten() {
        if !widget_caps(w).is_empty() {
            bail!("{id}: {w} only shows from firmware {since}; add a threshold");
        }
    }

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
    let battery = list_strings(ol, "BatteryType");
    if battery.is_empty() {
        bail!("{id}: no battery slot data");
    }
    let battery_slots: Vec<BatterySlot> =
        battery.iter().map(|b| parse_battery(b)).collect::<Result<_>>()?;

    // Noise modes. The ANC-only bar is a plain switch (setNoiseModeAnc /
    // setNoiseModeNormal, docs/families/rs-common-v2.md "控件与命令") with no list.
    let mut noise_names = list_strings(ol, "NoiseType");
    if noise_names.is_empty() && has("RDeviceComponentOnlyNoiseBarWidgetModel") {
        noise_names = vec!["anc".to_owned(), "normal".to_owned()];
    }
    if caps.has(Capability::NoiseMode) && noise_names.is_empty() {
        bail!("{id}: no noise mode data");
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
    let nl = &c["noise_levels"];
    let (anc_levels, transparency_levels) = if nl.is_null() {
        (vec![], vec![])
    } else {
        (
            noise_ui_levels(&id, family, &nl["anc"])?,
            noise_ui_levels(&id, family, &nl["transparency"])?,
        )
    };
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
    let mut eq_presets = eq_presets;
    let custom_slot = if c["eq"]["has_custom"].as_bool().unwrap_or(false) {
        if !caps.has(Capability::EqPreset) {
            bail!("{id}: custom EQ without an EQ panel");
        }
        caps.add(Capability::CustomEq);
        let slot = custom_eq_slot(&id, family)?;
        if eq_presets.iter().any(|o| o.value == slot) {
            bail!("{id}: EQ preset {slot} already taken, custom EQ needs it");
        }
        eq_presets.push(Opt { name: "customCurve".to_owned(), value: slot });
        Some(slot)
    } else {
        None
    };

    // Audio modes.
    let audio_modes = if caps.has(Capability::AudioMode) {
        let mut a = list_options(ol, "DeviceAudioType")?;
        if a.is_empty() {
            a = runtime_audio_modes(&id).ok_or_else(|| format!("{id}: no audio mode data"))?;
        }
        a
    } else {
        vec![]
    };

    // Touch.
    let (touch_slots, touch_actions) = if caps.has(Capability::TouchActions) {
        let gestures: Vec<Gesture> = list_strings(ol, "TouchIndex")
            .iter()
            .map(|g| parse_gesture(g))
            .collect::<Result<_>>()?;
        let mut actions = list_options(ol, "IntValueModel")?;
        if actions.is_empty() {
            actions =
                runtime_touch_actions(&id).ok_or_else(|| format!("{id}: no touch action data"))?;
        }
        let right: Option<Vec<Gesture>> = match c["touch_right_gestures"].as_array() {
            Some(r) => Some(
                r.iter()
                    .map(|g| parse_gesture(g.as_str().ok_or("gesture is not a string")?))
                    .collect::<Result<_>>()?,
            ),
            None => None,
        };
        (touch_slots(&gestures, right.as_deref()), actions)
    } else {
        (vec![], vec![])
    };
    // The touch page's master switch exists only where RoseLink's `touchInfo`
    // builds `RTouchInfoModel` with `showSwitch` true (registry
    // `touch_show_switch`); OpenFun decides per prefix at run time (null, see
    // `branch_variants`). V2 handshakes drop the `07` query along with it.
    if caps.has(Capability::TouchEnabled) {
        match &m["touch_show_switch"] {
            Value::Bool(true) => {}
            Value::Bool(false) => caps.0.retain(|c| *c != Capability::TouchEnabled),
            Value::Null if id == "OPENFUN" => {}
            other => bail!("{id}: unexpected touch_show_switch {other}"),
        }
    }

    let init_query_ids = if family == Family::RsCommonV2 {
        let ids: Vec<u8> = m["get_info_query_ids"]
            .as_array()
            .ok_or_else(|| format!("{id}: V2 model without get_info_query_ids"))?
            .iter()
            .map(|s| {
                let s = s.as_str().ok_or("query id is not a string")?;
                to_u8(
                    u64::from_str_radix(s, 16).map_err(|e| format!("query id `{s}`: {e}"))?,
                    "query id",
                )
            })
            .collect::<Result<_>>()?;
        ids
    } else {
        vec![]
    };

    let prompt_volume_levels = if caps.has(Capability::PromptVolume) {
        let off = c["prompt_volume"]["supports_off"].as_bool().unwrap_or(false);
        (if off { 0 } else { 1 }..=5).collect()
    } else {
        vec![]
    };
    // A bass-plus bar, or OpenFeel MK2's "loudness boost" EQ preset with its own
    // level count (`bassLoudnessBoostValue`).
    let bass =
        c["bass_boost_levels"].as_u64().or_else(|| c["eq"]["bass_loudness_boost_levels"].as_u64());
    let bass_boost_levels: Vec<u8> = (1..=to_u8(bass.unwrap_or(0), "bass levels")?).collect();
    if !bass_boost_levels.is_empty() {
        caps.add(Capability::BassBoost);
    }
    // The device expects host time after `getInfo` (docs/3.8.6-model-delta.md:
    // "Astro X 的初始化会在 getInfo 后发送时间").
    if id == "ASTROX" {
        caps.add(Capability::TimeSync);
    }
    let mut thresholds = thresholds(&id, c, ol)?;
    // Selecting the custom slot is the custom EQ: it opens at the same firmware.
    if let Some(slot) = custom_slot {
        let gate: Vec<u32> = thresholds
            .iter()
            .filter(|t| t.capability == Capability::CustomEq && t.value.is_none())
            .map(|t| t.min_firmware)
            .collect();
        for min_firmware in gate {
            thresholds.push(Thr {
                capability: Capability::EqPreset,
                value: Some(slot),
                min_firmware,
            });
        }
    }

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
        audio_multipoint_coupled: c["multipoint_audio_coupled"].as_bool().unwrap_or(false),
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
    let prompt_volume_levels =
        if caps.has(Capability::PromptVolume) { (1..=5).collect() } else { vec![] };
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
    need(
        has(Capability::BassBoost) == !m.bass_boost_levels.is_empty(),
        "BassBoost vs bass_boost_levels",
    )?;
    need(
        has(Capability::PromptVolume) == !m.prompt_volume_levels.is_empty(),
        "PromptVolume vs levels",
    )?;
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
    list.iter()
        .map(|o| format!("OptionValue {{ name: {}, value: {} }}", lit(&o.name), o.value))
        .collect()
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
    field(
        o,
        "battery_slots",
        m.battery_slots.iter().map(|b| format!("BatterySlot::{b:?}")).collect(),
    );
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
// fixtures/models.toml

/// The website's model catalog: one section per id, in registry order, listing
/// its capabilities; branches of one id share a section (union of capabilities).
fn render_models(models: &[Model]) -> String {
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
    let mut o = String::new();
    o.push_str("# @generated by `cargo xtask gen-registry`; do not edit.\n");
    o.push_str("#\n");
    o.push_str("# The capabilities each registry model offers (`rose_proto::Capability` variant\n");
    o.push_str("# names), for the website's model table. Branches of one model (OPENFREE,\n");
    o.push_str("# OPENFUN) share a section: the union of their capabilities.\n");
    for (m, caps) in &mut sections {
        caps.sort_by_key(|c| {
            CAPABILITY_ORDER.iter().position(|o| o == c).expect("capability in order table")
        });
        let names: Vec<String> = caps.iter().map(|c| format!("\"{c:?}\"")).collect();
        writeln!(o, "\n# {} ({:?})", m.display_name, m.family).unwrap();
        writeln!(o, "[{}]", m.id).unwrap();
        writeln!(o, "capabilities = [{}]", names.join(", ")).unwrap();
    }
    o
}
