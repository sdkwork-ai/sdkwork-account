use chrono::{DateTime, Utc};
use sdkwork_account_service::{
    AccountBalance, AccountLedgerAppendPort, AccountSummary, AccountSummaryQuery,
    AccountSummarySnapshot, AppendLedgerEntryCommand, AppendLedgerEntryOutcome,
    CompensateLedgerFenceCommand, CompensateLedgerFenceOutcome, OutboxDispatchOutcome,
    PointsAccountSnapshot, PointsLotItem, PointsLotListQuery, StoreListPage, WalletAccountItem,
    WalletAccountListQuery, WalletOperation, WalletOperationQuery, WalletOverview,
    WalletTransactionDetailQuery, WalletTransactionItem, WalletTransactionListQuery,
};
use sdkwork_contract_service::{
    CommerceAccountAssetType, CommerceLedgerDirection, CommerceMoney, CommercePoints,
    CommerceRequestHash, CommerceServiceError,
};
use sdkwork_utils_rust::sha256_hash;
use sqlx::{FromRow, PgPool, Postgres, Row, Transaction};

use crate::postgres_token_bank_lots::{
    consume_token_bank_lots_for_ledger, credit_token_bank_lot, TokenBankLotCreditInput,
};
use crate::store::{
    account_guard::{ensure_points_lot_debit_complete, require_positive_amount},
    account_status_label, account_summary, asset_code_from_type, asset_type_from_code, balance,
    billing_projection, currency_code_for_command, finalize_list_page, format_i64,
    idempotency_lock_expires_at_rfc3339, map_idempotency_insert_error, next_entity_id,
    next_entity_uuid, optional_org_string, org_id_from_option,
    outbox::{build_ledger_appended_outbox, insert_outbox_event_postgres, OutboxEventInsert},
    parse_subject_i64, points_lot_status_label, provision_currency_code,
    resolve_idempotency_from_row_fields, resolve_list_sql_paging, store_error,
    IdempotencyRecordAction, ACCOUNT_PURPOSE_GENERAL, ACCOUNT_STATUS_ACTIVE, LEDGER_APPEND_SCOPE,
    OWNER_TYPE_USER, POINTS_LOT_DEBIT_BATCH_SIZE, POINTS_LOT_STATUS_DEPLETED,
};

#[derive(Debug, Clone)]
pub struct PostgresCommerceAccountStore {
    pub(crate) pool: PgPool,
}

impl AccountLedgerAppendPort for PostgresCommerceAccountStore {
    fn append_ledger_entry<'a>(
        &'a self,
        command: AppendLedgerEntryCommand,
        request_hash: CommerceRequestHash,
    ) -> sdkwork_account_service::AccountLedgerAppendFuture<'a> {
        Box::pin(PostgresCommerceAccountStore::append_ledger_entry(
            self,
            command,
            request_hash,
        ))
    }
}

impl sdkwork_account_service::AccountLedgerFenceCompensationPort for PostgresCommerceAccountStore {
    fn compensate_ledger_fence<'a>(
        &'a self,
        command: CompensateLedgerFenceCommand,
        request_hash: CommerceRequestHash,
    ) -> sdkwork_account_service::AccountLedgerFenceCompensationFuture<'a> {
        Box::pin(PostgresCommerceAccountStore::compensate_ledger_fence(
            self,
            command,
            request_hash,
        ))
    }
}

#[derive(Debug)]
struct LedgerFenceRow {
    id: i64,
    tenant_id: i64,
    organization_id: i64,
    owner_type: String,
    owner_id: i64,
    resource_id: String,
    fencing_key: String,
    status: String,
    version: i64,
    account_id: Option<i64>,
    asset_code: Option<String>,
    currency_code: Option<String>,
    amount: Option<i64>,
    credit_idempotency_key: Option<String>,
    credit_request_no: Option<String>,
    credit_ledger_id: Option<i64>,
    credit_transaction_no: Option<String>,
    compensates_idempotency_key: Option<String>,
    compensation_ledger_id: Option<i64>,
    superseded_by_fencing_key: Option<String>,
}

impl<'r> FromRow<'r, sqlx::postgres::PgRow> for LedgerFenceRow {
    fn from_row(row: &'r sqlx::postgres::PgRow) -> Result<Self, sqlx::Error> {
        Ok(Self {
            id: row.try_get("id")?,
            tenant_id: row.try_get("tenant_id")?,
            organization_id: row.try_get("organization_id")?,
            owner_type: row.try_get("owner_type")?,
            owner_id: row.try_get("owner_id")?,
            resource_id: row.try_get("resource_id")?,
            fencing_key: row.try_get("fencing_key")?,
            status: row.try_get("status")?,
            version: row.try_get("version")?,
            account_id: row.try_get("account_id")?,
            asset_code: row.try_get("asset_code")?,
            currency_code: row.try_get("currency_code")?,
            amount: row.try_get("amount")?,
            credit_idempotency_key: row.try_get("credit_idempotency_key")?,
            credit_request_no: row.try_get("credit_request_no")?,
            credit_ledger_id: row.try_get("credit_ledger_id")?,
            credit_transaction_no: row.try_get("credit_transaction_no")?,
            compensates_idempotency_key: row.try_get("compensates_idempotency_key")?,
            compensation_ledger_id: row.try_get("compensation_ledger_id")?,
            superseded_by_fencing_key: row.try_get("superseded_by_fencing_key")?,
        })
    }
}

#[derive(Debug)]
struct FenceEventRow {
    fence_id: i64,
    request_hash: String,
    credit_applied: bool,
    ledger_id: Option<i64>,
}

impl<'r> FromRow<'r, sqlx::postgres::PgRow> for FenceEventRow {
    fn from_row(row: &'r sqlx::postgres::PgRow) -> Result<Self, sqlx::Error> {
        Ok(Self {
            fence_id: row.try_get("fence_id")?,
            request_hash: row.try_get("request_hash")?,
            credit_applied: row.try_get("credit_applied")?,
            ledger_id: row.try_get("ledger_id")?,
        })
    }
}

#[derive(Debug)]
struct FenceCreditRow {
    ledger_id: i64,
    account_id: i64,
    asset_code: String,
    currency_code: String,
    amount: i64,
    business_type: String,
    business_no: String,
    request_no: String,
    owner_type: String,
}

impl<'r> FromRow<'r, sqlx::postgres::PgRow> for FenceCreditRow {
    fn from_row(row: &'r sqlx::postgres::PgRow) -> Result<Self, sqlx::Error> {
        Ok(Self {
            ledger_id: row.try_get("ledger_id")?,
            account_id: row.try_get("account_id")?,
            asset_code: row.try_get("asset_code")?,
            currency_code: row.try_get("currency_code")?,
            amount: row.try_get("amount")?,
            business_type: row.try_get("business_type")?,
            business_no: row.try_get("business_no")?,
            request_no: row.try_get("request_no")?,
            owner_type: row.try_get("owner_type")?,
        })
    }
}

fn validate_fenced_append(command: &AppendLedgerEntryCommand) -> Result<(), CommerceServiceError> {
    match (
        command.fencing_key.as_deref(),
        command.fence_resource_id.as_deref(),
    ) {
        (None, None) => Ok(()),
        (Some(_), Some(_)) if command.direction == CommerceLedgerDirection::Credit => {
            if command.owner_type.as_deref().unwrap_or(OWNER_TYPE_USER) != OWNER_TYPE_USER {
                return Err(CommerceServiceError::validation(
                    "ledger fulfillment fences only support user-owned credits",
                ));
            }
            Ok(())
        }
        (Some(_), Some(_)) => Err(CommerceServiceError::validation(
            "fencing_key and fence_resource_id are only valid for credit",
        )),
        _ => Err(CommerceServiceError::validation(
            "fencing_key and fence_resource_id must be provided together",
        )),
    }
}

async fn lock_or_create_fence(
    tx: &mut Transaction<'_, Postgres>,
    tenant_id: i64,
    organization_id: i64,
    owner_type: &str,
    owner_id: i64,
    resource_id: &str,
    fencing_key: &str,
    compensates_idempotency_key: &str,
) -> Result<LedgerFenceRow, CommerceServiceError> {
    sqlx::query(
        "INSERT INTO acct_ledger_fulfillment_fence
            (id, uuid, tenant_id, organization_id, owner_type, owner_id, resource_id,
             fencing_key, status, version, compensates_idempotency_key)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, 'active', 0, $9)
         ON CONFLICT (tenant_id, organization_id, owner_type, owner_id, resource_id) DO NOTHING",
    )
    .bind(next_entity_id()?)
    .bind(next_entity_uuid())
    .bind(tenant_id)
    .bind(organization_id)
    .bind(owner_type)
    .bind(owner_id)
    .bind(resource_id)
    .bind(fencing_key)
    .bind(compensates_idempotency_key)
    .execute(&mut **tx)
    .await
    .map_err(|error| store_error("failed to create ledger fulfillment fence", error))?;
    lock_fence_scope(
        tx,
        tenant_id,
        organization_id,
        owner_type,
        owner_id,
        resource_id,
    )
    .await
}

async fn lock_fence_scope(
    tx: &mut Transaction<'_, Postgres>,
    tenant_id: i64,
    organization_id: i64,
    owner_type: &str,
    owner_id: i64,
    resource_id: &str,
) -> Result<LedgerFenceRow, CommerceServiceError> {
    sqlx::query_as::<_, LedgerFenceRow>(
        "SELECT id, tenant_id, organization_id, owner_type, owner_id, resource_id, fencing_key,
                status, version, account_id, asset_code, currency_code, amount,
                credit_idempotency_key, credit_request_no, credit_ledger_id, credit_transaction_no,
                compensates_idempotency_key, compensation_ledger_id, superseded_by_fencing_key
         FROM acct_ledger_fulfillment_fence
         WHERE tenant_id = $1 AND organization_id = $2 AND owner_type = $3 AND owner_id = $4
           AND resource_id = $5 FOR UPDATE",
    )
    .bind(tenant_id)
    .bind(organization_id)
    .bind(owner_type)
    .bind(owner_id)
    .bind(resource_id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(|error| store_error("failed to lock ledger fulfillment fence", error))?
    .ok_or_else(|| CommerceServiceError::storage("ledger fulfillment fence disappeared"))
}

async fn lock_fence_for_credit(
    tx: &mut Transaction<'_, Postgres>,
    tenant_id: i64,
    organization_id: i64,
    owner_type: &str,
    owner_id: i64,
    resource_id: &str,
    fencing_key: &str,
    credit_idempotency_key: &str,
    request_hash: &str,
) -> Result<LedgerFenceRow, CommerceServiceError> {
    let existing = sqlx::query_as::<_, LedgerFenceRow>(
        "SELECT id, tenant_id, organization_id, owner_type, owner_id, resource_id, fencing_key,
                status, version, account_id, asset_code, currency_code, amount,
                credit_idempotency_key, credit_request_no, credit_ledger_id, credit_transaction_no,
                compensates_idempotency_key, compensation_ledger_id, superseded_by_fencing_key
         FROM acct_ledger_fulfillment_fence
         WHERE tenant_id = $1 AND organization_id = $2 AND owner_type = $3 AND owner_id = $4
           AND resource_id = $5 FOR UPDATE",
    )
    .bind(tenant_id)
    .bind(organization_id)
    .bind(owner_type)
    .bind(owner_id)
    .bind(resource_id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(|error| store_error("failed to lock ledger fulfillment fence", error))?;
    if let Some(fence) = existing {
        if fence.status == "active" && fence.fencing_key == fencing_key {
            if fence
                .credit_idempotency_key
                .as_deref()
                .is_none_or(|value| value == credit_idempotency_key)
            {
                return Ok(fence);
            }
            return Err(CommerceServiceError::conflict(
                "ledger fulfillment fence credit conflict",
            ));
        }
        if fence.status == "superseded"
            && fence.superseded_by_fencing_key.as_deref() == Some(fencing_key)
        {
            let update = sqlx::query(
                "UPDATE acct_ledger_fulfillment_fence SET fencing_key = $1, status = 'active',
                    version = version + 1, account_id = NULL, asset_code = NULL, currency_code = NULL,
                    amount = NULL, credit_idempotency_key = NULL, credit_request_no = NULL,
                    credit_ledger_id = NULL, credit_transaction_no = NULL,
                    compensates_idempotency_key = NULL, compensation_ledger_id = NULL,
                    compensation_idempotency_key = NULL, superseded_by_fencing_key = NULL,
                    updated_at = now() WHERE id = $2 AND version = $3",
            ).bind(fencing_key).bind(fence.id).bind(fence.version).execute(&mut **tx).await
                .map_err(|error| store_error("failed to activate successor fence", error))?;
            require_fence_cas(update.rows_affected())?;
            let activation_key =
                shorten_fence_event_key(&format!("activate:{credit_idempotency_key}"));
            insert_fence_event(
                tx,
                &fence,
                "activated",
                fencing_key,
                credit_idempotency_key,
                &activation_key,
                request_hash,
                None,
                None,
                None,
                false,
                fence.version + 1,
            )
            .await?;
            return lock_fence_scope(
                tx,
                tenant_id,
                organization_id,
                owner_type,
                owner_id,
                resource_id,
            )
            .await;
        }
        return Err(CommerceServiceError::conflict(
            "ledger fulfillment fence generation conflict",
        ));
    }
    lock_or_create_fence(
        tx,
        tenant_id,
        organization_id,
        owner_type,
        owner_id,
        resource_id,
        fencing_key,
        credit_idempotency_key,
    )
    .await
}

async fn record_credit_on_fence(
    tx: &mut Transaction<'_, Postgres>,
    fence: &LedgerFenceRow,
    command: &AppendLedgerEntryCommand,
    outcome: &AppendLedgerEntryOutcome,
    request_hash: &str,
) -> Result<(), CommerceServiceError> {
    if outcome.replayed {
        return Ok(());
    }
    let account_id = parse_subject_i64("account_id", &outcome.account.id)?;
    let ledger_id = parse_subject_i64("ledger_entry_id", &outcome.ledger_entry.id)?;
    let amount = i64::try_from(parse_amount_minor(outcome.ledger_entry.amount.as_str())?)
        .map_err(|_| CommerceServiceError::storage("credited fence amount exceeds bigint"))?;
    let currency = outcome
        .account
        .currency_code
        .clone()
        .ok_or_else(|| CommerceServiceError::storage("credited account currency is missing"))?;
    let update = sqlx::query(
        "UPDATE acct_ledger_fulfillment_fence SET account_id = $1, asset_code = $2,
            currency_code = $3, amount = $4, credit_idempotency_key = $5,
            credit_request_no = $6, credit_ledger_id = $7, credit_transaction_no = $8,
            version = version + 1, updated_at = now() WHERE id = $9 AND version = $10",
    )
    .bind(account_id)
    .bind(outcome.account.asset_type.as_str())
    .bind(currency)
    .bind(amount)
    .bind(&command.idempotency_key)
    .bind(&command.request_no)
    .bind(ledger_id)
    .bind(&command.transaction_no)
    .bind(fence.id)
    .bind(fence.version)
    .execute(&mut **tx)
    .await
    .map_err(|error| store_error("failed to record credited fence", error))?;
    require_fence_cas(update.rows_affected())?;
    insert_fence_event(
        tx,
        fence,
        "credited",
        &fence.fencing_key,
        &command.request_no,
        &command.idempotency_key,
        request_hash,
        Some(ledger_id),
        Some(&command.idempotency_key),
        None,
        true,
        fence.version + 1,
    )
    .await
}

fn fence_compensation_matches(
    fence: &LedgerFenceRow,
    command: &CompensateLedgerFenceCommand,
) -> Result<bool, CommerceServiceError> {
    if fence.fencing_key != command.fencing_key {
        return Ok(false);
    }
    let identity_matches = fence.credit_idempotency_key.as_deref()
        == Some(command.compensates_idempotency_key.as_str())
        || fence.compensates_idempotency_key.as_deref()
            == Some(command.compensates_idempotency_key.as_str());
    match fence.status.as_str() {
        "active" => Ok(identity_matches),
        "compensated" => Ok(identity_matches
            && (fence.superseded_by_fencing_key.is_none()
                || fence.superseded_by_fencing_key == command.superseded_by_fencing_key)),
        "superseded" => Ok(identity_matches
            && fence.superseded_by_fencing_key == command.superseded_by_fencing_key),
        _ => Err(CommerceServiceError::storage(
            "unknown ledger fulfillment fence status",
        )),
    }
}

async fn load_fence_event_by_idempotency(
    tx: &mut Transaction<'_, Postgres>,
    tenant_id: i64,
    organization_id: i64,
    idempotency_key: &str,
) -> Result<Option<FenceEventRow>, CommerceServiceError> {
    sqlx::query_as::<_, FenceEventRow>(
        "SELECT fence_id, request_hash, credit_applied, ledger_id
         FROM acct_ledger_fulfillment_fence_event
         WHERE tenant_id = $1 AND organization_id = $2 AND idempotency_key = $3
           AND event_type IN ('compensated', 'superseded')",
    )
    .bind(tenant_id)
    .bind(organization_id)
    .bind(idempotency_key)
    .fetch_optional(&mut **tx)
    .await
    .map_err(|error| store_error("failed to load fence compensation event", error))
}

async fn load_credit_for_compensation(
    tx: &mut Transaction<'_, Postgres>,
    tenant_id: i64,
    organization_id: i64,
    owner_id: i64,
    idempotency_key: &str,
) -> Result<Option<FenceCreditRow>, CommerceServiceError> {
    sqlx::query_as::<_, FenceCreditRow>(
        "SELECT id AS ledger_id, account_id, asset_code, currency_code, amount, business_type,
                business_no, request_no, owner_type FROM acct_ledger_entry
         WHERE tenant_id = $1 AND organization_id = $2 AND owner_id = $3
           AND idempotency_key = $4 AND direction = 'CREDIT' AND owner_type = 'USER' LIMIT 1",
    )
    .bind(tenant_id)
    .bind(organization_id)
    .bind(owner_id)
    .bind(idempotency_key)
    .fetch_optional(&mut **tx)
    .await
    .map_err(|error| store_error("failed to load credit for fence compensation", error))
}

fn compensation_append_command(
    fence: &LedgerFenceRow,
    credit: &FenceCreditRow,
    command: &CompensateLedgerFenceCommand,
) -> Result<AppendLedgerEntryCommand, CommerceServiceError> {
    let account_id = fence
        .account_id
        .ok_or_else(|| CommerceServiceError::conflict("fence account identity is missing"))?;
    let asset_code = fence
        .asset_code
        .as_deref()
        .ok_or_else(|| CommerceServiceError::conflict("fence asset identity is missing"))?;
    let currency_code = fence
        .currency_code
        .as_deref()
        .ok_or_else(|| CommerceServiceError::conflict("fence currency identity is missing"))?;
    let amount = fence
        .amount
        .ok_or_else(|| CommerceServiceError::conflict("fence amount identity is missing"))?;
    if fence.account_id != Some(credit.account_id)
        || fence.asset_code.as_deref() != Some(credit.asset_code.as_str())
        || fence.currency_code.as_deref() != Some(credit.currency_code.as_str())
        || fence.amount != Some(credit.amount)
    {
        return Err(CommerceServiceError::conflict(
            "fence credit snapshot conflict",
        ));
    }
    let business_type = shorten_compensation_business_type(&credit.business_type);
    let business_no = shorten_compensation_business_no(&format!(
        "{}:{}:{}",
        credit.business_no, command.request_no, command.idempotency_key
    ));
    Ok(AppendLedgerEntryCommand {
        account_id: account_id.to_string(),
        amount: CommerceMoney::new(&amount.to_string())
            .map_err(CommerceServiceError::validation)?,
        asset_type: asset_type_from_code(asset_code)?,
        business_type,
        currency_code: Some(currency_code.to_owned()),
        direction: CommerceLedgerDirection::Debit,
        expires_at: None,
        idempotency_key: command.idempotency_key.clone(),
        organization_id: Some(command.organization_id.clone()),
        owner_user_id: command.owner_user_id.clone(),
        request_no: command.request_no.clone(),
        reversed_ledger_id: Some(credit.ledger_id.to_string()),
        tenant_id: command.tenant_id.clone(),
        transaction_no: business_no,
        owner_type: Some(credit.owner_type.clone()),
        account_purpose: None,
        fencing_key: None,
        fence_resource_id: None,
        token_bank_source_type: None,
        token_bank_source_id: None,
        token_bank_posting_ref: None,
        token_bank_cap_eligible: false,
    })
}

fn shorten_compensation_business_type(value: &str) -> String {
    let suffix = ":compensation";
    if value.len() + suffix.len() <= 64 {
        return format!("{value}{suffix}");
    }
    let mut prefix = String::new();
    for ch in value.chars() {
        if prefix.len() + ch.len_utf8() > 38 {
            break;
        }
        prefix.push(ch);
    }
    format!("{prefix}_{}{suffix}", &sha256_hash(value.as_bytes())[..12])
}

fn shorten_compensation_business_no(value: &str) -> String {
    if value.len() <= 128 {
        return value.to_owned();
    }
    let mut prefix = String::new();
    for ch in value.chars() {
        if prefix.len() + ch.len_utf8() > 100 {
            break;
        }
        prefix.push(ch);
    }
    format!("{prefix}:{}", &sha256_hash(value.as_bytes())[..24])
}

fn shorten_fence_event_key(value: &str) -> String {
    if value.chars().count() <= 200 {
        return value.to_owned();
    }
    let mut prefix = String::new();
    for ch in value.chars() {
        if prefix.chars().count() >= 175 {
            break;
        }
        prefix.push(ch);
    }
    format!("{prefix}:{}", &sha256_hash(value.as_bytes())[..24])
}

fn require_fence_cas(rows_affected: u64) -> Result<(), CommerceServiceError> {
    if rows_affected != 1 {
        return Err(CommerceServiceError::conflict(
            "ledger fulfillment fence version conflict",
        ));
    }
    Ok(())
}

async fn supersede_compensated_fence(
    tx: &mut Transaction<'_, Postgres>,
    fence: &mut LedgerFenceRow,
    command: &CompensateLedgerFenceCommand,
    request_hash: &str,
) -> Result<(), CommerceServiceError> {
    let update = sqlx::query(
        "UPDATE acct_ledger_fulfillment_fence SET status = 'superseded', version = version + 1,
            superseded_by_fencing_key = $1, compensation_idempotency_key = $2, updated_at = now()
         WHERE id = $3 AND version = $4 AND status = 'compensated'",
    )
    .bind(command.superseded_by_fencing_key.as_deref())
    .bind(&command.idempotency_key)
    .bind(fence.id)
    .bind(fence.version)
    .execute(&mut **tx)
    .await
    .map_err(|error| store_error("failed to supersede compensated fence", error))?;
    require_fence_cas(update.rows_affected())?;
    insert_fence_event(
        tx,
        fence,
        "superseded",
        &command.fencing_key,
        &command.request_no,
        &command.idempotency_key,
        request_hash,
        fence.compensation_ledger_id,
        Some(&command.compensates_idempotency_key),
        command.superseded_by_fencing_key.as_deref(),
        fence.credit_ledger_id.is_some() && fence.compensation_ledger_id.is_some(),
        fence.version + 1,
    )
    .await?;
    fence.status = "superseded".to_owned();
    fence.version += 1;
    fence.superseded_by_fencing_key = command.superseded_by_fencing_key.clone();
    Ok(())
}

#[allow(clippy::too_many_arguments)]
async fn insert_fence_event(
    tx: &mut Transaction<'_, Postgres>,
    fence: &LedgerFenceRow,
    event_type: &str,
    fencing_key: &str,
    request_no: &str,
    idempotency_key: &str,
    request_hash: &str,
    ledger_id: Option<i64>,
    compensates_idempotency_key: Option<&str>,
    superseded_by_fencing_key: Option<&str>,
    credit_applied: bool,
    fence_version: i64,
) -> Result<(), CommerceServiceError> {
    sqlx::query(
        "INSERT INTO acct_ledger_fulfillment_fence_event
            (id, uuid, tenant_id, organization_id, fence_id, owner_type, owner_id, resource_id,
             fencing_key, event_type, request_no, idempotency_key, request_hash, ledger_id,
             compensates_idempotency_key, superseded_by_fencing_key, credit_applied, fence_version)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, $18)",
    )
    .bind(next_entity_id()?)
    .bind(next_entity_uuid())
    .bind(fence.tenant_id)
    .bind(fence.organization_id)
    .bind(fence.id)
    .bind(&fence.owner_type)
    .bind(fence.owner_id)
    .bind(&fence.resource_id)
    .bind(fencing_key)
    .bind(event_type)
    .bind(request_no)
    .bind(idempotency_key)
    .bind(request_hash)
    .bind(ledger_id)
    .bind(compensates_idempotency_key)
    .bind(superseded_by_fencing_key)
    .bind(credit_applied)
    .bind(fence_version)
    .execute(&mut **tx)
    .await
    .map_err(|error| store_error("failed to append ledger fulfillment fence event", error))?;
    Ok(())
}

#[derive(Debug, Clone)]
pub(crate) struct StoredAccount {
    pub(crate) id: i64,
    pub(crate) uuid: String,
    pub(crate) tenant_id: i64,
    pub(crate) organization_id: i64,
    pub(crate) owner_type: String,
    pub(crate) owner_id: i64,
    pub(crate) asset_type: CommerceAccountAssetType,
    pub(crate) currency_code: String,
    pub(crate) available_amount: String,
    pub(crate) frozen_amount: String,
    pub(crate) pending_amount: String,
    pub(crate) status: i32,
    pub(crate) version: i64,
}

impl PostgresCommerceAccountStore {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    pub async fn retrieve_summary(
        &self,
        query: AccountSummaryQuery,
    ) -> Result<AccountSummary, CommerceServiceError> {
        let mut wallet_query = WalletAccountListQuery::new(
            &query.tenant_id,
            query.organization_id.as_deref(),
            &query.owner_user_id,
            None,
        )?;
        wallet_query.owner_type = query.owner_type.clone();
        let accounts = self.list_wallet_accounts(wallet_query).await?;

        let mut cash_available = 0_i128;
        let mut cash_frozen = 0_i128;
        let mut points_available = 0_i128;
        let mut points_frozen = 0_i128;
        let mut token_bank_available = 0_i128;
        let mut token_bank_frozen = 0_i128;

        for account in accounts {
            match account.asset_type {
                CommerceAccountAssetType::Cash => {
                    cash_available += parse_amount_minor(account.available_amount.as_str())?;
                    cash_frozen += parse_amount_minor(account.frozen_amount.as_str())?;
                }
                CommerceAccountAssetType::Points => {
                    points_available += parse_amount_minor(account.available_amount.as_str())?;
                    points_frozen += parse_amount_minor(account.frozen_amount.as_str())?;
                }
                CommerceAccountAssetType::TokenBank => {
                    token_bank_available += parse_amount_minor(account.available_amount.as_str())?;
                    token_bank_frozen += parse_amount_minor(account.frozen_amount.as_str())?;
                }
            }
        }

        Ok(AccountSummary {
            cash: AccountBalance::new(
                CommerceMoney::new(&format_amount_minor(cash_available))
                    .map_err(CommerceServiceError::storage)?,
                CommerceMoney::new(&format_amount_minor(cash_frozen))
                    .map_err(CommerceServiceError::storage)?,
            )?,
            owner_user_id: query.owner_user_id,
            points: AccountBalance::new(
                CommercePoints::new(&points_available.to_string())
                    .map_err(CommerceServiceError::storage)?,
                CommercePoints::new(&points_frozen.to_string())
                    .map_err(CommerceServiceError::storage)?,
            )?,
            tenant_id: query.tenant_id,
            token_bank: AccountBalance::new(
                CommerceMoney::new(&format_amount_minor(token_bank_available))
                    .map_err(CommerceServiceError::storage)?,
                CommerceMoney::new(&format_amount_minor(token_bank_frozen))
                    .map_err(CommerceServiceError::storage)?,
            )?,
        })
    }

    pub async fn retrieve_account_summary_snapshot(
        &self,
        query: AccountSummaryQuery,
    ) -> Result<AccountSummarySnapshot, CommerceServiceError> {
        let tenant_id = parse_subject_i64("tenant_id", &query.tenant_id)?;
        let organization_id = org_id_from_option(query.organization_id.as_deref())?;
        let owner_id = parse_subject_i64("owner_user_id", &query.owner_user_id)?;
        let summary = self.retrieve_summary(query.clone()).await?;
        let available_points = summary
            .points
            .available
            .as_str()
            .parse::<i128>()
            .map_err(|_| {
                CommerceServiceError::storage("invalid points amount in account summary")
            })?;
        let mut stats = account_summary::load_wallet_summary_stats_postgres(
            &self.pool,
            tenant_id,
            organization_id,
            owner_id,
            query.owner_type.as_deref().unwrap_or(OWNER_TYPE_USER),
        )
        .await?;
        stats.est_days_remaining = account_summary::estimate_days_remaining(
            available_points,
            stats.monthly_points_consumed,
        );
        Ok(account_summary::build_account_summary_snapshot(
            &query.owner_user_id,
            organization_id,
            available_points,
            stats,
        ))
    }

    pub async fn list_wallet_accounts(
        &self,
        query: WalletAccountListQuery,
    ) -> Result<Vec<WalletAccountItem>, CommerceServiceError> {
        let tenant_id = parse_subject_i64("tenant_id", &query.tenant_id)?;
        let organization_id = org_id_from_option(query.organization_id.as_deref())?;
        let owner_id = parse_subject_i64("owner_user_id", &query.owner_user_id)?;
        let asset_code = query.asset_type.as_ref().map(asset_code_from_type);

        let rows = sqlx::query(
            r#"
            SELECT id, uuid, tenant_id, organization_id, owner_type, owner_id, asset_code, currency_code,
                   available_amount, frozen_amount, pending_amount, status, version
            FROM acct_account
            WHERE tenant_id = $1
              AND organization_id = $2
              AND owner_type = $3
              AND owner_id = $4
              AND ($5 IS NULL OR asset_code = $6)
              AND status = $7
            ORDER BY asset_code ASC, currency_code ASC, id ASC
            "#,
        )
        .bind(tenant_id)
        .bind(organization_id)
        .bind(query.owner_type.as_deref().unwrap_or(OWNER_TYPE_USER))
        .bind(owner_id)
        .bind(asset_code)
        .bind(asset_code)
        .bind(ACCOUNT_STATUS_ACTIVE)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| store_error("failed to list wallet accounts", error))?;

        rows.iter().map(map_wallet_account).collect()
    }

    pub async fn retrieve_wallet_overview(
        &self,
        query: WalletAccountListQuery,
    ) -> Result<WalletOverview, CommerceServiceError> {
        Ok(WalletOverview::new(self.list_wallet_accounts(query).await?))
    }

    pub async fn list_wallet_transactions(
        &self,
        query: WalletTransactionListQuery,
    ) -> Result<StoreListPage<WalletTransactionItem>, CommerceServiceError> {
        let tenant_id = parse_subject_i64("tenant_id", &query.tenant_id)?;
        let organization_id = org_id_from_option(query.organization_id.as_deref())?;
        let owner_id = parse_subject_i64("owner_user_id", &query.owner_user_id)?;
        let account_id = match query.account_id.as_deref() {
            Some(value) => Some(parse_subject_i64("account_id", value)?),
            None => None,
        };
        let asset_code = query.asset_type.as_ref().map(asset_code_from_type);
        let paging = resolve_list_sql_paging(query.page, query.page_size, query.cursor.as_deref())?;
        let fetch_limit = paging.fetch_limit;
        let sql_offset = paging.sql_offset;
        let keyset_created_at = paging.keyset_before;

        let rows = if let Some(cursor) = keyset_created_at {
            sqlx::query(sqlx::AssertSqlSafe(format!(
                r#"
                SELECT id, uuid, account_id, tenant_id, organization_id, owner_id, asset_code,
                       direction, amount, balance_before, balance_after, business_type, business_no,
                       request_no, idempotency_key, created_at
                FROM acct_ledger_entry
                WHERE tenant_id = $1
                  AND organization_id = $2
                  AND owner_type = $3
                  AND owner_id = $4
                  AND ($5 IS NULL OR account_id = $6)
                  AND ($7 IS NULL OR asset_code = $8)
                  AND created_at < $9
                ORDER BY created_at DESC, id DESC
                LIMIT $10
                "#
            )))
            .bind(tenant_id)
            .bind(organization_id)
            .bind(query.owner_type.as_deref().unwrap_or(OWNER_TYPE_USER))
            .bind(owner_id)
            .bind(account_id)
            .bind(account_id)
            .bind(asset_code)
            .bind(asset_code)
            .bind(cursor)
            .bind(fetch_limit)
            .fetch_all(&self.pool)
            .await
        } else {
            sqlx::query(sqlx::AssertSqlSafe(format!(
                r#"
                SELECT id, uuid, account_id, tenant_id, organization_id, owner_id, asset_code,
                       direction, amount, balance_before, balance_after, business_type, business_no,
                       request_no, idempotency_key, created_at
                FROM acct_ledger_entry
                WHERE tenant_id = $1
                  AND organization_id = $2
                  AND owner_type = $3
                  AND owner_id = $4
                  AND ($5 IS NULL OR account_id = $6)
                  AND ($7 IS NULL OR asset_code = $8)
                ORDER BY created_at DESC, id DESC
                LIMIT $9 OFFSET $10
                "#
            )))
            .bind(tenant_id)
            .bind(organization_id)
            .bind(query.owner_type.as_deref().unwrap_or(OWNER_TYPE_USER))
            .bind(owner_id)
            .bind(account_id)
            .bind(account_id)
            .bind(asset_code)
            .bind(asset_code)
            .bind(fetch_limit)
            .bind(sql_offset)
            .fetch_all(&self.pool)
            .await
        }
        .map_err(|error| store_error("failed to list wallet transactions", error))?;

        let owner_type_value = query.owner_type.as_deref().unwrap_or(OWNER_TYPE_USER);
        let total_items = if let Some(cursor) = keyset_created_at {
            sqlx::query_scalar::<_, i64>(
                r#"
                SELECT COUNT(*)
                FROM acct_ledger_entry
                WHERE tenant_id = $1
                  AND organization_id = $2
                  AND owner_type = $3
                  AND owner_id = $4
                  AND ($5 IS NULL OR account_id = $5)
                  AND ($6 IS NULL OR asset_code = $6)
                  AND created_at < $7
                "#,
            )
            .bind(tenant_id)
            .bind(organization_id)
            .bind(owner_type_value)
            .bind(owner_id)
            .bind(account_id)
            .bind(asset_code)
            .bind(cursor)
            .fetch_one(&self.pool)
            .await
            .map_err(|error| store_error("failed to count wallet transactions", error))?
        } else {
            sqlx::query_scalar::<_, i64>(
                r#"
                SELECT COUNT(*)
                FROM acct_ledger_entry
                WHERE tenant_id = $1
                  AND organization_id = $2
                  AND owner_type = $3
                  AND owner_id = $4
                  AND ($5 IS NULL OR account_id = $5)
                  AND ($6 IS NULL OR asset_code = $6)
                "#,
            )
            .bind(tenant_id)
            .bind(organization_id)
            .bind(owner_type_value)
            .bind(owner_id)
            .bind(account_id)
            .bind(asset_code)
            .fetch_one(&self.pool)
            .await
            .map_err(|error| store_error("failed to count wallet transactions", error))?
        };
        let items: Result<Vec<_>, _> = rows.iter().map(map_wallet_transaction).collect();
        Ok(finalize_list_page(
            items?,
            paging.params.page_size,
            total_items,
        ))
    }

    pub async fn retrieve_wallet_transaction(
        &self,
        query: WalletTransactionDetailQuery,
    ) -> Result<Option<WalletTransactionItem>, CommerceServiceError> {
        let tenant_id = parse_subject_i64("tenant_id", &query.tenant_id)?;
        let organization_id = org_id_from_option(query.organization_id.as_deref())?;
        let owner_id = parse_subject_i64("owner_user_id", &query.owner_user_id)?;
        let ledger_key = query.transaction_id.trim();

        let row = sqlx::query(
            r#"
            SELECT id, uuid, account_id, tenant_id, organization_id, owner_id, asset_code,
                   direction, amount, balance_before, balance_after, business_type, business_no,
                   request_no, idempotency_key, created_at
            FROM acct_ledger_entry
            WHERE tenant_id = $1
              AND organization_id = $2
              AND owner_type = $3
              AND owner_id = $4
              AND (uuid = $5 OR CAST(id AS TEXT) = $6)
            LIMIT 1
            "#,
        )
        .bind(tenant_id)
        .bind(organization_id)
        .bind(query.owner_type.as_deref().unwrap_or(OWNER_TYPE_USER))
        .bind(owner_id)
        .bind(ledger_key)
        .bind(ledger_key)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| store_error("failed to retrieve wallet transaction", error))?;

        row.as_ref().map(map_wallet_transaction).transpose()
    }

    pub async fn retrieve_wallet_operation(
        &self,
        query: WalletOperationQuery,
    ) -> Result<Option<WalletOperation>, CommerceServiceError> {
        let tenant_id = parse_subject_i64("tenant_id", &query.tenant_id)?;
        let organization_id = org_id_from_option(query.organization_id.as_deref())?;
        let owner_id = parse_subject_i64("owner_user_id", &query.owner_user_id)?;

        let rows = sqlx::query(
            r#"
            SELECT id, uuid, account_id, tenant_id, organization_id, owner_id, asset_code,
                   direction, amount, balance_before, balance_after, business_type, business_no,
                   request_no, idempotency_key, created_at
            FROM acct_ledger_entry
            WHERE tenant_id = $1
              AND organization_id = $2
              AND owner_id = $3
              AND request_no = $4
            ORDER BY created_at DESC, id DESC
            "#,
        )
        .bind(tenant_id)
        .bind(organization_id)
        .bind(owner_id)
        .bind(&query.request_no)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| store_error("failed to retrieve wallet operation", error))?;

        if rows.is_empty() {
            return Ok(None);
        }

        let transactions = rows
            .iter()
            .map(map_wallet_transaction)
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Some(WalletOperation::new(&query.request_no, transactions)?))
    }

    pub async fn retrieve_wallet_account_for_asset(
        &self,
        query: WalletAccountListQuery,
        asset_type: CommerceAccountAssetType,
    ) -> Result<WalletAccountItem, CommerceServiceError> {
        let mut scoped = WalletAccountListQuery::new(
            &query.tenant_id,
            query.organization_id.as_deref(),
            &query.owner_user_id,
            Some(asset_type.clone()),
        )?;
        // Preserve the owner subject kind (PARTNER/ORG/...) so non-user
        // wallets resolve to their own account instead of falling back to USER.
        scoped.owner_type = query.owner_type.clone();
        if let Some(account) = self
            .list_wallet_accounts(scoped.clone())
            .await?
            .into_iter()
            .next()
        {
            return Ok(account);
        }
        // Accounts are provisioned lazily on first ledger write, so a fresh
        // owner has no row yet. Never fabricate a placeholder identity
        // (id=0 / zero uuid): create the real account so every read surface
        // (token bank, cash, points, summary, gateway balance) returns a
        // genuine entity identity.
        self.ensure_wallet_account_for_asset(scoped, &asset_type)
            .await
    }

    /// Idempotently provisions the standard owner accounts (cash, points,
    /// token bank) for an owner and returns them.
    ///
    /// Accounts are normally created lazily by write paths on first ledger
    /// entry; this is the explicit provisioning entry used after user
    /// registration so the owner's wallet (with zero initial balances)
    /// exists immediately. Existing accounts are returned untouched.
    pub async fn provision_owner_accounts(
        &self,
        tenant_id: &str,
        organization_id: Option<&str>,
        owner_user_id: &str,
        owner_type: Option<&str>,
    ) -> Result<Vec<WalletAccountItem>, CommerceServiceError> {
        let mut accounts = Vec::with_capacity(3);
        for asset_type in [
            CommerceAccountAssetType::Cash,
            CommerceAccountAssetType::Points,
            CommerceAccountAssetType::TokenBank,
        ] {
            let mut query = WalletAccountListQuery::new(
                tenant_id,
                organization_id,
                owner_user_id,
                Some(asset_type.clone()),
            )?;
            query.owner_type = owner_type.map(str::to_owned);
            accounts.push(
                self.ensure_wallet_account_for_asset(query, &asset_type)
                    .await?,
            );
        }
        Ok(accounts)
    }

    /// Idempotently creates the owner's account for `asset_type` when no row
    /// exists yet, then returns the stored account.
    ///
    /// Mirrors the lazy provisioning used by the ledger write paths; the
    /// `uk_acct_account_owner_asset` unique constraint makes concurrent first
    /// reads converge on a single row (insert, then re-read).
    async fn ensure_wallet_account_for_asset(
        &self,
        query: WalletAccountListQuery,
        asset_type: &CommerceAccountAssetType,
    ) -> Result<WalletAccountItem, CommerceServiceError> {
        let tenant_id = parse_subject_i64("tenant_id", &query.tenant_id)?;
        let organization_id = org_id_from_option(query.organization_id.as_deref())?;
        let owner_id = parse_subject_i64("owner_user_id", &query.owner_user_id)?;
        let account_id = next_entity_id()?;
        let account_uuid = next_entity_uuid();
        let currency_code = provision_currency_code(asset_type);
        let now = Utc::now().to_rfc3339();

        sqlx::query(
            r#"
            INSERT INTO acct_account
                (id, uuid, tenant_id, organization_id, owner_type, owner_id, asset_code, currency_code,
                 account_purpose, available_amount, frozen_amount, pending_amount, status, version,
                 created_at, updated_at)
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, '0', '0', '0', $10, 0, $11::timestamptz, $12::timestamptz)
            ON CONFLICT ON CONSTRAINT uk_acct_account_owner_asset DO NOTHING
            "#,
        )
        .bind(account_id)
        .bind(&account_uuid)
        .bind(tenant_id)
        .bind(organization_id)
        .bind(query.owner_type.as_deref().unwrap_or(OWNER_TYPE_USER))
        .bind(owner_id)
        .bind(asset_code_from_type(asset_type))
        .bind(currency_code)
        .bind(ACCOUNT_PURPOSE_GENERAL)
        .bind(ACCOUNT_STATUS_ACTIVE)
        .bind(&now)
        .bind(&now)
        .execute(&self.pool)
        .await
        .map_err(|error| store_error("failed to provision commerce account", error))?;

        let accounts = self.list_wallet_accounts(query).await?;
        accounts.into_iter().next().ok_or_else(|| {
            CommerceServiceError::storage("provisioned commerce account could not be loaded")
        })
    }

    pub async fn retrieve_points_account_snapshot(
        &self,
        query: WalletAccountListQuery,
    ) -> Result<PointsAccountSnapshot, CommerceServiceError> {
        let account = self
            .retrieve_wallet_account_for_asset(query.clone(), CommerceAccountAssetType::Points)
            .await?;
        let tenant_id = parse_subject_i64("tenant_id", &query.tenant_id)?;
        let organization_id = org_id_from_option(query.organization_id.as_deref())?;
        let account_id = parse_subject_i64("account_id", &account.id)?;

        let stats = sqlx::query(
            r#"
            SELECT
                COUNT(*) AS active_lot_count,
                COALESCE(SUM(CASE
                    WHEN expires_at IS NOT NULL
                         AND expires_at <= NOW() + INTERVAL '30 days'
                    THEN remaining_amount
                    ELSE 0
                END), 0) AS expiring_points
            FROM acct_points_lot
            WHERE tenant_id = $1
              AND organization_id = $4
              AND account_id = $2
              AND status = $3
            "#,
        )
        .bind(tenant_id)
        .bind(account_id)
        .bind(ACCOUNT_STATUS_ACTIVE)
        .bind(organization_id)
        .fetch_one(&self.pool)
        .await
        .map_err(|error| store_error("failed to load points lot stats", error))?;

        Ok(PointsAccountSnapshot {
            account,
            active_lot_count: integer_cell(&stats, "active_lot_count"),
            expiring_points: integer_cell(&stats, "expiring_points"),
        })
    }

    pub async fn list_points_lots(
        &self,
        query: PointsLotListQuery,
    ) -> Result<StoreListPage<PointsLotItem>, CommerceServiceError> {
        let tenant_id = parse_subject_i64("tenant_id", &query.tenant_id)?;
        let organization_id = org_id_from_option(query.organization_id.as_deref())?;
        let owner_id = parse_subject_i64("owner_user_id", &query.owner_user_id)?;
        let paging = resolve_list_sql_paging(query.page, query.page_size, None)?;

        let rows = sqlx::query(sqlx::AssertSqlSafe(format!(
            r#"
            SELECT lot.id, lot.uuid, lot.account_id, lot.granted_amount, lot.remaining_amount,
                   lot.source_type, lot.source_id, lot.expires_at, lot.status,
                   lot.created_at, lot.updated_at
            FROM acct_points_lot lot
            INNER JOIN acct_account account
                ON account.id = lot.account_id
               AND account.tenant_id = lot.tenant_id
            WHERE lot.tenant_id = $1
              AND lot.organization_id = $2
              AND account.organization_id = $2
              AND account.owner_type = $3
              AND account.owner_id = $4
              AND account.asset_code = $5
            ORDER BY lot.expires_at NULLS LAST, lot.created_at ASC
            LIMIT $6 OFFSET $7
            "#
        )))
        .bind(tenant_id)
        .bind(organization_id)
        .bind(
            query
                .owner_type
                .as_deref()
                .unwrap_or(OWNER_TYPE_USER),
        )
        .bind(owner_id)
        .bind(asset_code_from_type(&CommerceAccountAssetType::Points))
        .bind(paging.fetch_limit)
        .bind(paging.sql_offset)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| store_error("failed to list points lots", error))?;

        let total_items = sqlx::query_scalar::<_, i64>(
            r#"
            SELECT COUNT(*)
            FROM acct_points_lot lot
            INNER JOIN acct_account account
                ON account.id = lot.account_id
               AND account.tenant_id = lot.tenant_id
            WHERE lot.tenant_id = $1
              AND lot.organization_id = $2
              AND account.organization_id = $2
              AND account.owner_type = $3
              AND account.owner_id = $4
              AND account.asset_code = $5
            "#,
        )
        .bind(tenant_id)
        .bind(organization_id)
        .bind(query.owner_type.as_deref().unwrap_or(OWNER_TYPE_USER))
        .bind(owner_id)
        .bind(asset_code_from_type(&CommerceAccountAssetType::Points))
        .fetch_one(&self.pool)
        .await
        .map_err(|error| store_error("failed to count points lots", error))?;
        let items: Result<Vec<_>, _> = rows.iter().map(map_points_lot).collect();
        Ok(finalize_list_page(
            items?,
            paging.params.page_size,
            total_items,
        ))
    }

    pub async fn append_ledger_entry(
        &self,
        command: AppendLedgerEntryCommand,
        request_hash: CommerceRequestHash,
    ) -> Result<AppendLedgerEntryOutcome, CommerceServiceError> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|error| store_error("failed to begin ledger transaction", error))?;
        validate_fenced_append(&command)?;
        let tenant_id = parse_subject_i64("tenant_id", &command.tenant_id)?;
        let organization_id = org_id_from_option(command.organization_id.as_deref())?;
        let owner_id = parse_subject_i64("owner_user_id", &command.owner_user_id)?;
        let owner_type = command
            .owner_type
            .as_deref()
            .unwrap_or(OWNER_TYPE_USER)
            .to_owned();
        let fence = match (
            command.fencing_key.as_deref(),
            command.fence_resource_id.as_deref(),
        ) {
            (Some(key), Some(resource_id)) => Some(
                lock_fence_for_credit(
                    &mut tx,
                    tenant_id,
                    organization_id,
                    &owner_type,
                    owner_id,
                    resource_id,
                    key,
                    &command.idempotency_key,
                    request_hash.as_str(),
                )
                .await?,
            ),
            _ => None,
        };
        let outcome = Self::append_ledger_entry_in_tx(
            &mut tx,
            &command,
            &request_hash,
            tenant_id,
            organization_id,
            owner_id,
        )
        .await?;
        if let Some(fence) = fence {
            record_credit_on_fence(&mut tx, &fence, &command, &outcome, request_hash.as_str())
                .await?;
        }
        tx.commit()
            .await
            .map_err(|error| store_error("failed to commit ledger transaction", error))?;
        Ok(outcome)
    }

    /// Shared by ordinary appends, fenced credits and fence compensation. The
    /// caller owns the transaction and any fence row lock acquired before entry.
    async fn append_ledger_entry_in_tx(
        tx: &mut Transaction<'_, Postgres>,
        command: &AppendLedgerEntryCommand,
        request_hash: &CommerceRequestHash,
        tenant_id: i64,
        organization_id: i64,
        owner_id: i64,
    ) -> Result<AppendLedgerEntryOutcome, CommerceServiceError> {
        let now_dt = Utc::now();
        let now = now_dt.to_rfc3339();
        let lock_expires = idempotency_lock_expires_at_rfc3339(now_dt);
        if let Some(row) =
            load_idempotency_row(tx, tenant_id, organization_id, &command.idempotency_key).await?
        {
            match resolve_idempotency_from_row_fields(
                request_hash.as_str(),
                &string_cell(&row, "request_hash"),
                &string_cell(&row, "status"),
                &string_cell(&row, "locked_until"),
                now_dt,
            )? {
                IdempotencyRecordAction::Replay => {
                    let outcome = load_replayed_outcome(
                        tx,
                        tenant_id,
                        organization_id,
                        owner_id,
                        command.owner_type.as_deref().unwrap_or(OWNER_TYPE_USER),
                        &command,
                    )
                    .await?;
                    return Ok(outcome);
                }
                IdempotencyRecordAction::ReclaimLock => {
                    crate::postgres_hold::reclaim_idempotency_scoped_public(
                        tx,
                        tenant_id,
                        organization_id,
                        LEDGER_APPEND_SCOPE,
                        &command.idempotency_key,
                        request_hash.as_str(),
                        &now,
                    )
                    .await?;
                }
            }
        } else {
            insert_idempotency_lock(
                tx,
                tenant_id,
                organization_id,
                &command,
                request_hash.as_str(),
                &now,
                &lock_expires,
            )
            .await?;
        }

        let token_bank_lot_source = if command.asset_type == CommerceAccountAssetType::TokenBank {
            match command.direction {
                CommerceLedgerDirection::Credit => {
                    let source_type = command.token_bank_source_type.clone();
                    let source_id = command.token_bank_source_id.clone();
                    let posting_ref = command.token_bank_posting_ref.clone();
                    if source_type.is_some() != source_id.is_some()
                        || source_type.is_some() != posting_ref.is_some()
                    {
                        return Err(CommerceServiceError::validation(
                            "token_bank source_type, source_id and posting_ref must be provided together",
                        ));
                    }
                    if command.token_bank_cap_eligible && source_type.is_none() {
                        return Err(CommerceServiceError::validation(
                            "token_bank cap eligibility requires an explicit lot source",
                        ));
                    }
                    if let Some(posting_ref) = posting_ref.as_deref() {
                        let existing: Option<i64> = sqlx::query_scalar(
                            "SELECT id FROM acct_token_bank_lot_posting WHERE tenant_id = $1 AND organization_id = $2 AND posting_ref = $3 LIMIT 1",
                        )
                        .bind(tenant_id)
                        .bind(organization_id)
                        .bind(posting_ref)
                        .fetch_optional(&mut **tx)
                        .await
                        .map_err(|error| {
                            store_error("failed to check token bank lot posting reference", error)
                        })?;
                        if existing.is_some() {
                            return Err(CommerceServiceError::conflict(
                                "token bank lot posting_ref has already been applied",
                            ));
                        }
                    }
                    Some((
                        source_type.unwrap_or_else(|| command.business_type.clone()),
                        source_id.unwrap_or_else(|| command.idempotency_key.clone()),
                        posting_ref.unwrap_or_else(|| command.idempotency_key.clone()),
                    ))
                }
                CommerceLedgerDirection::Debit => {
                    if command.token_bank_source_type.is_some()
                        || command.token_bank_source_id.is_some()
                        || command.token_bank_posting_ref.is_some()
                        || command.token_bank_cap_eligible
                    {
                        return Err(CommerceServiceError::validation(
                            "token_bank lot source is only valid for Token Bank credit",
                        ));
                    }
                    None
                }
            }
        } else {
            if command.token_bank_source_type.is_some()
                || command.token_bank_source_id.is_some()
                || command.token_bank_posting_ref.is_some()
                || command.token_bank_cap_eligible
            {
                return Err(CommerceServiceError::validation(
                    "token_bank lot source is only valid for Token Bank credit",
                ));
            }
            None
        };

        let mut account = load_or_create_account_for_append(
            tx,
            &command,
            tenant_id,
            organization_id,
            owner_id,
            &now,
        )
        .await?;
        let current_balance = parse_amount_minor(&account.available_amount)?;
        let amount = parse_amount_minor(command.amount.as_str())?;
        require_positive_amount(amount, "amount")?;
        let next_balance = match command.direction {
            CommerceLedgerDirection::Credit => checked_add(current_balance, amount)?,
            CommerceLedgerDirection::Debit => {
                if current_balance < amount {
                    return Err(CommerceServiceError::invalid_state(
                        "insufficient account balance",
                    ));
                }
                current_balance
                    .checked_sub(amount)
                    .ok_or_else(|| CommerceServiceError::storage("balance subtraction overflow"))?
            }
        };
        let balance_before = format_amount_minor(current_balance);
        let balance_after = format_amount_minor(next_balance);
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
        .bind(account.tenant_id)
        .bind(account.organization_id)
        .execute(&mut **tx)
        .await
        .map_err(|error| store_error("failed to update commerce account balance", error))?;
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
        .bind(&command.business_type)
        .bind(&command.transaction_no)
        .bind(&command.request_no)
        .bind(&command.idempotency_key)
        .bind(ACCOUNT_STATUS_ACTIVE)
        .bind(&trace_id)
        .bind(&now)
        .bind(organization_id)
        .execute(&mut **tx)
        .await
        .map_err(|error| store_error("failed to insert journal", error))?;

        let entry_type = match command.direction {
            CommerceLedgerDirection::Credit => "CREDIT",
            CommerceLedgerDirection::Debit => "DEBIT",
        };

        let reversed_ledger_id = command
            .reversed_ledger_id
            .as_deref()
            .map(|value| parse_subject_i64("reversed_ledger_id", value))
            .transpose()?;

        sqlx::query(
            r#"
            INSERT INTO acct_ledger_entry
                (id, uuid, tenant_id, organization_id, account_id, journal_id, owner_type, owner_id,
                 asset_code, currency_code, ledger_type, entry_type, direction, amount,
                 balance_before, balance_after, business_type, business_no, request_no,
                 idempotency_key, reversed_ledger_id, trace_id, created_at)
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, 'AVAILABLE', $11, $12, $13::bigint, $14::bigint, $15::bigint, $16, $17, $18, $19, $20, $21, $22::timestamptz)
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
        .bind(asset_code_from_type(&account.asset_type))
        .bind(&account.currency_code)
        .bind(entry_type)
        // `acct_ledger_entry.direction` is constrained to uppercase labels.
        .bind(entry_type)
        .bind(command.amount.as_str())
        .bind(&balance_before)
        .bind(&balance_after)
        .bind(&command.business_type)
        .bind(&command.transaction_no)
        .bind(&command.request_no)
        .bind(&command.idempotency_key)
        .bind(reversed_ledger_id)
        .bind(&trace_id)
        .bind(&now)
        .execute(&mut **tx)
        .await
        .map_err(|error| store_error("failed to append ledger entry", error))?;

        sqlx::query(
            r#"
            INSERT INTO acct_journal_line
                (id, journal_id, account_id, direction, amount, ledger_id, created_at,
                 tenant_id, organization_id)
            VALUES ($1, $2, $3, $4, $5::bigint, $6, $7::timestamptz, $8, $9)
            "#,
        )
        .bind(next_entity_id()?)
        .bind(journal_id)
        .bind(account.id)
        .bind(entry_type)
        .bind(command.amount.as_str())
        .bind(ledger_id)
        .bind(&now)
        .bind(tenant_id)
        .bind(organization_id)
        .execute(&mut **tx)
        .await
        .map_err(|error| store_error("failed to insert journal line", error))?;

        if command.asset_type == CommerceAccountAssetType::TokenBank {
            let lot_amount = i64::try_from(amount).map_err(|_| {
                CommerceServiceError::validation("token bank amount exceeds supported lot range")
            })?;
            match command.direction {
                CommerceLedgerDirection::Credit => {
                    let (source_type, source_id, posting_ref) =
                        token_bank_lot_source.as_ref().ok_or_else(|| {
                            CommerceServiceError::storage(
                                "token bank credit lost its lot source identity",
                            )
                        })?;
                    credit_token_bank_lot(
                        tx,
                        TokenBankLotCreditInput {
                            tenant_id,
                            organization_id,
                            account_id: account.id,
                            owner_type: &account.owner_type,
                            owner_id: account.owner_id,
                            amount: lot_amount,
                            source_type,
                            source_id,
                            posting_ref,
                            expires_at: command.expires_at.as_deref(),
                            cap_eligible: command.token_bank_cap_eligible,
                            ledger_id,
                            ledger_uuid: &ledger_uuid,
                            now: &now,
                        },
                    )
                    .await?;
                }
                CommerceLedgerDirection::Debit => {
                    consume_token_bank_lots_for_ledger(
                        tx,
                        tenant_id,
                        account.id,
                        lot_amount,
                        ledger_id,
                        &ledger_uuid,
                        &now,
                    )
                    .await?;
                }
            }
        }

        if command.asset_type == CommerceAccountAssetType::Points {
            let lot_amount = i64::try_from(amount).map_err(|_| {
                CommerceServiceError::validation("points amount exceeds supported lot range")
            })?;
            apply_points_lot_movement(
                tx,
                PointsLotMovementInput {
                    account_id: account.id,
                    amount: lot_amount,
                    direction: command.direction.clone(),
                    expires_at: command.expires_at.as_deref(),
                    ledger_id,
                    now: &now,
                    organization_id,
                    source_type: &command.business_type,
                    tenant_id,
                },
            )
            .await?;
        }

        billing_projection::insert_billing_history_for_ledger_append_postgres(
            &mut **tx,
            tenant_id,
            organization_id,
            &account.owner_type,
            owner_id,
            ledger_id,
            &command,
            &now,
        )
        .await?;

        insert_ledger_appended_outbox(
            tx,
            LedgerAppendedOutboxInput {
                account_id: account.id,
                account_uuid: &account.uuid,
                command: &command,
                journal_uuid: &journal_uuid,
                ledger_uuid: &ledger_uuid,
                now: &now,
                organization_id,
                tenant_id,
            },
        )
        .await?;

        let account_item = account.to_wallet_item()?;
        let ledger_entry = WalletTransactionItem::new(
            &format_i64(ledger_id),
            &ledger_uuid,
            &format_i64(account.id),
            &command.tenant_id,
            optional_org_string(organization_id).as_deref(),
            &command.owner_user_id,
            command.asset_type.clone(),
            command.direction.clone(),
            command.amount.as_str(),
            &balance_before,
            &balance_after,
            &command.business_type,
            &command.transaction_no,
            &command.request_no,
            &command.idempotency_key,
            &now,
        )?;

        complete_idempotency(
            tx,
            tenant_id,
            organization_id,
            &command.idempotency_key,
            ledger_id,
            &ledger_entry,
            &now,
        )
        .await?;

        Ok(AppendLedgerEntryOutcome::executed(
            account_item,
            ledger_entry,
        ))
    }

    pub async fn compensate_ledger_fence(
        &self,
        command: CompensateLedgerFenceCommand,
        request_hash: CommerceRequestHash,
    ) -> Result<CompensateLedgerFenceOutcome, CommerceServiceError> {
        let mut tx = self.pool.begin().await.map_err(|error| {
            store_error("failed to begin fence compensation transaction", error)
        })?;
        let tenant_id = parse_subject_i64("tenant_id", &command.tenant_id)?;
        let organization_id = org_id_from_option(Some(&command.organization_id))?;
        let owner_id = parse_subject_i64("owner_user_id", &command.owner_user_id)?;
        let mut fence = lock_or_create_fence(
            &mut tx,
            tenant_id,
            organization_id,
            OWNER_TYPE_USER,
            owner_id,
            &command.resource_id,
            &command.fencing_key,
            &command.compensates_idempotency_key,
        )
        .await?;

        if let Some(event) =
            load_fence_event_by_idempotency(
                &mut tx,
                tenant_id,
                organization_id,
                &command.idempotency_key,
            )
            .await?
        {
            if event.fence_id != fence.id || event.request_hash != request_hash.as_str() {
                return Err(CommerceServiceError::conflict(
                    "fence compensation idempotency conflict",
                ));
            }
            tx.commit()
                .await
                .map_err(|error| store_error("failed to commit fence replay", error))?;
            return Ok(CompensateLedgerFenceOutcome {
                accepted: true,
                replayed: true,
                credit_applied: event.credit_applied,
                compensation_ledger_entry_id: event.ledger_id.map(format_i64),
            });
        }

        if !fence_compensation_matches(&fence, &command)? {
            return Err(CommerceServiceError::conflict(
                "ledger fulfillment fence generation conflict",
            ));
        }
        if fence.status != "active" {
            let outcome = CompensateLedgerFenceOutcome {
                accepted: true,
                replayed: true,
                credit_applied: fence.credit_ledger_id.is_some()
                    && fence.compensation_ledger_id.is_some(),
                compensation_ledger_entry_id: fence.compensation_ledger_id.map(format_i64),
            };
            if fence.status == "compensated" && command.superseded_by_fencing_key.is_some() {
                supersede_compensated_fence(&mut tx, &mut fence, &command, request_hash.as_str())
                    .await?;
                tx.commit()
                    .await
                    .map_err(|error| store_error("failed to commit fence supersede", error))?;
                return Ok(outcome);
            }
            tx.commit()
                .await
                .map_err(|error| store_error("failed to commit fence replay", error))?;
            return Ok(outcome);
        }

        let credit = load_credit_for_compensation(
            &mut tx,
            tenant_id,
            organization_id,
            owner_id,
            &command.compensates_idempotency_key,
        )
        .await?;
        if let Some(credit) = credit.as_ref() {
            if fence
                .credit_ledger_id
                .is_some_and(|id| id != credit.ledger_id)
                || fence.credit_request_no.as_deref() != Some(credit.request_no.as_str())
                || fence.credit_transaction_no.as_deref() != Some(credit.business_no.as_str())
            {
                return Err(CommerceServiceError::conflict(
                    "fence credit identity conflict",
                ));
            }
        }
        let (credit_applied, compensation_ledger_entry_id) = if let Some(credit) = credit {
            let debit = compensation_append_command(&fence, &credit, &command)?;
            let outcome = PostgresCommerceAccountStore::append_ledger_entry_in_tx(
                &mut tx,
                &debit,
                &request_hash,
                tenant_id,
                organization_id,
                owner_id,
            )
            .await?;
            (true, Some(outcome.ledger_entry.id))
        } else {
            (false, None)
        };
        let status = if command.superseded_by_fencing_key.is_some() {
            "superseded"
        } else {
            "compensated"
        };
        let ledger_id = compensation_ledger_entry_id
            .as_deref()
            .map(|value| parse_subject_i64("compensation_ledger_entry_id", value))
            .transpose()?;
        let update = sqlx::query(
            "UPDATE acct_ledger_fulfillment_fence SET status = $1, version = version + 1,
                compensates_idempotency_key = $2, compensation_ledger_id = $3,
                compensation_idempotency_key = $4, superseded_by_fencing_key = $5,
                updated_at = now() WHERE id = $6 AND version = $7",
        )
        .bind(status)
        .bind(&command.compensates_idempotency_key)
        .bind(ledger_id)
        .bind(&command.idempotency_key)
        .bind(command.superseded_by_fencing_key.as_deref())
        .bind(fence.id)
        .bind(fence.version)
        .execute(&mut *tx)
        .await
        .map_err(|error| store_error("failed to close ledger fulfillment fence", error))?;
        require_fence_cas(update.rows_affected())?;
        insert_fence_event(
            &mut tx,
            &fence,
            status,
            &command.fencing_key,
            &command.request_no,
            &command.idempotency_key,
            request_hash.as_str(),
            ledger_id,
            Some(&command.compensates_idempotency_key),
            command.superseded_by_fencing_key.as_deref(),
            credit_applied,
            fence.version + 1,
        )
        .await?;
        tx.commit()
            .await
            .map_err(|error| store_error("failed to commit fence compensation", error))?;
        Ok(CompensateLedgerFenceOutcome {
            accepted: true,
            replayed: false,
            credit_applied,
            compensation_ledger_entry_id,
        })
    }

    pub async fn dispatch_outbox_batch(
        &self,
        batch_size: Option<i64>,
    ) -> Result<OutboxDispatchOutcome, CommerceServiceError> {
        crate::store::outbox_relay::dispatch_pending_outbox_postgres(&self.pool, batch_size).await
    }

    pub async fn pending_outbox_lag(&self) -> Result<i64, CommerceServiceError> {
        crate::store::outbox_relay::count_pending_outbox_postgres(&self.pool).await
    }
}

impl StoredAccount {
    pub(crate) fn to_wallet_item(&self) -> Result<WalletAccountItem, CommerceServiceError> {
        WalletAccountItem::new(
            &format_i64(self.id),
            &self.uuid,
            &format_i64(self.tenant_id),
            optional_org_string(self.organization_id).as_deref(),
            &format_i64(self.owner_id),
            self.asset_type.clone(),
            Some(self.currency_code.as_str()).filter(|value| !value.is_empty()),
            &self.available_amount,
            &self.frozen_amount,
            &self.pending_amount,
            account_status_label(self.status),
            self.version,
        )
    }
}

struct LedgerAppendedOutboxInput<'a> {
    account_id: i64,
    account_uuid: &'a str,
    command: &'a AppendLedgerEntryCommand,
    journal_uuid: &'a str,
    ledger_uuid: &'a str,
    now: &'a str,
    organization_id: i64,
    tenant_id: i64,
}

async fn insert_ledger_appended_outbox(
    tx: &mut Transaction<'_, Postgres>,
    input: LedgerAppendedOutboxInput<'_>,
) -> Result<(), CommerceServiceError> {
    let (event_key, payload, payload_hash) = build_ledger_appended_outbox(
        input.journal_uuid,
        input.ledger_uuid,
        input.account_uuid,
        input.organization_id,
        input.command,
    )?;
    insert_outbox_event_postgres(
        &mut **tx,
        OutboxEventInsert {
            aggregate_id: input.account_id,
            event_key: &event_key,
            event_type: crate::store::outbox::OUTBOX_EVENT_TYPE_LEDGER_APPENDED,
            now: input.now,
            organization_id: input.organization_id,
            payload: &payload,
            payload_hash: &payload_hash,
            tenant_id: input.tenant_id,
        },
    )
    .await
}

async fn load_idempotency_row(
    tx: &mut Transaction<'_, Postgres>,
    tenant_id: i64,
    organization_id: i64,
    idempotency_key: &str,
) -> Result<Option<sqlx::postgres::PgRow>, CommerceServiceError> {
    sqlx::query(
        r#"
        SELECT request_hash, status, CAST(locked_until AS TEXT) AS locked_until
        FROM acct_idempotency_record
        WHERE tenant_id = $1 AND organization_id = $4 AND scope = $2 AND idempotency_key = $3
        LIMIT 1
        "#,
    )
    .bind(tenant_id)
    .bind(LEDGER_APPEND_SCOPE)
    .bind(idempotency_key)
    .bind(organization_id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(|error| store_error("failed to load idempotency record", error))
}

async fn insert_idempotency_lock(
    tx: &mut Transaction<'_, Postgres>,
    tenant_id: i64,
    organization_id: i64,
    command: &AppendLedgerEntryCommand,
    request_hash: &str,
    now: &str,
    lock_expires: &str,
) -> Result<(), CommerceServiceError> {
    sqlx::query(
        r#"
        INSERT INTO acct_idempotency_record
            (id, uuid, tenant_id, scope, idempotency_key, request_hash, target_type, status,
             locked_until, expire_at, created_at, updated_at, organization_id)
        VALUES ($1, $2, $3, $4, $5, $6, 'ledger', 'LOCKED', $7::timestamptz, $8::timestamptz, $9::timestamptz, $10::timestamptz, $11)
        "#,
    )
    .bind(next_entity_id()?)
    .bind(next_entity_uuid())
    .bind(tenant_id)
    .bind(LEDGER_APPEND_SCOPE)
    .bind(&command.idempotency_key)
    .bind(request_hash)
    .bind(lock_expires)
    .bind(lock_expires)
    .bind(now)
    .bind(now)
    .bind(organization_id)
    .execute(&mut **tx)
    .await
    .map_err(|error| map_idempotency_insert_error("failed to insert idempotency lock", error))?;
    Ok(())
}

async fn complete_idempotency(
    tx: &mut Transaction<'_, Postgres>,
    tenant_id: i64,
    organization_id: i64,
    idempotency_key: &str,
    ledger_id: i64,
    ledger_entry: &WalletTransactionItem,
    now: &str,
) -> Result<(), CommerceServiceError> {
    let response_json = serde_json::json!({
        "accountUuid": ledger_entry.account_id,
        "ledgerEntryUuid": ledger_entry.uuid,
        "requestNo": ledger_entry.request_no,
        "businessNo": ledger_entry.transaction_no,
    })
    .to_string();

    sqlx::query(
        r#"
        UPDATE acct_idempotency_record
        SET status = 'COMPLETED',
            target_id = $1,
            response_snapshot = $2::jsonb,
            locked_until = NULL,
            updated_at = $3::timestamptz
        WHERE tenant_id = $4 AND organization_id = $7 AND scope = $5 AND idempotency_key = $6
        "#,
    )
    .bind(ledger_id)
    .bind(response_json)
    .bind(now)
    .bind(tenant_id)
    .bind(LEDGER_APPEND_SCOPE)
    .bind(idempotency_key)
    .bind(organization_id)
    .execute(&mut **tx)
    .await
    .map_err(|error| store_error("failed to complete idempotency record", error))?;
    Ok(())
}

async fn load_or_create_account_for_append(
    tx: &mut Transaction<'_, Postgres>,
    command: &AppendLedgerEntryCommand,
    tenant_id: i64,
    organization_id: i64,
    owner_id: i64,
    now: &str,
) -> Result<StoredAccount, CommerceServiceError> {
    if let Some(account_id) = parse_optional_account_id(&command.account_id)? {
        let account = load_account_by_id(tx, tenant_id, organization_id, owner_id, account_id)
            .await?
            .ok_or_else(|| {
                CommerceServiceError::not_found("account was not found for the resolved owner scope")
            })?;
        let expected_owner_type = command.owner_type.as_deref().unwrap_or(OWNER_TYPE_USER);
        let expected_asset_code = asset_code_from_type(&command.asset_type);
        let expected_currency_code = currency_code_for_command(command);
        if account.owner_type != expected_owner_type
            || asset_code_from_type(&account.asset_type) != expected_asset_code
            || account.currency_code != expected_currency_code
        {
            return Err(CommerceServiceError::conflict(
                "account_id does not match the resolved owner, asset, or currency",
            ));
        }
        return Ok(account);
    }

    if let Some(account) =
        load_account_by_owner_asset(tx, command, tenant_id, organization_id, owner_id).await?
    {
        return Ok(account);
    }

    if matches!(command.direction, CommerceLedgerDirection::Debit) {
        return Err(CommerceServiceError::invalid_state(
            "insufficient account balance",
        ));
    }

    let account_id = next_entity_id()?;
    let account_uuid = next_entity_uuid();
    let currency_code = currency_code_for_command(command);

    sqlx::query(
        r#"
        INSERT INTO acct_account
            (id, uuid, tenant_id, organization_id, owner_type, owner_id, asset_code, currency_code,
             account_purpose, available_amount, frozen_amount, pending_amount, status, version,
             created_at, updated_at)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, '0', '0', '0', $10, 0, $11::timestamptz, $12::timestamptz)
        ON CONFLICT ON CONSTRAINT uk_acct_account_owner_asset DO NOTHING
        "#,
    )
    .bind(account_id)
    .bind(&account_uuid)
    .bind(tenant_id)
    .bind(organization_id)
    .bind(command.owner_type.as_deref().unwrap_or(OWNER_TYPE_USER))
    .bind(owner_id)
    .bind(asset_code_from_type(&command.asset_type))
    .bind(&currency_code)
    .bind(command.account_purpose.as_deref().unwrap_or(ACCOUNT_PURPOSE_GENERAL))
    .bind(ACCOUNT_STATUS_ACTIVE)
    .bind(now)
    .bind(now)
    .execute(&mut **tx)
    .await
    .map_err(|error| store_error("failed to create commerce account", error))?;

    // A concurrent first append may have created the account between the load
    // and this insert; the ON CONFLICT DO NOTHING insert waits for that
    // transaction, so the winner's row is visible here. Reuse it instead of
    // failing (mirrors the legacy recharge unique-key conflict guard).
    if let Some(account) =
        load_account_by_owner_asset(tx, command, tenant_id, organization_id, owner_id).await?
    {
        return Ok(account);
    }
    Err(CommerceServiceError::storage(
        "created commerce account could not be loaded",
    ))
}

fn parse_optional_account_id(value: &str) -> Result<Option<i64>, CommerceServiceError> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    parse_subject_i64("account_id", trimmed).map(Some)
}

async fn load_account_by_id(
    tx: &mut Transaction<'_, Postgres>,
    tenant_id: i64,
    organization_id: i64,
    owner_id: i64,
    account_id: i64,
) -> Result<Option<StoredAccount>, CommerceServiceError> {
    let row = sqlx::query(
        r#"
        SELECT id, uuid, tenant_id, organization_id, owner_type, owner_id, asset_code, currency_code,
               available_amount, frozen_amount, pending_amount, status, version
        FROM acct_account
        WHERE id = $1 AND tenant_id = $2 AND organization_id = $3 AND owner_id = $4
        LIMIT 1
        FOR UPDATE
        "#,
    )
    .bind(account_id)
    .bind(tenant_id)
    .bind(organization_id)
    .bind(owner_id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(|error| store_error("failed to load commerce account by id", error))?;

    row.as_ref().map(map_stored_account).transpose()
}

async fn load_account_by_owner_asset(
    tx: &mut Transaction<'_, Postgres>,
    command: &AppendLedgerEntryCommand,
    tenant_id: i64,
    organization_id: i64,
    owner_id: i64,
) -> Result<Option<StoredAccount>, CommerceServiceError> {
    let currency_code = currency_code_for_command(command);
    let row = sqlx::query(
        r#"
        SELECT id, uuid, tenant_id, organization_id, owner_type, owner_id, asset_code, currency_code,
               available_amount, frozen_amount, pending_amount, status, version
        FROM acct_account
        WHERE tenant_id = $1
          AND organization_id = $2
          AND owner_type = $3
          AND owner_id = $4
          AND asset_code = $5
          AND currency_code = $6
          AND account_purpose = $7
        ORDER BY updated_at DESC, id DESC
        LIMIT 1
        FOR UPDATE
        "#,
    )
    .bind(tenant_id)
    .bind(organization_id)
    .bind(command.owner_type.as_deref().unwrap_or(OWNER_TYPE_USER))
    .bind(owner_id)
    .bind(asset_code_from_type(&command.asset_type))
    .bind(currency_code)
    .bind(command.account_purpose.as_deref().unwrap_or(ACCOUNT_PURPOSE_GENERAL))
    .fetch_optional(&mut **tx)
    .await
    .map_err(|error| store_error("failed to load commerce account by owner asset", error))?;

    row.as_ref().map(map_stored_account).transpose()
}

async fn load_replayed_outcome(
    tx: &mut Transaction<'_, Postgres>,
    tenant_id: i64,
    organization_id: i64,
    owner_id: i64,
    owner_type: &str,
    command: &AppendLedgerEntryCommand,
) -> Result<AppendLedgerEntryOutcome, CommerceServiceError> {
    let row = sqlx::query(
        r#"
        SELECT id, uuid, account_id, tenant_id, organization_id, owner_id, asset_code,
               direction, amount, balance_before, balance_after, business_type, business_no,
               request_no, idempotency_key, created_at
        FROM acct_ledger_entry
        WHERE tenant_id = $1
          AND organization_id = $2
          AND owner_type = $3
          AND owner_id = $4
          AND idempotency_key = $5
        ORDER BY created_at DESC, id DESC
        LIMIT 1
        "#,
    )
    .bind(tenant_id)
    .bind(organization_id)
    .bind(owner_type)
    .bind(owner_id)
    .bind(&command.idempotency_key)
    .fetch_optional(&mut **tx)
    .await
    .map_err(|error| store_error("failed to load replayed ledger entry", error))?
    .ok_or_else(|| CommerceServiceError::invalid_state("idempotency record has no ledger entry"))?;

    let ledger_entry = map_wallet_transaction(&row)?;
    let account_id = parse_subject_i64("account_id", &ledger_entry.account_id)?;
    let account =
        load_account_item_for_replay(tx, tenant_id, organization_id, owner_id, account_id).await?;
    Ok(AppendLedgerEntryOutcome::replayed(account, ledger_entry))
}

async fn load_account_item_for_replay(
    tx: &mut Transaction<'_, Postgres>,
    tenant_id: i64,
    organization_id: i64,
    owner_id: i64,
    account_id: i64,
) -> Result<WalletAccountItem, CommerceServiceError> {
    let row = sqlx::query(
        r#"
        SELECT id, uuid, tenant_id, organization_id, owner_type, owner_id, asset_code, currency_code,
               available_amount, frozen_amount, pending_amount, status, version
        FROM acct_account
        WHERE id = $1
          AND tenant_id = $2
          AND organization_id = $3
          AND owner_id = $4
        LIMIT 1
        "#,
    )
    .bind(account_id)
    .bind(tenant_id)
    .bind(organization_id)
    .bind(owner_id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(|error| store_error("failed to load replayed account", error))?
    .ok_or_else(|| CommerceServiceError::invalid_state("ledger account is missing"))?;

    map_wallet_account(&row)
}

pub(crate) fn map_stored_account(
    row: &sqlx::postgres::PgRow,
) -> Result<StoredAccount, CommerceServiceError> {
    Ok(StoredAccount {
        id: integer_cell(row, "id"),
        uuid: string_cell(row, "uuid"),
        tenant_id: integer_cell(row, "tenant_id"),
        organization_id: integer_cell(row, "organization_id"),
        owner_type: string_cell(row, "owner_type"),
        owner_id: integer_cell(row, "owner_id"),
        asset_type: asset_type_from_code(&string_cell(row, "asset_code"))?,
        currency_code: string_cell(row, "currency_code"),
        available_amount: format_i64(integer_cell(row, "available_amount")),
        frozen_amount: format_i64(integer_cell(row, "frozen_amount")),
        pending_amount: format_i64(integer_cell(row, "pending_amount")),
        status: integer_cell(row, "status") as i32,
        version: integer_cell(row, "version"),
    })
}

fn map_wallet_account(
    row: &sqlx::postgres::PgRow,
) -> Result<WalletAccountItem, CommerceServiceError> {
    map_stored_account(row)?.to_wallet_item()
}

fn map_wallet_transaction(
    row: &sqlx::postgres::PgRow,
) -> Result<WalletTransactionItem, CommerceServiceError> {
    WalletTransactionItem::new(
        &format_i64(integer_cell(row, "id")),
        &string_cell(row, "uuid"),
        &format_i64(integer_cell(row, "account_id")),
        &format_i64(integer_cell(row, "tenant_id")),
        optional_org_string(integer_cell(row, "organization_id")).as_deref(),
        &format_i64(integer_cell(row, "owner_id")),
        asset_type_from_code(&string_cell(row, "asset_code"))?,
        parse_direction(&string_cell(row, "direction"))?,
        &format_i64(integer_cell(row, "amount")),
        &format_i64(integer_cell(row, "balance_before")),
        &format_i64(integer_cell(row, "balance_after")),
        &string_cell(row, "business_type"),
        &string_cell(row, "business_no"),
        &string_cell(row, "request_no"),
        &string_cell(row, "idempotency_key"),
        &timestamp_cell(row, "created_at"),
    )
}

fn map_points_lot(row: &sqlx::postgres::PgRow) -> Result<PointsLotItem, CommerceServiceError> {
    let expires_at =
        optional_timestamp_cell(row, "expires_at").filter(|value| !value.trim().is_empty());
    Ok(PointsLotItem {
        id: format_i64(integer_cell(row, "id")),
        uuid: string_cell(row, "uuid"),
        account_id: format_i64(integer_cell(row, "account_id")),
        granted_points: integer_cell(row, "granted_amount"),
        remaining_points: integer_cell(row, "remaining_amount"),
        source_type: string_cell(row, "source_type"),
        source_id: format_i64(integer_cell(row, "source_id")),
        expires_at,
        status: points_lot_status_label(integer_cell(row, "status") as i32).to_string(),
        created_at: timestamp_cell(row, "created_at"),
        updated_at: timestamp_cell(row, "updated_at"),
    })
}

fn parse_direction(value: &str) -> Result<CommerceLedgerDirection, CommerceServiceError> {
    match value.trim().to_ascii_lowercase().as_str() {
        "credit" => Ok(CommerceLedgerDirection::Credit),
        "debit" => Ok(CommerceLedgerDirection::Debit),
        _ => Err(CommerceServiceError::validation(
            "ledger direction is invalid",
        )),
    }
}

pub(crate) fn string_cell(row: &sqlx::postgres::PgRow, name: &str) -> String {
    row.try_get::<String, _>(name).unwrap_or_default()
}

/// Reads a logical `instant` column as canonical RFC3339 text. The physical
/// column is `TIMESTAMPTZ` (DATABASE_SPEC §8.1), so the value is decoded as
/// `DateTime<Utc>` and formatted; TEXT-stored legacy columns are read as-is.
fn timestamp_cell(row: &sqlx::postgres::PgRow, column: &str) -> String {
    optional_timestamp_cell(row, column).unwrap_or_default()
}

fn optional_timestamp_cell(row: &sqlx::postgres::PgRow, column: &str) -> Option<String> {
    if let Ok(Some(value)) = row.try_get::<Option<String>, _>(column) {
        return Some(value);
    }
    row.try_get::<Option<DateTime<Utc>>, _>(column)
        .ok()
        .flatten()
        .map(|value| value.to_rfc3339())
}

pub(crate) fn integer_cell(row: &sqlx::postgres::PgRow, name: &str) -> i64 {
    row.try_get::<i64, _>(name).unwrap_or_default()
}

pub(crate) fn parse_amount_minor(value: &str) -> Result<i128, CommerceServiceError> {
    let amount = CommerceMoney::new(value).map_err(CommerceServiceError::validation)?;
    amount
        .as_str()
        .parse::<i128>()
        .map_err(|_| CommerceServiceError::validation("amount is invalid"))
}

pub(crate) fn format_amount_minor(value: i128) -> String {
    if value == 0 {
        return "0".to_string();
    }
    value.to_string()
}

fn checked_add(left: i128, right: i128) -> Result<i128, CommerceServiceError> {
    left.checked_add(right)
        .ok_or_else(|| CommerceServiceError::storage("amount addition overflow"))
}

pub(crate) struct PointsLotMovementInput<'a> {
    pub account_id: i64,
    pub amount: i64,
    pub direction: CommerceLedgerDirection,
    pub expires_at: Option<&'a str>,
    pub ledger_id: i64,
    pub now: &'a str,
    pub organization_id: i64,
    pub source_type: &'a str,
    pub tenant_id: i64,
}

pub(crate) async fn apply_points_lot_movement(
    tx: &mut Transaction<'_, Postgres>,
    input: PointsLotMovementInput<'_>,
) -> Result<(), CommerceServiceError> {
    let PointsLotMovementInput {
        account_id,
        amount,
        direction,
        expires_at,
        ledger_id,
        now,
        organization_id,
        source_type,
        tenant_id,
    } = input;
    match direction {
        CommerceLedgerDirection::Credit => {
            let lot_id = next_entity_id()?;
            let lot_uuid = next_entity_uuid();
            sqlx::query(
                r#"
                INSERT INTO acct_points_lot
                    (id, uuid, tenant_id, account_id, granted_amount, remaining_amount,
                     source_type, source_id, expires_at, status, created_at, updated_at,
                     organization_id)
                VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9::timestamptz, $10, $11::timestamptz, $12::timestamptz, $13)
                "#,
            )
            .bind(lot_id)
            .bind(&lot_uuid)
            .bind(tenant_id)
            .bind(account_id)
            .bind(amount)
            .bind(amount)
            .bind(source_type)
            .bind(ledger_id)
            .bind(expires_at)
            .bind(ACCOUNT_STATUS_ACTIVE)
            .bind(now)
            .bind(now)
            .bind(organization_id)
            .execute(&mut **tx)
            .await
            .map_err(|error| store_error("failed to insert points lot", error))?;
        }
        CommerceLedgerDirection::Debit => {
            let mut remaining = amount;
            let mut last_lot_id: Option<i64> = None;

            loop {
                if remaining <= 0 {
                    break;
                }

                let rows = if let Some(last_id) = last_lot_id {
                    sqlx::query(
                        r#"
                        SELECT id, remaining_amount
                        FROM acct_points_lot
                        WHERE tenant_id = $1
                          AND organization_id = $7
                          AND account_id = $2
                          AND status = $3
                          AND remaining_amount > 0
                          AND (expires_at IS NULL OR expires_at > $4::timestamptz)
                          AND id > $5
                        ORDER BY expires_at NULLS LAST, created_at ASC, id ASC
                        LIMIT $6
                        "#,
                    )
                    .bind(tenant_id)
                    .bind(account_id)
                    .bind(ACCOUNT_STATUS_ACTIVE)
                    .bind(now)
                    .bind(last_id)
                    .bind(POINTS_LOT_DEBIT_BATCH_SIZE)
                    .bind(organization_id)
                    .fetch_all(&mut **tx)
                    .await
                    .map_err(|error| store_error("failed to load points lots for debit", error))?
                } else {
                    sqlx::query(
                        r#"
                        SELECT id, remaining_amount
                        FROM acct_points_lot
                        WHERE tenant_id = $1
                          AND organization_id = $6
                          AND account_id = $2
                          AND status = $3
                          AND remaining_amount > 0
                          AND (expires_at IS NULL OR expires_at > $4::timestamptz)
                        ORDER BY expires_at NULLS LAST, created_at ASC, id ASC
                        LIMIT $5
                        "#,
                    )
                    .bind(tenant_id)
                    .bind(account_id)
                    .bind(ACCOUNT_STATUS_ACTIVE)
                    .bind(now)
                    .bind(POINTS_LOT_DEBIT_BATCH_SIZE)
                    .bind(organization_id)
                    .fetch_all(&mut **tx)
                    .await
                    .map_err(|error| store_error("failed to load points lots for debit", error))?
                };

                if rows.is_empty() {
                    break;
                }

                for row in rows {
                    if remaining <= 0 {
                        break;
                    }
                    let lot_id = integer_cell(&row, "id");
                    let lot_remaining = integer_cell(&row, "remaining_amount");
                    let consume = remaining.min(lot_remaining);
                    let next_remaining = lot_remaining - consume;
                    let next_status = if next_remaining == 0 {
                        POINTS_LOT_STATUS_DEPLETED
                    } else {
                        ACCOUNT_STATUS_ACTIVE
                    };
                    sqlx::query(
                        r#"
                        UPDATE acct_points_lot
                        SET remaining_amount = $1, status = $2, updated_at = $3::timestamptz
                        WHERE id = $4 AND tenant_id = $5 AND organization_id = $6
                        "#,
                    )
                    .bind(next_remaining)
                    .bind(next_status)
                    .bind(now)
                    .bind(lot_id)
                    .bind(tenant_id)
                    .bind(organization_id)
                    .execute(&mut **tx)
                    .await
                    .map_err(|error| store_error("failed to consume points lot", error))?;

                    sqlx::query(
                        r#"
                        INSERT INTO acct_points_lot_allocation
                            (id, uuid, tenant_id, account_id, ledger_id, lot_id, amount, created_at,
                             organization_id)
                        VALUES ($1, $2, $3, $4, $5, $6, $7, $8::timestamptz, $9)
                        "#,
                    )
                    .bind(next_entity_id()?)
                    .bind(next_entity_uuid())
                    .bind(tenant_id)
                    .bind(account_id)
                    .bind(ledger_id)
                    .bind(lot_id)
                    .bind(consume)
                    .bind(now)
                    .bind(organization_id)
                    .execute(&mut **tx)
                    .await
                    .map_err(|error| {
                        store_error("failed to insert points lot allocation", error)
                    })?;

                    remaining -= consume;
                    last_lot_id = Some(lot_id);
                }
            }
            ensure_points_lot_debit_complete(remaining)?;
            let lot_sum: i64 = sqlx::query_scalar(
                r#"
                SELECT CAST(COALESCE(SUM(remaining_amount), 0) AS BIGINT)
                FROM acct_points_lot
                WHERE tenant_id = $1 AND account_id = $2 AND organization_id = $3
                "#,
            )
            .bind(tenant_id)
            .bind(account_id)
            .bind(organization_id)
            .fetch_one(&mut **tx)
            .await
            .map_err(|error| store_error("failed to sum points lot remaining", error))?;
            let available: String = sqlx::query_scalar(
                "SELECT CAST(available_amount AS TEXT) FROM acct_account WHERE tenant_id = $1 AND id = $2",
            )
            .bind(tenant_id)
            .bind(account_id)
            .fetch_one(&mut **tx)
            .await
            .map_err(|error| {
                store_error("failed to load account available for lot invariant", error)
            })?;
            balance::validate_points_lot_balance_invariant(&available, lot_sum)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{
        parse_amount_minor, shorten_compensation_business_no, shorten_compensation_business_type,
    };

    #[test]
    fn postgres_amount_parser_requires_integer_smallest_units() {
        assert_eq!(parse_amount_minor("1990").expect("integer amount"), 1990);
        assert!(parse_amount_minor("19.90").is_err());
        assert!(parse_amount_minor("-1").is_err());
    }

    #[test]
    fn compensation_identity_shortening_preserves_utf8_and_column_limits() {
        let business_type = shorten_compensation_business_type(&"订单退款".repeat(20));
        assert!(business_type.len() <= 64);
        assert!(business_type.ends_with(":compensation"));
        let business_no = shorten_compensation_business_no(&"交易".repeat(80));
        assert!(business_no.len() <= 128);
    }
}
