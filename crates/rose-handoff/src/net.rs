//! The iroh adapter for [`Network`], and pairing (`docs/architecture.md` 7.3).
//!
//! Hosts are dialled by their ed25519 key alone: n0's DNS discovery and relays
//! find the path (direct on a LAN or after hole punching, relayed otherwise).
//! Each conversation (a member's sync conversation, or one claim) is one QUIC
//! bi-stream of length-prefixed JSON [`Frame`]s on the one connection between
//! two hosts; the conversation ends when either side finishes its stream.
//! Connections are accepted from the hosts the node names in
//! [`Network::set_members`] only. Pairing uses a one-time [`Ticket`] (shown
//! as a QR code, see [`Net::invite`]): the host that scans it dials the
//! inviter, proves the ticket's secret, and both accept each other; the app
//! then adds the other host to the roster.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::fmt;
use std::str::FromStr;
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};

use iroh::endpoint::{Connection, RecvStream, SendStream, presets};
use iroh::{Endpoint, EndpointAddr, EndpointId, SecretKey};

pub use iroh::TransportAddr;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use tokio::io::AsyncReadExt;
use tokio::sync::mpsc;

use crate::{Conversation, Frame, Network, PeerId};

pub const HANDOFF_ALPN: &[u8] = b"openrose/handoff/2";
pub const PAIR_ALPN: &[u8] = b"openrose/pair/2";
const MAX_FRAME: usize = 64 * 1024;
const INVITE_TTL: Duration = Duration::from_secs(10 * 60);
/// How long [`Net::invite`] waits for a relay; without one (no internet) the
/// ticket carries the LAN addresses only.
const ONLINE_WAIT: Duration = Duration::from_secs(5);
const PAIR_TIMEOUT: Duration = Duration::from_secs(30);

/// A new 32-byte identity secret; the host keeps it for good, its public key
/// is the host's [`PeerId`].
pub fn generate_secret() -> [u8; 32] {
    SecretKey::generate().to_bytes()
}

/// A one-time pairing invitation: the inviter's key, a secret, and where the
/// inviter can be reached (its relay and direct addresses), so pairing does
/// not wait for the inviter's DNS record and works on a LAN without internet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ticket {
    pub peer: PeerId,
    pub secret: [u8; 16],
    pub addrs: BTreeSet<TransportAddr>,
}

/// `openrose-pair:<hex key><hex secret>` then `;r=<relay url>` / `;i=<ip:port>`
/// per address.
const TICKET_PREFIX: &str = "openrose-pair:";

impl fmt::Display for Ticket {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(TICKET_PREFIX)?;
        self.peer.0.iter().chain(&self.secret).try_for_each(|b| write!(f, "{b:02x}"))?;
        self.addrs.iter().try_for_each(|a| match a {
            TransportAddr::Relay(url) => write!(f, ";r={url}"),
            TransportAddr::Ip(ip) => write!(f, ";i={ip}"),
            _ => Ok(()),
        })
    }
}

impl FromStr for Ticket {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let body = s.trim().strip_prefix(TICKET_PREFIX).ok_or("not an OpenRose pairing code")?;
        let mut parts = body.split(';');
        let hex = parts.next().unwrap_or_default();
        if hex.len() != 96 || !hex.is_ascii() {
            return Err("pairing code has the wrong length".into());
        }
        let mut bytes = [0u8; 48];
        for (b, pair) in bytes.iter_mut().zip(hex.as_bytes().chunks(2)) {
            let digits = std::str::from_utf8(pair).map_err(|e| e.to_string())?;
            *b = u8::from_str_radix(digits, 16).map_err(|_| "pairing code is not hex")?;
        }
        let addrs = parts
            .map(|p| match p.split_once('=') {
                Some(("r", url)) => {
                    url.parse().map(TransportAddr::Relay).map_err(|e| e.to_string())
                }
                Some(("i", ip)) => ip.parse().map(TransportAddr::Ip).map_err(|e| e.to_string()),
                _ => Err(format!("unknown pairing code part {p:?}")),
            })
            .collect::<Result<_, _>>()?;
        let (peer, secret) = bytes.split_at(32);
        let peer = PeerId(peer.try_into().unwrap());
        Ok(Self { peer, secret: secret.try_into().unwrap(), addrs })
    }
}

/// A host that joined the group through pairing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Paired {
    pub peer: PeerId,
    pub name: String,
}

#[derive(Serialize, Deserialize)]
struct PairRequest {
    secret: [u8; 16],
    name: String,
}

#[derive(Serialize, Deserialize)]
enum PairAnswer {
    Welcome { name: String },
    Rejected,
}

/// What [`Net::bind`] returns: the network, the conversations group members
/// open with this host (for [`crate::start`]), and hosts that paired with
/// this host by scanning its ticket (persist them as group members).
pub struct Bound {
    pub net: Net,
    pub incoming: mpsc::Receiver<(PeerId, Conversation)>,
    pub paired: mpsc::Receiver<Paired>,
}

/// This host on the iroh network. Cheap to clone.
#[derive(Clone)]
pub struct Net {
    inner: Arc<Inner>,
}

struct Inner {
    endpoint: Endpoint,
    name: String,
    members: RwLock<HashSet<PeerId>>,
    conns: tokio::sync::Mutex<HashMap<PeerId, Connection>>,
    invites: Mutex<Vec<([u8; 16], Instant)>>,
    incoming: mpsc::Sender<(PeerId, Conversation)>,
    paired: mpsc::Sender<Paired>,
}

fn peer_of(conn: &Connection) -> PeerId {
    PeerId(*conn.remote_id().as_bytes())
}

fn endpoint_id(peer: PeerId) -> Result<EndpointId, String> {
    EndpointId::from_bytes(&peer.0).map_err(|e| format!("{peer}: {e}"))
}

impl Net {
    /// Binds this host's endpoint. `name` is shown to hosts that pair with it.
    pub async fn bind(secret: [u8; 32], name: String) -> Result<Bound, String> {
        let endpoint = Endpoint::builder(presets::N0)
            .secret_key(SecretKey::from_bytes(&secret))
            .alpns(vec![HANDOFF_ALPN.to_vec(), PAIR_ALPN.to_vec()])
            .bind()
            .await
            .map_err(|e| format!("iroh bind: {e}"))?;
        let (incoming_tx, incoming) = mpsc::channel(8);
        let (paired_tx, paired) = mpsc::channel(4);
        let inner = Arc::new(Inner {
            endpoint,
            name,
            members: Default::default(),
            conns: Default::default(),
            invites: Default::default(),
            incoming: incoming_tx,
            paired: paired_tx,
        });
        tokio::spawn(accept_loop(inner.clone()));
        Ok(Bound { net: Self { inner }, incoming, paired })
    }

    pub fn id(&self) -> PeerId {
        PeerId(*self.inner.endpoint.id().as_bytes())
    }

    /// A new one-time ticket, valid for 10 minutes. Waits up to 5 s for this
    /// host to reach its relay, so the ticket includes it.
    pub async fn invite(&self) -> Ticket {
        let _ = tokio::time::timeout(ONLINE_WAIT, self.inner.endpoint.online()).await;
        // The first half of a fresh ed25519 secret: 16 bytes from the OS RNG.
        let secret: [u8; 16] = SecretKey::generate().to_bytes()[..16].try_into().unwrap();
        {
            let mut invites = self.inner.invites.lock().unwrap();
            invites.retain(|(_, at)| at.elapsed() < INVITE_TTL);
            invites.push((secret, Instant::now()));
        }
        Ticket { peer: self.id(), secret, addrs: self.inner.endpoint.addr().addrs }
    }

    /// Pairs with the host that issued `ticket`; on success it is a group
    /// member here (persist it) and this host is one there.
    pub async fn pair(&self, ticket: &Ticket) -> Result<Paired, String> {
        let work = async {
            let addr = EndpointAddr::from_parts(endpoint_id(ticket.peer)?, ticket.addrs.clone());
            let conn = self
                .inner
                .endpoint
                .connect(addr, PAIR_ALPN)
                .await
                .map_err(|e| format!("connect: {e}"))?;
            let (mut send, mut recv) = conn.open_bi().await.map_err(|e| format!("stream: {e}"))?;
            let request = PairRequest { secret: ticket.secret, name: self.inner.name.clone() };
            write_frame(&mut send, &request).await?;
            let answer = read_frame::<PairAnswer>(&mut recv).await?;
            let _ = send.finish();
            conn.close(0u32.into(), b"paired");
            match answer {
                PairAnswer::Welcome { name } => Ok(Paired { peer: ticket.peer, name }),
                PairAnswer::Rejected => {
                    Err("the pairing code was not accepted (expired or used)".to_owned())
                }
            }
        };
        let paired = tokio::time::timeout(PAIR_TIMEOUT, work)
            .await
            .map_err(|_| format!("no answer within {PAIR_TIMEOUT:?}"))??;
        self.inner.members.write().unwrap().insert(paired.peer);
        Ok(paired)
    }

    /// Closes all connections; the node's incoming channel then ends.
    pub async fn close(&self) {
        self.inner.endpoint.close().await;
    }

    /// Tells the endpoint the host's network changed: it rebinds its sockets, resets its DNS
    /// resolver and finds its addresses again. Android does not let native code see network
    /// changes, so its Java host reports them; elsewhere iroh notices on its own.
    ///
    /// Cached connections are closed too: one made on the old network still carried this
    /// host's frames to the peer, but the peer's answers went down the old path and were lost
    /// (seen moving from mobile data to Wi-Fi). The next conversation dials again.
    pub async fn network_change(&self) {
        self.inner.endpoint.network_change().await;
        for (_, conn) in self.inner.conns.lock().await.drain() {
            conn.close(0u32.into(), b"network changed");
        }
    }

    /// A live connection to `peer`: the cached one, or a new one.
    async fn connection(&self, peer: PeerId, fresh: bool) -> Result<Connection, String> {
        let mut conns = self.inner.conns.lock().await;
        if !fresh
            && let Some(conn) = conns.get(&peer)
            && conn.close_reason().is_none()
        {
            return Ok(conn.clone());
        }
        let conn = self
            .inner
            .endpoint
            .connect(endpoint_id(peer)?, HANDOFF_ALPN)
            .await
            .map_err(|e| format!("connect {peer}: {e}"))?;
        conns.insert(peer, conn.clone());
        drop(conns);
        // The remote host reuses this connection for its own claims back to us, so accept
        // bi-streams on outbound connections just like inbound ones.
        tokio::spawn(serve_streams(self.inner.clone(), peer, conn.clone()));
        Ok(conn)
    }
}

impl Network for Net {
    async fn open(&self, peer: PeerId) -> Result<Conversation, String> {
        if !self.inner.members.read().unwrap().contains(&peer) {
            return Err(format!("{peer} is not in the group"));
        }
        let conn = self.connection(peer, false).await?;
        let (send, recv) = match conn.open_bi().await {
            Ok(streams) => streams,
            // The cached connection died without us noticing: dial again once.
            Err(_) => self
                .connection(peer, true)
                .await?
                .open_bi()
                .await
                .map_err(|e| format!("stream to {peer}: {e}"))?,
        };
        let (mine, theirs) = Conversation::pair();
        bridge(send, recv, theirs);
        Ok(mine)
    }

    /// Connections to hosts no longer named are closed.
    fn set_members(&self, members: Vec<PeerId>) {
        let members: HashSet<PeerId> = members.into_iter().collect();
        *self.inner.members.write().unwrap() = members.clone();
        let inner = self.inner.clone();
        tokio::spawn(async move {
            inner.conns.lock().await.retain(|peer, conn| {
                let keep = members.contains(peer);
                if !keep {
                    conn.close(0u32.into(), b"removed from the group");
                }
                keep
            });
        });
    }
}

async fn accept_loop(inner: Arc<Inner>) {
    while let Some(incoming) = inner.endpoint.accept().await {
        let inner = inner.clone();
        tokio::spawn(async move {
            let Ok(conn) = incoming.await else { return };
            let peer = peer_of(&conn);
            if conn.alpn() == PAIR_ALPN {
                accept_pair(&inner, peer, conn).await;
            } else if inner.members.read().unwrap().contains(&peer) {
                serve(inner, peer, conn).await;
            } else {
                conn.close(1u32.into(), b"not in the group");
            }
        });
    }
}

/// Hands every stream a member opens to the node; the connection is also
/// reused for this host's own conversations with the member.
async fn serve(inner: Arc<Inner>, peer: PeerId, conn: Connection) {
    {
        let mut conns = inner.conns.lock().await;
        let replace = conns.get(&peer).is_none_or(|c| c.close_reason().is_some());
        if replace {
            conns.insert(peer, conn.clone());
        }
    }
    serve_streams(inner, peer, conn).await;
}

async fn serve_streams(inner: Arc<Inner>, peer: PeerId, conn: Connection) {
    while let Ok((send, recv)) = conn.accept_bi().await {
        let (mine, theirs) = Conversation::pair();
        bridge(send, recv, theirs);
        if inner.incoming.send((peer, mine)).await.is_err() {
            break;
        }
    }
}

async fn accept_pair(inner: &Inner, peer: PeerId, conn: Connection) {
    let work = async {
        let (mut send, mut recv) = conn.accept_bi().await.map_err(|e| e.to_string())?;
        let request = read_frame::<PairRequest>(&mut recv).await?;
        let valid = {
            let mut invites = inner.invites.lock().unwrap();
            let found = invites
                .iter()
                .position(|(s, at)| *s == request.secret && at.elapsed() < INVITE_TTL);
            found.map(|i| invites.swap_remove(i)).is_some()
        };
        let answer = if valid {
            PairAnswer::Welcome { name: inner.name.clone() }
        } else {
            PairAnswer::Rejected
        };
        if valid {
            inner.members.write().unwrap().insert(peer);
        }
        write_frame(&mut send, &answer).await?;
        let _ = send.finish();
        conn.closed().await;
        Ok::<_, String>(valid.then_some(Paired { peer, name: request.name }))
    };
    if let Ok(Ok(Some(paired))) = tokio::time::timeout(PAIR_TIMEOUT, work).await {
        let _ = inner.paired.send(paired).await;
    }
}

/// Connects a QUIC bi-stream to the node's half of a conversation.
fn bridge(mut send: SendStream, mut recv: RecvStream, conv: Conversation) {
    let Conversation { tx, mut rx } = conv;
    tokio::spawn(async move {
        while let Some(msg) = rx.recv().await {
            if write_frame(&mut send, &msg).await.is_err() {
                return;
            }
        }
        let _ = send.finish();
    });
    tokio::spawn(async move {
        while let Ok(msg) = read_frame::<Frame>(&mut recv).await {
            if tx.send(msg).await.is_err() {
                break;
            }
        }
    });
}

async fn write_frame<T: Serialize>(send: &mut SendStream, value: &T) -> Result<(), String> {
    let body = serde_json::to_vec(value).map_err(|e| e.to_string())?;
    let len = u32::try_from(body.len()).map_err(|e| e.to_string())?;
    send.write_all(&len.to_be_bytes()).await.map_err(|e| e.to_string())?;
    send.write_all(&body).await.map_err(|e| e.to_string())
}

async fn read_frame<T: DeserializeOwned>(recv: &mut RecvStream) -> Result<T, String> {
    let mut len = [0u8; 4];
    AsyncReadExt::read_exact(recv, &mut len).await.map_err(|e| e.to_string())?;
    let len = u32::from_be_bytes(len) as usize;
    if len > MAX_FRAME {
        return Err(format!("frame of {len} bytes"));
    }
    let mut body = vec![0u8; len];
    AsyncReadExt::read_exact(recv, &mut body).await.map_err(|e| e.to_string())?;
    serde_json::from_slice(&body).map_err(|e| e.to_string())
}
