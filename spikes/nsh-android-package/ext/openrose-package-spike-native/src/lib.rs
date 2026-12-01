//! Spike: does Rust in an `nsh package` APK run without any NshView, and does
//! the UI see the same Rust state as a foreground service in that process?
//!
//! `SpikeService` (Java, `android/spike-host`) calls `SpikeNative.startCore`,
//! which starts a Tokio runtime here that ticks once a second and calls the
//! service back (`onTick`) to update its notification. TSX reads the same
//! statics through `Spike`.

use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};

use nsh_core::prelude::*;

static TICKS: AtomicU32 = AtomicU32::new(0);
static STARTED_BY: Mutex<String> = Mutex::new(String::new());

/// What App.tsx imports from `openrose-package-spike-native`.
#[native_module("openrose-package-spike-native")]
fn native(registry: &mut Registry) {
    registry.module::<Spike>();
}

/// The core's state as the service left it.
#[module]
pub struct Spike;

#[module]
impl Spike {
    /// Seconds the core has ticked since the service started it (0: not started).
    pub fn ticks() -> u32 {
        TICKS.load(Ordering::Relaxed)
    }

    /// Who started the core, and the process id it runs in.
    pub fn started_by() -> String {
        STARTED_BY.lock().unwrap().clone()
    }

    /// This process's id, to compare with the service's.
    pub fn pid() -> u32 {
        std::process::id()
    }
}

fn start(who: &str) -> bool {
    let mut started = STARTED_BY.lock().unwrap();
    if !started.is_empty() {
        return false;
    }
    *started = format!("{who} in pid {}", std::process::id());
    true
}

#[cfg(target_os = "android")]
mod android {
    use std::sync::atomic::Ordering;
    use std::time::Duration;

    use jni::JNIEnv;
    use jni::objects::{GlobalRef, JClass, JObject, JValue};

    use super::{TICKS, start};

    /// `io.github.dohex.openrose.spike.host.SpikeNative.startCore(SpikeService)`.
    #[unsafe(no_mangle)]
    pub extern "system" fn Java_io_github_dohex_openrose_spike_host_SpikeNative_startCore(
        env: JNIEnv,
        _class: JClass,
        service: JObject,
    ) {
        if !start("SpikeService") {
            return;
        }
        let vm = env.get_java_vm().expect("JavaVM");
        let service: GlobalRef = env.new_global_ref(service).expect("global ref");
        std::thread::spawn(move || {
            let runtime = tokio::runtime::Builder::new_current_thread().enable_time().build().unwrap();
            runtime.block_on(async move {
                let mut env = vm.attach_current_thread_permanently().expect("attach");
                loop {
                    tokio::time::sleep(Duration::from_secs(1)).await;
                    let n = TICKS.fetch_add(1, Ordering::Relaxed) + 1;
                    let call = env.call_method(service.as_obj(), "onTick", "(I)V", &[JValue::Int(n as i32)]);
                    if call.is_err() {
                        let _ = env.exception_clear();
                    }
                }
            });
        });
    }
}
