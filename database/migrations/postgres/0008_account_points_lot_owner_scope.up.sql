-- sdkwork:migration
-- id: 0008_account_points_lot_owner_scope
-- engine: postgres
-- module: sdkwork-account
-- purpose: Make points lot asset rows owner-scoped by adding organization_id
--   to acct_points_lot and acct_points_lot_allocation, backfilling it from the
--   owning account, and widening uniqueness/lookup indexes to bind the exact
--   (tenant_id, organization_id) owner (PAYMENT_SCOPE_SPEC.md section 5/7,
--   DATABASE_SPEC.md section 16.5).
-- reversible: false
-- rollback: forward-fix (reverting would drop asset-owner attribution and
--   re-introduce cross-owner allocation key collisions)
-- transactional: true
-- lock: explicit
-- lock_timeout: 5s
-- statement_timeout: 60s

BEGIN;

ALTER TABLE acct_points_lot
    ADD COLUMN IF NOT EXISTS organization_id BIGINT NOT NULL DEFAULT 0;
UPDATE acct_points_lot AS lot
SET organization_id = account.organization_id
FROM acct_account AS account
WHERE account.id = lot.account_id
  AND account.tenant_id = lot.tenant_id
  AND lot.organization_id = 0;

ALTER TABLE acct_points_lot_allocation
    ADD COLUMN IF NOT EXISTS organization_id BIGINT NOT NULL DEFAULT 0;
UPDATE acct_points_lot_allocation AS allocation
SET organization_id = account.organization_id
FROM acct_account AS account
WHERE account.id = allocation.account_id
  AND account.tenant_id = allocation.tenant_id
  AND allocation.organization_id = 0;

ALTER TABLE acct_points_lot_allocation
    DROP CONSTRAINT IF EXISTS uk_acct_points_lot_allocation_ledger_lot;
ALTER TABLE acct_points_lot_allocation
    ADD CONSTRAINT uk_acct_points_lot_allocation_ledger_lot
    UNIQUE (tenant_id, organization_id, ledger_id, lot_id);

DROP INDEX IF EXISTS idx_acct_points_lot_account_expires;
CREATE INDEX IF NOT EXISTS idx_acct_points_lot_account_expires
    ON acct_points_lot (tenant_id, organization_id, account_id, expires_at);

DROP INDEX IF EXISTS idx_acct_points_lot_allocation_ledger;
CREATE INDEX IF NOT EXISTS idx_acct_points_lot_allocation_ledger
    ON acct_points_lot_allocation (tenant_id, organization_id, ledger_id);

COMMIT;
