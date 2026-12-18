-- sdkwork:migration
-- id: 0004_acct_token_bank_lots
-- engine: postgres
-- module: sdkwork-account
-- purpose: Add the account-owned Token Bank lot subledger (expiring grants,
--   hold reservations, postings) and backfill every existing positive Token
--   Bank wallet into a non-expiring opening lot with provenance. Aggregate
--   available/frozen stays the spendable balance; lots are its composition.
-- reversible: false
-- rollback: forward-fix (live lot balances, hold reservations and postings are
--   financial facts; a destructive down migration is refused)
-- transactional: true
-- lock: lightweight
-- lock_timeout: 2s
-- statement_timeout: 30s

BEGIN;

CREATE TABLE IF NOT EXISTS acct_token_bank_lot (
    id BIGINT PRIMARY KEY,
    uuid VARCHAR(64) NOT NULL,
    tenant_id BIGINT NOT NULL,
    organization_id BIGINT NOT NULL DEFAULT 0,
    account_id BIGINT NOT NULL,
    owner_type VARCHAR(32) NOT NULL,
    owner_id BIGINT NOT NULL,
    granted_amount BIGINT NOT NULL,
    remaining_amount BIGINT NOT NULL,
    reserved_amount BIGINT NOT NULL DEFAULT 0,
    source_type VARCHAR(64) NOT NULL,
    source_id VARCHAR(200) NOT NULL,
    expires_at TIMESTAMPTZ,
    status INTEGER NOT NULL DEFAULT 1,
    cap_eligible BOOLEAN NOT NULL DEFAULT FALSE,
    cap_target_remaining BIGINT,
    original_ledger_id BIGINT,
    provenance_json JSONB NOT NULL DEFAULT '{}'::jsonb,
    version BIGINT NOT NULL DEFAULT 0,
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    CONSTRAINT uk_acct_token_bank_lot_uuid UNIQUE (uuid),
    CONSTRAINT uk_acct_token_bank_lot_source UNIQUE
        (tenant_id, organization_id, account_id, source_type, source_id),
    CONSTRAINT ck_acct_token_bank_lot_scope CHECK
        (tenant_id > 0 AND organization_id >= 0 AND account_id > 0 AND owner_id > 0),
    CONSTRAINT ck_acct_token_bank_lot_amounts CHECK
        (granted_amount > 0 AND remaining_amount >= 0 AND reserved_amount >= 0
         AND remaining_amount + reserved_amount <= granted_amount),
    CONSTRAINT ck_acct_token_bank_lot_status CHECK (status IN (1, 2, 3)),
    CONSTRAINT ck_acct_token_bank_lot_cap_target CHECK
        (cap_target_remaining IS NULL OR (cap_eligible AND cap_target_remaining >= 0)),
    CONSTRAINT ck_acct_token_bank_lot_source CHECK
        (length(btrim(source_type)) > 0 AND length(btrim(source_id)) > 0)
);

CREATE INDEX IF NOT EXISTS idx_acct_token_bank_lot_draw
    ON acct_token_bank_lot
        (tenant_id, account_id, status, expires_at ASC NULLS LAST, created_at ASC, id ASC);
CREATE INDEX IF NOT EXISTS idx_acct_token_bank_lot_source
    ON acct_token_bank_lot (tenant_id, source_type, source_id);
CREATE INDEX IF NOT EXISTS idx_acct_token_bank_lot_expiry
    ON acct_token_bank_lot (tenant_id, expires_at)
    WHERE remaining_amount > 0;

CREATE TABLE IF NOT EXISTS acct_token_bank_lot_posting (
    id BIGINT PRIMARY KEY,
    uuid VARCHAR(64) NOT NULL,
    tenant_id BIGINT NOT NULL,
    organization_id BIGINT NOT NULL DEFAULT 0,
    account_id BIGINT NOT NULL,
    lot_id BIGINT NOT NULL,
    ledger_id BIGINT,
    ledger_uuid VARCHAR(64),
    posting_ref VARCHAR(200) NOT NULL,
    posting_kind VARCHAR(32) NOT NULL,
    amount BIGINT NOT NULL,
    source_type VARCHAR(64) NOT NULL,
    source_id VARCHAR(200) NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    CONSTRAINT uk_acct_token_bank_lot_posting_uuid UNIQUE (uuid),
    CONSTRAINT uk_acct_token_bank_lot_posting_ref UNIQUE (tenant_id, posting_ref),
    CONSTRAINT ck_acct_token_bank_lot_posting_scope CHECK
        (tenant_id > 0 AND organization_id >= 0 AND account_id > 0 AND lot_id > 0),
    CONSTRAINT ck_acct_token_bank_lot_posting_amount CHECK (amount > 0),
    CONSTRAINT ck_acct_token_bank_lot_posting_kind CHECK
        (posting_kind IN ('grant', 'opening_balance', 'debit', 'expire', 'cap_forfeit')),
    CONSTRAINT ck_acct_token_bank_lot_posting_ledger CHECK
        (posting_kind = 'opening_balance' OR ledger_id IS NOT NULL)
);

CREATE INDEX IF NOT EXISTS idx_acct_token_bank_lot_posting_lot
    ON acct_token_bank_lot_posting (tenant_id, lot_id, created_at ASC, id ASC);
CREATE INDEX IF NOT EXISTS idx_acct_token_bank_lot_posting_ledger
    ON acct_token_bank_lot_posting (tenant_id, ledger_id);

CREATE TABLE IF NOT EXISTS acct_token_bank_lot_reservation (
    id BIGINT PRIMARY KEY,
    uuid VARCHAR(64) NOT NULL,
    tenant_id BIGINT NOT NULL,
    organization_id BIGINT NOT NULL DEFAULT 0,
    account_id BIGINT NOT NULL,
    lot_id BIGINT NOT NULL,
    hold_id BIGINT NOT NULL,
    hold_uuid VARCHAR(64) NOT NULL,
    reserved_amount BIGINT NOT NULL,
    captured_amount BIGINT NOT NULL DEFAULT 0,
    released_amount BIGINT NOT NULL DEFAULT 0,
    forfeited_amount BIGINT NOT NULL DEFAULT 0,
    status INTEGER NOT NULL DEFAULT 1,
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    CONSTRAINT uk_acct_token_bank_lot_reservation_uuid UNIQUE (uuid),
    CONSTRAINT uk_acct_token_bank_lot_reservation_hold_lot UNIQUE (tenant_id, hold_id, lot_id),
    CONSTRAINT ck_acct_token_bank_lot_reservation_scope CHECK
        (tenant_id > 0 AND organization_id >= 0 AND account_id > 0 AND lot_id > 0),
    CONSTRAINT ck_acct_token_bank_lot_reservation_amounts CHECK
        (reserved_amount > 0 AND captured_amount >= 0 AND released_amount >= 0
         AND forfeited_amount >= 0
         AND captured_amount + released_amount + forfeited_amount <= reserved_amount),
    CONSTRAINT ck_acct_token_bank_lot_reservation_status CHECK (status IN (1, 2, 3, 4))
);

CREATE INDEX IF NOT EXISTS idx_acct_token_bank_lot_reservation_hold
    ON acct_token_bank_lot_reservation (tenant_id, hold_id, status);
CREATE INDEX IF NOT EXISTS idx_acct_token_bank_lot_reservation_lot
    ON acct_token_bank_lot_reservation (tenant_id, lot_id, status);

-- Backfill every existing positive Token Bank wallet into one non-expiring
-- opening lot. available becomes unreserved remaining, frozen becomes reserved,
-- and the historical total is preserved as granted. Provenance is the account
-- uuid plus a deterministic migration/posting reference.
WITH opening AS (
    SELECT
        account.id AS account_id,
        account.uuid AS account_uuid,
        account.tenant_id,
        account.organization_id,
        account.owner_type,
        account.owner_id,
        account.available_amount,
        account.frozen_amount,
        account.available_amount + account.frozen_amount AS granted_amount,
        ROW_NUMBER() OVER (ORDER BY account.tenant_id, account.id) AS row_no,
        COALESCE((SELECT MAX(lot.id) FROM acct_token_bank_lot lot), 0) AS max_lot_id
    FROM acct_account account
    WHERE account.asset_code = 'token_bank'
      AND account.available_amount + account.frozen_amount > 0
      AND NOT EXISTS (
          SELECT 1
          FROM acct_token_bank_lot existing
          WHERE existing.tenant_id = account.tenant_id
            AND existing.account_id = account.id
      )
)
INSERT INTO acct_token_bank_lot
    (id, uuid, tenant_id, organization_id, account_id, owner_type, owner_id,
     granted_amount, remaining_amount, reserved_amount, source_type, source_id,
     expires_at, status, cap_eligible, original_ledger_id, provenance_json,
     version, created_at, updated_at)
SELECT
    opening.max_lot_id + opening.row_no,
    md5('acct-token-bank-opening:' || opening.account_uuid),
    opening.tenant_id,
    opening.organization_id,
    opening.account_id,
    opening.owner_type,
    opening.owner_id,
    opening.granted_amount,
    opening.available_amount,
    opening.frozen_amount,
    'opening_balance',
    opening.account_uuid,
    NULL,
    1,
    FALSE,
    NULL,
    jsonb_build_object(
        'migration', '0004_acct_token_bank_lots',
        'accountUuid', opening.account_uuid,
        'availableAmount', opening.available_amount::text,
        'frozenAmount', opening.frozen_amount::text
    ),
    0,
    CURRENT_TIMESTAMP,
    CURRENT_TIMESTAMP
FROM opening
ON CONFLICT DO NOTHING;

-- Record the opening lot as a posting with its unique grant reference. The
-- opening balance predates the lot subledger, so it has no originating ledger
-- row; every later grant/debit/expire/cap posting carries its ledger reference.
WITH opening_posting AS (
    SELECT
        lot.id AS lot_id,
        lot.tenant_id,
        lot.organization_id,
        lot.account_id,
        lot.granted_amount,
        lot.source_type,
        lot.source_id,
        lot.created_at,
        ROW_NUMBER() OVER (ORDER BY lot.tenant_id, lot.id) AS row_no,
        COALESCE((SELECT MAX(posting.id) FROM acct_token_bank_lot_posting posting), 0)
            AS max_posting_id
    FROM acct_token_bank_lot lot
    WHERE lot.source_type = 'opening_balance'
      AND NOT EXISTS (
          SELECT 1
          FROM acct_token_bank_lot_posting posting
          WHERE posting.tenant_id = lot.tenant_id
            AND posting.posting_ref = 'opening_balance:' || lot.source_id
      )
)
INSERT INTO acct_token_bank_lot_posting
    (id, uuid, tenant_id, organization_id, account_id, lot_id, ledger_id,
     ledger_uuid, posting_ref, posting_kind, amount, source_type, source_id,
     created_at)
SELECT
    opening_posting.max_posting_id + opening_posting.row_no,
    md5('acct-token-bank-opening-posting:' || opening_posting.lot_id::text),
    opening_posting.tenant_id,
    opening_posting.organization_id,
    opening_posting.account_id,
    opening_posting.lot_id,
    NULL,
    NULL,
    'opening_balance:' || opening_posting.source_id,
    'opening_balance',
    opening_posting.granted_amount,
    opening_posting.source_type,
    opening_posting.source_id,
    opening_posting.created_at
FROM opening_posting
ON CONFLICT DO NOTHING;

-- Existing active Token Bank holds are already frozen in the aggregate. Map
-- their amounts to reservations against the opening lot so settlement/release
-- keeps working. Allocations are capped by the lot's reserved amount; if the
-- frozen aggregate exceeds the active holds (a historical anomaly), the
-- remainder is kept as an unattributed frozen reservation instead of becoming
-- spendable again.
WITH hold_allocation AS (
    SELECT
        hold.id AS hold_id,
        hold.uuid AS hold_uuid,
        hold.tenant_id,
        hold.organization_id,
        hold.account_id,
        lot.id AS lot_id,
        lot.uuid AS lot_uuid,
        lot.reserved_amount,
        LEAST(
            hold.amount,
            GREATEST(
                lot.reserved_amount - COALESCE(
                    SUM(hold.amount) OVER (
                        PARTITION BY lot.id
                        ORDER BY hold.created_at ASC, hold.id ASC
                        ROWS BETWEEN UNBOUNDED PRECEDING AND 1 PRECEDING
                    ),
                    0
                ),
                0
            )
        ) AS allocated_amount
    FROM acct_hold hold
    INNER JOIN acct_token_bank_lot lot
        ON lot.tenant_id = hold.tenant_id
       AND lot.account_id = hold.account_id
       AND lot.source_type = 'opening_balance'
    WHERE hold.asset_code = 'token_bank'
      AND hold.status = 1
      AND hold.amount > 0
      -- Only holds that existed when the opening lot was backfilled belong to
      -- this migration. Holds created later already reserved their own lots;
      -- re-running the migration must never add a second reservation for them.
      AND hold.created_at <= lot.created_at
      AND NOT EXISTS (
          SELECT 1
          FROM acct_token_bank_lot_reservation reservation
          WHERE reservation.tenant_id = hold.tenant_id
            AND reservation.hold_id = hold.id
            AND reservation.lot_id = lot.id
      )
),
allocated AS (
    SELECT
        hold_allocation.*,
        ROW_NUMBER() OVER (ORDER BY hold_allocation.tenant_id, hold_allocation.hold_id)
            AS row_no,
        COALESCE((SELECT MAX(reservation.id) FROM acct_token_bank_lot_reservation reservation), 0)
            AS max_reservation_id
    FROM hold_allocation
    WHERE hold_allocation.allocated_amount > 0
)
INSERT INTO acct_token_bank_lot_reservation
    (id, uuid, tenant_id, organization_id, account_id, lot_id, hold_id, hold_uuid,
     reserved_amount, captured_amount, released_amount, forfeited_amount, status,
     created_at, updated_at)
SELECT
    allocated.max_reservation_id + allocated.row_no,
    md5('acct-token-bank-opening-reservation:' || allocated.lot_uuid || ':'
        || allocated.hold_id::text || ':' || allocated.hold_uuid),
    allocated.tenant_id,
    allocated.organization_id,
    allocated.account_id,
    allocated.lot_id,
    allocated.hold_id,
    allocated.hold_uuid,
    allocated.allocated_amount,
    0,
    0,
    0,
    1,
    CURRENT_TIMESTAMP,
    CURRENT_TIMESTAMP
FROM allocated
ON CONFLICT DO NOTHING;

-- Preserve any frozen amount that is not backed by an active hold as a frozen
-- opening reservation with hold_id = 0. It is never released or settled, so the
-- historical frozen aggregate keeps its exact non-spendable behaviour.
WITH frozen_gap AS (
    SELECT
        lot.id AS lot_id,
        lot.uuid AS lot_uuid,
        lot.tenant_id,
        lot.organization_id,
        lot.account_id,
        lot.reserved_amount - COALESCE((
            SELECT SUM(reservation.reserved_amount)
            FROM acct_token_bank_lot_reservation reservation
            WHERE reservation.tenant_id = lot.tenant_id
              AND reservation.lot_id = lot.id
        ), 0) AS unattributed_reserved,
        ROW_NUMBER() OVER (ORDER BY lot.tenant_id, lot.id) AS row_no,
        COALESCE((SELECT MAX(reservation.id) FROM acct_token_bank_lot_reservation reservation), 0)
            AS max_reservation_id
    FROM acct_token_bank_lot lot
    WHERE lot.source_type = 'opening_balance'
      AND lot.reserved_amount > 0
      AND NOT EXISTS (
          SELECT 1
          FROM acct_token_bank_lot_reservation reservation
          WHERE reservation.tenant_id = lot.tenant_id
            AND reservation.lot_id = lot.id
            AND reservation.hold_id = 0
      )
)
INSERT INTO acct_token_bank_lot_reservation
    (id, uuid, tenant_id, organization_id, account_id, lot_id, hold_id, hold_uuid,
     reserved_amount, captured_amount, released_amount, forfeited_amount, status,
     created_at, updated_at)
SELECT
    frozen_gap.max_reservation_id + frozen_gap.row_no,
    md5('acct-token-bank-opening-frozen:' || frozen_gap.lot_uuid),
    frozen_gap.tenant_id,
    frozen_gap.organization_id,
    frozen_gap.account_id,
    frozen_gap.lot_id,
    0,
    md5('acct-token-bank-opening-frozen-hold:' || frozen_gap.lot_uuid),
    frozen_gap.unattributed_reserved,
    0,
    0,
    0,
    1,
    CURRENT_TIMESTAMP,
    CURRENT_TIMESTAMP
FROM frozen_gap
WHERE frozen_gap.unattributed_reserved > 0
ON CONFLICT DO NOTHING;

COMMIT;
