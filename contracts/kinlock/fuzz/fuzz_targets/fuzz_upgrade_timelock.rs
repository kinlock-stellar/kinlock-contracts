#![no_main]

use kinlock::constants::UPGRADE_TIMELOCK_SECS;
use kinlock::{Kinlock, KinlockClient};
use libfuzzer_sys::fuzz_target;
use soroban_sdk::testutils::{Address as _, Ledger as _};
use soroban_sdk::{Address, BytesN, Env};

const T0: u64 = 1_000_000;
const NETWORK_MAX_ENTRY_TTL: u32 = 3_110_400;

fuzz_target!(|data: &[u8]| {
    if data.len() < 8 {
        return;
    }

    let env = Env::default();
    env.ledger().set_timestamp(T0);
    env.ledger().set_max_entry_ttl(NETWORK_MAX_ENTRY_TTL);
    env.mock_all_auths();

    let admin = Address::generate(&env);
    let contract_id = env.register(Kinlock, (admin,));
    let client = KinlockClient::new(&env, &contract_id);

    let mut now = T0;
    let mut proposed_at: Option<u64> = None;

    for chunk in data.chunks_exact(2).take(32) {
        let op = chunk[0] % 4;
        let hash = BytesN::from_array(&env, &[chunk[1]; 32]);
        match op {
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
                let jump = u64::from(chunk[1]) * 3_600;
                now = now.saturating_add(jump);
                env.ledger().set_timestamp(now);
            }
            _ => {
                let res = client.try_upgrade(&hash);
                if let Some(p_at) = proposed_at {
                    if now < p_at + UPGRADE_TIMELOCK_SECS {
                        assert!(res.is_err(), "upgrade must fail before timelock expires");
                    }
                } else {
                    assert!(res.is_err(), "upgrade must fail without active proposal");
                }
            }
        }
    }
});
