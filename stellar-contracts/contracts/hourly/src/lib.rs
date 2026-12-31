//! Hourly tier, for development and demos only.
#![no_std]

ajo_core::tier_contract!(
    AjoHourly,
    ajo_core::Tier {
        period: 3600,
        grace: 1200,
        max_size: 7,
        plans: &[
            (5_000_000, 1_000_000), // $0.5, fee $0.1
            (10_000_000, 1_000_000), // $1, fee $0.1
            (15_000_000, 1_000_000), // $1.5, fee $0.1
            (20_000_000, 1_000_000), // $2, fee $0.1
        ],
        late_fee: 1_000_000, // $0.1
    }
);
