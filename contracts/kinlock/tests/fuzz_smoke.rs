//! Deterministic smoke tests executing the same invariant checks as the three
//! `contracts/kinlock/fuzz/fuzz_targets/*.rs` targets on stable Rust (Issue #2, H-02 / H-01).

use kinlock::constants::{
    MAX_LOCK_DURATION_SECS, MAX_TRANCHES, MIN_AMOUNT, MIN_EXPIRY_AHEAD_SECS, UPGRADE_TIMELOCK_SECS,
};
use kinlock::types::{Category, LockState, TrancheInput};
use kinlock::{Kinlock, KinlockClient};
use soroban_sdk::testutils::{Address as _, IssuerFlags, Ledger as _};
use soroban_sdk::token::StellarAssetClient;
use soroban_sdk::{Address, BytesN, Env, Vec};

const T0: u64 = 1_000_000;
const DAY: u64 = 86_400;
const NETWORK_MAX_ENTRY_TTL: u32 = 3_110_400;

#[test]
fn fuzz_smoke_create_lock_invariants() {
    let seeds: [&[u8]; 4] = [
        include_bytes!("../fuzz/corpus/fuzz_create_lock/seed_valid"),
        include_bytes!("../fuzz/corpus/fuzz_create_lock/seed_boundary"),
        &[0, 1, 0x00, 0x10, 0x00, 0x00, 1, 2, 3, 4, 5, 6],
        &[1, 13, 0xff, 0xff, 0xff, 0x0f, 0, 1, 2, 3, 4, 5],
    ];
    for data in seeds {
        let env = Env::default();
        env.ledger().set_timestamp(T0);
        env.ledger().set_max_entry_ttl(NETWORK_MAX_ENTRY_TTL);
        env.mock_all_auths();

        let admin = Address::generate(&env);
        let contract_id = env.register(Kinlock, (admin,));
        let client = KinlockClient::new(&env, &contract_id);
        let attester = Address::generate(&env);
        client.add_attester(&attester);
        let payee_id = BytesN::from_array(&env, &[0x11; 32]);
        let payout = Address::generate(&env);
        let meta_hash = BytesN::from_array(&env, &[0x22; 32]);
        client.register_payee(&attester, &payee_id, &payout, &Category::School, &meta_hash);

        let issuer = Address::generate(&env);
        let sac = env.register_stellar_asset_contract_v2(issuer);
        sac.issuer().set_flag(IssuerFlags::RevocableFlag);
        let token = sac.address();
        client.add_token(&token);
        let sender = Address::generate(&env);
        StellarAssetClient::new(&env, &token).mint(&sender, &(1_000_000 * MIN_AMOUNT));

        let direct = (data[0] & 1) == 1;
        let tranche_count = (u32::from(data[1]) % (MAX_TRANCHES + 2)).max(1);
        let expiry_delta = u64::from(u32::from_le_bytes(data[2..6].try_into().unwrap()))
            % (MAX_LOCK_DURATION_SECS + 86_400);
        let expires_at = T0.saturating_add(expiry_delta);

        let mut tranches = Vec::new(&env);
        let mut sum: i128 = 0;
        for idx in 0..tranche_count {
            let off = 6 + ((idx as usize * 4) % (data.len() - 6));
            let raw = i128::from(data[off]);
            let amount = if raw == 0 {
                0
            } else {
                MIN_AMOUNT.saturating_mul((raw % 10) + 1)
            };
            let unlock_delta = (u64::from(data[off]) * 3_600) % (MIN_EXPIRY_AHEAD_SECS * 24);
            tranches.push_back(TrancheInput {
                amount,
                unlock_at: T0.saturating_add(unlock_delta),
            });
            sum = sum.saturating_add(amount);
        }

        let ref_hash = BytesN::from_array(&env, &[data[0]; 32]);
        let res = if direct {
            client.try_create_direct_lock(
                &sender,
                &token,
                &payout,
                &tranches,
                &ref_hash,
                &expires_at,
            )
        } else {
            client.try_create_lock(
                &sender,
                &token,
                &payee_id,
                &tranches,
                &ref_hash,
                &expires_at,
            )
        };

        if let Ok(Ok(lock_id)) = res {
            let lock = client.get_lock(&lock_id);
            assert_eq!(lock.state, LockState::Open);
            assert_eq!(lock.total, sum);
            assert_eq!(lock.released + lock.returned, 0);
            assert!(lock.tranches.len() <= MAX_TRANCHES);
        }
    }
}

#[test]
fn fuzz_smoke_release_refund_conservation() {
    let seeds: [&[u8]; 3] = [
        include_bytes!("../fuzz/corpus/fuzz_release_refund/seed_valid"),
        include_bytes!("../fuzz/corpus/fuzz_release_refund/seed_boundary"),
        &[0, 1, 0, 1, 0, 2, 3, 4, 0, 1, 2],
    ];
    for data in seeds {
        let env = Env::default();
        env.ledger().set_timestamp(T0);
        env.ledger().set_max_entry_ttl(NETWORK_MAX_ENTRY_TTL);
        env.mock_all_auths();

        let admin = Address::generate(&env);
        let contract_id = env.register(Kinlock, (admin,));
        let client = KinlockClient::new(&env, &contract_id);
        let attester = Address::generate(&env);
        client.add_attester(&attester);
        let payee_id = BytesN::from_array(&env, &[0x33; 32]);
        let payout = Address::generate(&env);
        let meta_hash = BytesN::from_array(&env, &[0x44; 32]);
        client.register_payee(&attester, &payee_id, &payout, &Category::Rent, &meta_hash);

        let issuer = Address::generate(&env);
        let sac = env.register_stellar_asset_contract_v2(issuer);
        sac.issuer().set_flag(IssuerFlags::RevocableFlag);
        let token = sac.address();
        client.add_token(&token);
        let sender = Address::generate(&env);
        StellarAssetClient::new(&env, &token).mint(&sender, &(3 * MIN_AMOUNT));

        let mut tranches = Vec::new(&env);
        tranches.push_back(TrancheInput {
            amount: MIN_AMOUNT,
            unlock_at: T0 + DAY,
        });
        tranches.push_back(TrancheInput {
            amount: 2 * MIN_AMOUNT,
            unlock_at: T0 + 2 * DAY,
        });

        let ref_hash = BytesN::from_array(&env, &[0xAB; 32]);
        let lock_id = client.create_lock(
            &sender,
            &token,
            &payee_id,
            &tranches,
            &ref_hash,
            &(T0 + 10 * DAY),
        );

        let mut now = T0;
        for &b in data {
            match b % 5 {
                0 => {
                    now = now.saturating_add(u64::from((b % 6) + 1) * DAY);
                    env.ledger().set_timestamp(now);
                }
                1 => {
                    let _ = client.try_release(&lock_id, &u32::from(b & 1));
                }
                2 => {
                    let _ = client.try_refund(&lock_id);
                }
                3 => {
                    let _ = client.try_decline(&lock_id);
                }
                _ => {
                    let _ = client.try_bump_lock(&lock_id);
                }
            }
            let lock = client.get_lock(&lock_id);
            let accounted = lock.released.checked_add(lock.returned).unwrap();
            assert!(accounted <= lock.total);
            if lock.state != LockState::Open {
                assert_eq!(accounted, lock.total);
            }
        }
    }
}

#[test]
fn fuzz_smoke_upgrade_timelock_bounds() {
    let seeds: [&[u8]; 2] = [
        include_bytes!("../fuzz/corpus/fuzz_upgrade_timelock/seed_valid"),
        include_bytes!("../fuzz/corpus/fuzz_upgrade_timelock/seed_boundary"),
    ];
    for data in seeds {
        let env = Env::default();
        env.ledger().set_timestamp(T0);
        env.ledger().set_max_entry_ttl(NETWORK_MAX_ENTRY_TTL);
        env.mock_all_auths();

        let admin = Address::generate(&env);
        let contract_id = env.register(Kinlock, (admin,));
        let client = KinlockClient::new(&env, &contract_id);

        let mut now = T0;
        let mut proposed_at: Option<u64> = None;

        for chunk in data.chunks_exact(2) {
            let hash = BytesN::from_array(&env, &[chunk[1]; 32]);
            match chunk[0] % 4 {
                0 => {
                    if client.try_propose_upgrade(&hash).is_ok() {
                        proposed_at = Some(now);
                    }
                }
                1 => {
                    if client.try_cancel_upgrade().is_ok() {
                        proposed_at = None;
                    }
                }
                2 => {
                    now = now.saturating_add(u64::from(chunk[1]) * 3_600);
                    env.ledger().set_timestamp(now);
                }
                _ => {
                    let res = client.try_upgrade(&hash);
                    if let Some(p_at) = proposed_at {
                        if now < p_at + UPGRADE_TIMELOCK_SECS {
                            assert!(res.is_err());
                        }
                    } else {
                        assert!(res.is_err());
                    }
                }
            }
        }
    }
}
