# fixtures

Test vectors and verification state shared by the workspace.

## validation.toml

One table per registry model (`rose_registry::MODELS`, keyed by `ModelSpec::id`),
one key per `rose_proto::Capability` the model offers (the variant name, e.g.
`NoiseMode`). The value is the highest verification level reached for that
model × capability:

| level | meaning |
|---|---|
| `static` | Derived from RoseLink's decompiled configuration and the research docs only. No device has confirmed it. The UI must show writes to these capabilities as experimental. |
| `read` | The device's reply for this capability was received and decoded on real hardware. Nothing was written. |
| `written` | A write was sent to real hardware and the device acknowledged it at the protocol level. This does not show the setting took effect. |
| `confirmed` | A write was followed by a read-back (or an observable change) showing the device applied it. |

Levels only go up. After a hardware test, raise the entry by hand and keep the
evidence (log, date, firmware) with the change. Never present `written` as "the
device did it"; only `confirmed` supports that wording.

Initial content: everything `static`, except the EARFREE_I5 capabilities read
live on 2026-10-18 (`read`; rose_reverse
`analysis/i5_live_validation_2026-10-18.json`).

### Maintenance

`cargo run -p xtask -- gen-validation` adds entries for new models or
capabilities and never lowers a level. It fails instead of dropping a
non-`static` entry whose capability left the registry; resolve that by hand.

`cargo test -p rose-registry` checks that every model and capability has exactly
one entry and that all levels are valid.

## Registry regeneration

`cargo run -p xtask -- gen-registry [--source <rose_reverse path>]` rewrites
`crates/rose-registry/src/generated.rs` (default source
`/home/dohex/Projects/rose_reverse`). The output is deterministic and its header
lists the SHA-256 of every input file.

Models split into prefix branches in the registry (OPENFREE, OPENFUN) share one
section, covering the union of their branches' capabilities.
