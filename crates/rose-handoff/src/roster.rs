//! The roster: the group's member table and headphone table, which every
//! member may write and every member keeps a full copy of
//! (`docs/architecture.md` 7.4).
//!
//! Each entry carries the Lamport stamp of its last write; the larger stamp
//! wins, equal clocks are ordered by the writing peer. A removal keeps the
//! entry as a tombstone, so an older copy cannot bring it back, while a later
//! write can. Merging is commutative, associative and idempotent, so replicas
//! that have seen the same writes hold the same roster, whatever the order.

use std::collections::BTreeMap;

use rose_session::Mac;
use serde::{Deserialize, Serialize};

use crate::PeerId;
use crate::session_view::ModelKey;
use crate::wire::MacText;

/// The group's shared record.
///
/// Invariant: `clock` is at least every entry's stamp clock, so a write
/// stamped `clock + 1` is newer than everything this replica has seen. A
/// stamp is unique to one write: one peer never stamps two writes with the
/// same clock.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(into = "WireRoster", from = "WireRoster")]
pub struct Roster {
    clock: u64,
    members: BTreeMap<PeerId, Entry<Member>>,
    headphones: BTreeMap<Mac, Entry<Headphone>>,
}

/// A host in the group. Only the member itself renames it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Member {
    pub name: String,
}

/// A headphone some member has connected; any member can claim it, even one
/// that never connected it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Headphone {
    pub model: ModelKey,
    pub name: String,
}

/// When an entry was last written: the writer's Lamport clock, then the
/// writer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
struct Stamp {
    clock: u64,
    peer: PeerId,
}

/// The last write to one key; `value` is `None` after a removal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Entry<T> {
    at: Stamp,
    value: Option<T>,
}

/// The roster as sent and saved: lists, since JSON map keys are strings.
#[derive(Serialize, Deserialize)]
struct WireRoster {
    members: Vec<(PeerId, Entry<Member>)>,
    headphones: Vec<(MacText, Entry<Headphone>)>,
}

impl From<Roster> for WireRoster {
    fn from(r: Roster) -> Self {
        Self {
            members: r.members.into_iter().collect(),
            headphones: r.headphones.into_iter().map(|(m, e)| (MacText(m), e)).collect(),
        }
    }
}

/// The clock is not sent: every write stamps the incremented clock and a
/// merge takes the larger one, so it always equals the largest stamp.
impl From<WireRoster> for Roster {
    fn from(w: WireRoster) -> Self {
        let members: BTreeMap<_, _> = w.members.into_iter().collect();
        let headphones: BTreeMap<_, _> =
            w.headphones.into_iter().map(|(m, e)| (m.0, e)).collect();
        let clock = members
            .values()
            .map(|e| e.at.clock)
            .chain(headphones.values().map(|e| e.at.clock))
            .max()
            .unwrap_or(0);
        Self { clock, members, headphones }
    }
}

impl Roster {
    /// The live members, ordered by peer.
    pub fn members(&self) -> impl Iterator<Item = (PeerId, &Member)> {
        live(&self.members)
    }

    pub fn member(&self, peer: PeerId) -> Option<&Member> {
        self.members.get(&peer)?.value.as_ref()
    }

    /// The live headphones, ordered by address.
    pub fn headphones(&self) -> impl Iterator<Item = (Mac, &Headphone)> {
        live(&self.headphones)
    }

    pub fn headphone(&self, mac: Mac) -> Option<&Headphone> {
        self.headphones.get(&mac)?.value.as_ref()
    }

    /// Whether `peer` was a member and has been removed since: the removed
    /// host clears its roster on learning this.
    pub fn is_removed(&self, peer: PeerId) -> bool {
        self.members.get(&peer).is_some_and(|e| e.value.is_none())
    }

    /// Every peer with a member entry, removed ones included: the hosts
    /// whose conversations to accept, so a removed host that was offline
    /// still learns it was removed.
    pub fn known_peers(&self) -> impl Iterator<Item = PeerId> {
        self.members.keys().copied()
    }

    /// Writes `peer`'s member entry as `by`. Returns whether anything
    /// changed; rewriting the live value is a no-op.
    pub fn set_member(&mut self, by: PeerId, peer: PeerId, member: Member) -> bool {
        write(&mut self.clock, &mut self.members, by, peer, Some(member))
    }

    /// Removes `peer` (or, with `peer == by`, leaves the group).
    pub fn remove_member(&mut self, by: PeerId, peer: PeerId) -> bool {
        write(&mut self.clock, &mut self.members, by, peer, None)
    }

    pub fn set_headphone(&mut self, by: PeerId, mac: Mac, headphone: Headphone) -> bool {
        write(&mut self.clock, &mut self.headphones, by, mac, Some(headphone))
    }

    pub fn forget_headphone(&mut self, by: PeerId, mac: Mac) -> bool {
        write(&mut self.clock, &mut self.headphones, by, mac, None)
    }

    /// Folds `other` into this roster. Returns whether anything changed.
    pub fn merge(&mut self, other: &Roster) -> bool {
        let clock = self.clock.max(other.clock);
        let changed = clock != self.clock;
        self.clock = clock;
        let members = merge_table(&mut self.members, &other.members);
        let headphones = merge_table(&mut self.headphones, &other.headphones);
        changed | members | headphones
    }
}

fn live<K: Copy, T>(table: &BTreeMap<K, Entry<T>>) -> impl Iterator<Item = (K, &T)> {
    table
        .iter()
        .filter_map(|(k, e)| Some((*k, e.value.as_ref()?)))
}

fn write<K: Ord, T: PartialEq>(
    clock: &mut u64,
    table: &mut BTreeMap<K, Entry<T>>,
    by: PeerId,
    key: K,
    value: Option<T>,
) -> bool {
    let unchanged = match table.get(&key) {
        Some(entry) => entry.value == value,
        // Removing what was never there leaves nothing to remember.
        None => value.is_none(),
    };
    if unchanged {
        return false;
    }
    *clock += 1;
    let at = Stamp { clock: *clock, peer: by };
    table.insert(key, Entry { at, value });
    true
}

fn merge_table<K: Ord + Copy, T: Clone>(
    table: &mut BTreeMap<K, Entry<T>>,
    other: &BTreeMap<K, Entry<T>>,
) -> bool {
    let mut changed = false;
    for (key, theirs) in other {
        if table.get(key).is_none_or(|ours| theirs.at > ours.at) {
            table.insert(*key, theirs.clone());
            changed = true;
        }
    }
    changed
}
