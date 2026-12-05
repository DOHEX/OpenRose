# fixtures

Data shared by the workspace and the website.

## models.toml

The model catalog the website's model table reads: one table per registry
model (`rose_registry::MODELS`, keyed by `ModelSpec::id`), with the
`rose_proto::Capability` variant names it offers in `capabilities`. The comment
above each section carries the RoseLink name and protocol family. Models split
into prefix branches in the registry (OPENFREE, OPENFUN) share one section,
covering the union of their branches' capabilities.

Every capability listed is live in the app; there are no per-capability
verification levels. Problems come back as user reports with the raw log
(`.github/ISSUE_TEMPLATE/device-problem.yml`).

`cargo test -p rose-registry` checks that the file lists exactly the registry's
models and capabilities.

## Registry regeneration

`cargo run -p xtask -- gen-registry [--source <rose_reverse path>]` rewrites
`crates/rose-registry/src/generated.rs` and `fixtures/models.toml` (default
source: the sibling `../rose_reverse`, or `ROSE_REVERSE_DIR`). The output is
deterministic and the registry's header lists the SHA-256 of every input file.
