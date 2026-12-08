#![no_main]

use kinlock::constants::{MAX_LOCK_DURATION_SECS, MAX_TRANCHES, MIN_AMOUNT, MIN_EXPIRY_AHEAD_SECS};
use kinlock::types::{Category, LockState, TrancheInput};
use kinlock::{Kinlock, KinlockClient};
use libfuzzer_sys::fuzz_target;
use soroban_sdk::testutils::{Address as _, IssuerFlags, Ledger as _};
use soroban_sdk::token::StellarAssetClient;
use soroban_sdk::{Address, BytesN, Env, Vec};

const T0: u64 = 1_000_000;
const NETWORK_MAX_ENTRY_TTL: u32 = 3_110_400;

fuzz_target!(|data: &[u8]| {
    if data.len() < 12 {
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
    let tranche_count = ((data[1] as u32) % (MAX_TRANCHES + 2)).max(1);
    let expiry_delta = u64::from(u32::from_le_bytes(data[2..6].try_into().unwrap()))
        % (MAX_LOCK_DURATION_SECS + 86_400);
    let expires_at = T0.saturating_add(expiry_delta);

    let mut tranches = Vec::new(&env);
    let mut sum: i128 = 0;
    for idx in 0..tranche_count {
        let off = 6 + ((idx as usize * 4) % (data.len() - 6));
        let raw = data[off] as i128;
        let amount = if raw == 0 {
            0
        } else {
            MIN_AMOUNT.saturating_mul((raw % 10) + 1)
        };
        let unlock_delta = ((data[off] as u64) * 3_600) % (MIN_EXPIRY_AHEAD_SECS * 24);
        tranches.push_back(TrancheInput {
            amount,
            unlock_at: T0.saturating_add(unlock_delta),
        });
        sum = sum.saturating_add(amount);
    }

    let ref_hash = BytesN::from_array(&env, &[data[0]; 32]);
    let res = if direct {
        client.try_create_direct_lock(&sender, &token, &payout, &tranches, &ref_hash, &expires_at)
    } else {
        client.try_create_lock(&sender, &token, &payee_id, &tranches, &ref_hash, &expires_at)
    };

    if let Ok(Ok(lock_id)) = res {
        let lock = client.get_lock(&lock_id);
        assert_eq!(lock.state, LockState::Open);
        assert_eq!(lock.total, sum);
        assert_eq!(lock.released, 0);
        assert_eq!(lock.returned, 0);
        assert_eq!(lock.payout, payout);
        assert!(lock.tranches.len() <= MAX_TRANCHES);
        assert!(lock.expires_at >= T0 + MIN_EXPIRY_AHEAD_SECS);
        assert!(lock.expires_at <= T0 + MAX_LOCK_DURATION_SECS);
    }
});
