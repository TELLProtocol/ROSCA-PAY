# Ajo on Stellar (Soroban)

`core/` moves the money. `contracts/{hourly,daily,weekly,monthly}` hold the tier values,
for each tier. Lobbies and profiles stay in MySQL.

## Deploy (testnet)

Needs Rust 1.91+, stellar-cli 30+ and `rustup target add wasm32v1-none`.

    cargo test
    stellar contract build
    stellar keys generate deployer --network testnet --fund
    USDC=$(stellar contract id asset --network testnet \
      --asset USDC:GBBD47IF6LWK7P7MDEVSCWR7DPUWV3NY3DTQEVFL4NAT4AQH3ZLLFLA5)
    for t in hourly daily weekly monthly; do
      stellar contract deploy --wasm target/wasm32v1-none/release/ajo_$t.wasm \
        --source deployer --network testnet --alias ajo_$t \
        -- --usdc $USDC --treasury $(stellar keys address deployer)
    done

## Calls

| Call | Signed by | When |
|---|---|---|
| `start(members, contribution, allowance_expiration_ledger)` | every member | circle filled; `members` in payout order |
| `run_cycle(id)` | anyone | due date, then retry while someone is late |
| `pay(id, member)` | member | paying directly, usually when late |
| `claim(id, member)` | anyone (pays the member) | after a payout or dissolution |
| `sweep()` | anyone (pays the treasury) | any time |

## Rules

- `start` takes collateral (one contribution), the joining fee and the first contribution.
- A failed pull marks the member late and starts the grace period (hourly 20 min, daily 6 h,
  weekly 1 day, monthly 3 days). A late payment costs contribution + late fee.
- Still unpaid at a `run_cycle` after `pay_by`: the circle dissolves. This cycle's payments and
  collateral are returned, and the defaulter's collateral is split among the others.
- Joining and late fees go to the treasury. Joining fees are not refunded.
- Barring defaulters is the backend's job: read the `Dissolved` event.
- `books()` returns each term of the balance equation.

## MySQL

Run `migrate.sql`. `current_cycle` = contract `cycle` + 1.

Unaudited.
