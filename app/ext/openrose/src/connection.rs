//! This host's connection to one headphone, from connecting to idle, and the
//! snapshot TSX reads of it.
//!
//! Every connect and disconnect starts a new epoch; whatever an older epoch
//! reports (its platform connect, its session's state, its failure) changes
//! nothing.

use rose_platform::{ActiveTransport, DeviceId};
use rose_proto::ModelSpec;
use rose_session::DeviceState;

use crate::names::{LinkState, TransportName};
use crate::view::{HostFacts, Snapshot, ValuesView, model_key};

#[derive(Default)]
pub(crate) struct Connection {
    epoch: u64,
    link: LinkState,
    error: Option<String>,
    device: Option<DeviceId>,
    model: Option<&'static ModelSpec>,
    transport: Option<ActiveTransport>,
    last_state: Option<DeviceState>,
}

impl Connection {
    /// The connecting or connected device.
    pub(crate) fn device(&self) -> Option<&DeviceId> {
        self.device.as_ref()
    }

    /// The device and model of the connection, kept once it is lost or failed.
    pub(crate) fn target(&self) -> Option<(&DeviceId, &'static ModelSpec)> {
        Some((self.device.as_ref()?, self.model?))
    }

    /// Connecting or connected to `device`: the same control address, or the same Classic
    /// address.
    pub(crate) fn holds(&self, device: &DeviceId) -> bool {
        matches!(self.link, LinkState::Connecting | LinkState::Connected)
            && self.device.as_ref().is_some_and(|cur| {
                cur.control.eq_ignore_ascii_case(&device.control)
                    || (device.audio.is_some() && cur.audio == device.audio)
            })
    }

    /// Starts connecting to `device`; returns the new epoch.
    pub(crate) fn begin(&mut self, device: DeviceId, model: &'static ModelSpec) -> u64 {
        *self = Self {
            epoch: self.epoch + 1,
            link: LinkState::Connecting,
            device: Some(device),
            model: Some(model),
            ..Self::default()
        };
        self.epoch
    }

    pub(crate) fn current(&self, epoch: u64) -> bool {
        self.epoch == epoch
    }

    /// The platform connect of `epoch` brought the link up; false when a newer epoch
    /// superseded it, and its session and link are to be closed.
    pub(crate) fn opened(&mut self, epoch: u64, transport: ActiveTransport) -> bool {
        if !self.current(epoch) {
            return false;
        }
        self.link = LinkState::Connected;
        self.transport = Some(transport);
        true
    }

    /// Connecting failed; false when `epoch` is not the current one.
    pub(crate) fn failed(&mut self, epoch: u64, message: String) -> bool {
        if !self.current(epoch) {
            return false;
        }
        self.link = LinkState::Failed;
        self.error = Some(message);
        true
    }

    /// The session of `epoch` reported `state`; false when `epoch` is not the current one.
    pub(crate) fn reported(&mut self, epoch: u64, state: DeviceState) -> bool {
        if !self.current(epoch) {
            return false;
        }
        self.last_state = Some(state);
        true
    }

    /// The device whose case battery outlives the session (`ModelSpec::keeps_case_battery`).
    pub(crate) fn case_keeper(&self) -> Option<&str> {
        self.model
            .filter(|model| model.keeps_case_battery())
            .and(self.device.as_ref())
            .map(|device| device.control.as_str())
    }

    /// The session of `epoch` ended on its own; false when `epoch` is not the current one.
    pub(crate) fn lost(&mut self, epoch: u64) -> bool {
        if !self.current(epoch) {
            return false;
        }
        self.link = LinkState::Lost;
        self.error = Some("link closed".to_owned());
        true
    }

    /// Disconnects and starts a new epoch; true when it was not idle.
    pub(crate) fn end(&mut self) -> bool {
        let was_idle = self.link == LinkState::Idle;
        *self = Self { epoch: self.epoch + 1, ..Self::default() };
        !was_idle
    }

    pub(crate) fn snapshot(&self, rev: u32, facts: &HostFacts) -> Snapshot {
        let address = self.device.as_ref().map(|device| device.control.clone());
        let session = self
            .last_state
            .as_ref()
            .filter(|_| matches!(self.link, LinkState::Connected | LinkState::Lost));
        Snapshot {
            rev,
            link: self.link,
            error: self.error.clone(),
            companion: match (&facts.companions, &address) {
                (Some(companions), Some(address)) => {
                    Some(companions.iter().any(|c| c.eq_ignore_ascii_case(address)))
                }
                _ => None,
            },
            address,
            model_key: session.map(|state| state.model).or(self.model).map(model_key),
            transport: self.transport.map(Into::into),
            transports: self
                .model
                .map(|model| reachable_over(model, facts.spp))
                .unwrap_or_default(),
            phase: session.map(|state| state.phase.into()),
            values: session.map(|state| ValuesView::from(&state.values)).unwrap_or_default(),
            pending: session
                .map(|state| state.pending.iter().map(|c| (*c).into()).collect())
                .unwrap_or_default(),
            battery_restricted: facts.battery_restricted,
            lsposed: facts.lsposed,
            island: facts.island,
            handoff: facts.handoff.clone(),
        }
    }
}

/// The control transports this host can open `model` with: GATT always, SPP where this
/// backend has it and the model allows it.
fn reachable_over(model: &'static ModelSpec, spp: bool) -> Vec<TransportName> {
    let allows_spp = rose_proto::codec_for(model).transport().spp_uuid.is_some();
    let mut transports = vec![TransportName::Gatt];
    if spp && allows_spp {
        transports.push(TransportName::Spp);
    }
    transports
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use rose_proto::NoiseMode;
    use rose_proto::models::MODELS;
    use rose_session::{Mac, Phase, Reported, Values};

    use super::*;
    use crate::names::{DevicePhase, NoiseModeName};

    fn i5() -> &'static ModelSpec {
        rose_proto::models::by_key("EARFREE_I5", None).unwrap()
    }

    fn device(control: &str) -> DeviceId {
        DeviceId::from_address(control)
    }

    fn loaded(model: &'static ModelSpec) -> DeviceState {
        let values = Values {
            noise_mode: Some(Reported { value: NoiseMode::Anc, at: Instant::now() }),
            ..Values::default()
        };
        DeviceState { model, phase: Phase::Loaded, values, pending: Vec::new() }
    }

    fn snapshot(connection: &Connection) -> Snapshot {
        connection.snapshot(1, &HostFacts::default())
    }

    #[test]
    fn an_older_epoch_changes_nothing() {
        let mut connection = Connection::default();
        let old = connection.begin(device("AA:00:00:00:00:01"), i5());
        let new = connection.begin(device("AA:00:00:00:00:02"), i5());

        assert!(!connection.reported(old, loaded(i5())));
        assert!(!connection.failed(old, "late".to_owned()));
        assert!(!connection.lost(old));
        assert!(!connection.opened(old, ActiveTransport::Gatt));

        let seen = snapshot(&connection);
        assert_eq!(seen.link, LinkState::Connecting);
        assert_eq!(seen.address.as_deref(), Some("AA:00:00:00:00:02"));
        assert_eq!((seen.error, seen.phase, seen.transport), (None, None, None));
        assert!(connection.opened(new, ActiveTransport::Gatt));
    }

    #[test]
    fn a_disconnect_supersedes_a_connect_in_flight() {
        let mut connection = Connection::default();
        let epoch = connection.begin(device("AA:00:00:00:00:01"), i5());
        assert!(connection.end());

        assert!(!connection.opened(epoch, ActiveTransport::Spp));
        assert_eq!(snapshot(&connection).link, LinkState::Idle);
        assert!(!connection.end());
    }

    #[test]
    fn a_lost_link_keeps_the_last_reported_values() {
        let mut connection = Connection::default();
        let epoch = connection.begin(device("AA:00:00:00:00:01"), i5());
        assert!(connection.opened(epoch, ActiveTransport::Gatt));
        assert!(connection.reported(epoch, loaded(i5())));
        assert!(connection.lost(epoch));

        let seen = snapshot(&connection);
        assert_eq!(seen.link, LinkState::Lost);
        assert_eq!(seen.error.as_deref(), Some("link closed"));
        assert_eq!(seen.phase, Some(DevicePhase::Loaded));
        assert_eq!(seen.values.noise_mode, Some(NoiseModeName::Anc));
    }

    #[test]
    fn a_state_before_the_link_is_up_shows_only_the_model() {
        let mut connection = Connection::default();
        let epoch = connection.begin(device("AA:00:00:00:00:01"), i5());
        assert!(connection.reported(epoch, loaded(i5())));

        let seen = snapshot(&connection);
        assert_eq!(seen.model_key, Some(model_key(i5())));
        assert_eq!((seen.phase, seen.values.noise_mode), (None, None));
    }

    #[test]
    fn only_models_that_keep_the_case_battery_have_a_case_keeper() {
        let keeps = MODELS.iter().find(|m| m.keeps_case_battery()).unwrap();
        let drops = MODELS.iter().find(|m| !m.keeps_case_battery()).unwrap();
        let mut connection = Connection::default();
        assert_eq!(connection.case_keeper(), None);

        connection.begin(device("AA:00:00:00:00:01"), keeps);
        assert_eq!(connection.case_keeper(), Some("AA:00:00:00:00:01"));
        connection.begin(device("AA:00:00:00:00:01"), drops);
        assert_eq!(connection.case_keeper(), None);
    }

    #[test]
    fn holds_the_same_device_by_either_address_while_connecting_or_connected() {
        let mac = Mac([0xAA, 0, 0, 0, 0, 0x01]);
        let mut connection = Connection::default();
        let epoch = connection.begin(device("aa:00:00:00:00:01"), i5());

        assert!(connection.holds(&device("AA:00:00:00:00:01")));
        assert!(connection.holds(&DeviceId { control: "uuid-1".to_owned(), audio: Some(mac) }));
        assert!(!connection.holds(&DeviceId { control: "uuid-2".to_owned(), audio: None }));

        assert!(connection.failed(epoch, "refused".to_owned()));
        assert!(!connection.holds(&device("AA:00:00:00:00:01")));
    }

    #[test]
    fn offers_spp_only_where_the_backend_and_the_model_both_allow_it() {
        let zircon = MODELS.iter().find(|m| m.id == "ZIRCON").unwrap();
        let mut connection = Connection::default();
        assert!(snapshot(&connection).transports.is_empty(), "no device, nothing to reconnect");

        connection.begin(device("AA:00:00:00:00:01"), zircon);
        let with_spp = HostFacts { spp: true, ..HostFacts::default() };
        let both = vec![TransportName::Gatt, TransportName::Spp];
        assert_eq!(connection.snapshot(1, &with_spp).transports, both);
        assert_eq!(snapshot(&connection).transports, [TransportName::Gatt]);

        connection.begin(device("AA:00:00:00:00:02"), i5());
        assert_eq!(connection.snapshot(1, &with_spp).transports, [TransportName::Gatt]);
    }

    #[test]
    fn the_companion_matches_the_address_in_any_case() {
        let mut connection = Connection::default();
        let facts = HostFacts {
            companions: Some(vec!["aa:00:00:00:00:01".to_owned()]),
            ..HostFacts::default()
        };
        assert_eq!(connection.snapshot(1, &facts).companion, None);

        connection.begin(device("AA:00:00:00:00:01"), i5());
        assert_eq!(connection.snapshot(1, &facts).companion, Some(true));
        connection.begin(device("AA:00:00:00:00:02"), i5());
        assert_eq!(connection.snapshot(1, &facts).companion, Some(false));
    }
}
