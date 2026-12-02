//! Pairing and one handoff between two hosts over the real iroh network
//! (n0 discovery and relays). Needs internet: `cargo test -p rose-handoff
//! --test net -- --ignored`.

mod common;

use std::sync::Arc;
use std::sync::atomic::AtomicU8;
use std::time::Duration;

use common::{DEVICE, FakeAudio, Headphone, OK};
use rose_handoff::net::{Net, Paired, Ticket, generate_secret};
use rose_handoff::{Claimed, Config, Event};

#[test]
fn ticket_survives_text() {
    let addrs = [
        rose_handoff::net::TransportAddr::Relay("https://relay.example.org./".parse().unwrap()),
        rose_handoff::net::TransportAddr::Ip("192.168.1.20:51820".parse().unwrap()),
        rose_handoff::net::TransportAddr::Ip("[fe80::1]:51821".parse().unwrap()),
    ];
    let ticket =
        Ticket { peer: rose_handoff::PeerId([0xab; 32]), secret: [7; 16], addrs: addrs.into() };
    let text = ticket.to_string();
    assert_eq!(text.parse::<Ticket>(), Ok(ticket.clone()));
    let bare = Ticket { addrs: Default::default(), ..ticket };
    assert_eq!(bare.to_string().parse::<Ticket>(), Ok(bare));
    assert!(text.replacen(";r=", ";x=", 1).parse::<Ticket>().is_err());
    assert!("openrose-pair:zz".parse::<Ticket>().is_err());
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs internet"]
async fn pair_then_hand_off_over_iroh() {
    let a = Net::bind(generate_secret(), "laptop".into(), vec![]).await.unwrap();
    let b = Net::bind(generate_secret(), "phone".into(), vec![]).await.unwrap();
    let (a_id, b_id) = (a.net.id(), b.net.id());

    let ticket: Ticket = a.net.invite().await.to_string().parse().unwrap();
    let paired = tokio::time::timeout(Duration::from_secs(30), b.net.pair(&ticket)).await;
    assert_eq!(paired.unwrap(), Ok(Paired { peer: a_id, name: "laptop".into() }));
    let mut a_paired = a.paired;
    assert_eq!(a_paired.recv().await, Some(Paired { peer: b_id, name: "phone".into() }));
    assert!(b.net.pair(&ticket).await.is_err(), "a ticket works once");

    let headphone = Arc::new(Headphone::default());
    *headphone.holder.lock().unwrap() = Some(a_id);
    let audio =
        |me| FakeAudio { me, headphone: headphone.clone(), acquire: Arc::new(AtomicU8::new(OK)) };
    let node_a =
        rose_handoff::start(audio(a_id), a.net.clone(), a.incoming, Config::new(vec![b_id]));
    let node_b =
        rose_handoff::start(audio(b_id), b.net.clone(), b.incoming, Config::new(vec![a_id]));
    let mut a_events = node_a.events();
    let mut b_events = node_b.events();

    let claimed = node_b.claim(DEVICE).await.unwrap();

    let Claimed::Switched(s) = claimed else { panic!("{claimed:?}") };
    assert_eq!(s.from, Some(a_id));
    assert_eq!(headphone.holder(), Some(b_id));
    assert_eq!(a_events.recv().await.unwrap(), Event::Out { device: DEVICE.into(), to: b_id });
    eprintln!("A->B: release {:?}, connect {:?}", s.release, s.connect);

    // Reverse direction reuses the QUIC connection B opened to A: B must accept bi-streams on it.
    let back = node_a.claim(DEVICE).await.unwrap();
    let Claimed::Switched(s2) = back else { panic!("{back:?}") };
    assert_eq!(s2.from, Some(b_id));
    assert_eq!(headphone.holder(), Some(a_id));
    assert_eq!(b_events.recv().await.unwrap(), Event::In(s));
    assert_eq!(b_events.recv().await.unwrap(), Event::Out { device: DEVICE.into(), to: a_id });
    eprintln!("B->A: release {:?}, connect {:?}", s2.release, s2.connect);

    a.net.close().await;
    b.net.close().await;
}
