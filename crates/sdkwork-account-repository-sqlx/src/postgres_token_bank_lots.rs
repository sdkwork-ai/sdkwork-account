//! Token Bank lot subledger.
//!
//! The aggregate `acct_account.available_amount` / `frozen_amount` stays the one
//! spendable/frozen balance; `acct_token_bank_lot` is its composition:
//! `remaining_amount` equals available and `reserved_amount` equals frozen for
//! Token Bank wallets. Every mutation locks the account row first and then the
//! lot rows, so admission, hold reservation and lot movement see one consistent
//! snapshot and cannot oversell the last unit.

use chrono::{DateTime, Utc};
use sdkwork_account_service::{
    AccountTokenBankLotPort, AppendLedgerEntryCommand, CapTokenBankLotSourceCommand,
    CapTokenBankLotSourceOutcome, ExpireTokenBankLotsCommand, ExpireTokenBankLotsOutcome,
    GrantTokenBankLotCommand, GrantTokenBankLotOutcome, SweepExpiredTokenBankLotsCommand,
    SweepExpiredTokenBankLotsOutcome, TokenBankLotCapItem, TokenBankLotItem,
    TokenBankLotPostingReceipt,
};
use sdkwork_contract_service::{
    CommerceAccountAssetType, CommerceLedgerBusinessType, CommerceLedgerDirection, CommerceMoney,
    CommerceRequestHash, CommerceServiceError,
};
use sqlx::{Postgres, Row, Transaction};

use crate::postgres_account::{
    PostgresCommerceAccountStore, StoredAccount, format_amount_minor, integer_cell,
    map_stored_account, parse_amount_minor, string_cell,
};
use crate::store::{
    ACCOUNT_STATUS_ACTIVE, EXPIRE_SWEEP_BATCH_SIZE, OWNER_TYPE_USER, TOKEN_BANK_LOT_CAP_SCOPE,
    TOKEN_BANK_LOT_EXPIRE_SCOPE, TOKEN_BANK_LOT_RESERVATION_STATUS_FORFEITED,
    TOKEN_BANK_LOT_RESERVATION_STATUS_HELD, TOKEN_BANK_LOT_RESERVATION_STATUS_RELEASED,
    TOKEN_BANK_LOT_RESERVATION_STATUS_SETTLED, TOKEN_BANK_LOT_STATUS_ACTIVE,
    TOKEN_BANK_LOT_STATUS_DEPLETED, TOKEN_BANK_LOT_STATUS_EXPIRED,
    account_guard::require_positive_amount,
    billing_projection, format_i64, next_entity_id, next_entity_uuid, org_id_from_option,
    outbox::{
        OUTBOX_EVENT_TYPE_TOKEN_BANK_LOTS_CAPPED, OUTBOX_EVENT_TYPE_TOKEN_BANK_LOTS_EXPIRED,
        emit_domain_outbox_postgres,
    },
    parse_subject_i64, store_error,
};

const TOKEN_BANK_LOT_COLUMNS: &str = r#"
    id, uuid, tenant_id, organization_id, account_id, owner_type, owner_id,
    granted_amount, remaining_amount, reserved_amount, source_type, source_id,
    expires_at, status, cap_eligible, cap_target_remaining, original_ledger_id, provenance_json,
    version, created_at, updated_at
"#;

#[derive(Clone, Debug)]
struct TokenBankLotRow {
    id: i64,
    uuid: String,
    tenant_id: i64,
    organization_id: i64,
    account_id: i64,
    owner_type: String,
    owner_id: i64,
    granted_amount: i64,
    remaining_amount: i64,
    reserved_amount: i64,
    source_type: String,
    source_id: String,
    expires_at: Option<DateTime<Utc>>,
    status: i32,
    cap_eligible: bool,
    cap_target_remaining: Option<i64>,
    original_ledger_id: Option<i64>,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

#[derive(Clone, Debug)]
pub(crate) struct TokenBankLotCreditInput<'a> {
    pub tenant_id: i64,
    pub organization_id: i64,
    pub account_id: i64,
    pub owner_type: &'a str,
    pub owner_id: i64,
    pub amount: i64,
    pub source_type: &'a str,
    pub source_id: &'a str,
    pub posting_ref: &'a str,
    pub expires_at: Option<&'a str>,
    pub cap_eligible: bool,
    pub ledger_id: i64,
    pub ledger_uuid: &'a str,
    pub now: &'a str,
}

#[derive(Clone, Debug)]
pub(crate) struct TokenBankConsumedLot {
    pub lot_id: i64,
    pub expires_at: Option<DateTime<Utc>>,
    pub amount: i64,
}

#[derive(Clone, Debug)]
struct TokenBankReservationPlanEntry {
    reservation_id: i64,
    lot_id: i64,
    reservation_amount: i64,
    capture: i64,
    release: i64,
    forfeit: i64,
    lot_remaining_before: i64,
    lot_reserved_before: i64,
    lot_expires_at: Option<DateTime<Utc>>,
}

#[derive(Clone, Debug)]
pub(crate) struct TokenBankReservationPlan {
    pub total_reserved: i64,
    pub returned: i64,
    entries: Vec<TokenBankReservationPlanEntry>,
}

fn timestamp_required(
    row: &sqlx::postgres::PgRow,
    column: &str,
) -> Result<DateTime<Utc>, CommerceServiceError> {
    row.try_get::<DateTime<Utc>, _>(column)
        .map_err(|error| store_error(&format!("token bank lot timestamp {column}"), error))
}

fn timestamp_optional(
    row: &sqlx::postgres::PgRow,
    column: &str,
) -> Result<Option<DateTime<Utc>>, CommerceServiceError> {
    row.try_get::<Option<DateTime<Utc>>, _>(column)
        .map_err(|error| store_error(&format!("token bank lot timestamp {column}"), error))
}

fn integer_status_cell(row: &sqlx::postgres::PgRow, column: &str) -> i64 {
    row.try_get::<i32, _>(column)
        .map(i64::from)
        .or_else(|_| row.try_get::<i64, _>(column))
        .unwrap_or_default()
}

fn map_token_bank_lot_row(
    row: &sqlx::postgres::PgRow,
) -> Result<TokenBankLotRow, CommerceServiceError> {
    Ok(TokenBankLotRow {
        id: integer_cell(row, "id"),
        uuid: string_cell(row, "uuid"),
        tenant_id: integer_cell(row, "tenant_id"),
        organization_id: integer_cell(row, "organization_id"),
        account_id: integer_cell(row, "account_id"),
        owner_type: string_cell(row, "owner_type"),
        owner_id: integer_cell(row, "owner_id"),
        granted_amount: integer_cell(row, "granted_amount"),
        remaining_amount: integer_cell(row, "remaining_amount"),
        reserved_amount: integer_cell(row, "reserved_amount"),
        source_type: string_cell(row, "source_type"),
        source_id: string_cell(row, "source_id"),
        expires_at: timestamp_optional(row, "expires_at")?,
        status: integer_status_cell(row, "status") as i32,
        cap_eligible: row
            .try_get::<bool, _>("cap_eligible")
            .map_err(|error| store_error("token bank lot cap_eligible", error))?,
        cap_target_remaining: row
            .try_get::<Option<i64>, _>("cap_target_remaining")
            .map_err(|error| store_error("token bank lot cap_target_remaining", error))?,
        original_ledger_id: row
            .try_get::<Option<i64>, _>("original_ledger_id")
            .map_err(|error| store_error("token bank lot original_ledger_id", error))?,
        created_at: timestamp_required(row, "created_at")?,
        updated_at: timestamp_required(row, "updated_at")?,
    })
}

fn token_bank_lot_status_label(status: i32) -> &'static str {
    match status {
        TOKEN_BANK_LOT_STATUS_ACTIVE => "active",
        TOKEN_BANK_LOT_STATUS_DEPLETED => "depleted",
        TOKEN_BANK_LOT_STATUS_EXPIRED => "expired",
        _ => "unknown",
    }
}

fn map_token_bank_lot_item(
    row: &sqlx::postgres::PgRow,
) -> Result<TokenBankLotItem, CommerceServiceError> {
    let lot = map_token_bank_lot_row(row)?;
    Ok(TokenBankLotItem {
        id: format_i64(lot.id),
        uuid: lot.uuid,
        tenant_id: format_i64(lot.tenant_id),
        organization_id: crate::store::optional_org_string(lot.organization_id),
        account_id: format_i64(lot.account_id),
        owner_type: lot.owner_type,
        owner_id: format_i64(lot.owner_id),
        granted_amount: format_i64(lot.granted_amount),
        remaining_amount: format_i64(lot.remaining_amount),
        reserved_amount: format_i64(lot.reserved_amount),
        source_type: lot.source_type,
        source_id: lot.source_id,
        expires_at: lot.expires_at.map(|value| value.to_rfc3339()),
        status: token_bank_lot_status_label(lot.status).to_owned(),
        cap_eligible: lot.cap_eligible,
        cap_target_remaining: lot.cap_target_remaining.map(format_i64),
        original_ledger_id: lot.original_ledger_id.map(format_i64),
        created_at: lot.created_at.to_rfc3339(),
        updated_at: lot.updated_at.to_rfc3339(),
    })
}

fn parse_optional_expires_at(
    value: Option<&str>,
) -> Result<Option<DateTime<Utc>>, CommerceServiceError> {
    match value.map(str::trim).filter(|raw| !raw.is_empty()) {
        None => Ok(None),
        Some(raw) => {
            let parsed = sdkwork_utils_rust::parse_datetime(raw, None).ok_or_else(|| {
                CommerceServiceError::validation("expires_at must be a valid RFC3339 timestamp")
            })?;
            // PostgreSQL TIMESTAMPTZ keeps microseconds. Normalize before the
            // equality check against an existing source pool and before bind.
            Ok(Some(
                DateTime::<Utc>::from_timestamp_micros(parsed.timestamp_micros()).unwrap_or(parsed),
            ))
        }
    }
}

fn parse_now(now: &str) -> Result<DateTime<Utc>, CommerceServiceError> {
    DateTime::parse_from_rfc3339(now)
        .map(|value| value.with_timezone(&Utc))
        .map_err(|_| CommerceServiceError::storage("current timestamp is not valid RFC3339"))
}

/// Loads one account row for update while keeping the tenant/owner scope bound.
pub(crate) async fn lock_token_bank_account_by_id(
    tx: &mut Transaction<'_, Postgres>,
    tenant_id: i64,
    account_id: i64,
) -> Result<StoredAccount, CommerceServiceError> {
    let row = sqlx::query(
        r#"
        SELECT id, uuid, tenant_id, organization_id, owner_type, owner_id, asset_code,
               currency_code, available_amount, frozen_amount, pending_amount, status, version
        FROM acct_account
        WHERE tenant_id = $1 AND id = $2
        LIMIT 1
        FOR UPDATE
        "#,
    )
    .bind(tenant_id)
    .bind(account_id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(|error| store_error("failed to lock token bank account", error))?
    .ok_or_else(|| CommerceServiceError::not_found("account was not found"))?;
    let account = map_stored_account(&row)?;
    if account.asset_type != CommerceAccountAssetType::TokenBank {
        return Err(CommerceServiceError::validation(
            "account is not a Token Bank wallet",
        ));
    }
    Ok(account)
}

async fn lock_token_bank_account_for_owner(
    tx: &mut Transaction<'_, Postgres>,
    tenant_id: i64,
    organization_id: i64,
    owner_id: i64,
    owner_type: Option<&str>,
    account_purpose: Option<&str>,
    account_id: &str,
) -> Result<StoredAccount, CommerceServiceError> {
    let trimmed = account_id.trim();
    let account = if trimmed.is_empty() {
        let row = sqlx::query(
            r#"
            SELECT id, uuid, tenant_id, organization_id, owner_type, owner_id, asset_code,
                   currency_code, available_amount, frozen_amount, pending_amount, status, version
            FROM acct_account
            WHERE tenant_id = $1 AND organization_id = $2 AND owner_type = $3 AND owner_id = $4
              AND asset_code = 'token_bank' AND account_purpose = $5
            ORDER BY updated_at DESC, id DESC
            LIMIT 1
            FOR UPDATE
            "#,
        )
        .bind(tenant_id)
        .bind(organization_id)
        .bind(owner_type.unwrap_or(OWNER_TYPE_USER))
        .bind(owner_id)
        .bind(account_purpose.unwrap_or(crate::store::ACCOUNT_PURPOSE_GENERAL))
        .fetch_optional(&mut **tx)
        .await
        .map_err(|error| store_error("failed to lock token bank account by owner", error))?
        .ok_or_else(|| CommerceServiceError::not_found("Token Bank account was not found"))?;
        map_stored_account(&row)?
    } else {
        let account_id = parse_subject_i64("account_id", trimmed)?;
        lock_token_bank_account_by_id(tx, tenant_id, account_id).await?
    };
    crate::store::account_guard::validate_account_owner_scope(
        account.organization_id,
        account.owner_id,
        organization_id,
        owner_id,
    )?;
    if let Some(owner_type) = owner_type {
        if account.owner_type != owner_type {
            return Err(CommerceServiceError::validation(
                "account owner_type does not match command scope",
            ));
        }
    }
    if let Some(account_purpose) = account_purpose {
        // The stored purpose is intentionally not selected by StoredAccount;
        // owner scope plus asset code already bind the wallet identity.
        let _ = account_purpose;
    }
    Ok(account)
}

/// Adds a Token Bank grant to its source pool with the same account lock the
/// ledger append path holds, keeping ledger, aggregate and lot atomic.
pub(crate) async fn credit_token_bank_lot(
    tx: &mut Transaction<'_, Postgres>,
    input: TokenBankLotCreditInput<'_>,
) -> Result<(), CommerceServiceError> {
    let amount = input.amount;
    require_positive_amount(i128::from(amount), "token bank lot amount")?;
    let now_dt = parse_now(input.now)?;
    let expires_at = parse_optional_expires_at(input.expires_at)?;
    if expires_at.is_some_and(|value| value <= now_dt) {
        return Err(CommerceServiceError::validation(
            "token bank lot expires_at must be in the future",
        ));
    }
    let source_type = input.source_type.trim();
    let source_id = input.source_id.trim();
    let posting_ref = input.posting_ref.trim();
    if source_type.is_empty() || source_id.is_empty() || posting_ref.is_empty() {
        return Err(CommerceServiceError::validation(
            "token bank lot source_type, source_id and posting_ref are required",
        ));
    }

    let posting_exists: Option<i64> = sqlx::query_scalar(
        "SELECT id FROM acct_token_bank_lot_posting WHERE tenant_id = $1 AND organization_id = $2 AND posting_ref = $3 LIMIT 1",
    )
    .bind(input.tenant_id)
    .bind(input.organization_id)
    .bind(posting_ref)
    .fetch_optional(&mut **tx)
    .await
    .map_err(|error| store_error("failed to check token bank lot posting reference", error))?;
    if posting_exists.is_some() {
        return Err(CommerceServiceError::conflict(
            "token bank lot posting_ref has already been applied",
        ));
    }

    let existing_sql = format!(
        "SELECT {TOKEN_BANK_LOT_COLUMNS} FROM acct_token_bank_lot \
         WHERE tenant_id = $1 AND organization_id = $2 AND account_id = $3 \
           AND source_type = $4 AND source_id = $5 \
         LIMIT 1 FOR UPDATE"
    );
    let existing_row = sqlx::query(sqlx::AssertSqlSafe(existing_sql))
        .bind(input.tenant_id)
        .bind(input.organization_id)
        .bind(input.account_id)
        .bind(source_type)
        .bind(source_id)
        .fetch_optional(&mut **tx)
        .await
        .map_err(|error| store_error("failed to lock token bank lot source pool", error))?;

    let (lot_id, _lot_uuid, _granted_amount, _remaining_amount, _reserved_amount) =
        if let Some(row) = existing_row.as_ref() {
            let lot = map_token_bank_lot_row(row)?;
            if lot.expires_at != expires_at {
                return Err(CommerceServiceError::validation(
                    "token bank lot source pool already has a different expires_at",
                ));
            }
            if lot.cap_eligible != input.cap_eligible {
                return Err(CommerceServiceError::validation(
                    "token bank lot source pool already has a different cap eligibility",
                ));
            }
            if lot.status == TOKEN_BANK_LOT_STATUS_EXPIRED
                || lot.expires_at.is_some_and(|value| value <= now_dt)
            {
                return Err(CommerceServiceError::validation(
                    "cannot grant into an expired token bank lot",
                ));
            }
            sqlx::query(
                r#"
                UPDATE acct_token_bank_lot
                SET granted_amount = granted_amount + $1::bigint,
                    remaining_amount = remaining_amount + $1::bigint,
                    status = $2,
                    cap_target_remaining = CASE
                        WHEN cap_target_remaining IS NOT NULL
                        THEN cap_target_remaining + $1::bigint
                        ELSE NULL
                    END,
                    updated_at = $3::timestamptz,
                    version = version + 1
                WHERE tenant_id = $4 AND id = $5
                "#,
            )
            .bind(amount)
            .bind(TOKEN_BANK_LOT_STATUS_ACTIVE)
            .bind(input.now)
            .bind(input.tenant_id)
            .bind(lot.id)
            .execute(&mut **tx)
            .await
            .map_err(|error| store_error("failed to increase token bank lot", error))?;
            (
                lot.id,
                lot.uuid,
                lot.granted_amount + amount,
                lot.remaining_amount + amount,
                lot.reserved_amount,
            )
        } else {
            let lot_id = next_entity_id()?;
            let lot_uuid = next_entity_uuid();
            sqlx::query(
                r#"
                INSERT INTO acct_token_bank_lot
                    (id, uuid, tenant_id, organization_id, account_id, owner_type, owner_id,
                     granted_amount, remaining_amount, reserved_amount, source_type, source_id,
                     expires_at, status, cap_eligible, original_ledger_id, provenance_json,
                     version, created_at, updated_at)
                VALUES ($1, $2, $3, $4, $5, $6, $7, $8::bigint, $9::bigint, 0, $10, $11,
                        $12::timestamptz, $13, $14, $15, '{}'::jsonb, 0,
                        $16::timestamptz, $17::timestamptz)
                "#,
            )
            .bind(lot_id)
            .bind(&lot_uuid)
            .bind(input.tenant_id)
            .bind(input.organization_id)
            .bind(input.account_id)
            .bind(input.owner_type)
            .bind(input.owner_id)
            .bind(amount)
            .bind(amount)
            .bind(source_type)
            .bind(source_id)
            .bind(expires_at.map(|value| value.to_rfc3339()))
            .bind(TOKEN_BANK_LOT_STATUS_ACTIVE)
            .bind(input.cap_eligible)
            .bind(input.ledger_id)
            .bind(input.now)
            .bind(input.now)
            .execute(&mut **tx)
            .await
            .map_err(|error| store_error("failed to insert token bank lot", error))?;
            (lot_id, lot_uuid, amount, amount, 0)
        };

    let posting_id = next_entity_id()?;
    let posting_uuid = next_entity_uuid();
    sqlx::query(
        r#"
        INSERT INTO acct_token_bank_lot_posting
            (id, uuid, tenant_id, organization_id, account_id, lot_id, ledger_id, ledger_uuid,
             posting_ref, posting_kind, amount, source_type, source_id, created_at)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, 'grant', $10::bigint, $11, $12,
                $13::timestamptz)
        "#,
    )
    .bind(posting_id)
    .bind(&posting_uuid)
    .bind(input.tenant_id)
    .bind(input.organization_id)
    .bind(input.account_id)
    .bind(lot_id)
    .bind(input.ledger_id)
    .bind(input.ledger_uuid)
    .bind(posting_ref)
    .bind(amount)
    .bind(source_type)
    .bind(source_id)
    .bind(input.now)
    .execute(&mut **tx)
    .await
    .map_err(|error| match &error {
        sqlx::Error::Database(database) if database.is_unique_violation() => {
            CommerceServiceError::conflict("token bank lot posting_ref has already been applied")
        }
        _ => store_error("failed to insert token bank lot posting", error),
    })?;

    Ok(())
}

/// Consumes unreserved usable lots (earliest expiry, then creation/id) for a
/// direct Token Bank debit and records one posting per consumed lot.
pub(crate) async fn consume_token_bank_lots_for_ledger(
    tx: &mut Transaction<'_, Postgres>,
    tenant_id: i64,
    account_id: i64,
    amount: i64,
    ledger_id: i64,
    ledger_uuid: &str,
    now: &str,
) -> Result<Vec<TokenBankConsumedLot>, CommerceServiceError> {
    if amount <= 0 {
        return Ok(Vec::new());
    }
    let rows = sqlx::query(
        r#"
        SELECT id, expires_at, remaining_amount, reserved_amount
        FROM acct_token_bank_lot
        WHERE tenant_id = $1
          AND account_id = $2
          AND status = $3
          AND remaining_amount > 0
          AND (expires_at IS NULL OR expires_at > $4::timestamptz)
        ORDER BY expires_at ASC NULLS LAST, created_at ASC, id ASC
        FOR UPDATE
        "#,
    )
    .bind(tenant_id)
    .bind(account_id)
    .bind(TOKEN_BANK_LOT_STATUS_ACTIVE)
    .bind(now)
    .fetch_all(&mut **tx)
    .await
    .map_err(|error| store_error("failed to lock token bank lots for debit", error))?;

    let available: i64 = rows
        .iter()
        .map(|row| integer_cell(row, "remaining_amount"))
        .sum();
    if available < amount {
        return Err(CommerceServiceError::insufficient_balance(
            "insufficient unreserved usable token bank balance for debit",
        ));
    }

    let mut remaining = amount;
    let mut consumed = Vec::new();
    for row in rows {
        if remaining == 0 {
            break;
        }
        let lot_id = integer_cell(&row, "id");
        let lot_remaining = integer_cell(&row, "remaining_amount");
        let lot_reserved = integer_cell(&row, "reserved_amount");
        let take = lot_remaining.min(remaining);
        if take <= 0 {
            continue;
        }
        let next_remaining = lot_remaining - take;
        let status = if next_remaining == 0 && lot_reserved == 0 {
            TOKEN_BANK_LOT_STATUS_DEPLETED
        } else {
            TOKEN_BANK_LOT_STATUS_ACTIVE
        };
        sqlx::query(
            r#"
            UPDATE acct_token_bank_lot
            SET remaining_amount = $1::bigint, status = $2,
                updated_at = $3::timestamptz, version = version + 1
            WHERE tenant_id = $4 AND id = $5
            "#,
        )
        .bind(next_remaining)
        .bind(status)
        .bind(now)
        .bind(tenant_id)
        .bind(lot_id)
        .execute(&mut **tx)
        .await
        .map_err(|error| store_error("failed to consume token bank lot", error))?;

        sqlx::query(
            r#"
            INSERT INTO acct_token_bank_lot_posting
                (id, uuid, tenant_id, organization_id, account_id, lot_id, ledger_id, ledger_uuid,
                 posting_ref, posting_kind, amount, source_type, source_id, created_at)
            SELECT $1, $2, lot.tenant_id, lot.organization_id, lot.account_id, lot.id,
                   $3, $4, $5, 'debit', $6::bigint, lot.source_type, lot.source_id,
                   $7::timestamptz
            FROM acct_token_bank_lot lot
            WHERE lot.tenant_id = $8 AND lot.id = $9
            "#,
        )
        .bind(next_entity_id()?)
        .bind(next_entity_uuid())
        .bind(ledger_id)
        .bind(ledger_uuid)
        .bind(format!(
            "system:token-bank-lot:{}:{}:debit",
            ledger_uuid, lot_id
        ))
        .bind(take)
        .bind(now)
        .bind(tenant_id)
        .bind(lot_id)
        .execute(&mut **tx)
        .await
        .map_err(|error| store_error("failed to record token bank lot debit posting", error))?;

        consumed.push(TokenBankConsumedLot {
            lot_id,
            expires_at: timestamp_optional(&row, "expires_at")?,
            amount: take,
        });
        remaining -= take;
    }
    if remaining != 0 {
        return Err(CommerceServiceError::insufficient_balance(
            "insufficient unreserved usable token bank balance for debit",
        ));
    }
    Ok(consumed)
}

/// Reserves a Token Bank hold from lots in `expires_at ASC NULLS LAST, created_at, id`
/// order. The account row is already locked by the caller.
pub(crate) async fn reserve_token_bank_lots(
    tx: &mut Transaction<'_, Postgres>,
    tenant_id: i64,
    organization_id: i64,
    account_id: i64,
    hold_id: i64,
    hold_uuid: &str,
    amount: i64,
    now: &str,
) -> Result<(), CommerceServiceError> {
    require_positive_amount(i128::from(amount), "hold amount")?;
    let rows = sqlx::query(
        r#"
        SELECT id, remaining_amount
        FROM acct_token_bank_lot
        WHERE tenant_id = $1
          AND account_id = $2
          AND status = $3
          AND remaining_amount > 0
          AND (expires_at IS NULL OR expires_at > $4::timestamptz)
        ORDER BY expires_at ASC NULLS LAST, created_at ASC, id ASC
        FOR UPDATE
        "#,
    )
    .bind(tenant_id)
    .bind(account_id)
    .bind(TOKEN_BANK_LOT_STATUS_ACTIVE)
    .bind(now)
    .fetch_all(&mut **tx)
    .await
    .map_err(|error| store_error("failed to lock token bank lots for hold", error))?;

    let available: i64 = rows
        .iter()
        .map(|row| integer_cell(row, "remaining_amount"))
        .sum();
    if available < amount {
        return Err(CommerceServiceError::insufficient_balance(
            "insufficient unreserved usable token bank balance for hold",
        ));
    }

    let mut remaining = amount;
    for row in rows {
        if remaining == 0 {
            break;
        }
        let lot_id = integer_cell(&row, "id");
        let lot_remaining = integer_cell(&row, "remaining_amount");
        let take = lot_remaining.min(remaining);
        if take <= 0 {
            continue;
        }
        sqlx::query(
            r#"
            UPDATE acct_token_bank_lot
            SET remaining_amount = remaining_amount - $1::bigint,
                reserved_amount = reserved_amount + $1::bigint,
                updated_at = $2::timestamptz,
                version = version + 1
            WHERE tenant_id = $3 AND id = $4
            "#,
        )
        .bind(take)
        .bind(now)
        .bind(tenant_id)
        .bind(lot_id)
        .execute(&mut **tx)
        .await
        .map_err(|error| store_error("failed to reserve token bank lot", error))?;

        sqlx::query(
            r#"
            INSERT INTO acct_token_bank_lot_reservation
                (id, uuid, tenant_id, organization_id, account_id, lot_id, hold_id, hold_uuid,
                 reserved_amount, captured_amount, released_amount, forfeited_amount, status,
                 created_at, updated_at)
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9::bigint, 0, 0, 0, $10,
                    $11::timestamptz, $12::timestamptz)
            "#,
        )
        .bind(next_entity_id()?)
        .bind(next_entity_uuid())
        .bind(tenant_id)
        .bind(organization_id)
        .bind(account_id)
        .bind(lot_id)
        .bind(hold_id)
        .bind(hold_uuid)
        .bind(take)
        .bind(TOKEN_BANK_LOT_RESERVATION_STATUS_HELD)
        .bind(now)
        .bind(now)
        .execute(&mut **tx)
        .await
        .map_err(|error| store_error("failed to insert token bank lot reservation", error))?;
        remaining -= take;
    }
    if remaining != 0 {
        return Err(CommerceServiceError::insufficient_balance(
            "insufficient unreserved usable token bank balance for hold",
        ));
    }
    Ok(())
}

/// Plans how `capture_amount` is taken from a hold's active lot reservations
/// and how the rest is released (or forfeited when the backing lot has expired).
pub(crate) async fn plan_token_bank_reservations(
    tx: &mut Transaction<'_, Postgres>,
    tenant_id: i64,
    hold_id: i64,
    capture_amount: i64,
    now: &str,
) -> Result<TokenBankReservationPlan, CommerceServiceError> {
    if capture_amount < 0 {
        return Err(CommerceServiceError::validation(
            "capture amount cannot be negative",
        ));
    }
    let now_dt = parse_now(now)?;
    let rows = sqlx::query(
        r#"
        SELECT reservation.id AS reservation_id,
               reservation.lot_id,
               reservation.reserved_amount AS reservation_amount,
               lot.expires_at,
               lot.remaining_amount AS lot_remaining,
               lot.reserved_amount AS lot_reserved,
               lot.cap_target_remaining,
               lot.source_type,
               lot.source_id
        FROM acct_token_bank_lot_reservation reservation
        INNER JOIN acct_token_bank_lot lot
            ON lot.tenant_id = reservation.tenant_id
           AND lot.id = reservation.lot_id
        WHERE reservation.tenant_id = $1
          AND reservation.hold_id = $2
          AND reservation.status = $3
        ORDER BY lot.expires_at ASC NULLS LAST, lot.created_at ASC, lot.id ASC
        FOR UPDATE OF reservation, lot
        "#,
    )
    .bind(tenant_id)
    .bind(hold_id)
    .bind(TOKEN_BANK_LOT_RESERVATION_STATUS_HELD)
    .fetch_all(&mut **tx)
    .await
    .map_err(|error| store_error("failed to lock token bank lot reservations", error))?;

    let total_reserved: i64 = rows
        .iter()
        .map(|row| integer_cell(row, "reservation_amount"))
        .sum();
    if total_reserved == 0 {
        // Legacy Token Bank holds created before the lot subledger existed may
        // have no reservation rows. The caller keeps the pre-lot settlement
        // behaviour for those holds instead of failing live settlements.
        return Ok(TokenBankReservationPlan {
            total_reserved: 0,
            returned: 0,
            entries: Vec::new(),
        });
    }
    if capture_amount > total_reserved {
        return Err(CommerceServiceError::invalid_state(
            "settlement exceeds token bank lot reservations",
        ));
    }
    let mut still_to_capture = capture_amount;
    let mut returned = 0_i64;
    let mut entries = Vec::with_capacity(rows.len());
    for row in rows {
        let reservation_amount = integer_cell(&row, "reservation_amount");
        let capture = still_to_capture.min(reservation_amount);
        still_to_capture -= capture;
        let unused = reservation_amount - capture;
        let expires_at = timestamp_optional(&row, "expires_at")?;
        let expired = expires_at.is_some_and(|value| value <= now_dt);
        let lot_remaining_before = integer_cell(&row, "lot_remaining");
        let cap_target = row
            .try_get::<Option<i64>, _>("cap_target_remaining")
            .map_err(|error| store_error("token bank lot cap target in reservation plan", error))?;
        let mut forfeit = if expired { unused } else { 0 };
        let mut release = unused - forfeit;
        if release > 0 {
            if let Some(target) = cap_target {
                let allowed_addition = target.saturating_sub(lot_remaining_before).max(0);
                if release > allowed_addition {
                    let capped_excess = release - allowed_addition;
                    release = allowed_addition;
                    forfeit += capped_excess;
                }
            }
        }
        returned += release;
        entries.push(TokenBankReservationPlanEntry {
            reservation_id: integer_cell(&row, "reservation_id"),
            lot_id: integer_cell(&row, "lot_id"),
            reservation_amount,
            capture,
            release,
            forfeit,
            lot_remaining_before,
            lot_reserved_before: integer_cell(&row, "lot_reserved"),
            lot_expires_at: expires_at,
        });
    }
    if still_to_capture != 0 {
        return Err(CommerceServiceError::invalid_state(
            "token bank lot reservations do not cover the settlement amount",
        ));
    }
    Ok(TokenBankReservationPlan {
        total_reserved,
        returned,
        entries,
    })
}

/// Applies a previously locked plan to reservation and lot rows. Account
/// balance updates happen in the caller under the same account row lock.
pub(crate) async fn apply_token_bank_reservation_plan(
    tx: &mut Transaction<'_, Postgres>,
    tenant_id: i64,
    now: &str,
    plan: &TokenBankReservationPlan,
) -> Result<(), CommerceServiceError> {
    let now_dt = parse_now(now)?;
    for entry in &plan.entries {
        let remaining_after = entry.lot_remaining_before + entry.release;
        let reserved_after = entry.lot_reserved_before - entry.reservation_amount;
        if reserved_after < 0 {
            return Err(CommerceServiceError::storage(
                "token bank lot reserved amount would become negative",
            ));
        }
        let status = if remaining_after == 0 && reserved_after == 0 {
            if entry.lot_expires_at.is_some_and(|value| value <= now_dt) {
                TOKEN_BANK_LOT_STATUS_EXPIRED
            } else {
                TOKEN_BANK_LOT_STATUS_DEPLETED
            }
        } else {
            TOKEN_BANK_LOT_STATUS_ACTIVE
        };
        let lot_update = sqlx::query(
            r#"
            UPDATE acct_token_bank_lot
            SET remaining_amount = $1::bigint, reserved_amount = $2::bigint,
                status = $3, updated_at = $4::timestamptz, version = version + 1
            WHERE tenant_id = $5 AND id = $6
            "#,
        )
        .bind(remaining_after)
        .bind(reserved_after)
        .bind(status)
        .bind(now)
        .bind(tenant_id)
        .bind(entry.lot_id)
        .execute(&mut **tx)
        .await
        .map_err(|error| store_error("failed to apply token bank lot reservation", error))?;
        if lot_update.rows_affected() != 1 {
            return Err(CommerceServiceError::conflict(
                "token bank lot reservation update was not applied atomically",
            ));
        }

        let reservation_status = if entry.capture > 0 {
            TOKEN_BANK_LOT_RESERVATION_STATUS_SETTLED
        } else if entry.forfeit > 0 {
            TOKEN_BANK_LOT_RESERVATION_STATUS_FORFEITED
        } else {
            TOKEN_BANK_LOT_RESERVATION_STATUS_RELEASED
        };
        let reservation_update = sqlx::query(
            r#"
            UPDATE acct_token_bank_lot_reservation
            SET captured_amount = captured_amount + $1::bigint,
                released_amount = released_amount + $2::bigint,
                forfeited_amount = forfeited_amount + $3::bigint,
                status = $4,
                updated_at = $5::timestamptz
            WHERE tenant_id = $6 AND id = $7 AND status = $8
            "#,
        )
        .bind(entry.capture)
        .bind(entry.release)
        .bind(entry.forfeit)
        .bind(reservation_status)
        .bind(now)
        .bind(tenant_id)
        .bind(entry.reservation_id)
        .bind(TOKEN_BANK_LOT_RESERVATION_STATUS_HELD)
        .execute(&mut **tx)
        .await
        .map_err(|error| store_error("failed to settle token bank lot reservation", error))?;
        if reservation_update.rows_affected() != 1 {
            return Err(CommerceServiceError::conflict(
                "token bank lot reservation was already closed",
            ));
        }
    }
    Ok(())
}

/// Moves unreserved Token Bank lots from one account to another by consuming
/// source lots and creating destination lots that preserve each source expiry.
pub(crate) async fn transfer_token_bank_lots(
    tx: &mut Transaction<'_, Postgres>,
    tenant_id: i64,
    from_account: &StoredAccount,
    to_account: &StoredAccount,
    amount: i64,
    debit_ledger_id: i64,
    debit_ledger_uuid: &str,
    credit_ledger_id: i64,
    credit_ledger_uuid: &str,
    business_no: &str,
    now: &str,
) -> Result<(), CommerceServiceError> {
    let consumed = consume_token_bank_lots_for_ledger(
        tx,
        tenant_id,
        from_account.id,
        amount,
        debit_ledger_id,
        debit_ledger_uuid,
        now,
    )
    .await?;
    for item in consumed {
        let destination_source_type = "token_bank_transfer";
        let destination_source_id = format!("{business_no}:{}", item.lot_id);
        // The source pool is scoped to the destination account, and the source
        // lot id plus transfer business number make the new pool unique.
        let _ = credit_token_bank_lot(
            tx,
            TokenBankLotCreditInput {
                tenant_id,
                organization_id: to_account.organization_id,
                account_id: to_account.id,
                owner_type: &to_account.owner_type,
                owner_id: to_account.owner_id,
                amount: item.amount,
                source_type: destination_source_type,
                source_id: &destination_source_id,
                posting_ref: &format!(
                    "system:token-bank-transfer:{}:{}:credit",
                    credit_ledger_uuid, item.lot_id
                ),
                expires_at: item.expires_at.map(|value| value.to_rfc3339()).as_deref(),
                cap_eligible: false,
                ledger_id: credit_ledger_id,
                ledger_uuid: credit_ledger_uuid,
                now,
            },
        )
        .await
        .map_err(|error| {
            if error
                .message()
                .contains("cannot grant into an expired token bank lot")
            {
                CommerceServiceError::invalid_state(
                    "a consumed token bank lot expired before the transfer completed",
                )
            } else {
                error
            }
        })?;
    }
    Ok(())
}

impl PostgresCommerceAccountStore {
    pub async fn grant_token_bank_lot(
        &self,
        command: GrantTokenBankLotCommand,
        request_hash: CommerceRequestHash,
    ) -> Result<GrantTokenBankLotOutcome, CommerceServiceError> {
        if command.owner_type.is_some() != command.account_purpose.is_some() {
            return Err(CommerceServiceError::validation(
                "owner_type and account_purpose must be provided together",
            ));
        }
        let mut append = AppendLedgerEntryCommand::with_options(
            &command.tenant_id,
            command.organization_id.as_deref(),
            &command.account_id,
            &command.owner_user_id,
            CommerceAccountAssetType::TokenBank,
            None,
            CommerceLedgerDirection::Credit,
            command.amount.clone(),
            &command.business_type,
            &command.transaction_no,
            &command.request_no,
            &command.idempotency_key,
            command.expires_at.as_deref(),
            None,
        )?;
        append = append.with_token_bank_lot_source(
            &command.source_type,
            &command.source_id,
            &command.posting_ref,
        )?;
        if command.cap_eligible {
            append = append.with_token_bank_lot_cap_eligible();
        }
        if let (Some(owner_type), Some(account_purpose)) = (
            command.owner_type.as_deref(),
            command.account_purpose.as_deref(),
        ) {
            append = append.with_account_subject(owner_type, account_purpose);
        }

        let outcome = self.append_ledger_entry(append, request_hash).await?;
        let tenant_id = parse_subject_i64("tenant_id", &command.tenant_id)?;
        let organization_id = org_id_from_option(command.organization_id.as_deref())?;
        let account_id = parse_subject_i64("account_id", &outcome.account.id)?;

        let lot_sql = format!(
            "SELECT {TOKEN_BANK_LOT_COLUMNS} FROM acct_token_bank_lot \
             WHERE tenant_id = $1 AND organization_id = $2 AND account_id = $3 \
               AND source_type = $4 AND source_id = $5 LIMIT 1"
        );
        let lot_row = sqlx::query(sqlx::AssertSqlSafe(lot_sql))
            .bind(tenant_id)
            .bind(organization_id)
            .bind(account_id)
            .bind(command.source_type.trim())
            .bind(command.source_id.trim())
            .fetch_optional(&self.pool)
            .await
            .map_err(|error| store_error("failed to load granted token bank lot", error))?
            .ok_or_else(|| {
                CommerceServiceError::storage("granted token bank lot could not be loaded")
            })?;
        let lot = map_token_bank_lot_item(&lot_row)?;
        let posting = sqlx::query(
            r#"
            SELECT id, uuid, lot_id
            FROM acct_token_bank_lot_posting
            WHERE tenant_id = $1 AND organization_id = $2 AND posting_ref = $3
            LIMIT 1
            "#,
        )
        .bind(tenant_id)
        .bind(organization_id)
        .bind(command.posting_ref.trim())
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| store_error("failed to load token bank lot grant posting", error))?
        .ok_or_else(|| {
            CommerceServiceError::storage("token bank lot grant posting could not be loaded")
        })?;
        let receipt = TokenBankLotPostingReceipt {
            posting_id: format_i64(integer_cell(&posting, "id")),
            posting_uuid: string_cell(&posting, "uuid"),
            posting_ref: command.posting_ref.trim().to_owned(),
            lot_id: format_i64(integer_cell(&posting, "lot_id")),
            lot_uuid: lot.uuid.clone(),
            account_id: outcome.account.id.clone(),
            ledger_entry_id: outcome.ledger_entry.id.clone(),
            ledger_entry_uuid: outcome.ledger_entry.uuid.clone(),
            granted_amount: lot.granted_amount.clone(),
            remaining_after: lot.remaining_amount.clone(),
            reserved_after: lot.reserved_amount.clone(),
        };
        Ok(GrantTokenBankLotOutcome {
            replayed: outcome.replayed,
            account: outcome.account,
            ledger_entry: outcome.ledger_entry,
            lot,
            receipt,
        })
    }

    pub async fn cap_token_bank_lot_source(
        &self,
        command: CapTokenBankLotSourceCommand,
        request_hash: CommerceRequestHash,
    ) -> Result<CapTokenBankLotSourceOutcome, CommerceServiceError> {
        let mut tx =
            self.pool.begin().await.map_err(|error| {
                store_error("failed to begin token bank cap transaction", error)
            })?;
        let now = Utc::now().to_rfc3339();
        let tenant_id = parse_subject_i64("tenant_id", &command.tenant_id)?;
        let organization_id = org_id_from_option(command.organization_id.as_deref())?;
        let owner_id = parse_subject_i64("owner_user_id", &command.owner_user_id)?;

        if let Some(replayed) = replay_token_bank_cap(
            &mut tx,
            tenant_id,
            organization_id,
            &command.idempotency_key,
            request_hash.as_str(),
        )
        .await?
        {
            tx.commit()
                .await
                .map_err(|error| store_error("failed to commit token bank cap replay", error))?;
            return Ok(replayed);
        }
        insert_token_bank_idempotency(
            &mut tx,
            tenant_id,
            organization_id,
            TOKEN_BANK_LOT_CAP_SCOPE,
            &command.idempotency_key,
            request_hash.as_str(),
            "token_bank_lot_cap",
            &now,
        )
        .await?;

        let account = lock_token_bank_account_for_owner(
            &mut tx,
            tenant_id,
            organization_id,
            owner_id,
            command.owner_type.as_deref(),
            command.account_purpose.as_deref(),
            &command.account_id,
        )
        .await?;
        let target = parse_amount_minor(command.target_remaining_amount.as_str())?;
        if target > i128::from(i64::MAX) {
            return Err(CommerceServiceError::validation(
                "target_remaining_amount exceeds supported range",
            ));
        }
        let target = i64::try_from(target).map_err(|_| {
            CommerceServiceError::validation("target_remaining_amount exceeds supported range")
        })?;
        let rows = sqlx::query(
            r#"
            SELECT id, uuid, remaining_amount, reserved_amount, cap_target_remaining
            FROM acct_token_bank_lot
            WHERE tenant_id = $1
              AND organization_id = $2
              AND account_id = $3
              AND source_type = $4
              AND source_id = $5
              AND cap_eligible = TRUE
            ORDER BY expires_at ASC NULLS LAST, created_at ASC, id ASC
            FOR UPDATE
            "#,
        )
        .bind(tenant_id)
        .bind(organization_id)
        .bind(account.id)
        .bind(command.source_type.trim())
        .bind(command.source_id.trim())
        .fetch_all(&mut *tx)
        .await
        .map_err(|error| store_error("failed to lock token bank cap source lots", error))?;
        if rows.is_empty() {
            return Err(CommerceServiceError::not_found(
                "cap-eligible token bank lot source was not found",
            ));
        }
        let previous: i64 = rows
            .iter()
            .map(|row| integer_cell(row, "remaining_amount"))
            .sum();
        let mut existing_target: Option<i64> = None;
        for row in &rows {
            if let Some(value) = row
                .try_get::<Option<i64>, _>("cap_target_remaining")
                .map_err(|error| store_error("token bank lot cap target", error))?
            {
                existing_target = Some(existing_target.map_or(value, |current| current.min(value)));
            }
        }
        let effective_target = existing_target.map_or(target, |value| value.min(target));
        let forfeited = (previous - effective_target).max(0);
        if forfeited == 0 {
            for row in &rows {
                let current = row
                    .try_get::<Option<i64>, _>("cap_target_remaining")
                    .map_err(|error| store_error("token bank lot cap target", error))?;
                if current != Some(effective_target) {
                    sqlx::query(
                        r#"
                        UPDATE acct_token_bank_lot
                        SET cap_target_remaining = $1::bigint,
                            updated_at = $2::timestamptz,
                            version = version + 1
                        WHERE tenant_id = $3 AND id = $4
                        "#,
                    )
                    .bind(effective_target)
                    .bind(&now)
                    .bind(tenant_id)
                    .bind(integer_cell(row, "id"))
                    .execute(&mut *tx)
                    .await
                    .map_err(|error| {
                        store_error("failed to record token bank cap target", error)
                    })?;
                }
            }
            let outcome = CapTokenBankLotSourceOutcome {
                accepted: true,
                replayed: false,
                source_type: command.source_type.trim().to_owned(),
                source_id: command.source_id.trim().to_owned(),
                previous_remaining_total: format_i64(previous),
                target_remaining_amount: format_i64(effective_target),
                remaining_total: format_i64(previous),
                forfeited_amount: "0".to_owned(),
                ledger_entry_id: None,
                ledger_entry_uuid: None,
                affected_lots: Vec::new(),
            };
            complete_token_bank_cap_idempotency(
                &mut tx,
                tenant_id,
                organization_id,
                &command.idempotency_key,
                &outcome,
                &now,
            )
            .await?;
            tx.commit()
                .await
                .map_err(|error| store_error("failed to commit token bank cap no-op", error))?;
            return Ok(outcome);
        }

        let available = parse_amount_minor(&account.available_amount)?;
        if available < i128::from(forfeited) {
            return Err(CommerceServiceError::invalid_state(
                "token bank cap exceeds account available balance",
            ));
        }
        let balance_before = format_amount_minor(available);
        let balance_after = format_amount_minor(available - i128::from(forfeited));
        let next_version = account.version.checked_add(1).ok_or_else(|| {
            CommerceServiceError::storage("commerce account version increment overflow")
        })?;
        let update = sqlx::query(
            r#"
            UPDATE acct_account
            SET available_amount = $1::bigint, version = $2, updated_at = $3::timestamptz
            WHERE id = $4 AND version = $5
              AND tenant_id = $6 AND organization_id = $7
            "#,
        )
        .bind(&balance_after)
        .bind(next_version)
        .bind(&now)
        .bind(account.id)
        .bind(account.version)
        .bind(tenant_id)
        .bind(account.organization_id)
        .execute(&mut *tx)
        .await
        .map_err(|error| store_error("failed to update account for token bank cap", error))?;
        if update.rows_affected() != 1 {
            return Err(CommerceServiceError::conflict(
                "commerce account balance update was not applied atomically",
            ));
        }

        let journal_id = next_entity_id()?;
        let journal_uuid = next_entity_uuid();
        let ledger_id = next_entity_id()?;
        let ledger_uuid = next_entity_uuid();
        let trace_id = next_entity_uuid();
        let transaction_no = format!("token-bank-cap:{}", journal_uuid);
        let ledger_key = format!("token-bank-cap:{}", ledger_uuid);
        sqlx::query(
            r#"
            INSERT INTO acct_journal
                (id, uuid, tenant_id, business_type, business_no, request_no, idempotency_key,
                 status, trace_id, created_at, organization_id)
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10::timestamptz, $11)
            "#,
        )
        .bind(journal_id)
        .bind(&journal_uuid)
        .bind(tenant_id)
        .bind(CommerceLedgerBusinessType::TOKEN_BANK_LOT_CAP_FORFEIT)
        .bind(&transaction_no)
        .bind(&command.request_no)
        .bind(&ledger_key)
        .bind(ACCOUNT_STATUS_ACTIVE)
        .bind(&trace_id)
        .bind(&now)
        .bind(organization_id)
        .execute(&mut *tx)
        .await
        .map_err(|error| store_error("failed to insert token bank cap journal", error))?;
        sqlx::query(
            r#"
            INSERT INTO acct_ledger_entry
                (id, uuid, tenant_id, organization_id, account_id, journal_id, owner_type, owner_id,
                 asset_code, currency_code, ledger_type, entry_type, direction, amount,
                 balance_before, balance_after, business_type, business_no, request_no,
                 idempotency_key, reference_no, trace_id, created_at)
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, 'token_bank', $9, 'AVAILABLE',
                    'DEBIT', 'DEBIT', $10::bigint, $11::bigint, $12::bigint, $13, $14, $15,
                    $16, $17, $18, $19::timestamptz)
            "#,
        )
        .bind(ledger_id)
        .bind(&ledger_uuid)
        .bind(tenant_id)
        .bind(account.organization_id)
        .bind(account.id)
        .bind(journal_id)
        .bind(&account.owner_type)
        .bind(account.owner_id)
        .bind(&account.currency_code)
        .bind(forfeited)
        .bind(&balance_before)
        .bind(&balance_after)
        .bind(CommerceLedgerBusinessType::TOKEN_BANK_LOT_CAP_FORFEIT)
        .bind(&transaction_no)
        .bind(&command.request_no)
        .bind(&ledger_key)
        .bind(&transaction_no)
        .bind(&trace_id)
        .bind(&now)
        .execute(&mut *tx)
        .await
        .map_err(|error| store_error("failed to insert token bank cap ledger", error))?;

        let mut affected = Vec::new();
        let mut still_to_forfeit = forfeited;
        for row in rows {
            if still_to_forfeit == 0 {
                break;
            }
            let lot_id = integer_cell(&row, "id");
            let lot_uuid = string_cell(&row, "uuid");
            let remaining = integer_cell(&row, "remaining_amount");
            let reserved = integer_cell(&row, "reserved_amount");
            let take = remaining.min(still_to_forfeit);
            if take <= 0 {
                continue;
            }
            let remaining_after = remaining - take;
            let status = if remaining_after == 0 && reserved == 0 {
                TOKEN_BANK_LOT_STATUS_DEPLETED
            } else {
                TOKEN_BANK_LOT_STATUS_ACTIVE
            };
            sqlx::query(
                r#"
                UPDATE acct_token_bank_lot
                SET remaining_amount = $1::bigint, status = $2,
                    cap_target_remaining = $6::bigint,
                    updated_at = $3::timestamptz, version = version + 1
                WHERE tenant_id = $4 AND id = $5
                "#,
            )
            .bind(remaining_after)
            .bind(status)
            .bind(&now)
            .bind(tenant_id)
            .bind(lot_id)
            .bind(effective_target)
            .execute(&mut *tx)
            .await
            .map_err(|error| store_error("failed to apply token bank cap to lot", error))?;
            sqlx::query(
                r#"
                INSERT INTO acct_token_bank_lot_posting
                    (id, uuid, tenant_id, organization_id, account_id, lot_id, ledger_id,
                     ledger_uuid, posting_ref, posting_kind, amount, source_type, source_id,
                     created_at)
                SELECT $1, $2, lot.tenant_id, lot.organization_id, lot.account_id, lot.id,
                       $3, $4, $5, 'cap_forfeit', $6::bigint, lot.source_type, lot.source_id,
                       $7::timestamptz
                FROM acct_token_bank_lot lot
                WHERE lot.tenant_id = $8 AND lot.id = $9
                "#,
            )
            .bind(next_entity_id()?)
            .bind(next_entity_uuid())
            .bind(ledger_id)
            .bind(&ledger_uuid)
            .bind(format!("cap_forfeit:{}:{}", ledger_uuid, lot_id))
            .bind(take)
            .bind(&now)
            .bind(tenant_id)
            .bind(lot_id)
            .execute(&mut *tx)
            .await
            .map_err(|error| store_error("failed to record token bank cap posting", error))?;
            affected.push(TokenBankLotCapItem {
                lot_id: format_i64(lot_id),
                lot_uuid,
                forfeited_amount: format_i64(take),
                remaining_after: format_i64(remaining_after),
                reserved_after: format_i64(reserved),
            });
            still_to_forfeit -= take;
        }
        if still_to_forfeit != 0 {
            return Err(CommerceServiceError::storage(
                "token bank cap lot remaining did not cover the forfeit",
            ));
        }

        let billing_command = AppendLedgerEntryCommand::with_options(
            &command.tenant_id,
            command.organization_id.as_deref(),
            &format_i64(account.id),
            &format_i64(account.owner_id),
            CommerceAccountAssetType::TokenBank,
            Some(&account.currency_code),
            CommerceLedgerDirection::Debit,
            CommerceMoney::new(&format_i64(forfeited)).map_err(CommerceServiceError::validation)?,
            CommerceLedgerBusinessType::TOKEN_BANK_LOT_CAP_FORFEIT,
            &transaction_no,
            &command.request_no,
            &ledger_key,
            None,
            None,
        )?;
        billing_projection::insert_billing_history_for_ledger_append_postgres(
            &mut *tx,
            tenant_id,
            account.organization_id,
            &account.owner_type,
            account.owner_id,
            ledger_id,
            &billing_command,
            &now,
        )
        .await?;

        let outcome = CapTokenBankLotSourceOutcome {
            accepted: true,
            replayed: false,
            source_type: command.source_type.trim().to_owned(),
            source_id: command.source_id.trim().to_owned(),
            previous_remaining_total: format_i64(previous),
            target_remaining_amount: format_i64(effective_target),
            remaining_total: format_i64(effective_target),
            forfeited_amount: format_i64(forfeited),
            ledger_entry_id: Some(format_i64(ledger_id)),
            ledger_entry_uuid: Some(ledger_uuid),
            affected_lots: affected,
        };
        complete_token_bank_cap_idempotency(
            &mut tx,
            tenant_id,
            organization_id,
            &command.idempotency_key,
            &outcome,
            &now,
        )
        .await?;

        emit_domain_outbox_postgres(
            &mut tx,
            tenant_id,
            organization_id,
            account.id,
            OUTBOX_EVENT_TYPE_TOKEN_BANK_LOTS_CAPPED,
            &command.idempotency_key,
            &serde_json::json!({
                "sourceType": outcome.source_type,
                "sourceId": outcome.source_id,
                "forfeitedAmount": outcome.forfeited_amount,
                "remainingTotal": outcome.remaining_total,
                "ledgerEntryUuid": outcome.ledger_entry_uuid,
                "accountId": format_i64(account.id),
            }),
            &now,
        )
        .await?;

        tx.commit()
            .await
            .map_err(|error| store_error("failed to commit token bank cap", error))?;
        Ok(outcome)
    }

    pub async fn expire_token_bank_lots(
        &self,
        command: ExpireTokenBankLotsCommand,
        request_hash: CommerceRequestHash,
    ) -> Result<ExpireTokenBankLotsOutcome, CommerceServiceError> {
        let mut tx =
            self.pool.begin().await.map_err(|error| {
                store_error("failed to begin token bank expire transaction", error)
            })?;
        let now = Utc::now().to_rfc3339();
        let tenant_id = parse_subject_i64("tenant_id", &command.tenant_id)?;
        let organization_id = org_id_from_option(command.organization_id.as_deref())?;

        if let Some(replayed) = replay_token_bank_expire(
            &mut tx,
            tenant_id,
            organization_id,
            &command.idempotency_key,
            request_hash.as_str(),
        )
        .await?
        {
            tx.commit()
                .await
                .map_err(|error| store_error("failed to commit token bank expire replay", error))?;
            return Ok(replayed);
        }
        insert_token_bank_idempotency(
            &mut tx,
            tenant_id,
            organization_id,
            TOKEN_BANK_LOT_EXPIRE_SCOPE,
            &command.idempotency_key,
            request_hash.as_str(),
            "token_bank_lot_expire",
            &now,
        )
        .await?;

        let owner_filter = command
            .owner_user_id
            .as_deref()
            .map(|value| parse_subject_i64("owner_user_id", value))
            .transpose()?;
        let account_filter = command
            .account_id
            .as_deref()
            .map(|value| parse_subject_i64("account_id", value))
            .transpose()?;

        let mut expired_lot_count = 0_i64;
        let mut expired_total = 0_i128;
        loop {
            let account_rows = sqlx::query(
                r#"
                SELECT DISTINCT account.id
                FROM acct_token_bank_lot lot
                INNER JOIN acct_account account
                    ON account.id = lot.account_id
                   AND account.tenant_id = lot.tenant_id
                WHERE lot.tenant_id = $1
                  AND account.organization_id = $2
                  AND account.asset_code = 'token_bank'
                  AND lot.status = $7
                  AND lot.remaining_amount > 0
                  AND lot.expires_at IS NOT NULL
                  AND lot.expires_at <= $3::timestamptz
                  AND ($4::bigint IS NULL OR account.owner_id = $4)
                  AND ($5::bigint IS NULL OR lot.account_id = $5)
                ORDER BY account.id ASC
                LIMIT $6
                "#,
            )
            .bind(tenant_id)
            .bind(organization_id)
            .bind(&now)
            .bind(owner_filter)
            .bind(account_filter)
            .bind(EXPIRE_SWEEP_BATCH_SIZE)
            .bind(TOKEN_BANK_LOT_STATUS_ACTIVE)
            .fetch_all(&mut *tx)
            .await
            .map_err(|error| {
                store_error(
                    "failed to find accounts with expired token bank lots",
                    error,
                )
            })?;
            if account_rows.is_empty() {
                break;
            }
            let batch_accounts = account_rows.len();
            for account_row in account_rows {
                let account_id = integer_cell(&account_row, "id");
                let mut account =
                    lock_token_bank_account_by_id(&mut tx, tenant_id, account_id).await?;
                if account.organization_id != organization_id {
                    continue;
                }
                if owner_filter.is_some_and(|value| value != account.owner_id) {
                    continue;
                }
                let lots_sql = format!(
                    "SELECT {TOKEN_BANK_LOT_COLUMNS} FROM acct_token_bank_lot \
                     WHERE tenant_id = $1 AND account_id = $2 AND status = $3 \
                       AND remaining_amount > 0 AND expires_at IS NOT NULL \
                       AND expires_at <= $4::timestamptz \
                     ORDER BY expires_at ASC, id ASC LIMIT $5 FOR UPDATE"
                );
                loop {
                    let lots = sqlx::query(sqlx::AssertSqlSafe(lots_sql.clone()))
                        .bind(tenant_id)
                        .bind(account.id)
                        .bind(TOKEN_BANK_LOT_STATUS_ACTIVE)
                        .bind(&now)
                        .bind(EXPIRE_SWEEP_BATCH_SIZE)
                        .fetch_all(&mut *tx)
                        .await
                        .map_err(|error| {
                            store_error("failed to lock expired token bank lots", error)
                        })?;
                    let batch_lots = lots.len();
                    for lot_row in lots {
                        let lot = map_token_bank_lot_row(&lot_row)?;
                        let amount = lot.remaining_amount;
                        if amount <= 0 {
                            continue;
                        }
                        expire_one_token_bank_lot(
                            &mut tx,
                            tenant_id,
                            &mut account,
                            &lot,
                            amount,
                            &command.request_no,
                            &now,
                        )
                        .await?;
                        expired_lot_count += 1;
                        expired_total += i128::from(amount);
                    }
                    if batch_lots < EXPIRE_SWEEP_BATCH_SIZE as usize {
                        break;
                    }
                }
            }
            if batch_accounts < EXPIRE_SWEEP_BATCH_SIZE as usize {
                break;
            }
        }

        let outcome = ExpireTokenBankLotsOutcome {
            accepted: true,
            replayed: false,
            expired_lot_count,
            expired_amount_total: format_amount_minor(expired_total),
        };
        complete_token_bank_expire_idempotency(
            &mut tx,
            tenant_id,
            organization_id,
            &command.idempotency_key,
            &outcome,
            &now,
        )
        .await?;
        if expired_lot_count > 0 {
            let aggregate_id = account_filter.unwrap_or(if organization_id != 0 {
                organization_id
            } else {
                tenant_id
            });
            emit_domain_outbox_postgres(
                &mut tx,
                tenant_id,
                organization_id,
                aggregate_id,
                OUTBOX_EVENT_TYPE_TOKEN_BANK_LOTS_EXPIRED,
                &command.idempotency_key,
                &serde_json::json!({
                    "expiredLotCount": outcome.expired_lot_count,
                    "expiredAmountTotal": outcome.expired_amount_total,
                    "organizationId": organization_id,
                    "ownerUserId": command.owner_user_id,
                    "accountId": command.account_id,
                }),
                &now,
            )
            .await?;
        }
        tx.commit()
            .await
            .map_err(|error| store_error("failed to commit token bank expire", error))?;
        Ok(outcome)
    }

    /// Lists the verified tenant ids that currently own at least one due active
    /// Token Bank lot. This is the platform worker's explicit tenant iterator;
    /// it returns only tenant identifiers and never scoped wallet data. Each
    /// returned tenant is then swept through the tenant-bound
    /// [`Self::sweep_expired_token_bank_lots`] operation.
    pub async fn list_tenants_with_due_token_bank_lots(
        &self,
    ) -> Result<Vec<String>, CommerceServiceError> {
        let now = Utc::now().to_rfc3339();
        sqlx::query_scalar(
            r#"
            SELECT DISTINCT CAST(account.tenant_id AS TEXT) AS tenant_id
            FROM acct_token_bank_lot lot
            INNER JOIN acct_account account
                ON account.id = lot.account_id
               AND account.tenant_id = lot.tenant_id
            WHERE lot.status = $1
              AND lot.remaining_amount > 0
              AND lot.expires_at IS NOT NULL
              AND lot.expires_at <= CAST($2 AS TIMESTAMPTZ)
            ORDER BY 1
            "#,
        )
        .bind(TOKEN_BANK_LOT_STATUS_ACTIVE)
        .bind(&now)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| store_error("failed to list due token bank lot tenants", error))
    }

    /// Expires every due active lot in one verified tenant and whichever wallet
    /// owner types that tenant has, via the account-owned idempotent expiry
    /// path. The tenant predicate is mandatory; only the wallet-owner filter is
    /// optional. Each (tenant, organization) group uses a fresh
    /// deterministic-prefixed request key (the sweep itself has no caller
    /// idempotency key), so a later sweep sees only newly due lots and never
    /// expires the same allowance twice.
    pub async fn sweep_expired_token_bank_lots(
        &self,
        command: SweepExpiredTokenBankLotsCommand,
    ) -> Result<SweepExpiredTokenBankLotsOutcome, CommerceServiceError> {
        let tenant_id = parse_subject_i64("tenant_id", &command.tenant_id)?;
        if tenant_id <= 0 {
            return Err(CommerceServiceError::validation(
                "token bank lot sweep requires a positive tenant_id",
            ));
        }
        let owner_filter = command
            .owner_user_id
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(|value| parse_subject_i64("owner_user_id", value))
            .transpose()?;
        let now = Utc::now().to_rfc3339();
        let groups = sqlx::query(
            r#"
            SELECT DISTINCT
                account.tenant_id AS tenant_id,
                account.organization_id AS organization_id
            FROM acct_token_bank_lot lot
            INNER JOIN acct_account account
                ON account.id = lot.account_id
               AND account.tenant_id = lot.tenant_id
            WHERE lot.status = $1
              AND lot.tenant_id = $2
              AND account.tenant_id = $2
              AND lot.remaining_amount > 0
              AND lot.expires_at IS NOT NULL
              AND lot.expires_at <= CAST($4 AS TIMESTAMPTZ)
              AND ($3::BIGINT IS NULL OR account.owner_id = $3)
            ORDER BY account.tenant_id, account.organization_id
            "#,
        )
        .bind(TOKEN_BANK_LOT_STATUS_ACTIVE)
        .bind(tenant_id)
        .bind(owner_filter)
        .bind(&now)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| store_error("failed to find due token bank lot owners", error))?;
        let mut expired_lot_count = 0i64;
        let mut expired_total = 0i128;
        for row in &groups {
            let tenant = tenant_id.to_string();
            let organization = integer_cell(row, "organization_id").to_string();
            let sweep_key = format!(
                "acct-tbk-sweep:{}:{}:{}",
                tenant,
                organization,
                next_entity_uuid()
            );
            let expire = ExpireTokenBankLotsCommand::new(
                &tenant,
                Some(&organization),
                command.owner_user_id.as_deref(),
                None,
                &sweep_key,
                &sweep_key,
            )?;
            let hash = crate::hold_request_hash(&format!(
                "{}|{}|{}|{}|{}",
                expire.tenant_id,
                expire.organization_id.as_deref().unwrap_or(""),
                expire.owner_user_id.as_deref().unwrap_or(""),
                expire.request_no,
                expire.idempotency_key
            ))?;
            let outcome = self.expire_token_bank_lots(expire, hash).await?;
            expired_lot_count += outcome.expired_lot_count;
            expired_total += outcome.expired_amount_total.parse::<i128>().unwrap_or(0);
        }
        Ok(SweepExpiredTokenBankLotsOutcome {
            tenant_groups_checked: groups.len() as i64,
            expired_lot_count,
            expired_amount_total: expired_total.to_string(),
        })
    }
}

async fn expire_one_token_bank_lot(
    tx: &mut Transaction<'_, Postgres>,
    tenant_id: i64,
    account: &mut StoredAccount,
    lot: &TokenBankLotRow,
    amount: i64,
    request_no: &str,
    now: &str,
) -> Result<(), CommerceServiceError> {
    let available = parse_amount_minor(&account.available_amount)?;
    if available < i128::from(amount) {
        return Err(CommerceServiceError::invalid_state(
            "insufficient account balance for token bank lot expiry",
        ));
    }
    let balance_before = format_amount_minor(available);
    let balance_after = format_amount_minor(available - i128::from(amount));
    let next_version = account.version.checked_add(1).ok_or_else(|| {
        CommerceServiceError::storage("commerce account version increment overflow")
    })?;
    let update = sqlx::query(
        r#"
        UPDATE acct_account
        SET available_amount = $1::bigint, version = $2, updated_at = $3::timestamptz
        WHERE id = $4 AND version = $5 AND tenant_id = $6 AND organization_id = $7
        "#,
    )
    .bind(&balance_after)
    .bind(next_version)
    .bind(now)
    .bind(account.id)
    .bind(account.version)
    .bind(tenant_id)
    .bind(account.organization_id)
    .execute(&mut **tx)
    .await
    .map_err(|error| store_error("failed to update account for token bank lot expiry", error))?;
    if update.rows_affected() != 1 {
        return Err(CommerceServiceError::conflict(
            "commerce account balance update was not applied atomically",
        ));
    }
    account.available_amount = balance_after.clone();
    account.version = next_version;

    let journal_id = next_entity_id()?;
    let journal_uuid = next_entity_uuid();
    let ledger_id = next_entity_id()?;
    let ledger_uuid = next_entity_uuid();
    let trace_id = next_entity_uuid();
    let transaction_no = format!("token-bank-expire:{}", ledger_uuid);
    let ledger_key = format!("token-bank-expire:{}", ledger_uuid);
    sqlx::query(
        r#"
        INSERT INTO acct_journal
            (id, uuid, tenant_id, business_type, business_no, request_no, idempotency_key,
             status, trace_id, created_at, organization_id)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10::timestamptz, $11)
        "#,
    )
    .bind(journal_id)
    .bind(&journal_uuid)
    .bind(tenant_id)
    .bind(CommerceLedgerBusinessType::TOKEN_BANK_LOT_EXPIRE)
    .bind(&transaction_no)
    .bind(request_no)
    .bind(&ledger_key)
    .bind(ACCOUNT_STATUS_ACTIVE)
    .bind(&trace_id)
    .bind(now)
    .bind(account.organization_id)
    .execute(&mut **tx)
    .await
    .map_err(|error| store_error("failed to insert token bank expire journal", error))?;
    sqlx::query(
        r#"
        INSERT INTO acct_ledger_entry
            (id, uuid, tenant_id, organization_id, account_id, journal_id, owner_type, owner_id,
             asset_code, currency_code, ledger_type, entry_type, direction, amount,
             balance_before, balance_after, business_type, business_no, request_no,
             idempotency_key, reference_no, trace_id, created_at)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, 'token_bank', $9, 'AVAILABLE',
                'DEBIT', 'DEBIT', $10::bigint, $11::bigint, $12::bigint, $13, $14, $15,
                $16, $17, $18, $19::timestamptz)
        "#,
    )
    .bind(ledger_id)
    .bind(&ledger_uuid)
    .bind(tenant_id)
    .bind(account.organization_id)
    .bind(account.id)
    .bind(journal_id)
    .bind(&account.owner_type)
    .bind(account.owner_id)
    .bind(&account.currency_code)
    .bind(amount)
    .bind(&balance_before)
    .bind(&balance_after)
    .bind(CommerceLedgerBusinessType::TOKEN_BANK_LOT_EXPIRE)
    .bind(&transaction_no)
    .bind(request_no)
    .bind(&ledger_key)
    .bind(format!("lot:{}", lot.id))
    .bind(&trace_id)
    .bind(now)
    .execute(&mut **tx)
    .await
    .map_err(|error| store_error("failed to insert token bank expire ledger", error))?;

    sqlx::query(
        r#"
        INSERT INTO acct_token_bank_lot_posting
            (id, uuid, tenant_id, organization_id, account_id, lot_id, ledger_id, ledger_uuid,
             posting_ref, posting_kind, amount, source_type, source_id, created_at)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, 'expire', $10::bigint, $11, $12,
                $13::timestamptz)
        "#,
    )
    .bind(next_entity_id()?)
    .bind(next_entity_uuid())
    .bind(tenant_id)
    .bind(lot.organization_id)
    .bind(lot.account_id)
    .bind(lot.id)
    .bind(ledger_id)
    .bind(&ledger_uuid)
    .bind(format!("expire:{}:{}", ledger_uuid, lot.id))
    .bind(amount)
    .bind(&lot.source_type)
    .bind(&lot.source_id)
    .bind(now)
    .execute(&mut **tx)
    .await
    .map_err(|error| store_error("failed to record token bank expire posting", error))?;

    let new_status = if lot.reserved_amount == 0 {
        TOKEN_BANK_LOT_STATUS_EXPIRED
    } else {
        TOKEN_BANK_LOT_STATUS_ACTIVE
    };
    let lot_update = sqlx::query(
        r#"
        UPDATE acct_token_bank_lot
        SET remaining_amount = 0, status = $1, updated_at = $2::timestamptz,
            version = version + 1
        WHERE tenant_id = $3 AND id = $4 AND status = $5
        "#,
    )
    .bind(new_status)
    .bind(now)
    .bind(tenant_id)
    .bind(lot.id)
    .bind(TOKEN_BANK_LOT_STATUS_ACTIVE)
    .execute(&mut **tx)
    .await
    .map_err(|error| store_error("failed to mark token bank lot expired", error))?;
    if lot_update.rows_affected() != 1 {
        return Err(CommerceServiceError::conflict(
            "expired token bank lot changed concurrently",
        ));
    }

    let billing_command = AppendLedgerEntryCommand::with_options(
        &format_i64(tenant_id),
        crate::store::optional_org_string(account.organization_id).as_deref(),
        &format_i64(account.id),
        &format_i64(account.owner_id),
        CommerceAccountAssetType::TokenBank,
        Some(&account.currency_code),
        CommerceLedgerDirection::Debit,
        CommerceMoney::new(&format_i64(amount)).map_err(CommerceServiceError::validation)?,
        CommerceLedgerBusinessType::TOKEN_BANK_LOT_EXPIRE,
        &transaction_no,
        request_no,
        &ledger_key,
        None,
        None,
    )?;
    billing_projection::insert_billing_history_for_ledger_append_postgres(
        &mut **tx,
        tenant_id,
        account.organization_id,
        &account.owner_type,
        account.owner_id,
        ledger_id,
        &billing_command,
        now,
    )
    .await?;
    Ok(())
}

async fn insert_token_bank_idempotency(
    tx: &mut Transaction<'_, Postgres>,
    tenant_id: i64,
    organization_id: i64,
    scope: &str,
    idempotency_key: &str,
    request_hash: &str,
    target_type: &str,
    now: &str,
) -> Result<(), CommerceServiceError> {
    let lock_expires = crate::store::idempotency_lock_expires_at_rfc3339(Utc::now());
    sqlx::query(
        r#"
        INSERT INTO acct_idempotency_record
            (id, uuid, tenant_id, scope, idempotency_key, request_hash, target_type, status,
             locked_until, expire_at, created_at, updated_at, organization_id)
        VALUES ($1, $2, $3, $4, $5, $6, $7, 'LOCKED', $8::timestamptz, $9::timestamptz,
                $10::timestamptz, $11::timestamptz, $12)
        "#,
    )
    .bind(next_entity_id()?)
    .bind(next_entity_uuid())
    .bind(tenant_id)
    .bind(scope)
    .bind(idempotency_key)
    .bind(request_hash)
    .bind(target_type)
    .bind(&lock_expires)
    .bind(&lock_expires)
    .bind(now)
    .bind(now)
    .bind(organization_id)
    .execute(&mut **tx)
    .await
    .map_err(|error| {
        crate::store::map_idempotency_insert_error(
            "failed to insert token bank idempotency lock",
            error,
        )
    })?;
    Ok(())
}

async fn replay_token_bank_cap(
    tx: &mut Transaction<'_, Postgres>,
    tenant_id: i64,
    organization_id: i64,
    idempotency_key: &str,
    request_hash: &str,
) -> Result<Option<CapTokenBankLotSourceOutcome>, CommerceServiceError> {
    let Some(row) = crate::postgres_hold::load_idempotency_scoped_public(
        tx,
        tenant_id,
        organization_id,
        TOKEN_BANK_LOT_CAP_SCOPE,
        idempotency_key,
    )
    .await?
    else {
        return Ok(None);
    };
    if string_cell(&row, "request_hash") != request_hash {
        return Err(CommerceServiceError::conflict(
            "idempotency key was used with a different request hash",
        ));
    }
    match crate::store::resolve_idempotency_from_row_fields(
        request_hash,
        &string_cell(&row, "request_hash"),
        &string_cell(&row, "status"),
        &string_cell(&row, "locked_until"),
        Utc::now(),
    )? {
        crate::store::IdempotencyRecordAction::ReclaimLock => {
            crate::postgres_hold::reclaim_idempotency_scoped_public(
                tx,
                tenant_id,
                organization_id,
                TOKEN_BANK_LOT_CAP_SCOPE,
                idempotency_key,
                request_hash,
                &Utc::now().to_rfc3339(),
            )
            .await?;
            return Ok(None);
        }
        crate::store::IdempotencyRecordAction::Replay => {}
    }
    let snapshot = string_cell(&row, "response_snapshot");
    let value: serde_json::Value = serde_json::from_str(&snapshot).map_err(|error| {
        CommerceServiceError::storage(format!("failed to decode token bank cap replay: {error}"))
    })?;
    let affected_lots = value
        .get("affectedLots")
        .and_then(|items| items.as_array())
        .map(|items| {
            items
                .iter()
                .filter_map(|item| {
                    Some(TokenBankLotCapItem {
                        lot_id: item.get("lotId")?.as_str()?.to_owned(),
                        lot_uuid: item.get("lotUuid")?.as_str()?.to_owned(),
                        forfeited_amount: item.get("forfeitedAmount")?.as_str()?.to_owned(),
                        remaining_after: item.get("remainingAfter")?.as_str()?.to_owned(),
                        reserved_after: item.get("reservedAfter")?.as_str()?.to_owned(),
                    })
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    Ok(Some(CapTokenBankLotSourceOutcome {
        accepted: value
            .get("accepted")
            .and_then(|v| v.as_bool())
            .unwrap_or(true),
        replayed: true,
        source_type: value
            .get("sourceType")
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .to_owned(),
        source_id: value
            .get("sourceId")
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .to_owned(),
        previous_remaining_total: value
            .get("previousRemainingTotal")
            .and_then(|v| v.as_str())
            .unwrap_or("0")
            .to_owned(),
        target_remaining_amount: value
            .get("targetRemainingAmount")
            .and_then(|v| v.as_str())
            .unwrap_or("0")
            .to_owned(),
        remaining_total: value
            .get("remainingTotal")
            .and_then(|v| v.as_str())
            .unwrap_or("0")
            .to_owned(),
        forfeited_amount: value
            .get("forfeitedAmount")
            .and_then(|v| v.as_str())
            .unwrap_or("0")
            .to_owned(),
        ledger_entry_id: value
            .get("ledgerEntryId")
            .and_then(|v| v.as_str())
            .map(str::to_owned),
        ledger_entry_uuid: value
            .get("ledgerEntryUuid")
            .and_then(|v| v.as_str())
            .map(str::to_owned),
        affected_lots,
    }))
}

async fn complete_token_bank_cap_idempotency(
    tx: &mut Transaction<'_, Postgres>,
    tenant_id: i64,
    organization_id: i64,
    idempotency_key: &str,
    outcome: &CapTokenBankLotSourceOutcome,
    now: &str,
) -> Result<(), CommerceServiceError> {
    let snapshot = serde_json::json!({
        "accepted": outcome.accepted,
        "sourceType": outcome.source_type,
        "sourceId": outcome.source_id,
        "previousRemainingTotal": outcome.previous_remaining_total,
        "targetRemainingAmount": outcome.target_remaining_amount,
        "remainingTotal": outcome.remaining_total,
        "forfeitedAmount": outcome.forfeited_amount,
        "ledgerEntryId": outcome.ledger_entry_id,
        "ledgerEntryUuid": outcome.ledger_entry_uuid,
        "affectedLots": outcome.affected_lots.iter().map(|item| serde_json::json!({
            "lotId": item.lot_id,
            "lotUuid": item.lot_uuid,
            "forfeitedAmount": item.forfeited_amount,
            "remainingAfter": item.remaining_after,
            "reservedAfter": item.reserved_after,
        })).collect::<Vec<_>>(),
    })
    .to_string();
    sqlx::query(
        r#"
        UPDATE acct_idempotency_record
        SET status = 'COMPLETED', target_id = 0, response_snapshot = $1::jsonb,
            locked_until = NULL, updated_at = $2::timestamptz
        WHERE tenant_id = $3 AND scope = $4 AND idempotency_key = $5
          AND organization_id = $6
        "#,
    )
    .bind(snapshot)
    .bind(now)
    .bind(tenant_id)
    .bind(TOKEN_BANK_LOT_CAP_SCOPE)
    .bind(idempotency_key)
    .bind(organization_id)
    .execute(&mut **tx)
    .await
    .map_err(|error| store_error("failed to complete token bank cap idempotency", error))?;
    Ok(())
}

async fn replay_token_bank_expire(
    tx: &mut Transaction<'_, Postgres>,
    tenant_id: i64,
    organization_id: i64,
    idempotency_key: &str,
    request_hash: &str,
) -> Result<Option<ExpireTokenBankLotsOutcome>, CommerceServiceError> {
    let Some(row) = crate::postgres_hold::load_idempotency_scoped_public(
        tx,
        tenant_id,
        organization_id,
        TOKEN_BANK_LOT_EXPIRE_SCOPE,
        idempotency_key,
    )
    .await?
    else {
        return Ok(None);
    };
    if string_cell(&row, "request_hash") != request_hash {
        return Err(CommerceServiceError::conflict(
            "idempotency key was used with a different request hash",
        ));
    }
    match crate::store::resolve_idempotency_from_row_fields(
        request_hash,
        &string_cell(&row, "request_hash"),
        &string_cell(&row, "status"),
        &string_cell(&row, "locked_until"),
        Utc::now(),
    )? {
        crate::store::IdempotencyRecordAction::ReclaimLock => {
            crate::postgres_hold::reclaim_idempotency_scoped_public(
                tx,
                tenant_id,
                organization_id,
                TOKEN_BANK_LOT_EXPIRE_SCOPE,
                idempotency_key,
                request_hash,
                &Utc::now().to_rfc3339(),
            )
            .await?;
            return Ok(None);
        }
        crate::store::IdempotencyRecordAction::Replay => {}
    }
    let snapshot = string_cell(&row, "response_snapshot");
    let value: serde_json::Value = serde_json::from_str(&snapshot).map_err(|error| {
        CommerceServiceError::storage(format!(
            "failed to decode token bank expire replay: {error}"
        ))
    })?;
    Ok(Some(ExpireTokenBankLotsOutcome {
        accepted: value
            .get("accepted")
            .and_then(|v| v.as_bool())
            .unwrap_or(true),
        replayed: true,
        expired_lot_count: value
            .get("expiredLotCount")
            .and_then(|v| v.as_i64())
            .unwrap_or(0),
        expired_amount_total: value
            .get("expiredAmountTotal")
            .and_then(|v| v.as_str())
            .unwrap_or("0")
            .to_owned(),
    }))
}

async fn complete_token_bank_expire_idempotency(
    tx: &mut Transaction<'_, Postgres>,
    tenant_id: i64,
    organization_id: i64,
    idempotency_key: &str,
    outcome: &ExpireTokenBankLotsOutcome,
    now: &str,
) -> Result<(), CommerceServiceError> {
    let snapshot = serde_json::json!({
        "accepted": outcome.accepted,
        "expiredLotCount": outcome.expired_lot_count,
        "expiredAmountTotal": outcome.expired_amount_total,
    })
    .to_string();
    sqlx::query(
        r#"
        UPDATE acct_idempotency_record
        SET status = 'COMPLETED', target_id = 0, response_snapshot = $1::jsonb,
            locked_until = NULL, updated_at = $2::timestamptz
        WHERE tenant_id = $3 AND scope = $4 AND idempotency_key = $5
          AND organization_id = $6
        "#,
    )
    .bind(snapshot)
    .bind(now)
    .bind(tenant_id)
    .bind(TOKEN_BANK_LOT_EXPIRE_SCOPE)
    .bind(idempotency_key)
    .bind(organization_id)
    .execute(&mut **tx)
    .await
    .map_err(|error| store_error("failed to complete token bank expire idempotency", error))?;
    Ok(())
}

impl AccountTokenBankLotPort for PostgresCommerceAccountStore {
    fn grant_token_bank_lot<'a>(
        &'a self,
        command: GrantTokenBankLotCommand,
        request_hash: CommerceRequestHash,
    ) -> sdkwork_account_service::TokenBankLotGrantFuture<'a> {
        Box::pin(PostgresCommerceAccountStore::grant_token_bank_lot(
            self,
            command,
            request_hash,
        ))
    }

    fn cap_token_bank_lot_source<'a>(
        &'a self,
        command: CapTokenBankLotSourceCommand,
        request_hash: CommerceRequestHash,
    ) -> sdkwork_account_service::TokenBankLotCapFuture<'a> {
        Box::pin(PostgresCommerceAccountStore::cap_token_bank_lot_source(
            self,
            command,
            request_hash,
        ))
    }

    fn expire_token_bank_lots<'a>(
        &'a self,
        command: ExpireTokenBankLotsCommand,
        request_hash: CommerceRequestHash,
    ) -> sdkwork_account_service::TokenBankLotExpireFuture<'a> {
        Box::pin(PostgresCommerceAccountStore::expire_token_bank_lots(
            self,
            command,
            request_hash,
        ))
    }
}
