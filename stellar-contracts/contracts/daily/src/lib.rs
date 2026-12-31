//! Tier 1: daily.
#![no_std]

ajo_core::tier_contract!(
    AjoDaily,
    ajo_core::Tier {
        period: 86400,
        grace: 21600,
        max_size: 7,
        plans: &[
            (50_000_000, 5_000_000), // $5, fee $0.5
            (100_000_000, 5_000_000), // $10, fee $0.5
            (150_000_000, 5_000_000), // $15, fee $0.5
            (200_000_000, 5_000_000), // $20, fee $0.5
        ],
        late_fee: 10_000_000, // $1
    }
);
