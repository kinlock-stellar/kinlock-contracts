# Testnet TTL & Ledger-Close Timing Verification

**Verified at:** 2026-12-08T20:50:45Z  
**Network:** Stellar Testnet (`Test SDF Network ; September 2015`, Protocol `30`)  
**Scope:** Verification of TTL constants in `contracts/kinlock/src/constants.rs` against live Soroban Testnet parameters and `docs/adr/0020-vault-validation-and-storage-lifetime.md` (`M0-08`, `M1-34`). No constant values were modified.

## 1. Live Testnet Observations

### Soroban RPC `getNetwork` & `getLatestLedger`
```bash
curl -s -X POST https://soroban-testnet.stellar.org \
  -H "Content-Type: application/json" \
  -d '{"jsonrpc":"2.0","id":1,"method":"getNetwork"}'
```
Observed output (`2026-12-08T20:40:23Z`):
```json
{"jsonrpc":"2.0","id":1,"result":{"friendbotUrl":"https://friendbot.stellar.org/","passphrase":"Test SDF Network ; September 2015","protocolVersion":30}}
```
`getLatestLedger`:
```json
{"jsonrpc":"2.0","id":2,"result":{"id":"cf39e5cffe2d0091c2f1f4665abeb7363f27ee7eff11651aafa95f29742b94de","protocolVersion":30,"sequence":6147754,"closeTime":"1796762420"}}
```

### Horizon Testnet Ledger Close Intervals (50-Ledger Window)
```bash
curl -s "https://horizon-testnet.stellar.org/ledgers?order=desc&limit=50"
```
Observed over ledgers `6147830..6147879` (latest `closed_at: 2026-12-08T20:50:45Z`, `protocol_version: 30`):
- **Min close interval:** `5.00 s`
- **Max close interval:** `5.00 s`
- **Average close interval:** `5.000 s`
- **Network `max_entry_ttl` (ADR-0020 / `constants.rs`):** `3,110,400` ledgers (`extend_ttl` cap is `max_entry_ttl - 1 = 3,110,399` ledgers)

## 2. Constant Audit (`contracts/kinlock/src/constants.rs`)

| Constant | Current Value | Ledger Equivalent at `5.0 s/ledger` | Status |
|---|---|---|---|
| `MAX_LOCK_DURATION_SECS` | `149 * 86,400 = 12,873,600 s` | `2,574,720` ledgers | Consistent with ADR-0020 (`DEC-07`) |
| `TTL_GRACE_SECS` | `30 * 86,400 = 2,592,000 s` | `518,400` ledgers | Consistent with ADR-0020 |
| `MAX_LOCK_DURATION_SECS + TTL_GRACE_SECS` | `179 * 86,400 = 15,465,600 s` | `3,093,120` ledgers | Fits under `3,110,399` (+`17,279` ledgers / `~24.0 h` margin) |
| `APPROX_LEDGER_CLOSE_SECS` | `5 s` | `1` ledger | Matches live `5.000 s` average |
| `TTL_REFRESH_WINDOW_SECS` | `86,400 s` (`24 h`) | `17,280` ledgers | ~1 refresh/day upper bound |

## 3. Ledger-Close Drift Sensitivity Analysis

Total required persistent TTL at lock creation for a maximum-duration lock is `15,465,600 s` (`149 d + 30 d`). Because Soroban enforces `extend_ttl <= max_entry_ttl - 1 = 3,110,399` ledgers:

| Assumed Close Time (`s/ledger`) | Required Ledgers (`ceil(15,465,600 / t)`) | Delta vs `3,110,399` | Fits `max_entry_ttl`? | Max Safe Lock Duration (`30 d` grace) |
|---|---:|---:|---|---:|
| `5.5 s` (slower) | `2,811,928` | `+298,471` margin | Yes | `167` days |
| `5.0 s` (current) | `3,093,120` | `+17,279` margin (`~24.0 h`) | Yes | `149` days |
| `4.972 s` (breakeven) | `3,110,539` | `-140` overflow | **No (`LockTtlTooLong`)** | `148` days |
| `4.5 s` (10% faster) | `3,436,800` | `-326,401` overflow | **No (`LockTtlTooLong`)** | `131` days |
| `4.0 s` (20% faster) | `3,866,400` | `-756,001` overflow | **No (`LockTtlTooLong`)** | `113` days |

## 4. `bump_lock` & Archival Risk Notes (`M1-34`)

1. **Current margin at `5.0 s/ledger`:** `17,279` ledgers (`24.0` hours) is tight against a sustained `>0.56%` speedup in average ledger close time (anything below `4.972 s/ledger` causes a 149-day lock's `expires_at + TTL_GRACE_SECS` to exceed `max_entry_ttl - 1`).
2. **If actual close times drop below `5.0 s` while `APPROX_LEDGER_CLOSE_SECS` stays `5`:** a lock created at `149 d` will still pass on-chain `create_lock` validation (`3,093,120 <= 3,110,399`), **but** its live ledger TTL will elapse in `3,093,120 * t_actual` seconds (`161.1 d` at `4.5 s/ledger`, `143.2 d` at `4.0 s/ledger`). At `4.0 s/ledger`, the lock entry would archive **before** `expires_at` unless `bump_lock` is called periodically by a keeper or client.
3. **Recommendation for `M1-34` (human decision required before changing constants):**
   - Keep `bump_lock` permissionless and ensure keepers/UI call `bump_lock` for long-lived locks when remaining TTL falls below `TTL_GRACE_SECS`.
   - Before mainnet launch, re-verify `max_entry_ttl` and `ledger_target_close_time_milliseconds` on mainnet, and decide whether `bump_lock` should clamp to `max_entry_ttl - 1` when `expires_at + TTL_GRACE_SECS` exceeds the cap.
