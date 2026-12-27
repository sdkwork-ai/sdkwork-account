-- sdkwork:migration
-- id: 0005_account_reference_indexes
-- engine: postgres
-- module: account
-- purpose: Revert the reference/tenant supporting indexes.
-- reversible: true
-- rollback: down-migration
-- transactional: false
-- lock: share-update-exclusive (DROP INDEX CONCURRENTLY does not block reads/writes)
-- lock_timeout: 5s
-- statement_timeout: 60min

SET lock_timeout = '5s';
SET statement_timeout = '60min';

DROP INDEX CONCURRENTLY IF EXISTS idx_acct_outbox_event_tenant_scope;
DROP INDEX CONCURRENTLY IF EXISTS idx_acct_ledger_fulfillment_fence_event_fence_id;
