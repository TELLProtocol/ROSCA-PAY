ALTER TABLE tier_config
  ADD COLUMN allowed_contributions JSON NULL,
  ADD COLUMN late_fee BIGINT UNSIGNED NOT NULL DEFAULT 0;

UPDATE tier_config SET allowed_sizes='[3,4,5,6,7]', min_contribution=50000000, max_contribution=200000000,
  min_fee=5000000, max_fee=5000000, late_fee=10000000, coverage_pct=100,
  allowed_contributions='[50000000,100000000,150000000,200000000]' WHERE tier=1;
UPDATE tier_config SET allowed_sizes='[3,4,5,6,7,8]', min_contribution=200000000, max_contribution=1000000000,
  min_fee=10000000, max_fee=30000000, late_fee=20000000, coverage_pct=100,
  allowed_contributions='[200000000,300000000,400000000,500000000,600000000,700000000,800000000,900000000,1000000000]' WHERE tier=2;
UPDATE tier_config SET allowed_sizes='[3,4,5,6,7,8,9,10,11,12]', min_contribution=1000000000, max_contribution=5000000000,
  min_fee=50000000, max_fee=50000000, late_fee=30000000, coverage_pct=100,
  allowed_contributions='[1000000000,1500000000,2000000000,2500000000,3000000000,3500000000,4000000000,4500000000,5000000000]' WHERE tier=3;
UPDATE tier_config SET min_contribution=5000000, max_contribution=20000000, late_fee=1000000, coverage_pct=100,
  allowed_contributions='[5000000,10000000,15000000,20000000]' WHERE tier=6;

ALTER TABLE circles MODIFY status ENUM('active','completed','dissolved') NOT NULL DEFAULT 'active';
ALTER TABLE circle_members_activities
  MODIFY status ENUM('active','ejected','completed','defaulted') NOT NULL DEFAULT 'active';
ALTER TABLE transactions MODIFY purpose ENUM('create_account','fund_xlm','trustline','start','approve','revoke',
  'run_cycle','pay','claim','sweep','repay','withdraw','extend_ttl','restore') NOT NULL;
ALTER TABLE notifications MODIFY type ENUM('lobby_filled','lobby_expired','signature_needed','allowance_renewal',
  'payment_due','payment_missed','payout','payout_unclaimed','ejected','debt_open','circle_dissolved') NOT NULL;
