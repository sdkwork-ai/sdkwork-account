-- sdkwork:migration
-- id: 0011_account_exchange_owner_scope
-- engine: postgres
-- module: sdkwork-account
-- purpose: Make Token Bank exchange configuration/quotes/snapshots
--   owner-scoped by adding organization_id to acct_token_bank_exchange_rate,
--   acct_token_bank_exchange_quote, and acct_token_bank_exchange_snapshot,
--   backfilling quote/snapshot owners from the owning account, and widening
--   uniqueness/lookup indexes to bind the exact (tenant_id, organization_id)
--   owner (PAYMENT_SCOPE_SPEC.md section 5/7, DATABASE_SPEC.md section 16.5).
-- reversible: false
-- rollback: forward-fix (reverting would drop exchange-owner attribution and
--   re-introduce cross-owner quote/snapshot key collisions)
-- transactional: true
-- lock: explicit
-- lock_timeout: 5s
-- statement_timeout: 60s

BEGIN;

ALTER TABLE acct_token_bank_exchange_rate
    ADD COLUMN IF NOT EXISTS organization_id BIGINT NOT NULL DEFAULT 0;
ALTER TABLE acct_token_bank_exchange_rate
    DROP CONSTRAINT IF EXISTS uk_acct_token_bank_exchange_rate_no;
ALTER TABLE acct_token_bank_exchange_rate
    ADD CONSTRAINT uk_acct_token_bank_exchange_rate_no
    UNIQUE (tenant_id, organization_id, rate_no);
DROP INDEX IF EXISTS idx_acct_token_bank_exchange_rate_lookup;
CREATE INDEX IF NOT EXISTS idx_acct_token_bank_exchange_rate_lookup
    ON acct_token_bank_exchange_rate
        (tenant_id, organization_id, from_currency_code, channel, tenant_scope, status, effective_from DESC);

ALTER TABLE acct_token_bank_exchange_quote
    ADD COLUMN IF NOT EXISTS organization_id BIGINT NOT NULL DEFAULT 0;
UPDATE acct_token_bank_exchange_quote AS quote
SET organization_id = account.organization_id
FROM acct_account AS account
WHERE account.id = quote.account_id
  AND account.tenant_id = quote.tenant_id
  AND quote.organization_id = 0;
ALTER TABLE acct_token_bank_exchange_quote
    DROP CONSTRAINT IF EXISTS uk_acct_token_bank_exchange_quote_no;
ALTER TABLE acct_token_bank_exchange_quote
    ADD CONSTRAINT uk_acct_token_bank_exchange_quote_no
    UNIQUE (tenant_id, organization_id, quote_no);
ALTER TABLE acct_token_bank_exchange_quote
    DROP CONSTRAINT IF EXISTS uk_acct_token_bank_exchange_quote_idempotency;
ALTER TABLE acct_token_bank_exchange_quote
    ADD CONSTRAINT uk_acct_token_bank_exchange_quote_idempotency
    UNIQUE (tenant_id, organization_id, idempotency_key);
DROP INDEX IF EXISTS idx_acct_token_bank_exchange_quote_owner;
CREATE INDEX IF NOT EXISTS idx_acct_token_bank_exchange_quote_owner
    ON acct_token_bank_exchange_quote
        (tenant_id, organization_id, owner_type, owner_id, status, created_at DESC);

ALTER TABLE acct_token_bank_exchange_snapshot
    ADD COLUMN IF NOT EXISTS organization_id BIGINT NOT NULL DEFAULT 0;
UPDATE acct_token_bank_exchange_snapshot AS snapshot
SET organization_id = account.organization_id
FROM acct_account AS account
WHERE account.id = snapshot.account_id
  AND account.tenant_id = snapshot.tenant_id
  AND snapshot.organization_id = 0;
ALTER TABLE acct_token_bank_exchange_snapshot
    DROP CONSTRAINT IF EXISTS uk_acct_token_bank_exchange_snapshot_no;
ALTER TABLE acct_token_bank_exchange_snapshot
    ADD CONSTRAINT uk_acct_token_bank_exchange_snapshot_no
    UNIQUE (tenant_id, organization_id, snapshot_no);
DROP INDEX IF EXISTS idx_acct_token_bank_exchange_snapshot_account;
CREATE INDEX IF NOT EXISTS idx_acct_token_bank_exchange_snapshot_account
    ON acct_token_bank_exchange_snapshot
        (tenant_id, organization_id, account_id, created_at DESC);
DROP INDEX IF EXISTS idx_acct_token_bank_exchange_snapshot_order;
CREATE INDEX IF NOT EXISTS idx_acct_token_bank_exchange_snapshot_order
    ON acct_token_bank_exchange_snapshot
        (tenant_id, organization_id, order_id, payment_id);

COMMIT;
