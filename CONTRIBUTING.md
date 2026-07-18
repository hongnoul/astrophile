# Contributing

Issues and PRs welcome. Useful contributions:

- New audit checks (each is ~15 lines in `src/audit.rs`: id, surface, weight, predicate, action text).
- New fix generators in `src/fix.rs` (drafts by default, never clobber existing files).
- Ecosystem packaging templates beyond PKGBUILD (nix flake, homebrew formula, deb).

Run `cargo test` before submitting: the integration tests in `tests/e2e.rs`
exercise every subcommand against a scratch repo and must stay green.
