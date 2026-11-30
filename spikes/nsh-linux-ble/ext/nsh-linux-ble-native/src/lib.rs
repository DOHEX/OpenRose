//! Spike: NSH mixed mode + btleplug reading the i5 battery on Linux.
//! `App.tsx` imports `I5` from `nsh-linux-ble-native`.

pub mod ble;
pub mod i5;

use std::time::Duration;

use nsh_core::prelude::*;

/// What the nshm exports to TSX, imported from `nsh-linux-ble-native`.
#[native_module("nsh-linux-ble-native")]
fn native(registry: &mut Registry) {
    registry.module::<I5>();
}

/// One battery reading of an i5.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub struct Battery {
    /// Left earbud percent; absent when the earbud reports no valid value.
    pub left: Option<u32>,
    /// Right earbud percent.
    pub right: Option<u32>,
    /// Case percent; absent when the case reports `FF`.
    pub case: Option<u32>,
    /// Left earbud is charging.
    pub left_charging: bool,
    /// Right earbud is charging.
    pub right_charging: bool,
    /// The raw notification, lowercase hex.
    pub raw_hex: String,
    /// System address of the device.
    pub address: String,
    /// `advertisement` or `paired-cache`.
    pub found_via: String,
    /// Extra `Connect` calls BlueZ needed.
    pub reconnects: u32,
    /// One-line text for display.
    pub summary: String,
}

impl From<ble::Reading> for Battery {
    fn from(r: ble::Reading) -> Self {
        let b = &r.battery;
        Battery {
            left: b.left.map(u32::from),
            right: b.right.map(u32::from),
            case: b.case.map(u32::from),
            left_charging: b.left_charging,
            right_charging: b.right_charging,
            summary: ble::describe(&r),
            raw_hex: r.raw_hex,
            address: r.address,
            found_via: r.found_via.to_owned(),
            reconnects: r.reconnects,
        }
    }
}

/// Talks to an i5 over Bluetooth LE.
#[module]
pub struct I5;

#[module]
impl I5 {
    /// Finds the i5, connects, sends `getInfo` and resolves with the battery
    /// reply. Rejects with the reason when no i5 can be reached.
    pub async fn read_battery() -> Result<Battery, String> {
        background(ble::read_battery(Duration::from_secs(15)))
            .await
            .map_err(|e| format!("ble task: {e}"))?
            .map(Battery::from)
    }
}
