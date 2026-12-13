//! A fake headphone that behaves like the i5 with multipoint off
//! (docs/hardware-log.md, 流转): one host at a time, and a connect from a
//! second host fails while the first holds it.

#![allow(dead_code)]

use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use rose_handoff::{
    Executed, Headphone as Entry, Host, LogKind, LogRecord, ModelKey, Outcome, PeerId,
    RemoteCommand,
};
use rose_session::Mac;
use tokio::time::sleep;

pub const MAC: Mac = Mac([0xD1, 0x02, 0x03, 0x04, 0x14, 0x87]);

/// The roster entry for [`MAC`].
pub fn i5() -> Entry {
    Entry { model: ModelKey { id: "EARFREE_I5".into(), branch: None }, name: "i5".into() }
}

#[derive(Default)]
pub struct Headphone {
    pub holder: Mutex<Option<PeerId>>,
    /// Remote commands run: by which host, for which, the command.
    pub ran: Mutex<Vec<(PeerId, PeerId, rose_proto::Command)>>,
    /// Remote commands never finish.
    pub hang_commands: AtomicBool,
}

impl Headphone {
    pub fn holder(&self) -> Option<PeerId> {
        *self.holder.lock().unwrap()
    }
}

pub const OK: u8 = 0;
pub const REFUSE: u8 = 1;
pub const HANG: u8 = 2;

pub struct FakeAudio {
    pub me: PeerId,
    pub headphone: Arc<Headphone>,
    /// How the next acquires behave: OK, REFUSE (page timeout), HANG.
    pub acquire: Arc<AtomicU8>,
}

impl Host for FakeAudio {
    async fn holding(&self, _mac: Mac) -> Result<bool, String> {
        Ok(self.headphone.holder() == Some(self.me))
    }

    async fn release(&self, _mac: Mac) -> Result<(), String> {
        sleep(Duration::from_millis(700)).await;
        let mut holder = self.headphone.holder.lock().unwrap();
        if *holder == Some(self.me) {
            *holder = None;
        }
        Ok(())
    }

    async fn acquire(&self, _mac: Mac) -> Result<(), String> {
        match self.acquire.load(Ordering::SeqCst) {
            HANG => std::future::pending().await,
            REFUSE => {
                sleep(Duration::from_secs(5)).await;
                Err("page timeout".into())
            }
            _ => {
                sleep(Duration::from_millis(500)).await;
                let mut holder = self.headphone.holder.lock().unwrap();
                match *holder {
                    Some(other) if other != self.me => Err("br-connection-busy".into()),
                    _ => {
                        *holder = Some(self.me);
                        Ok(())
                    }
                }
            }
        }
    }

    async fn execute(&self, from: PeerId, _mac: Mac, command: RemoteCommand) -> Option<Executed> {
        if self.headphone.holder() != Some(self.me) {
            return None;
        }
        if self.headphone.hang_commands.load(Ordering::SeqCst) {
            std::future::pending::<()>().await;
        }
        sleep(Duration::from_millis(300)).await;
        self.headphone.ran.lock().unwrap().push((self.me, from, command.command()));
        let log = vec![LogRecord { kind: LogKind::Tx, at_ms: 0, hex: "aa".into(), note: None }];
        Some(Executed { outcome: Outcome::Confirmed, log })
    }
}
