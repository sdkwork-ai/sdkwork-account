-- sdkwork:migration
-- id: 0010_account_outbox_owner_scope
-- engine: postgres
-- module: sdkwork-account
-- purpose: Make account outbox events owner-scoped by adding organization_id
--   to acct_outbox_event, backfilling from the owning account, and replacing
--   the tenant-wide event-key uniqueness with an owner-inclusive key and
--   owner-aware retry lookup index (PAYMENT_SCOPE_SPEC.md section 5/7,
--   DATABASE_SPEC.md section 16.5).
-- reversible: false
-- rollback: forward-fix (reverting would drop event-owner attribution and
--   re-introduce tenant-wide outbox event-key collisions)
-- transactional: true
-- lock: explicit
-- lock_timeout: 5s
-- statement_timeout: 60s

BEGIN;

ALTER TABLE acct_outbox_event
    ADD COLUMN IF NOT EXISTS organization_id BIGINT NOT NULL DEFAULT 0;
UPDATE acct_outbox_event AS event
SET organization_id = account.organization_id
FROM acct_account AS account
WHERE account.id = event.aggregate_id
  AND account.tenant_id = event.tenant_id
  AND event.aggregate_type = 'account'
  AND event.organization_id = 0;

ALTER TABLE acct_outbox_event
    DROP CONSTRAINT IF EXISTS uk_acct_outbox_event_key;
ALTER TABLE acct_outbox_event
    ADD CONSTRAINT uk_acct_outbox_event_key
    UNIQUE (tenant_id, organization_id, event_key);

CREATE INDEX IF NOT EXISTS idx_acct_outbox_event_owner_status_retry
    ON acct_outbox_event (tenant_id, organization_id, status, next_retry_at);

COMMIT;
