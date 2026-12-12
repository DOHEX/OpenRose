//! Rendering of reported values, as JSON and as one text line each.

use std::collections::BTreeMap;
use std::fmt::Debug;
use std::time::Instant;

use rose_proto::BatteryCell;
use rose_session::{Battery, Reported, TouchSlotKey, Values};
use serde_json::{Value, json};

/// One reported capability: stable name, JSON value, human text.
pub struct Row {
    pub name: &'static str,
    pub json: Value,
    pub text: String,
}

fn put<T>(
    out: &mut Vec<Row>,
    name: &'static str,
    reported: &Option<Reported<T>>,
    render: impl FnOnce(&T) -> (Value, String),
) {
    if let Some(r) = reported {
        let (json, text) = render(&r.value);
        out.push(Row { name, json, text });
    }
}

fn level(v: &u8) -> (Value, String) {
    (json!(v), v.to_string())
}

fn flag(v: &bool) -> (Value, String) {
    (json!(v), if *v { "on" } else { "off" }.to_owned())
}

fn name<T: Debug>(v: &T) -> (Value, String) {
    let s = format!("{v:?}");
    (json!(s), s)
}

fn list<T: Debug>(v: &[T]) -> (Value, String) {
    let items: Vec<String> = v.iter().map(|x| format!("{x:?}")).collect();
    (json!(items), items.join(", "))
}

/// `snapshot` is when the battery report arrived; a cell reported earlier
/// (RS Common V2 keeps the last valid case reading) is marked cached.
fn cell(c: &Option<Reported<BatteryCell>>, snapshot: Instant) -> (Value, String) {
    match c {
        None => (Value::Null, "-".to_owned()),
        Some(Reported { value: c, at }) => {
            let cached = *at < snapshot;
            let mut text = c.percent.map_or("?".to_owned(), |p| format!("{p}%"));
            if c.charging == Some(true) {
                text.push_str(" charging");
            }
            if c.in_case == Some(true) {
                text.push_str(" in case");
            }
            if cached {
                text.push_str(" (cached)");
            }
            (
                json!({
                    "raw": c.raw,
                    "percent": c.percent,
                    "charging": c.charging,
                    "in_case": c.in_case,
                    "cached": cached,
                }),
                text,
            )
        }
    }
}

fn battery_row(b: &Battery, snapshot: Instant) -> (Value, String) {
    let (l, lt) = cell(&b.left, snapshot);
    let (r, rt) = cell(&b.right, snapshot);
    let (c, ct) = cell(&b.case, snapshot);
    (json!({ "left": l, "right": r, "case": c }), format!("L {lt}, R {rt}, case {ct}"))
}

fn slots(m: &BTreeMap<TouchSlotKey, u8>) -> (Value, String) {
    let side = |k: &TouchSlotKey| if k.side == 0 { "left" } else { "right" };
    let gesture = |k: &TouchSlotKey| ["single", "double", "triple", "long"][k.gesture as usize % 4];
    let items: Vec<(String, u8)> =
        m.iter().map(|(k, a)| (format!("{}.{}", side(k), gesture(k)), *a)).collect();
    let text = items.iter().map(|(k, a)| format!("{k}={a}")).collect::<Vec<_>>().join(", ");
    (json!(items.into_iter().collect::<BTreeMap<_, _>>()), text)
}

/// Every reported value, in a fixed order; unreported capabilities are absent.
pub fn rows(v: &Values) -> Vec<Row> {
    let Values {
        battery,
        firmware,
        find_left,
        find_right,
        noise_mode,
        anc_level,
        transparency_level,
        eq_preset,
        custom_eq,
        bass_boost,
        game_mode,
        multipoint,
        audio_mode,
        touch_enabled,
        ear_detection,
        prompt_volume,
        prompt_language,
        gain_level,
        hearing_protection,
        hide_search,
        spatial_audio,
        spatial_mode,
        spatial_content,
        ear_adaptive,
        tap_enabled,
        independent_mic_active,
        independent_mic_mode,
        anc_cycle,
        touch_actions,
        tap_actions,
    } = v;
    let mut o = Vec::new();
    if let Some(b) = battery {
        let (json, text) = battery_row(&b.value, b.at);
        o.push(Row { name: "battery", json, text });
    }
    put(&mut o, "firmware", firmware, |f| {
        (json!({ "display": f.display, "number": f.number }), f.display.clone())
    });
    put(&mut o, "noise_mode", noise_mode, name);
    put(&mut o, "anc_level", anc_level, level);
    put(&mut o, "transparency_level", transparency_level, level);
    put(&mut o, "anc_cycle", anc_cycle, |m| list(m));
    put(&mut o, "eq_preset", eq_preset, level);
    put(&mut o, "custom_eq", custom_eq, |b| list(b));
    put(&mut o, "bass_boost", bass_boost, level);
    put(&mut o, "game_mode", game_mode, flag);
    put(&mut o, "multipoint", multipoint, flag);
    put(&mut o, "audio_mode", audio_mode, level);
    put(&mut o, "touch_enabled", touch_enabled, flag);
    put(&mut o, "touch_actions", touch_actions, slots);
    put(&mut o, "ear_detection", ear_detection, flag);
    put(&mut o, "prompt_volume", prompt_volume, level);
    put(&mut o, "prompt_language", prompt_language, name);
    put(&mut o, "find_left", find_left, flag);
    put(&mut o, "find_right", find_right, flag);
    put(&mut o, "gain_level", gain_level, level);
    put(&mut o, "hearing_protection", hearing_protection, level);
    put(&mut o, "hide_search", hide_search, flag);
    put(&mut o, "spatial_audio", spatial_audio, flag);
    put(&mut o, "spatial_mode", spatial_mode, name);
    put(&mut o, "spatial_content", spatial_content, name);
    put(&mut o, "ear_adaptive", ear_adaptive, flag);
    put(&mut o, "tap_enabled", tap_enabled, flag);
    put(&mut o, "tap_actions", tap_actions, slots);
    put(&mut o, "independent_mic_active", independent_mic_active, flag);
    put(&mut o, "independent_mic_mode", independent_mic_mode, flag);
    o
}
