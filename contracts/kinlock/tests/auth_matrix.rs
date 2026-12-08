//! Classic `G...` vs contract `C...` caller authorization matrix (Issue #4, M1-22).
//!
//! Exercises every privileged admin and attester entry point in `Kinlock`:
//! - `add_attester`, `remove_attester`, `add_token`, `remove_token`,
//!   `set_paused_new_locks`, `set_caps`, `set_admin`,
//!   `propose_upgrade`, `cancel_upgrade`, `upgrade`
//! - `register_payee`, `update_payout`, `set_status`
//!
//! Covers:
//! 1. Authorized classic (`G...`) admin & attester callers with explicit `env.auths()` assertions.
//! 2. Authorized contract (`C...`) admin & attester callers with explicit `env.auths()` assertions.
//! 3. Unauthorized classic (`G...`) and contract (`C...`) callers WITHOUT `mock_all_auths`
//!    (mocking only the intruder's auth so missing `require_auth` would be caught immediately).
//! 4. Wrong attester and removed attester rejection for both `G...` and `C...` callers.

use kinlock::constants::{MIN_AMOUNT, UPGRADE_TIMELOCK_SECS};
use kinlock::errors::Error;
use kinlock::types::{Category, PayeeStatus};
use kinlock::{Kinlock, KinlockClient};
use soroban_sdk::testutils::{
    Address as _, AuthorizedFunction, AuthorizedInvocation, Ledger as _, MockAuth, MockAuthInvoke,
};
use soroban_sdk::{contract, contractimpl, Address, BytesN, Env, IntoVal, Symbol, Val, Vec};

const T0: u64 = 1_000_000;
const NETWORK_MAX_ENTRY_TTL: u32 = 3_110_400;

const KINLOCK_WASM: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../target/wasm32v1-none/release/kinlock.wasm"
));

/// Minimal contract to obtain legitimate Soroban `C...` account addresses.
#[contract]
pub struct MockAccountContract;

#[contractimpl]
impl MockAccountContract {
    pub fn noop(_env: Env) {}
}

#[derive(Clone, Copy)]
enum CallerKind {
    ClassicG,
    ContractC,
}

fn make_addr(env: &Env, kind: CallerKind) -> Address {
    match kind {
        CallerKind::ClassicG => Address::generate(env),
        CallerKind::ContractC => env.register(MockAccountContract, ()),
    }
}

fn setup_env(mock_all: bool) -> Env {
    let env = Env::default();
    env.ledger().set_timestamp(T0);
    env.ledger().set_max_entry_ttl(NETWORK_MAX_ENTRY_TTL);
    if mock_all {
        env.mock_all_auths();
    }
    env
}

fn assert_single_auth(
    env: &Env,
    contract_id: &Address,
    who: &Address,
    fn_name: &str,
    args: Vec<Val>,
) {
    assert_eq!(
        env.auths(),
        std::vec![(
            who.clone(),
            AuthorizedInvocation {
                function: AuthorizedFunction::Contract((
                    contract_id.clone(),
                    Symbol::new(env, fn_name),
                    args,
                )),
                sub_invocations: std::vec![],
            }
        )]
    );
}

fn run_authorized_admin_matrix(kind: CallerKind) {
    let env = setup_env(true);
    let admin = make_addr(&env, kind);
    let contract_id = env.register(Kinlock, (admin.clone(),));
    let client = KinlockClient::new(&env, &contract_id);

    let attester = make_addr(&env, kind);
    client.add_attester(&attester);
    assert_single_auth(
        &env,
        &contract_id,
        &admin,
        "add_attester",
        (attester.clone(),).into_val(&env),
    );

    client.remove_attester(&attester);
    assert_single_auth(
        &env,
        &contract_id,
        &admin,
        "remove_attester",
        (attester.clone(),).into_val(&env),
    );

    let token = env
        .register_stellar_asset_contract_v2(Address::generate(&env))
        .address();
    client.add_token(&token);
    assert_single_auth(
        &env,
        &contract_id,
        &admin,
        "add_token",
        (token.clone(),).into_val(&env),
    );

    client.remove_token(&token);
    assert_single_auth(
        &env,
        &contract_id,
        &admin,
        "remove_token",
        (token.clone(),).into_val(&env),
    );

    client.set_paused_new_locks(&true);
    assert_single_auth(
        &env,
        &contract_id,
        &admin,
        "set_paused_new_locks",
        (true,).into_val(&env),
    );

    client.set_caps(&(10 * MIN_AMOUNT), &(100 * MIN_AMOUNT));
    assert_single_auth(
        &env,
        &contract_id,
        &admin,
        "set_caps",
        (10 * MIN_AMOUNT, 100 * MIN_AMOUNT).into_val(&env),
    );

    let wasm_hash = env.deployer().upload_contract_wasm(KINLOCK_WASM);
    client.propose_upgrade(&wasm_hash);
    assert_single_auth(
        &env,
        &contract_id,
        &admin,
        "propose_upgrade",
        (wasm_hash.clone(),).into_val(&env),
    );

    client.cancel_upgrade();
    assert_single_auth(
        &env,
        &contract_id,
        &admin,
        "cancel_upgrade",
        ().into_val(&env),
    );

    client.propose_upgrade(&wasm_hash);
    env.ledger().set_timestamp(T0 + UPGRADE_TIMELOCK_SECS);
    client.upgrade(&wasm_hash);
    assert_single_auth(
        &env,
        &contract_id,
        &admin,
        "upgrade",
        (wasm_hash.clone(),).into_val(&env),
    );

    let next_admin = make_addr(&env, kind);
    client.set_admin(&next_admin);
    assert_single_auth(
        &env,
        &contract_id,
        &admin,
        "set_admin",
        (next_admin.clone(),).into_val(&env),
    );
}

#[test]
fn authorized_g_admin_all_privileged_entrypoints() {
    run_authorized_admin_matrix(CallerKind::ClassicG);
}

#[test]
fn authorized_c_admin_all_privileged_entrypoints() {
    run_authorized_admin_matrix(CallerKind::ContractC);
}

fn run_authorized_attester_matrix(kind: CallerKind) {
    let env = setup_env(true);
    let admin = make_addr(&env, kind);
    let contract_id = env.register(Kinlock, (admin.clone(),));
    let client = KinlockClient::new(&env, &contract_id);

    let attester = make_addr(&env, kind);
    client.add_attester(&attester);

    let payee_id = BytesN::from_array(&env, &[0x11; 32]);
    let payout = make_addr(&env, kind);
    let meta_hash = BytesN::from_array(&env, &[0x22; 32]);

    client.register_payee(&attester, &payee_id, &payout, &Category::School, &meta_hash);
    assert_single_auth(
        &env,
        &contract_id,
        &attester,
        "register_payee",
        (
            attester.clone(),
            payee_id.clone(),
            payout.clone(),
            Category::School,
            meta_hash.clone(),
        )
            .into_val(&env),
    );

    let new_payout = make_addr(&env, kind);
    client.update_payout(&attester, &payee_id, &new_payout);
    assert_single_auth(
        &env,
        &contract_id,
        &attester,
        "update_payout",
        (attester.clone(), payee_id.clone(), new_payout.clone()).into_val(&env),
    );

    client.set_status(&attester, &payee_id, &PayeeStatus::Suspended);
    assert_single_auth(
        &env,
        &contract_id,
        &attester,
        "set_status",
        (attester.clone(), payee_id.clone(), PayeeStatus::Suspended).into_val(&env),
    );

    // Admin can also invoke set_status (e.g., emergency revoke)
    client.set_status(&admin, &payee_id, &PayeeStatus::Revoked);
    assert_single_auth(
        &env,
        &contract_id,
        &admin,
        "set_status",
        (admin.clone(), payee_id.clone(), PayeeStatus::Revoked).into_val(&env),
    );
}

#[test]
fn authorized_g_attester_all_registry_entrypoints() {
    run_authorized_attester_matrix(CallerKind::ClassicG);
}

#[test]
fn authorized_c_attester_all_registry_entrypoints() {
    run_authorized_attester_matrix(CallerKind::ContractC);
}

#[test]
fn removed_and_unknown_attester_rejected_for_g_and_c() {
    for kind in [CallerKind::ClassicG, CallerKind::ContractC] {
        let env = setup_env(true);
        let admin = make_addr(&env, kind);
        let contract_id = env.register(Kinlock, (admin,));
        let client = KinlockClient::new(&env, &contract_id);

        let attester = make_addr(&env, kind);
        let stranger = make_addr(&env, kind);
        client.add_attester(&attester);

        let payee_id = BytesN::from_array(&env, &[0x33; 32]);
        let payout = Address::generate(&env);
        let new_payout = Address::generate(&env);
        let meta_hash = BytesN::from_array(&env, &[0x44; 32]);

        // Stranger cannot register
        assert_eq!(
            client.try_register_payee(&stranger, &payee_id, &payout, &Category::Rent, &meta_hash),
            Err(Ok(Error::NotAttester))
        );

        // Authorized attester registers, then gets removed
        client.register_payee(&attester, &payee_id, &payout, &Category::Rent, &meta_hash);
        client.remove_attester(&attester);

        // Removed attester loses update_payout and set_status powers
        assert_eq!(
            client.try_update_payout(&attester, &payee_id, &new_payout),
            Err(Ok(Error::NotVouchingAttester))
        );
        assert_eq!(
            client.try_set_status(&attester, &payee_id, &PayeeStatus::Suspended),
            Err(Ok(Error::NotVouchingAttester))
        );
    }
}

#[test]
#[should_panic]
fn unauthorized_g_caller_blocked_on_admin_entrypoint_without_mock_all() {
    let env = setup_env(false);
    let admin = make_addr(&env, CallerKind::ClassicG);
    let intruder = make_addr(&env, CallerKind::ClassicG);
    let contract_id = env.register(Kinlock, (admin,));
    let client = KinlockClient::new(&env, &contract_id);

    // Only the intruder authorizes; admin does NOT.
    let target = Address::generate(&env);
    client
        .mock_auths(&[MockAuth {
            address: &intruder,
            invoke: &MockAuthInvoke {
                contract: &contract_id,
                fn_name: "add_attester",
                args: (target.clone(),).into_val(&env),
                sub_invokes: &[],
            },
        }])
        .add_attester(&target);
}

#[test]
#[should_panic]
fn unauthorized_c_caller_blocked_on_admin_entrypoint_without_mock_all() {
    let env = setup_env(false);
    let admin = make_addr(&env, CallerKind::ContractC);
    let intruder = make_addr(&env, CallerKind::ContractC);
    let contract_id = env.register(Kinlock, (admin,));
    let client = KinlockClient::new(&env, &contract_id);

    client
        .mock_auths(&[MockAuth {
            address: &intruder,
            invoke: &MockAuthInvoke {
                contract: &contract_id,
                fn_name: "set_paused_new_locks",
                args: (true,).into_val(&env),
                sub_invokes: &[],
            },
        }])
        .set_paused_new_locks(&true);
}

#[test]
#[should_panic]
fn unauthorized_c_caller_blocked_on_propose_upgrade_without_mock_all() {
    let env = setup_env(false);
    let admin = make_addr(&env, CallerKind::ClassicG);
    let intruder = make_addr(&env, CallerKind::ContractC);
    let contract_id = env.register(Kinlock, (admin,));
    let client = KinlockClient::new(&env, &contract_id);
    let fake_hash = BytesN::from_array(&env, &[0xAA; 32]);

    client
        .mock_auths(&[MockAuth {
            address: &intruder,
            invoke: &MockAuthInvoke {
                contract: &contract_id,
                fn_name: "propose_upgrade",
                args: (fake_hash.clone(),).into_val(&env),
                sub_invokes: &[],
            },
        }])
        .propose_upgrade(&fake_hash);
}

#[test]
#[should_panic]
fn unauthorized_g_caller_blocked_on_register_payee_without_mock_all() {
    let env = setup_env(false);
    let admin = make_addr(&env, CallerKind::ClassicG);
    let attester = make_addr(&env, CallerKind::ContractC);
    let intruder = make_addr(&env, CallerKind::ClassicG);
    let contract_id = env.register(Kinlock, (admin.clone(),));
    let client = KinlockClient::new(&env, &contract_id);

    client
        .mock_auths(&[MockAuth {
            address: &admin,
            invoke: &MockAuthInvoke {
                contract: &contract_id,
                fn_name: "add_attester",
                args: (attester.clone(),).into_val(&env),
                sub_invokes: &[],
            },
        }])
        .add_attester(&attester);

    let payee_id = BytesN::from_array(&env, &[0x55; 32]);
    let payout = Address::generate(&env);
    let meta_hash = BytesN::from_array(&env, &[0x66; 32]);

    // Intruder signs instead of the registered C-address attester
    client
        .mock_auths(&[MockAuth {
            address: &intruder,
            invoke: &MockAuthInvoke {
                contract: &contract_id,
                fn_name: "register_payee",
                args: (
                    attester.clone(),
                    payee_id.clone(),
                    payout.clone(),
                    Category::School,
                    meta_hash.clone(),
                )
                    .into_val(&env),
                sub_invokes: &[],
            },
        }])
        .register_payee(&attester, &payee_id, &payout, &Category::School, &meta_hash);
}
