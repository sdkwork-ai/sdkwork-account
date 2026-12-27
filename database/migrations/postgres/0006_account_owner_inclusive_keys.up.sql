-- sdkwork:migration
-- id: 0006_account_owner_inclusive_keys
-- engine: postgres
-- module: sdkwork-account
-- purpose: Make account business, idempotency, ledger, hold, transfer,
--   billing-history, Token Bank lot, and fulfillment-fence uniqueness keys
--   owner-inclusive by including organization_id alongside tenant_id
--   (PAYMENT_SCOPE_SPEC.md section 7, DATABASE_SPEC.md section 16.5).
--   No table or column is added; the contract table registries need no change.
-- reversible: false
-- rollback: forward-fix (reverting would re-introduce cross-owner key collisions
--   and tenant-wide uniqueness pools; an old owner-less unique key cannot be
--   re-established without dropping owner-separated data)
-- transactional: true
-- lock: explicit
-- lock_timeout: 5s
-- statement_timeout: 60s

BEGIN;

ALTER TABLE acct_billing_history
    DROP CONSTRAINT IF EXISTS uk_acct_billing_history_no;
ALTER TABLE acct_billing_history
    ADD CONSTRAINT uk_acct_billing_history_no
    UNIQUE (tenant_id, organization_id, history_no);

ALTER TABLE acct_hold
    DROP CONSTRAINT IF EXISTS uk_acct_hold_business_no;
ALTER TABLE acct_hold
    ADD CONSTRAINT uk_acct_hold_business_no
    UNIQUE (tenant_id, organization_id, business_no);
ALTER TABLE acct_hold
    DROP CONSTRAINT IF EXISTS uk_acct_hold_idempotency;
ALTER TABLE acct_hold
    ADD CONSTRAINT uk_acct_hold_idempotency
    UNIQUE (tenant_id, organization_id, idempotency_key);

ALTER TABLE acct_ledger_entry
    DROP CONSTRAINT IF EXISTS uk_acct_ledger_entry_business_no;
ALTER TABLE acct_ledger_entry
    ADD CONSTRAINT uk_acct_ledger_entry_business_no
    UNIQUE (tenant_id, organization_id, business_no);
ALTER TABLE acct_ledger_entry
    DROP CONSTRAINT IF EXISTS uk_acct_ledger_entry_idempotency;
ALTER TABLE acct_ledger_entry
    ADD CONSTRAINT uk_acct_ledger_entry_idempotency
    UNIQUE (tenant_id, organization_id, idempotency_key);

ALTER TABLE acct_ledger_fulfillment_fence_event
    DROP CONSTRAINT IF EXISTS uk_acct_ledger_fulfillment_fence_event_idempotency;
ALTER TABLE acct_ledger_fulfillment_fence_event
    ADD CONSTRAINT uk_acct_ledger_fulfillment_fence_event_idempotency
    UNIQUE (tenant_id, organization_id, idempotency_key);

ALTER TABLE acct_token_bank_lot_posting
    DROP CONSTRAINT IF EXISTS uk_acct_token_bank_lot_posting_ref;
ALTER TABLE acct_token_bank_lot_posting
    ADD CONSTRAINT uk_acct_token_bank_lot_posting_ref
    UNIQUE (tenant_id, organization_id, posting_ref);

ALTER TABLE acct_token_bank_lot_reservation
    DROP CONSTRAINT IF EXISTS uk_acct_token_bank_lot_reservation_hold_lot;
ALTER TABLE acct_token_bank_lot_reservation
    ADD CONSTRAINT uk_acct_token_bank_lot_reservation_hold_lot
    UNIQUE (tenant_id, organization_id, hold_id, lot_id);

ALTER TABLE acct_token_bank_settlement_snapshot
    DROP CONSTRAINT IF EXISTS uk_acct_token_bank_settlement_snapshot_no;
ALTER TABLE acct_token_bank_settlement_snapshot
    ADD CONSTRAINT uk_acct_token_bank_settlement_snapshot_no
    UNIQUE (tenant_id, organization_id, settlement_no);

ALTER TABLE acct_transfer
    DROP CONSTRAINT IF EXISTS uk_acct_transfer_business_no;
ALTER TABLE acct_transfer
    ADD CONSTRAINT uk_acct_transfer_business_no
    UNIQUE (tenant_id, organization_id, business_no);
ALTER TABLE acct_transfer
    DROP CONSTRAINT IF EXISTS uk_acct_transfer_idempotency;
ALTER TABLE acct_transfer
    ADD CONSTRAINT uk_acct_transfer_idempotency
    UNIQUE (tenant_id, organization_id, idempotency_key);

COMMIT;
