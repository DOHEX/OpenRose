//! What group members send each other (`docs/architecture.md` 7.4): length-
//! prefixed JSON [`Frame`]s over conversations.
//!
//! A member keeps one sync conversation with every other online member: it
//! opens with `Hello` both ways, then carries the roster and the sender's
//! held headphones whenever they change. A claim is a conversation of its own
//! (7.2): B sends `Claim`, then `Done` or `Failed`; A answers `Releasing` (or
//! `NotHolding` / `Busy` / `Refused`), `Released` (or `Refused`), and
//! `Restored` after `Failed`. A remote command is one too: B sends `Command`,
//! A answers `Applied`, `NotHolding` or `Busy`.

use std::fmt;

use rose_session::Mac;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::{Executed, Held, RemoteCommand, Roster};

/// One message between group members; opaque outside the node.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Frame(pub(crate) Msg);

impl fmt::Debug for Frame {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) enum Msg {
    /// The first message each way: the sender's roster and held headphones.
    Hello {
        roster: Roster,
        held: Vec<Held>,
    },
    Roster(Roster),
    Held(Vec<Held>),

    /// B wants the headphone at `mac`.
    Claim {
        mac: MacText,
    },
    /// A holds it and is releasing it.
    Releasing,
    /// A has taken its audio link down; B may connect.
    Released,
    NotHolding,
    /// A is in another handoff.
    Busy,
    /// A could not check or release its link and keeps the headphone.
    Refused {
        reason: String,
    },
    /// B has connected.
    Done,
    /// B could not connect; A should connect again.
    Failed {
        reason: String,
    },
    /// A's attempt to connect again after `Failed`.
    Restored {
        ok: bool,
    },
    /// B asks the holder's session to run `command` on `mac`.
    Command {
        mac: MacText,
        command: RemoteCommand,
    },
    /// A ran it.
    Applied(Executed),
}

/// A [`Mac`] in its text form on the wire.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct MacText(pub Mac);

impl Serialize for MacText {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        mac_text::serialize(&self.0, s)
    }
}

impl<'de> Deserialize<'de> for MacText {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        mac_text::deserialize(d).map(Self)
    }
}

/// `#[serde(with = "mac_text")]` for a [`Mac`] field.
pub(crate) mod mac_text {
    use rose_session::Mac;
    use serde::{Deserialize, Deserializer, Serializer, de};

    pub fn serialize<S: Serializer>(mac: &Mac, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(mac)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Mac, D::Error> {
        String::deserialize(d)?.parse().map_err(de::Error::custom)
    }
}
