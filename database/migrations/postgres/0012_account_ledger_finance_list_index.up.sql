-- sdkwork:migration
-- id: 0012_account_ledger_finance_list_index
-- engine: postgres
-- module: account
-- purpose: Reconcile the admin finance ledger list index on acct_ledger_entry that was created only by cloudrouter migration 0070 and therefore absent from every fresh account/cloudrouter baseline install.
-- reversible: false
-- rollback: forward-fix (the index is additive and serves the admin finance ledger list keyset; dropping it would restore the missing-index drift)
-- transactional: true
-- lock: share (plain CREATE INDEX takes SHARE on the table for the build)
-- lock_timeout: 5s
-- statement_timeout: 60s

BEGIN;

CREATE INDEX IF NOT EXISTS idx_acct_ledger_entry_finance_list
    ON acct_ledger_entry (tenant_id, organization_id, created_at DESC NULLS LAST, id DESC);

COMMIT;
