#!/bin/sh

set -eux

# Downgrade reqwest v0.12.x in Cargo.toml to v0.11.11.
cargo remove --dev reqwest
cargo add --dev reqwest@0.11.11 --no-default-features --features rustls-tls

# Require `parking_lot` v0.12.x. This is a no-op while `Cargo.toml` has
# `parking_lot = "0.12"`. If `Cargo.toml` allows v0.13 (e.g. `">=0.12, <0.14"`),
# Cargo selects v0.13, which requires Rust 1.95 and is edition 2024. In addition,
# `tokio` still depends on v0.12, so two versions get into the dependency tree and
# the `parking_lot` pin below fails with "There are multiple `parking_lot`
# packages in your project".
cargo add parking_lot@0.12

# Pin some dependencies to specific versions for the MSRV.
cargo update -p url --precise 2.5.2
cargo update -p actix-rt --precise 2.10.0
# `actix-macros` v0.2.5 requires Rust 1.88. Pin to the last 1.71.1-compatible
# release.
cargo update -p actix-macros --precise 0.2.4
# `tokio-util` v0.7.20+ requires `tokio = "^1.51"`, so this pin must run before
# the `tokio` pin below. Otherwise, the `tokio` pin fails with "failed to select a
# version for the requirement `tokio = "^1.51.0"`".
cargo update -p tokio-util --precise 0.7.16
cargo update -p tokio --precise 1.47.1
cargo update -p tokio-rustls --precise 0.24.1
cargo update -p mio --precise 1.0.4
# `encoding_rs` v0.8.40+ is edition 2024. Pin to the last edition-2018 release.
# (It is a dependency of `reqwest`.)
cargo update -p encoding_rs --precise 0.8.35
# `ahash` v0.8.13+ depends on `getrandom` v0.4, which is edition 2024. Pin to the
# last release that depends on `getrandom` v0.3.
cargo update -p ahash --precise 0.8.12
# `trybuild` v1.0.106+ requires `toml = "^0.9"`, and v1.0.118 additionally bumped
# its own crate to edition 2024. Both pull in edition-2024 manifests (the `toml`
# 1.x stack, `serde_spanned` 1.x, `toml_parser`, `toml_writer`, ...) that Cargo
# 1.71.1 cannot even parse ("this version of Cargo is older than the `2024`
# edition"). Pin `trybuild` to v1.0.105 — the newest release that still requires
# `toml = "^0.8"`, whose entire dependency subtree remains on edition 2021.
# `trybuild` is only built under `--cfg trybuild` (which this job does not set),
# so pinning it to an older release has no effect on the tests we actually run.
cargo update -p trybuild --precise 1.0.105
# `indexmap` v2.13.0+ requires Rust 1.82+. Pin to the last 1.71.1-compatible release.
cargo update -p indexmap --precise 2.11.4
cargo update -p parking_lot --precise 0.12.4
cargo update -p parking_lot_core --precise 0.9.11
cargo update -p lock_api --precise 0.4.13
cargo update -p async-lock --precise 3.4.1
cargo update -p uuid --precise 1.20.0
