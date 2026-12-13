//! The case battery level saved per device in `case-battery.json` of the app's data
//! directory, as RoseLink's `saveCaseBattery` / `getCaseBattery` keep it: a session
//! whose battery reports carry no current case level (earbuds out of the case) shows
//! the level the last session saved. Only models with
//! [`ModelSpec::keeps_case_battery`](rose_proto::ModelSpec::keeps_case_battery) use it.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use rose_proto::BatteryCell;
use rose_session::{Battery, Reported};
use serde::{Deserialize, Serialize};

const FILE: &str = "case-battery.json";

static STORE: OnceLock<Store> = OnceLock::new();

/// Opens the store in `dir`; later calls keep the first one.
pub(crate) fn init(dir: &Path) {
    let _ = STORE.get_or_init(|| Store::open(dir));
}

/// The case cell saved for `device` (its control address), dated by its age.
pub(crate) fn load(device: &str) -> Option<Reported<BatteryCell>> {
    STORE.get()?.load(device, SystemTime::now(), Instant::now())
}

/// Saves the case cell of `battery` for `device` when the report carried it.
pub(crate) fn save(device: &str, battery: &Reported<Battery>) {
    let Some(store) = STORE.get() else { return };
    if let Err(e) = store.save(device, battery, SystemTime::now()) {
        log::warn!("case battery: {e}");
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
struct Saved {
    raw: u8,
    percent: u8,
    /// Seconds since the Unix epoch.
    saved_at: u64,
}

struct Store {
    path: PathBuf,
    saved: Mutex<HashMap<String, Saved>>,
}

impl Store {
    fn open(dir: &Path) -> Self {
        let path = dir.join(FILE);
        let saved = match std::fs::read(&path) {
            Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_else(|e| {
                log::warn!("case battery: {}: {e}", path.display());
                HashMap::new()
            }),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => HashMap::new(),
            Err(e) => {
                log::warn!("case battery: {}: {e}", path.display());
                HashMap::new()
            }
        };
        Self { path, saved: Mutex::new(saved) }
    }

    fn load(&self, device: &str, wall: SystemTime, now: Instant) -> Option<Reported<BatteryCell>> {
        let saved = *self.lock().get(&key(device))?;
        let age = wall
            .duration_since(UNIX_EPOCH + Duration::from_secs(saved.saved_at))
            .unwrap_or(Duration::ZERO);
        let value = BatteryCell {
            raw: saved.raw,
            percent: Some(saved.percent),
            charging: None,
            in_case: None,
        };
        Some(Reported { value, at: now.checked_sub(age).unwrap_or(now) })
    }

    /// Writes only when the snapshot's own case cell carries a level other than the
    /// saved one; a kept cell is older than its snapshot and is not saved again.
    fn save(
        &self,
        device: &str,
        battery: &Reported<Battery>,
        wall: SystemTime,
    ) -> Result<(), String> {
        let Some(case) = battery.value.case.filter(|c| c.at == battery.at) else { return Ok(()) };
        let Some(percent) = case.value.percent else { return Ok(()) };
        let mut saved = self.lock();
        let key = key(device);
        if saved.get(&key).is_some_and(|s| s.raw == case.value.raw && s.percent == percent) {
            return Ok(());
        }
        let saved_at = wall.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
        saved.insert(key, Saved { raw: case.value.raw, percent, saved_at });
        let body = serde_json::to_vec_pretty(&*saved).map_err(|e| e.to_string())?;
        if let Some(dir) = self.path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        }
        let tmp = self.path.with_extension("json.tmp");
        std::fs::write(&tmp, body).map_err(|e| format!("{}: {e}", tmp.display()))?;
        std::fs::rename(&tmp, &self.path).map_err(|e| format!("{}: {e}", self.path.display()))
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<String, Saved>> {
        self.saved.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

fn key(device: &str) -> String {
    device.to_ascii_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("openrose-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    fn cell(raw: u8, at: Instant) -> Option<Reported<BatteryCell>> {
        let percent = (1..=100).contains(&raw).then_some(raw);
        Some(Reported { value: BatteryCell { raw, percent, charging: None, in_case: None }, at })
    }

    fn battery(case: Option<Reported<BatteryCell>>, at: Instant) -> Reported<Battery> {
        Reported { value: Battery { left: cell(80, at), right: cell(80, at), case }, at }
    }

    #[test]
    fn a_saved_case_level_comes_back_in_a_new_store_dated_by_its_age() {
        let dir = dir("case-battery-roundtrip");
        let (now, wall) = (Instant::now(), SystemTime::now());
        let store = Store::open(&dir);
        store.save("AA:BB:CC:DD:EE:FF", &battery(cell(64, now), now), wall).unwrap();

        let later = Duration::from_secs(90);
        let reopened = Store::open(&dir);
        let loaded = reopened.load("aa:bb:cc:dd:ee:ff", wall + later, now + later).unwrap();
        assert_eq!((loaded.value.raw, loaded.value.percent), (64, Some(64)));
        assert!(loaded.at <= now + Duration::from_secs(1), "dated when it was saved");
        assert!(reopened.load("11:22:33:44:55:66", wall, now).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn only_a_case_level_reported_with_its_snapshot_is_saved() {
        let dir = dir("case-battery-current");
        let (t0, wall) = (Instant::now(), SystemTime::now());
        let t1 = t0 + Duration::from_secs(5);
        let store = Store::open(&dir);
        let device = "AA:BB:CC:DD:EE:FF";
        store.save(device, &battery(cell(64, t0), t0), wall).unwrap();
        store.save(device, &battery(cell(50, t0), t1), wall).unwrap();
        store.save(device, &battery(cell(0xFF, t1), t1), wall).unwrap();
        store.save(device, &battery(None, t1), wall).unwrap();
        let loaded = Store::open(&dir).load(device, wall, t1).unwrap();
        assert_eq!(loaded.value.percent, Some(64));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
