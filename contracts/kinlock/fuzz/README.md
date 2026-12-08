# Kinlock `cargo-fuzz` Targets

Isolated `libfuzzer-sys` fuzz crate exercising Kinlock's core money paths and upgrade timelock (`H-02`, `H-01`).

## Targets
- `fuzz_create_lock`: Fuzzes `create_lock` and `create_direct_lock` with arbitrary tranche counts, amounts, unlock times, and expiry windows, asserting hard rules 1–4 and `Lock` invariants.
- `fuzz_release_refund`: Fuzzes interleaved `release`, `refund`, `decline`, and `bump_lock` sequences across time advances, asserting `released + returned <= total` and equality on terminal states.
- `fuzz_upgrade_timelock`: Fuzzes `propose_upgrade`, `cancel_upgrade`, and `upgrade` across timestamps before/at/after `UPGRADE_TIMELOCK_SECS` and mismatched hashes.

## Running
```bash
cargo install cargo-fuzz
cd contracts/kinlock/fuzz
cargo +nightly fuzz run fuzz_create_lock -- -max_total_time=60
cargo +nightly fuzz run fuzz_release_refund -- -max_total_time=60
cargo +nightly fuzz run fuzz_upgrade_timelock -- -max_total_time=60
```

Deterministic corpus/smoke verification also runs on stable Rust via:
```bash
cargo test --test fuzz_smoke
```
