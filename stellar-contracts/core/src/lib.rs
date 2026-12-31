//! Holds and moves USDC for Ajo circles. Lobbies and profiles stay off chain.
#![no_std]
use soroban_sdk::{
    contracterror, contractevent, contracttype, panic_with_error, token, Address, Env, Vec,
};

/// USDC has 7 decimals; all amounts below are in its smallest unit.
pub struct Tier {
    pub period: u64,
    /// Time to pay after being marked late, before it counts as a default.
    pub grace: u64,
    pub max_size: u32,
    /// Allowed (contribution, joining fee) pairs.
    pub plans: &'static [(i128, i128)],
    pub late_fee: i128,
}

pub const MIN_SIZE: u32 = 3;

#[contracterror]
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum Error {
    BadParams = 1,
    NotFound = 2,
    NotActive = 3,
    NotDue = 4,
    NotMember = 5,
    AlreadyPaid = 6,
    DeadlinePassed = 7,
    NothingToClaim = 8,
}

#[contracttype]
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Status {
    Active,
    Completed,
    Dissolved,
}

#[contracttype]
#[derive(Clone, Debug)]
pub struct Member {
    pub addr: Address,
    pub collateral: i128,
    pub claimable: i128,
    /// Has paid the current cycle.
    pub paid: bool,
    /// 0 when not late, otherwise the time by which they must pay.
    pub pay_by: u64,
}

#[contracttype]
#[derive(Clone, Debug)]
pub struct Circle {
    pub contribution: i128,
    pub start_time: u64,
    /// Current cycle, 0-based. Slot n is paid in cycle n.
    pub cycle: u32,
    pub status: Status,
    pub members: Vec<Member>,
}

/// What the contract owes, across all circles.
/// Token balance = collateral + contributions + claims + late_fees + joining_fees.
#[contracttype]
#[derive(Clone, Debug, Default)]
pub struct Books {
    pub collateral: i128,
    pub contributions: i128,
    pub claims: i128,
    pub late_fees: i128,
    pub joining_fees: i128,
}

#[contracttype]
pub enum Key {
    Usdc,
    Treasury,
    Count,
    Books,
    Circle(u32),
}

#[contractevent]
pub struct Started {
    #[topic]
    pub id: u32,
    pub members: Vec<Address>,
    pub contribution: i128,
}

#[contractevent]
pub struct Late {
    #[topic]
    pub id: u32,
    pub member: Address,
    pub cycle: u32,
    pub amount_due: i128,
    pub pay_by: u64,
}

#[contractevent]
pub struct Paid {
    #[topic]
    pub id: u32,
    pub member: Address,
    pub cycle: u32,
    pub late_fee: i128,
}

#[contractevent]
pub struct Closed {
    #[topic]
    pub id: u32,
    pub recipient: Address,
    pub cycle: u32,
    pub pot: i128,
    pub completed: bool,
}

#[contractevent]
pub struct Dissolved {
    #[topic]
    pub id: u32,
    pub cycle: u32,
    pub defaulters: Vec<Address>,
}

#[contractevent]
pub struct Claimed {
    #[topic]
    pub id: u32,
    pub member: Address,
    pub amount: i128,
}

fn fail(env: &Env, e: Error) -> ! {
    panic_with_error!(env, e)
}

fn address(env: &Env, key: Key) -> Address {
    env.storage().instance().get(&key).unwrap()
}

fn usdc(env: &Env) -> token::Client<'_> {
    token::Client::new(env, &address(env, Key::Usdc))
}

pub fn init(env: &Env, usdc: Address, treasury: Address) {
    env.storage().instance().set(&Key::Usdc, &usdc);
    env.storage().instance().set(&Key::Treasury, &treasury);
}

pub fn count(env: &Env) -> u32 {
    env.storage().instance().get(&Key::Count).unwrap_or(0)
}

pub fn books(env: &Env) -> Books {
    env.storage().instance().get(&Key::Books).unwrap_or_default()
}

fn set_books(env: &Env, b: &Books) {
    env.storage().instance().set(&Key::Books, b);
    let max = env.storage().max_ttl();
    env.storage().instance().extend_ttl(max / 2, max);
}

pub fn load(env: &Env, id: u32) -> Circle {
    env.storage()
        .persistent()
        .get(&Key::Circle(id))
        .unwrap_or_else(|| fail(env, Error::NotFound))
}

fn save(env: &Env, id: u32, c: &Circle) {
    let key = Key::Circle(id);
    let max = env.storage().max_ttl();
    env.storage().persistent().set(&key, c);
    env.storage().persistent().extend_ttl(&key, max / 2, max);
}

fn find(env: &Env, c: &Circle, who: &Address) -> (u32, Member) {
    (0..c.members.len())
        .map(|i| (i, c.members.get_unchecked(i)))
        .find(|(_, m)| m.addr == *who)
        .unwrap_or_else(|| fail(env, Error::NotMember))
}

/// Every member signs this one call. It takes collateral (one contribution),
/// the joining fee and the first contribution, and approves later pulls.
/// If any member can't pay, nobody is charged.
pub fn start(
    env: &Env,
    t: &Tier,
    members: Vec<Address>,
    contribution: i128,
    allowance_expiration_ledger: u32,
) -> u32 {
    let size = members.len();
    let fee = match t.plans.iter().find(|p| p.0 == contribution) {
        Some(p) if (MIN_SIZE..=t.max_size).contains(&size) => p.1,
        _ => fail(env, Error::BadParams),
    };
    let usdc = usdc(env);
    let me = env.current_contract_address();
    let mut list: Vec<Member> = Vec::new(env);

    for addr in members.iter() {
        if list.iter().any(|m| m.addr == addr) {
            fail(env, Error::BadParams);
        }
        addr.require_auth();
        usdc.transfer(&addr, &me, &(contribution * 2 + fee));
        // Room for every later cycle, including a late fee on each.
        usdc.approve(
            &addr,
            &me,
            &((contribution + t.late_fee) * (size - 1) as i128),
            &allowance_expiration_ledger,
        );
        list.push_back(Member {
            addr,
            collateral: contribution,
            claimable: 0,
            paid: true,
            pay_by: 0,
        });
    }

    let id = count(env) + 1;
    env.storage().instance().set(&Key::Count, &id);
    let mut b = books(env);
    b.collateral += contribution * size as i128;
    b.contributions += contribution * size as i128;
    b.joining_fees += fee * size as i128;
    set_books(env, &b);
    let c = Circle {
        contribution,
        start_time: env.ledger().timestamp(),
        cycle: 0,
        status: Status::Active,
        members: list,
    };
    save(env, id, &c);
    Started { id, members, contribution }.publish(env);
    id
}

fn active(env: &Env, t: &Tier, id: u32) -> Circle {
    let c = load(env, id);
    if c.status != Status::Active {
        fail(env, Error::NotActive);
    }
    if env.ledger().timestamp() < c.start_time + t.period * c.cycle as u64 {
        fail(env, Error::NotDue);
    }
    c
}

fn record_payment(env: &Env, t: &Tier, id: u32, c: &Circle, m: &mut Member, b: &mut Books) {
    let late_fee = if m.pay_by > 0 { t.late_fee } else { 0 };
    m.paid = true;
    m.pay_by = 0;
    b.contributions += c.contribution;
    b.late_fees += late_fee;
    Paid { id, member: m.addr.clone(), cycle: c.cycle, late_fee }.publish(env);
}

/// Anyone may call once a cycle is due (cycle 0 is due at once). It pulls what
/// is unpaid, marks who is late, and then pays out, waits, or dissolves.
pub fn run_cycle(env: &Env, t: &Tier, id: u32) {
    let mut c = active(env, t, id);
    let usdc = usdc(env);
    let me = env.current_contract_address();
    let mut b = books(env);
    let now = env.ledger().timestamp();
    let mut waiting = false;
    let mut defaulters: Vec<Address> = Vec::new(env);

    for i in 0..c.members.len() {
        let mut m = c.members.get_unchecked(i);
        if m.paid {
            continue;
        }
        let amount = c.contribution + if m.pay_by > 0 { t.late_fee } else { 0 };
        if usdc.try_transfer_from(&me, &m.addr, &me, &amount).is_ok() {
            record_payment(env, t, id, &c, &mut m, &mut b);
        } else if m.pay_by == 0 {
            m.pay_by = now + t.grace;
            waiting = true;
            Late {
                id,
                member: m.addr.clone(),
                cycle: c.cycle,
                amount_due: c.contribution + t.late_fee,
                pay_by: m.pay_by,
            }
            .publish(env);
        } else if now > m.pay_by {
            defaulters.push_back(m.addr.clone());
        } else {
            waiting = true;
        }
        c.members.set(i, m);
    }

    if !defaulters.is_empty() {
        dissolve(env, id, &mut c, &mut b, defaulters);
    } else if !waiting {
        pay_out(env, id, &mut c, &mut b);
    }
    set_books(env, &b);
    save(env, id, &c);
}

/// A member pays the current cycle directly, for example after topping up.
pub fn pay(env: &Env, t: &Tier, id: u32, member: Address) {
    member.require_auth();
    let mut c = active(env, t, id);
    let (i, mut m) = find(env, &c, &member);
    if m.paid {
        fail(env, Error::AlreadyPaid);
    }
    if m.pay_by > 0 && env.ledger().timestamp() > m.pay_by {
        fail(env, Error::DeadlinePassed);
    }
    let amount = c.contribution + if m.pay_by > 0 { t.late_fee } else { 0 };
    usdc(env).transfer(&member, &env.current_contract_address(), &amount);
    let mut b = books(env);
    record_payment(env, t, id, &c, &mut m, &mut b);
    c.members.set(i, m);
    set_books(env, &b);
    save(env, id, &c);
}

fn pay_out(env: &Env, id: u32, c: &mut Circle, b: &mut Books) {
    let size = c.members.len();
    let turn = c.cycle;
    let pot = c.contribution * size as i128;
    let mut r = c.members.get_unchecked(turn);
    r.claimable += pot;
    let recipient = r.addr.clone();
    c.members.set(turn, r);
    b.contributions -= pot;
    b.claims += pot;

    c.cycle += 1;
    let completed = c.cycle == size;
    if completed {
        c.status = Status::Completed;
    }
    for i in 0..size {
        let mut m = c.members.get_unchecked(i);
        if completed {
            m.claimable += m.collateral;
            b.claims += m.collateral;
            b.collateral -= m.collateral;
            m.collateral = 0;
        } else {
            m.paid = false;
        }
        c.members.set(i, m);
    }
    Closed { id, recipient, cycle: turn, pot, completed }.publish(env);
}

/// Refunds this cycle's payments and collateral, and splits the defaulters'
/// collateral among everyone else.
fn dissolve(env: &Env, id: u32, c: &mut Circle, b: &mut Books, defaulters: Vec<Address>) {
    let size = c.members.len();
    let others = (size - defaulters.len()) as i128;
    let mut forfeited: i128 = 0;
    for m in c.members.iter() {
        if defaulters.contains(&m.addr) {
            forfeited += m.collateral;
        }
    }
    let share = if others > 0 { forfeited / others } else { 0 };
    let mut dust = forfeited - share * others;

    for i in 0..size {
        let mut m = c.members.get_unchecked(i);
        if !defaulters.contains(&m.addr) {
            let refund = if m.paid { c.contribution } else { 0 };
            let back = refund + m.collateral + share + dust;
            dust = 0;
            m.claimable += back;
            b.contributions -= refund;
            b.claims += back;
        }
        b.collateral -= m.collateral;
        m.collateral = 0;
        m.paid = false;
        m.pay_by = 0;
        c.members.set(i, m);
    }
    // Only if every member defaulted.
    if others == 0 {
        b.late_fees += forfeited;
    }
    c.status = Status::Dissolved;
    Dissolved { id, cycle: c.cycle, defaulters }.publish(env);
}

/// Anyone may trigger it; funds only ever go to the member.
pub fn claim(env: &Env, id: u32, member: Address) -> i128 {
    let mut c = load(env, id);
    let (i, mut m) = find(env, &c, &member);
    let amount = m.claimable;
    if amount == 0 {
        fail(env, Error::NothingToClaim);
    }
    m.claimable = 0;
    c.members.set(i, m);
    save(env, id, &c);
    let mut b = books(env);
    b.claims -= amount;
    set_books(env, &b);
    usdc(env).transfer(&env.current_contract_address(), &member, &amount);
    Claimed { id, member, amount }.publish(env);
    amount
}

/// Sends joining and late fees to the treasury.
pub fn sweep(env: &Env) {
    let mut b = books(env);
    let amount = b.joining_fees + b.late_fees;
    if amount > 0 {
        b.joining_fees = 0;
        b.late_fees = 0;
        set_books(env, &b);
        usdc(env).transfer(
            &env.current_contract_address(),
            &address(env, Key::Treasury),
            &amount,
        );
    }
}

#[macro_export]
macro_rules! tier_contract {
    ($name:ident, $tier:expr) => {
        #[soroban_sdk::contract]
        pub struct $name;

        #[soroban_sdk::contractimpl]
        impl $name {
            pub fn __constructor(
                env: soroban_sdk::Env,
                usdc: soroban_sdk::Address,
                treasury: soroban_sdk::Address,
            ) {
                $crate::init(&env, usdc, treasury)
            }
            pub fn start(
                env: soroban_sdk::Env,
                members: soroban_sdk::Vec<soroban_sdk::Address>,
                contribution: i128,
                allowance_expiration_ledger: u32,
            ) -> u32 {
                $crate::start(&env, &$tier, members, contribution, allowance_expiration_ledger)
            }
            pub fn run_cycle(env: soroban_sdk::Env, id: u32) {
                $crate::run_cycle(&env, &$tier, id)
            }
            pub fn pay(env: soroban_sdk::Env, id: u32, member: soroban_sdk::Address) {
                $crate::pay(&env, &$tier, id, member)
            }
            pub fn claim(env: soroban_sdk::Env, id: u32, member: soroban_sdk::Address) -> i128 {
                $crate::claim(&env, id, member)
            }
            pub fn sweep(env: soroban_sdk::Env) {
                $crate::sweep(&env)
            }
            pub fn books(env: soroban_sdk::Env) -> $crate::Books {
                $crate::books(&env)
            }
            pub fn get_circle(env: soroban_sdk::Env, id: u32) -> $crate::Circle {
                $crate::load(&env, id)
            }
            pub fn circle_count(env: soroban_sdk::Env) -> u32 {
                $crate::count(&env)
            }
        }
    };
}
