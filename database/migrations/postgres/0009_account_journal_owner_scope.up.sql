-- sdkwork:migration
-- id: 0009_account_journal_owner_scope
-- engine: postgres
-- module: sdkwork-account
-- purpose: Make double-entry journal headers and lines owner-scoped by adding
--   organization_id to acct_journal and (tenant_id, organization_id) to
--   acct_journal_line, backfilling owner columns from ledger/account rows, and
--   widening journal uniqueness and line lookup indexes to bind the exact
--   (tenant_id, organization_id) owner (PAYMENT_SCOPE_SPEC.md section 5/7,
--   DATABASE_SPEC.md section 16.5).
-- reversible: false
-- rollback: forward-fix (reverting would drop journal-owner attribution and
--   re-introduce tenant-wide journal business/idempotency key collisions)
-- transactional: true
-- lock: explicit
-- lock_timeout: 5s
-- statement_timeout: 60s

BEGIN;

ALTER TABLE acct_journal
    ADD COLUMN IF NOT EXISTS organization_id BIGINT NOT NULL DEFAULT 0;
UPDATE acct_journal AS journal
SET organization_id = ledger.organization_id
FROM acct_ledger_entry AS ledger
WHERE ledger.tenant_id = journal.tenant_id
  AND ledger.journal_id = journal.id
  AND journal.organization_id = 0
  AND ledger.organization_id <> 0;

ALTER TABLE acct_journal_line
    ADD COLUMN IF NOT EXISTS tenant_id BIGINT NOT NULL DEFAULT 0;
ALTER TABLE acct_journal_line
    ADD COLUMN IF NOT EXISTS organization_id BIGINT NOT NULL DEFAULT 0;
UPDATE acct_journal_line AS journal_line
SET tenant_id = account.tenant_id,
    organization_id = account.organization_id
FROM acct_account AS account
WHERE account.id = journal_line.account_id
  AND (journal_line.tenant_id = 0 OR journal_line.organization_id = 0);

ALTER TABLE acct_journal
    DROP CONSTRAINT IF EXISTS uk_acct_journal_idempotency;
ALTER TABLE acct_journal
    ADD CONSTRAINT uk_acct_journal_idempotency
    UNIQUE (tenant_id, organization_id, idempotency_key);

ALTER TABLE acct_journal
    DROP CONSTRAINT IF EXISTS uk_acct_journal_business_no;
ALTER TABLE acct_journal
    ADD CONSTRAINT uk_acct_journal_business_no
    UNIQUE (tenant_id, organization_id, business_no);

DROP INDEX IF EXISTS idx_acct_journal_line_journal;
CREATE INDEX IF NOT EXISTS idx_acct_journal_line_journal
    ON acct_journal_line (tenant_id, organization_id, journal_id);

COMMIT;
