//! Simulated headphones: the device side of each family's wire format, for
//! session, platform and hub tests. Each family's simulator reads the frame
//! format and key table its host codec uses; how a value is stored, when an
//! empty acknowledgement goes out and in which order replies arrive live only
//! on the simulator side, with the evidence for each in its module docs.
//!
//! Pure and synchronous: a frame the host wrote goes in, the notifications
//! the headphone sends back come out.

use crate::families::{f8, rs_common, rs_common_v2, zt};
use crate::{Capability, Family, ModelSpec};

/// How the simulated headphone treats one Capability.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Behavior {
    /// Setters apply and the headphone reports the value as the model does.
    #[default]
    Normal,
    /// Setters apply, but the headphone never reports the Capability: neither
    /// after a setter nor on a query. Acknowledgements are unchanged.
    Silent,
    /// Setters do not change the value; the headphone reports the old value
    /// where it would report the new one.
    Ignored,
}

/// The [`Behavior`] of every Capability; [`Behavior::Normal`] unless set.
#[derive(Debug, Clone, Default)]
pub struct Behaviors(Vec<(Capability, Behavior)>);

impl Behaviors {
    pub fn of(&self, capability: Capability) -> Behavior {
        self.0.iter().find(|(c, _)| *c == capability).map_or_else(Behavior::default, |(_, b)| *b)
    }

    fn set(&mut self, capability: Capability, behavior: Behavior) {
        self.0.retain(|(c, _)| *c != capability);
        self.0.push((capability, behavior));
    }
}

enum Device {
    F8(f8::sim::Device),
    Zt(zt::sim::Device),
    RsCommon(rs_common::sim::Device),
    RsCommonV2(rs_common_v2::sim::Device),
}

/// One simulated headphone of a registered model, starting with plausible
/// values for everything the model reports.
pub struct SimHeadphone {
    device: Device,
    behaviors: Behaviors,
}

impl SimHeadphone {
    pub fn new(model: &'static ModelSpec) -> Self {
        let device = match model.family {
            Family::F8(handler) => Device::F8(f8::sim::Device::new(model, handler)),
            Family::Zt(sender) => Device::Zt(zt::sim::Device::new(model, sender)),
            Family::RsCommon => Device::RsCommon(rs_common::sim::Device::new(model)),
            Family::RsCommonV2(_) => Device::RsCommonV2(rs_common_v2::sim::Device::new(model)),
        };
        Self { device, behaviors: Behaviors::default() }
    }

    pub fn set(&mut self, capability: Capability, behavior: Behavior) {
        self.behaviors.set(capability, behavior);
    }

    /// One complete frame the host wrote; the notifications the headphone
    /// sends back, in order (possibly none). Frames it cannot read are
    /// ignored.
    pub fn write(&mut self, frame: &[u8]) -> Vec<Vec<u8>> {
        match &mut self.device {
            Device::F8(device) => device.write(frame, &self.behaviors),
            Device::Zt(device) => device.write(frame, &self.behaviors),
            Device::RsCommon(device) => device.write(frame, &self.behaviors),
            Device::RsCommonV2(device) => device.write(frame, &self.behaviors),
        }
    }
}
