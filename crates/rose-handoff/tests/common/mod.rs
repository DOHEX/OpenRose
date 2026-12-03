//! A fake headphone that behaves like the i5 with multipoint off
//! (docs/architecture.md 12.6): one host at a time, and a connect from a
//! second host fails while the first holds it.

#![allow(dead_code)]

use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use rose_handoff::{Headphone as Entry, Host, ModelKey, PeerId};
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
}
