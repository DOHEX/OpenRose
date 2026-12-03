//! The roster's merge (`docs/architecture.md` 7.4): every replica that has
//! seen the same writes holds the same roster, whatever the order and however
//! often they were exchanged.

use proptest::prelude::*;
use rose_handoff::{Headphone, Member, ModelKey, PeerId, Roster};
use rose_session::Mac;

const A: PeerId = PeerId([1; 32]);
const B: PeerId = PeerId([2; 32]);
const C: PeerId = PeerId([3; 32]);
const I5: Mac = Mac([0x10, 0, 0, 0, 0, 0x01]);

fn member(name: &str) -> Member {
    Member { name: name.into() }
}

fn headphone(name: &str) -> Headphone {
    Headphone {
        model: ModelKey {
            id: "EARFREE_I5".into(),
            branch: None,
        },
        name: name.into(),
    }
}

fn names(roster: &Roster) -> Vec<(PeerId, String)> {
    roster
        .members()
        .map(|(peer, m)| (peer, m.name.clone()))
        .collect()
}

#[test]
fn a_member_learns_members_it_never_paired_with() {
    let mut a = Roster::default();
    a.set_member(A, A, member("laptop"));
    let mut b = Roster::default();
    b.set_member(B, B, member("phone"));
    b.set_member(B, C, member("tablet"));

    assert!(a.merge(&b));

    assert_eq!(
        names(&a),
        [(A, "laptop".into()), (B, "phone".into()), (C, "tablet".into())]
    );
}

#[test]
fn a_removal_is_not_undone_by_an_older_copy() {
    let mut a = Roster::default();
    a.set_member(A, C, member("tablet"));
    let stale = a.clone();
    let mut b = a.clone();
    b.remove_member(B, C);

    a.merge(&b);
    assert!(!a.merge(&stale));

    assert_eq!(a.member(C), None);
}

#[test]
fn a_write_after_seeing_a_removal_brings_the_entry_back() {
    let mut a = Roster::default();
    a.set_headphone(A, I5, headphone("i5"));
    let mut b = a.clone();
    b.forget_headphone(B, I5);
    a.merge(&b);

    a.set_headphone(A, I5, headphone("i5 again"));
    b.merge(&a);

    assert_eq!(b.headphone(I5), Some(&headphone("i5 again")));
}

#[test]
fn concurrent_writes_with_equal_clocks_resolve_by_peer() {
    let mut a = Roster::default();
    a.set_member(A, C, member("from A"));
    let mut b = Roster::default();
    b.set_member(B, C, member("from B"));

    let mut ab = a.clone();
    ab.merge(&b);
    let mut ba = b.clone();
    ba.merge(&a);

    assert_eq!(ab.member(C), Some(&member("from B")));
    assert_eq!(ab, ba);
}

#[test]
fn rewriting_the_same_value_changes_nothing() {
    let mut a = Roster::default();
    assert!(a.set_member(A, A, member("laptop")));
    let before = a.clone();

    assert!(!a.set_member(A, A, member("laptop")));
    assert!(!a.remove_member(A, B));

    assert_eq!(a, before);
}

/// One step of a random history: a replica writes, or one replica merges
/// another's roster.
#[derive(Debug, Clone)]
enum Op {
    Member { by: usize, peer: usize, name: Option<u8> },
    Headphone { by: usize, mac: u8, name: Option<u8> },
    Merge { into: usize, from: usize },
}

const PEERS: [PeerId; 3] = [A, B, C];

fn op() -> impl Strategy<Value = Op> {
    let replica = 0..PEERS.len();
    let name = prop::option::of(0..3u8);
    prop_oneof![
        (replica.clone(), replica.clone(), name.clone())
            .prop_map(|(by, peer, name)| Op::Member { by, peer, name }),
        (replica.clone(), 0..3u8, name).prop_map(|(by, mac, name)| Op::Headphone { by, mac, name }),
        (replica.clone(), replica).prop_map(|(into, from)| Op::Merge { into, from }),
    ]
}

fn run(ops: &[Op]) -> [Roster; 3] {
    let mut replicas: [Roster; 3] = Default::default();
    for op in ops {
        match *op {
            Op::Member { by, peer, name } => {
                let (roster, by, peer) = (&mut replicas[by], PEERS[by], PEERS[peer]);
                match name {
                    Some(n) => roster.set_member(by, peer, member(&n.to_string())),
                    None => roster.remove_member(by, peer),
                };
            }
            Op::Headphone { by, mac, name } => {
                let (roster, by, mac) = (&mut replicas[by], PEERS[by], Mac([0, 0, 0, 0, 0, mac]));
                match name {
                    Some(n) => roster.set_headphone(by, mac, headphone(&n.to_string())),
                    None => roster.forget_headphone(by, mac),
                };
            }
            Op::Merge { into, from } => {
                let other = replicas[from].clone();
                replicas[into].merge(&other);
            }
        }
    }
    replicas
}

fn merged(a: &Roster, b: &Roster) -> Roster {
    let mut out = a.clone();
    out.merge(b);
    out
}

proptest! {
    #[test]
    fn merge_is_commutative_associative_and_idempotent(ops in prop::collection::vec(op(), 0..40)) {
        let [a, b, c] = run(&ops);
        prop_assert_eq!(merged(&a, &b), merged(&b, &a));
        prop_assert_eq!(merged(&merged(&a, &b), &c), merged(&a, &merged(&b, &c)));
        prop_assert_eq!(merged(&a, &a), a.clone());
        prop_assert!(!merged(&a, &b).clone().merge(&b));
    }

    #[test]
    fn replicas_that_exchange_everything_agree(ops in prop::collection::vec(op(), 0..40)) {
        let [a, b, c] = run(&ops);
        let all = merged(&merged(&a, &b), &c);
        for one in [&a, &b, &c] {
            let mut synced = one.clone();
            synced.merge(&all);
            prop_assert_eq!(&synced, &all);
        }
    }

    #[test]
    fn a_local_write_wins_over_everything_already_seen(ops in prop::collection::vec(op(), 0..40)) {
        let [mut a, b, c] = run(&ops);
        a.merge(&b);
        a.merge(&c);
        a.set_member(A, C, member("last"));
        let mut b = b;
        b.merge(&a);
        b.merge(&c);
        prop_assert_eq!(b.member(C), Some(&member("last")));
    }
}
