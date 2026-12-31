use ajo_core::{Error, Status, Tier};
use soroban_sdk::{
    testutils::{Address as _, Ledger},
    token::{StellarAssetClient, TokenClient},
    vec, Address, Env,
};

const C: i128 = 50_000_000; // $5
const FEE: i128 = 5_000_000;
const LATE: i128 = 10_000_000;
const MINT: i128 = 1_000_000_000;

ajo_core::tier_contract!(
    Ajo,
    Tier {
        period: 86400,
        grace: 21600,
        max_size: 7,
        plans: &[(C, FEE)],
        late_fee: LATE,
    }
);

struct T {
    env: Env,
    ajo: AjoClient<'static>,
    usdc: Address,
    treasury: Address,
    m: [Address; 3],
    id: u32,
}

impl T {
    fn new() -> T {
        let env = Env::default();
        env.mock_all_auths();
        let usdc = env
            .register_stellar_asset_contract_v2(Address::generate(&env))
            .address();
        let treasury = Address::generate(&env);
        let ajo = AjoClient::new(&env, &env.register(Ajo, (&usdc, &treasury)));
        let m: [Address; 3] = core::array::from_fn(|_| Address::generate(&env));
        for a in &m {
            StellarAssetClient::new(&env, &usdc).mint(a, &MINT);
        }
        let list = vec![&env, m[0].clone(), m[1].clone(), m[2].clone()];
        let id = ajo.start(&list, &C, &100_000);
        let t = T { env, ajo, usdc, treasury, m, id };
        t.check();
        t
    }
    fn bal(&self, a: &Address) -> i128 {
        TokenClient::new(&self.env, &self.usdc).balance(a)
    }
    /// The balance equation.
    fn check(&self) {
        let b = self.ajo.books();
        assert_eq!(
            self.bal(&self.ajo.address),
            b.collateral + b.contributions + b.claims + b.late_fees + b.joining_fees
        );
    }
    fn run(&self, at: u64) {
        self.env.ledger().set_timestamp(at);
        self.ajo.run_cycle(&self.id);
        self.check();
    }
    fn revoke(&self, i: usize) {
        TokenClient::new(&self.env, &self.usdc).approve(&self.m[i], &self.ajo.address, &0, &100_000);
    }
    fn drain(&self) {
        for a in &self.m {
            let _ = self.ajo.try_claim(&self.id, a);
            self.check();
        }
        self.ajo.sweep();
        assert_eq!(self.bal(&self.ajo.address), 0);
    }
}

#[test]
fn everyone_pays() {
    let t = T::new();
    for n in 0..3 {
        t.run(86400 * n);
    }
    assert_eq!(t.ajo.get_circle(&t.id).status, Status::Completed);
    t.drain();
    for a in &t.m {
        assert_eq!(t.bal(a), MINT - FEE);
    }
    assert_eq!(t.bal(&t.treasury), 3 * FEE);
}

#[test]
fn late_member_pays_with_fee() {
    let t = T::new();
    t.run(0);
    t.revoke(2);
    t.run(86400);
    assert!(t.ajo.get_circle(&t.id).members.get_unchecked(2).pay_by > 0);
    t.ajo.pay(&t.id, &t.m[2]);
    t.check();
    t.run(86400);
    assert_eq!(t.ajo.get_circle(&t.id).cycle, 2);
    t.run(2 * 86400);
    t.ajo.pay(&t.id, &t.m[2]);
    t.run(2 * 86400);
    t.drain();
    // Late twice: cycle 2 and cycle 3.
    assert_eq!(t.bal(&t.m[2]), MINT - FEE - 2 * LATE);
}

#[test]
fn default_dissolves_the_circle() {
    let t = T::new();
    t.run(0);
    t.revoke(0); // already received the first pot
    t.run(86400);
    t.run(86400 + 21600); // still inside the grace period
    assert_eq!(t.ajo.get_circle(&t.id).status, Status::Active);
    t.run(86400 + 21601);
    assert_eq!(t.ajo.get_circle(&t.id).status, Status::Dissolved);
    assert_eq!(t.ajo.try_run_cycle(&t.id), Err(Ok(Error::NotActive.into())));
    t.drain();
    assert_eq!(t.bal(&t.m[0]), MINT - FEE + C);
    assert_eq!(t.bal(&t.m[1]), MINT - FEE - C / 2);
    assert_eq!(t.bal(&t.m[2]), MINT - FEE - C / 2);
}
