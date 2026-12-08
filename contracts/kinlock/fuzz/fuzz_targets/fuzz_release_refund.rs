#![no_main]

use kinlock::constants::MIN_AMOUNT;
use kinlock::types::{Category, LockState, TrancheInput};
use kinlock::{Kinlock, KinlockClient};
use libfuzzer_sys::fuzz_target;
use soroban_sdk::testutils::{Address as _, IssuerFlags, Ledger as _};
use soroban_sdk::token::StellarAssetClient;
use soroban_sdk::{Address, BytesN, Env, Vec};

const T0: u64 = 1_000_000;
const DAY: u64 = 86_400;
const NETWORK_MAX_ENTRY_TTL: u32 = 3_110_400;

fuzz_target!(|data: &[u8]| {
    if data.len() < 4 {
        return;
    }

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
    let lock_id = client.create_lock(&sender, &token, &payee_id, &tranches, &ref_hash, &(T0 + 10 * DAY));

    let mut now = T0;
    for &b in data.iter().take(64) {
        match b % 5 {
            0 => {
                now = now.saturating_add(u64::from(b % 6) * DAY);
                env.ledger().set_timestamp(now);
            }
            1 => {
                let idx = u32::from(b & 1);
                let _ = client.try_release(&lock_id, &idx);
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
        assert!(accounted <= lock.total, "conservation violated");
        if lock.state != LockState::Open {
            assert_eq!(accounted, lock.total, "terminal lock must conserve 100% of funds");
        }
    }
});
