-- sdkwork:migration
-- id: 0003_acct_ledger_fulfillment_fence
-- engine: postgres
-- module: sdkwork-account
-- purpose: Add the durable cross-service ledger fulfillment fence and append-only audit events.
-- reversible: false
-- rollback: forward-fix (live fulfillment generations and audit facts are never dropped).
-- transactional: true
-- lock: lightweight
-- lock_timeout: 2s
-- statement_timeout: 30s

BEGIN;

CREATE TABLE IF NOT EXISTS acct_ledger_fulfillment_fence (
    id BIGINT PRIMARY KEY,
    uuid VARCHAR(64) NOT NULL,
    tenant_id BIGINT NOT NULL,
    organization_id BIGINT NOT NULL DEFAULT 0,
    owner_type VARCHAR(32) NOT NULL DEFAULT 'USER',
    owner_id BIGINT NOT NULL,
    resource_id VARCHAR(200) NOT NULL,
    fencing_key VARCHAR(200) NOT NULL,
    status VARCHAR(16) NOT NULL DEFAULT 'active',
    version BIGINT NOT NULL DEFAULT 0,
    account_id BIGINT,
    asset_code VARCHAR(32),
    currency_code VARCHAR(16),
    amount BIGINT,
    credit_idempotency_key VARCHAR(200),
    credit_request_no VARCHAR(128),
    credit_ledger_id BIGINT,
    credit_transaction_no VARCHAR(128),
    compensates_idempotency_key VARCHAR(200),
    compensation_ledger_id BIGINT,
    compensation_idempotency_key VARCHAR(200),
    superseded_by_fencing_key VARCHAR(200),
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    CONSTRAINT uk_acct_ledger_fulfillment_fence_uuid UNIQUE (uuid),
    CONSTRAINT uk_acct_ledger_fulfillment_fence_scope UNIQUE
        (tenant_id, organization_id, owner_type, owner_id, resource_id),
    CONSTRAINT ck_acct_ledger_fulfillment_fence_status
        CHECK (status IN ('active', 'compensated', 'superseded')),
    CONSTRAINT ck_acct_ledger_fulfillment_fence_scope_ids
        CHECK (tenant_id > 0 AND organization_id >= 0 AND owner_id > 0),
    CONSTRAINT ck_acct_ledger_fulfillment_fence_amount CHECK (amount IS NULL OR amount > 0),
    CONSTRAINT ck_acct_ledger_fulfillment_fence_supersede
        CHECK (superseded_by_fencing_key IS NULL OR superseded_by_fencing_key <> fencing_key)
);

CREATE TABLE IF NOT EXISTS acct_ledger_fulfillment_fence_event (
    id BIGINT PRIMARY KEY,
    uuid VARCHAR(64) NOT NULL,
    tenant_id BIGINT NOT NULL,
    organization_id BIGINT NOT NULL DEFAULT 0,
    fence_id BIGINT NOT NULL,
    owner_type VARCHAR(32) NOT NULL,
    owner_id BIGINT NOT NULL,
    resource_id VARCHAR(200) NOT NULL,
    fencing_key VARCHAR(200) NOT NULL,
    event_type VARCHAR(32) NOT NULL,
    request_no VARCHAR(128) NOT NULL,
    idempotency_key VARCHAR(200) NOT NULL,
    request_hash VARCHAR(128) NOT NULL,
    ledger_id BIGINT,
    compensates_idempotency_key VARCHAR(200),
    superseded_by_fencing_key VARCHAR(200),
    credit_applied BOOLEAN NOT NULL DEFAULT FALSE,
    fence_version BIGINT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    CONSTRAINT uk_acct_ledger_fulfillment_fence_event_uuid UNIQUE (uuid),
    CONSTRAINT uk_acct_ledger_fulfillment_fence_event_idempotency UNIQUE (tenant_id, idempotency_key),
    CONSTRAINT fk_acct_ledger_fulfillment_fence_event_fence
        FOREIGN KEY (fence_id) REFERENCES acct_ledger_fulfillment_fence (id),
    CONSTRAINT ck_acct_ledger_fulfillment_fence_event_type
        CHECK (event_type IN ('activated', 'credited', 'compensated', 'superseded'))
);

CREATE INDEX IF NOT EXISTS idx_acct_ledger_fulfillment_fence_key
    ON acct_ledger_fulfillment_fence (tenant_id, fencing_key);
CREATE INDEX IF NOT EXISTS idx_acct_ledger_fulfillment_fence_audit
    ON acct_ledger_fulfillment_fence_event
        (tenant_id, organization_id, owner_type, owner_id, resource_id, created_at DESC, id DESC);
CREATE INDEX IF NOT EXISTS idx_acct_ledger_fulfillment_fence_event_credit
    ON acct_ledger_fulfillment_fence_event
        (tenant_id, compensates_idempotency_key, created_at DESC);

COMMIT;
