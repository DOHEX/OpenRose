//! `openrose --version`: the app's version (`app/nsh.json` `"version"`), so the CLI and the
//! app it ships with never disagree. build.yml sets `OPENROSE_VERSION` instead, for the
//! `-dev.<count>+g<commit>` version of a nightly or a manual run (packaging/dev-version.sh).

use std::{env, fs};

fn main() {
    println!("cargo::rerun-if-env-changed=OPENROSE_VERSION");
    let version = match env::var("OPENROSE_VERSION") {
        Ok(v) if !v.is_empty() => v,
        _ => {
            let manifest = "../app/nsh.json";
            println!("cargo::rerun-if-changed={manifest}");
            let text = fs::read_to_string(manifest).expect("read app/nsh.json");
            let json: serde_json::Value = serde_json::from_str(&text).expect("parse app/nsh.json");
            json["version"].as_str().expect("app/nsh.json has a \"version\" string").to_owned()
        }
    };
    println!("cargo::rustc-env=OPENROSE_VERSION={version}");
}
