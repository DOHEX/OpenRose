//! Verification level per model and capability, from `fixtures/validation.toml`.
//!
//! The file is embedded at build time, so the app shows exactly the levels the
//! repository records; nothing is inferred at run time.

use std::collections::BTreeMap;
use std::sync::OnceLock;

use crate::names::{Cap, ValidationLevel};

const SOURCE: &str = include_str!("../../../../fixtures/validation.toml");

type Table = BTreeMap<String, BTreeMap<Cap, ValidationLevel>>;

fn parse(source: &str) -> Result<Table, String> {
    let root: toml::Table = source
        .parse()
        .map_err(|e| format!("validation.toml: {e}"))?;
    let mut table = Table::new();
    for (model, section) in root {
        let toml::Value::Table(section) = section else {
            return Err(format!("validation.toml: `{model}` is not a table"));
        };
        let mut levels = BTreeMap::new();
        for (name, value) in section {
            let cap = Cap::ALL
                .into_iter()
                .find(|cap| format!("{cap:?}") == name)
                .ok_or_else(|| {
                    format!("validation.toml: [{model}] has unknown capability `{name}`")
                })?;
            let level = value
                .as_str()
                .and_then(ValidationLevel::parse)
                .ok_or_else(|| format!("validation.toml: [{model}] {name} is not a level"))?;
            levels.insert(cap, level);
        }
        table.insert(model, levels);
    }
    Ok(table)
}

fn table() -> &'static Table {
    static TABLE: OnceLock<Table> = OnceLock::new();
    TABLE.get_or_init(|| {
        parse(SOURCE).expect("fixtures/validation.toml is checked by rose-registry's tests")
    })
}

/// The recorded levels of one registry id (`ModelSpec::id`), in capability order.
/// Branches of one id share a section.
pub fn levels(model_id: &str) -> Vec<(Cap, ValidationLevel)> {
    table()
        .get(model_id)
        .map(|m| m.iter().map(|(c, l)| (*c, *l)).collect())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_embedded_file_parses_and_covers_every_registered_model() {
        let table = parse(SOURCE).unwrap();
        for model in rose_registry::MODELS {
            assert!(
                table.contains_key(model.id),
                "{} missing from validation.toml",
                model.id
            );
        }
    }

    #[test]
    fn i5_has_read_levels_except_find_device() {
        let i5 = levels("EARFREE_I5");
        let level = |cap| i5.iter().find(|(c, _)| *c == cap).map(|(_, l)| *l);
        assert_eq!(level(Cap::Battery), Some(ValidationLevel::Read));
        assert_eq!(level(Cap::NoiseMode), Some(ValidationLevel::Read));
        assert_eq!(level(Cap::FindDevice), Some(ValidationLevel::Static));
        assert_eq!(level(Cap::CustomEq), None);
    }

    #[test]
    fn an_unknown_capability_is_an_error() {
        assert!(parse("[X]\nNoSuchThing = \"static\"\n").is_err());
        assert!(parse("[X]\nBattery = \"maybe\"\n").is_err());
    }
}
