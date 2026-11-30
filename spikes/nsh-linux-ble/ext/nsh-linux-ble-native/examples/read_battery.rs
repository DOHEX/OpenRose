//! Runs the nshm's BLE logic with no NSH around it: `cargo run --example read_battery`.
use std::time::Duration;

use nsh_linux_ble_native::ble;

#[tokio::main]
async fn main() {
    match ble::read_battery(Duration::from_secs(20)).await {
        Ok(r) => {
            println!("{r:#?}");
            println!("{}", ble::describe(&r));
        }
        Err(e) => {
            eprintln!("FAILED: {e}");
            std::process::exit(1);
        }
    }
}
