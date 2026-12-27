-- sdkwork:migration
-- id: 0007_account_idempotency_owner_scope
-- engine: postgres
-- module: sdkwork-account
-- purpose: Make account idempotency records owner-scoped by adding the
--   organization_id column and replacing the tenant-wide idempotency key with
--   an owner-inclusive (tenant_id, organization_id, scope, idempotency_key)
--   unique constraint (PAYMENT_SCOPE_SPEC.md section 7, DATABASE_SPEC.md
--   section 16.5).
-- reversible: false
-- rollback: forward-fix (reverting would re-introduce cross-owner idempotency
--   key collisions and drop owner attribution from existing records)
-- transactional: true
-- lock: explicit
-- lock_timeout: 5s
-- statement_timeout: 60s

BEGIN;

ALTER TABLE acct_idempotency_record
    ADD COLUMN IF NOT EXISTS organization_id BIGINT NOT NULL DEFAULT 0;

ALTER TABLE acct_idempotency_record
    DROP CONSTRAINT IF EXISTS uk_acct_idempotency_record_key;
ALTER TABLE acct_idempotency_record
    ADD CONSTRAINT uk_acct_idempotency_record_key
    UNIQUE (tenant_id, organization_id, scope, idempotency_key);

COMMIT;
