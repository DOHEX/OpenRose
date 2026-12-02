//! A fake headphone that behaves like the i5 with multipoint off
//! (docs/architecture.md 12.6): one host at a time, and a connect from a
//! second host fails while the first holds it.

#![allow(dead_code)]

use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use rose_handoff::{AudioLink, PeerId};
use tokio::time::sleep;

pub const DEVICE: &str = "D1:02:03:04:14:87";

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

impl AudioLink for FakeAudio {
    async fn holding(&self, _device: &str) -> Result<bool, String> {
        Ok(self.headphone.holder() == Some(self.me))
    }

    async fn release(&self, _device: &str) -> Result<(), String> {
        sleep(Duration::from_millis(700)).await;
        let mut holder = self.headphone.holder.lock().unwrap();
        if *holder == Some(self.me) {
            *holder = None;
        }
        Ok(())
    }

    async fn acquire(&self, _device: &str) -> Result<(), String> {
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
