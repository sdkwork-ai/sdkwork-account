//! Live PostgreSQL checks for the account-owned Token Bank lot subledger.
//!
//! Every test creates its own schema, applies the account baseline there and
//! either seeds data before running `0004_acct_token_bank_lots.up.sql` (backfill)
//! or applies it immediately. Skipped unless `SDKWORK_ACCOUNT_TEST_DATABASE_URL`
//! is set.
//!
//! ```bash
//! SDKWORK_ACCOUNT_TEST_DATABASE_URL='postgres://postgres@127.0.0.1:55450/postgres' \
//!   cargo test -p sdkwork-account-repository-sqlx --test postgres_token_bank_lots_live
//! ```

use std::str::FromStr;
use std::sync::atomic::{AtomicU64, Ordering};

use chrono::{Duration, Utc};
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use sqlx::{PgPool, Row};

use sdkwork_account_repository_sqlx::PostgresCommerceAccountStore;
use sdkwork_account_service::{
    AppendLedgerEntryCommand, CapTokenBankLotSourceCommand, CapTokenBankLotSourceOutcome,
    CreateAccountHoldCommand, ExpireTokenBankLotsCommand, ExpireTokenBankLotsOutcome,
    GrantTokenBankLotCommand, GrantTokenBankLotOutcome, ReleaseAccountHoldCommand,
    SettleAccountHoldCommand, SweepExpiredTokenBankLotsCommand,
};
use sdkwork_contract_service::{
    CommerceAccountAssetType, CommerceLedgerDirection, CommerceMoney, CommerceRequestHash,
    CommerceServiceError, CommerceServiceErrorKind,
};

static SCHEMA_SEQUENCE: AtomicU64 = AtomicU64::new(0);

const TENANT: i64 = 1_001;
const ORG: i64 = 2_001;
const USER: i64 = 3_001;
const OTHER_USER: i64 = 3_002;

async fn baseline_pool() -> Option<PgPool> {
    let url = std::env::var("SDKWORK_ACCOUNT_TEST_DATABASE_URL").ok()?;
    let admin = match PgPoolOptions::new().max_connections(1).connect(&url).await {
        Ok(pool) => pool,
        Err(error) => panic!("SDKWORK_ACCOUNT_TEST_DATABASE_URL is set but unusable: {error}"),
    };
    let sequence = SCHEMA_SEQUENCE.fetch_add(1, Ordering::Relaxed);
    let schema = format!(
        "account_token_bank_lots_{}_{}",
        std::process::id(),
        sequence
    );
    sqlx::query(sqlx::AssertSqlSafe(format!("CREATE SCHEMA {schema}")))
        .execute(&admin)
        .await
        .expect("create isolated token bank lots schema");
    let options = PgConnectOptions::from_str(&url)
        .expect("parse account test database URL")
        .options([("search_path", schema.as_str())]);
    let pool = PgPoolOptions::new()
        .max_connections(8)
        .connect_with(options)
        .await
        .expect("connect isolated token bank lots schema");
    sqlx::raw_sql(include_str!(
        "../../../database/ddl/baseline/postgres/0001_account_baseline.sql"
    ))
    .execute(&pool)
    .await
    .expect("apply account baseline");
    admin.close().await;
    Some(pool)
}

async fn migrate(pool: &PgPool) {
    sqlx::raw_sql(include_str!(
        "../../../database/migrations/postgres/0004_acct_token_bank_lots.up.sql"
    ))
    .execute(pool)
    .await
    .expect("apply token bank lots migration");
}

fn money(value: &str) -> CommerceMoney {
    CommerceMoney::new(value).expect("valid integer money")
}

fn hash(value: &str) -> CommerceRequestHash {
    CommerceRequestHash::new(value).expect("valid request hash")
}

fn future(days: i64) -> String {
    (Utc::now() + Duration::days(days)).to_rfc3339()
}

#[allow(clippy::too_many_arguments)]
async fn grant(
    store: &PostgresCommerceAccountStore,
    account_id: &str,
    organization: Option<i64>,
    owner_id: i64,
    owner_type: Option<(&str, &str)>,
    amount: &str,
    source_type: &str,
    source_id: &str,
    posting_ref: &str,
    expires_at: Option<&str>,
    idempotency_key: &str,
    cap_eligible: bool,
) -> Result<GrantTokenBankLotOutcome, CommerceServiceError> {
    let tenant = TENANT.to_string();
    let organization = organization.map(|value| value.to_string());
    let owner = owner_id.to_string();
    let mut command = GrantTokenBankLotCommand::new(
        &tenant,
        organization.as_deref(),
        account_id,
        &owner,
        money(amount),
        source_type,
        source_id,
        posting_ref,
        expires_at,
        &format!("tx:{idempotency_key}"),
        &format!("req:{idempotency_key}"),
        idempotency_key,
    )
    .expect("grant command");
    if cap_eligible {
        command = command.with_cap_eligible(true);
    }
    if let Some((owner_type, account_purpose)) = owner_type {
        command = command.with_account_subject(owner_type, account_purpose);
    }
    store
        .grant_token_bank_lot(command, hash(&format!("hash:{idempotency_key}")))
        .await
}

#[allow(clippy::too_many_arguments)]
async fn hold(
    store: &PostgresCommerceAccountStore,
    account_id: &str,
    organization: Option<i64>,
    owner_id: i64,
    owner_type: Option<(&str, &str)>,
    amount: &str,
    idempotency_key: &str,
) -> Result<sdkwork_account_service::HoldMutationOutcome, CommerceServiceError> {
    let tenant = TENANT.to_string();
    let organization = organization.map(|value| value.to_string());
    let owner = owner_id.to_string();
    let mut command = CreateAccountHoldCommand::new(
        &tenant,
        organization.as_deref(),
        account_id,
        &owner,
        CommerceAccountAssetType::TokenBank,
        money(amount),
        "usage_hold",
        &format!("hold-business:{idempotency_key}"),
        "usage",
        "1",
        &format!("req:{idempotency_key}"),
        idempotency_key,
        Some(&future(5)),
    )
    .expect("hold command");
    if let Some((owner_type, account_purpose)) = owner_type {
        command = command.with_account_subject(owner_type, account_purpose);
    }
    store
        .create_account_hold(command, hash(&format!("hold-hash:{idempotency_key}")))
        .await
}

async fn settle(
    store: &PostgresCommerceAccountStore,
    hold_uuid: &str,
    settled_amount: Option<&str>,
    idempotency_key: &str,
) -> Result<sdkwork_account_service::HoldMutationOutcome, CommerceServiceError> {
    let tenant = TENANT.to_string();
    let mut command = SettleAccountHoldCommand::new(
        &tenant,
        hold_uuid,
        "usage_settle",
        &format!("settle-tx:{idempotency_key}"),
        &format!("req:{idempotency_key}"),
        idempotency_key,
    )
    .expect("settle command");
    if let Some(amount) = settled_amount {
        command = command.with_settled_amount(amount).expect("settled amount");
    }
    store
        .settle_account_hold(command, hash(&format!("settle-hash:{idempotency_key}")))
        .await
}

async fn release(
    store: &PostgresCommerceAccountStore,
    hold_uuid: &str,
    idempotency_key: &str,
) -> Result<sdkwork_account_service::HoldMutationOutcome, CommerceServiceError> {
    let tenant = TENANT.to_string();
    let command = ReleaseAccountHoldCommand::new(
        &tenant,
        hold_uuid,
        &format!("req:{idempotency_key}"),
        idempotency_key,
    )
    .expect("release command");
    store
        .release_account_hold(command, hash(&format!("release-hash:{idempotency_key}")))
        .await
}

#[allow(clippy::too_many_arguments)]
async fn cap(
    store: &PostgresCommerceAccountStore,
    account_id: &str,
    organization: Option<i64>,
    owner_id: i64,
    owner_type: Option<(&str, &str)>,
    source_type: &str,
    source_id: &str,
    target: &str,
    idempotency_key: &str,
) -> Result<CapTokenBankLotSourceOutcome, CommerceServiceError> {
    let tenant = TENANT.to_string();
    let organization = organization.map(|value| value.to_string());
    let owner = owner_id.to_string();
    let mut command = CapTokenBankLotSourceCommand::new(
        &tenant,
        organization.as_deref(),
        account_id,
        &owner,
        source_type,
        source_id,
        money(target),
        &format!("req:{idempotency_key}"),
        idempotency_key,
    )
    .expect("cap command");
    if let Some((owner_type, account_purpose)) = owner_type {
        command = command.with_account_subject(owner_type, account_purpose);
    }
    store
        .cap_token_bank_lot_source(command, hash(&format!("cap-hash:{idempotency_key}")))
        .await
}

async fn expire(
    store: &PostgresCommerceAccountStore,
    organization: Option<i64>,
    owner_id: Option<i64>,
    account_id: Option<&str>,
    idempotency_key: &str,
) -> Result<ExpireTokenBankLotsOutcome, CommerceServiceError> {
    let tenant = TENANT.to_string();
    let organization = organization.map(|value| value.to_string());
    let owner = owner_id.map(|value| value.to_string());
    let account = account_id.map(str::to_owned);
    let command = ExpireTokenBankLotsCommand::new(
        &tenant,
        organization.as_deref(),
        owner.as_deref(),
        account.as_deref(),
        &format!("req:{idempotency_key}"),
        idempotency_key,
    )
    .expect("expire command");
    store
        .expire_token_bank_lots(command, hash(&format!("expire-hash:{idempotency_key}")))
        .await
}

async fn account_balances(pool: &PgPool, account_id: i64) -> (i64, i64) {
    let row = sqlx::query(
        "SELECT available_amount, frozen_amount FROM acct_account WHERE tenant_id = $1 AND id = $2",
    )
    .bind(TENANT)
    .bind(account_id)
    .fetch_one(pool)
    .await
    .expect("read account balances");
    (
        row.get::<i64, _>("available_amount"),
        row.get::<i64, _>("frozen_amount"),
    )
}

async fn lot_totals(pool: &PgPool, account_id: i64) -> (i64, i64) {
    sqlx::query_as::<_, (i64, i64)>(
        "SELECT COALESCE(SUM(remaining_amount),0)::bigint, COALESCE(SUM(reserved_amount),0)::bigint
         FROM acct_token_bank_lot WHERE tenant_id = $1 AND account_id = $2",
    )
    .bind(TENANT)
    .bind(account_id)
    .fetch_one(pool)
    .await
    .expect("read lot totals")
}

async fn lot_by_source(
    pool: &PgPool,
    account_id: i64,
    source_type: &str,
    source_id: &str,
) -> (i64, i64, i64, i64, i32) {
    let row = sqlx::query(
        "SELECT id, granted_amount, remaining_amount, reserved_amount, status
         FROM acct_token_bank_lot
         WHERE tenant_id = $1 AND account_id = $2 AND source_type = $3 AND source_id = $4",
    )
    .bind(TENANT)
    .bind(account_id)
    .bind(source_type)
    .bind(source_id)
    .fetch_one(pool)
    .await
    .expect("read lot by source");
    (
        row.get("id"),
        row.get("granted_amount"),
        row.get("remaining_amount"),
        row.get("reserved_amount"),
        row.get::<i32, _>("status"),
    )
}

async fn expected_hold_uuid(outcome: &sdkwork_account_service::HoldMutationOutcome) -> String {
    outcome.hold.uuid.clone()
}

async fn seed_account(
    pool: &PgPool,
    id: i64,
    owner_id: i64,
    owner_type: &str,
    asset_code: &str,
    currency_code: &str,
    available: i64,
    frozen: i64,
) {
    sqlx::query(
        "INSERT INTO acct_account
             (id, uuid, tenant_id, organization_id, owner_type, owner_id, asset_code,
              currency_code, account_purpose, available_amount, frozen_amount, pending_amount,
              status, version, created_at, updated_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, 'GENERAL', $9, $10, 0, 1, 1, now(), now())",
    )
    .bind(id)
    .bind(format!("seed-account-{id}"))
    .bind(TENANT)
    .bind(ORG)
    .bind(owner_type)
    .bind(owner_id)
    .bind(asset_code)
    .bind(currency_code)
    .bind(available)
    .bind(frozen)
    .execute(pool)
    .await
    .expect("seed account");
}

async fn seed_active_hold(
    pool: &PgPool,
    id: i64,
    account_id: i64,
    owner_id: i64,
    amount: i64,
    key: &str,
) {
    sqlx::query(
        "INSERT INTO acct_hold
             (id, uuid, tenant_id, organization_id, account_id, owner_type, owner_id,
              asset_code, currency_code, amount, settled_amount, released_amount, status,
              business_type, business_no, source_type, source_id, idempotency_key,
              request_no, trace_id, created_at, updated_at)
         VALUES ($1, $2, $3, $4, $5, 'ORG', $6, 'token_bank', 'TOKEN_BANK', $7, 0, 0, 1,
                 'seed_hold', $8, 'seed', 0, $9, $10, $11, now(), now())",
    )
    .bind(id)
    .bind(format!("seed-hold-{id}"))
    .bind(TENANT)
    .bind(ORG)
    .bind(account_id)
    .bind(owner_id)
    .bind(amount)
    .bind(format!("seed-bn:{key}"))
    .bind(format!("seed-idem:{key}"))
    .bind(format!("seed-req:{key}"))
    .bind(format!("seed-trace:{key}"))
    .execute(pool)
    .await
    .expect("seed active hold");
}

#[tokio::test]
async fn migration_backfills_positive_token_bank_wallets_with_exact_totals_and_is_idempotent() {
    let Some(pool) = baseline_pool().await else {
        return;
    };
    seed_account(&pool, 11, ORG, "ORG", "token_bank", "TOKEN_BANK", 150, 50).await;
    seed_account(
        &pool,
        12,
        ORG + 1,
        "ORG",
        "token_bank",
        "TOKEN_BANK",
        30,
        10,
    )
    .await;
    seed_account(&pool, 13, ORG + 2, "ORG", "token_bank", "TOKEN_BANK", 0, 0).await;
    seed_account(&pool, 14, ORG + 3, "ORG", "points", "POINT", 100, 0).await;
    seed_account(&pool, 15, ORG + 4, "ORG", "token_bank", "TOKEN_BANK", 0, 20).await;
    seed_active_hold(&pool, 101, 11, ORG, 50, "a").await;
    seed_active_hold(&pool, 103, 15, ORG + 4, 20, "e").await;

    migrate(&pool).await;

    let totals: (i64, i64, i64) = sqlx::query_as(
        "SELECT COUNT(*)::bigint, COALESCE(SUM(granted_amount),0)::bigint,
                COALESCE(SUM(remaining_amount),0)::bigint
         FROM acct_token_bank_lot WHERE tenant_id = $1",
    )
    .bind(TENANT)
    .fetch_one(&pool)
    .await
    .expect("lot totals");
    assert_eq!(
        3, totals.0,
        "one opening lot per positive Token Bank wallet"
    );
    assert_eq!(260, totals.1, "granted preserves available + frozen");
    assert_eq!(180, totals.2, "remaining preserves available");
    let reserved: i64 = sqlx::query_scalar(
        "SELECT COALESCE(SUM(reserved_amount),0)::bigint FROM acct_token_bank_lot WHERE tenant_id = $1",
    )
    .bind(TENANT)
    .fetch_one(&pool)
    .await
    .expect("reserved total");
    assert_eq!(80, reserved, "reserved preserves frozen");

    let wallet: (i64, i64) = sqlx::query_as(
        "SELECT COALESCE(SUM(available_amount),0)::bigint, COALESCE(SUM(frozen_amount),0)::bigint
         FROM acct_account WHERE tenant_id = $1 AND asset_code = 'token_bank'",
    )
    .bind(TENANT)
    .fetch_one(&pool)
    .await
    .expect("wallet totals");
    assert_eq!((180, 80), wallet);

    let opening_count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM acct_token_bank_lot
         WHERE tenant_id = $1 AND source_type = 'opening_balance'
           AND expires_at IS NULL AND cap_eligible = FALSE AND original_ledger_id IS NULL
           AND source_id = (SELECT uuid FROM acct_account a WHERE a.id = acct_token_bank_lot.account_id)
           AND provenance_json->>'migration' = '0004_acct_token_bank_lots'",
    )
    .bind(TENANT)
    .fetch_one(&pool)
    .await
    .expect("opening lot provenance");
    assert_eq!(3, opening_count);

    let posting_count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM acct_token_bank_lot_posting
         WHERE tenant_id = $1 AND posting_kind = 'opening_balance'",
    )
    .bind(TENANT)
    .fetch_one(&pool)
    .await
    .expect("opening posting count");
    assert_eq!(3, posting_count);

    let reservations: Vec<(i64, i64, i64)> = sqlx::query_as(
        "SELECT reservation.hold_id, reservation.lot_id, reservation.reserved_amount
         FROM acct_token_bank_lot_reservation reservation
         WHERE reservation.tenant_id = $1 AND reservation.hold_id <> 0
         ORDER BY reservation.hold_id",
    )
    .bind(TENANT)
    .fetch_all(&pool)
    .await
    .expect("backfilled hold reservations");
    assert_eq!(2, reservations.len());
    assert_eq!(50, reservations[0].2);
    assert_eq!(101, reservations[0].0);
    assert_eq!(20, reservations[1].2);
    assert_eq!(103, reservations[1].0);
    let gap: i64 = sqlx::query_scalar(
        "SELECT reserved_amount FROM acct_token_bank_lot_reservation
         WHERE tenant_id = $1 AND hold_id = 0",
    )
    .bind(TENANT)
    .fetch_one(&pool)
    .await
    .expect("frozen gap reservation");
    assert_eq!(10, gap);

    migrate(&pool).await;
    let after: (i64, i64, i64) = sqlx::query_as(
        "SELECT COUNT(*)::bigint, COALESCE(SUM(granted_amount),0)::bigint,
                COALESCE(SUM(remaining_amount),0)::bigint
         FROM acct_token_bank_lot WHERE tenant_id = $1",
    )
    .bind(TENANT)
    .fetch_one(&pool)
    .await
    .expect("lot totals after re-run");
    assert_eq!(totals, after, "migration backfill is idempotent");
    let posting_after: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM acct_token_bank_lot_posting WHERE tenant_id = $1")
            .bind(TENANT)
            .fetch_one(&pool)
            .await
            .expect("postings after re-run");
    assert_eq!(3, posting_after);

    // A later hold that reserves a newer lot must not be mistaken for a
    // pre-migration hold when the migration is re-run.
    let store = PostgresCommerceAccountStore::new(pool.clone());
    let _ = grant(
        &store,
        "11",
        Some(ORG),
        ORG,
        Some(("ORG", "GENERAL")),
        "100",
        "team_seat_credit",
        "sub-postback:cycle",
        "postback-grant",
        Some(&future(2)),
        "postback-grant-idem",
        true,
    )
    .await
    .expect("post-migration grant");
    let post_hold = hold(
        &store,
        "11",
        Some(ORG),
        ORG,
        Some(("ORG", "GENERAL")),
        "100",
        "postback-hold",
    )
    .await
    .expect("post-migration hold");
    let post_hold_id = post_hold.hold.id.parse::<i64>().expect("post hold id");
    migrate(&pool).await;
    let post_reservations: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM acct_token_bank_lot_reservation
         WHERE tenant_id = $1 AND hold_id = $2",
    )
    .bind(TENANT)
    .bind(post_hold_id)
    .fetch_one(&pool)
    .await
    .expect("post-migration reservation count");
    assert_eq!(
        1, post_reservations,
        "re-running the backfill must not add a reservation for a later hold"
    );
    assert_eq!((150, 150), account_balances(&pool, 11).await);
}

#[tokio::test]
async fn grant_aggregates_same_source_pool_and_replays_without_double_credit() {
    let Some(pool) = baseline_pool().await else {
        return;
    };
    migrate(&pool).await;
    let store = PostgresCommerceAccountStore::new(pool.clone());
    let expires = future(30);

    let first = grant(
        &store,
        "",
        None,
        USER,
        None,
        "100",
        "team_seat_credit",
        "sub-1:cycle-2026-12",
        "base-1",
        Some(&expires),
        "grant-1",
        true,
    )
    .await
    .expect("base grant");
    let account_id = first.account.id.clone();
    assert_eq!("100", first.lot.granted_amount);
    assert_eq!("100", first.account.available_amount.as_str());
    assert_eq!("base-1", first.receipt.posting_ref);
    assert_eq!(first.ledger_entry.id, first.receipt.ledger_entry_id);

    let second = grant(
        &store,
        &account_id,
        None,
        USER,
        None,
        "50",
        "team_seat_credit",
        "sub-1:cycle-2026-12",
        "expansion-1",
        Some(&expires),
        "grant-2",
        true,
    )
    .await
    .expect("expansion grant");
    assert_eq!(first.lot.id, second.lot.id, "same cycle pool aggregates");
    assert_eq!("150", second.lot.granted_amount);
    assert_eq!("150", second.lot.remaining_amount);
    let lot_count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM acct_token_bank_lot WHERE tenant_id = $1 AND account_id = $2",
    )
    .bind(TENANT)
    .bind(account_id.parse::<i64>().expect("account id"))
    .fetch_one(&pool)
    .await
    .expect("lot count");
    assert_eq!(1, lot_count);
    let posting_count: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM acct_token_bank_lot_posting WHERE tenant_id = $1")
            .bind(TENANT)
            .fetch_one(&pool)
            .await
            .expect("posting count");
    assert_eq!(2, posting_count);

    let replay = grant(
        &store,
        &account_id,
        None,
        USER,
        None,
        "100",
        "team_seat_credit",
        "sub-1:cycle-2026-12",
        "base-1",
        Some(&expires),
        "grant-1",
        true,
    )
    .await
    .expect("grant replay");
    assert!(replay.replayed);
    let (_, granted, remaining, _, _) = lot_by_source(
        &pool,
        account_id.parse::<i64>().expect("account id"),
        "team_seat_credit",
        "sub-1:cycle-2026-12",
    )
    .await;
    assert_eq!(
        (150, 150),
        (granted, remaining),
        "replay must not double-credit"
    );

    let conflict = grant(
        &store,
        &account_id,
        None,
        USER,
        None,
        "50",
        "team_seat_credit",
        "sub-1:cycle-2026-12",
        "base-1",
        Some(&expires),
        "grant-3",
        true,
    )
    .await
    .expect_err("same posting_ref with a new idempotency key must conflict");
    assert_eq!(&CommerceServiceErrorKind::Conflict, conflict.kind());
}

#[tokio::test]
async fn hold_draws_earliest_expiry_first_and_rejects_expired_lots() {
    let Some(pool) = baseline_pool().await else {
        return;
    };
    migrate(&pool).await;
    let store = PostgresCommerceAccountStore::new(pool.clone());

    let first = grant(
        &store,
        "",
        Some(ORG),
        ORG,
        Some(("ORG", "BUDGET")),
        "100",
        "grant_soon",
        "elder",
        "soon-1",
        Some(&future(1)),
        "hold-src-1",
        false,
    )
    .await
    .expect("soon lot");
    let account_id = first.account.id.clone();
    let account_numeric = account_id.parse::<i64>().expect("account id");

    let _ = grant(
        &store,
        &account_id,
        Some(ORG),
        ORG,
        Some(("ORG", "BUDGET")),
        "200",
        "grant_later",
        "later",
        "later-1",
        Some(&future(10)),
        "hold-src-2",
        false,
    )
    .await
    .expect("later lot");
    let _ = grant(
        &store,
        &account_id,
        Some(ORG),
        ORG,
        Some(("ORG", "BUDGET")),
        "100",
        "grant_open",
        "open",
        "open-1",
        None,
        "hold-src-3",
        false,
    )
    .await
    .expect("open lot");
    let expired = grant(
        &store,
        &account_id,
        Some(ORG),
        ORG,
        Some(("ORG", "BUDGET")),
        "500",
        "grant_expired",
        "expired",
        "expired-1",
        Some(&future(1)),
        "hold-src-4",
        false,
    )
    .await
    .expect("to-be-expired lot");
    sqlx::query(
        "UPDATE acct_token_bank_lot SET expires_at = now() - interval '1 hour' WHERE id = $1",
    )
    .bind(expired.lot.id.parse::<i64>().expect("lot id"))
    .execute(&pool)
    .await
    .expect("mark lot expired");

    let held = hold(
        &store,
        &account_id,
        Some(ORG),
        ORG,
        Some(("ORG", "BUDGET")),
        "250",
        "hold-order",
    )
    .await
    .expect("org wallet hold");
    let hold_id = held.hold.id.parse::<i64>().expect("hold id");
    let reservations: Vec<(i64, i64)> = sqlx::query_as(
        "SELECT reservation.lot_id, reservation.reserved_amount
         FROM acct_token_bank_lot_reservation reservation
         WHERE reservation.tenant_id = $1 AND reservation.hold_id = $2
         ORDER BY reservation.id ASC",
    )
    .bind(TENANT)
    .bind(hold_id)
    .fetch_all(&pool)
    .await
    .expect("reservations");
    assert_eq!(2, reservations.len());
    assert_eq!(
        first.lot.id.parse::<i64>().expect("lot id"),
        reservations[0].0
    );
    assert_eq!(100, reservations[0].1);
    assert_eq!(150, reservations[1].1);
    let later = lot_by_source(&pool, account_numeric, "grant_later", "later").await;
    assert_eq!((200, 50, 150, 1), (later.1, later.2, later.3, later.4));

    let before = account_balances(&pool, account_numeric).await;
    let error = hold(
        &store,
        &account_id,
        Some(ORG),
        ORG,
        Some(("ORG", "BUDGET")),
        "200",
        "hold-over-usable",
    )
    .await
    .expect_err("expired lot must not fund a new hold");
    assert_eq!(&CommerceServiceErrorKind::InsufficientBalance, error.kind());
    assert_eq!(before, account_balances(&pool, account_numeric).await);
}

#[tokio::test]
async fn settle_after_lot_expiry_captures_and_forfeits_unused_remaining() {
    let Some(pool) = baseline_pool().await else {
        return;
    };
    migrate(&pool).await;
    let store = PostgresCommerceAccountStore::new(pool.clone());
    let first = grant(
        &store,
        "",
        None,
        USER,
        None,
        "300",
        "grant_to_expire",
        "cycle-1",
        "settle-lot",
        Some(&future(1)),
        "settle-grant",
        false,
    )
    .await
    .expect("grant");
    let account_id = first.account.id.clone();
    let account_numeric = account_id.parse::<i64>().expect("account id");
    let lot_id = first.lot.id.parse::<i64>().expect("lot id");
    let held = hold(&store, &account_id, None, USER, None, "200", "settle-hold")
        .await
        .expect("hold");
    let hold_uuid = expected_hold_uuid(&held).await;
    let hold_id = held.hold.id.parse::<i64>().expect("hold id");
    sqlx::query(
        "UPDATE acct_token_bank_lot SET expires_at = now() - interval '1 minute' WHERE id = $1",
    )
    .bind(lot_id)
    .execute(&pool)
    .await
    .expect("expire lot");

    let settled = settle(&store, &hold_uuid, Some("120"), "settle-after-expiry")
        .await
        .expect("a reservation made before expiry may still settle");
    assert_eq!("settled", settled.hold.status);
    assert_eq!((100, 0), account_balances(&pool, account_numeric).await);
    let lot = lot_by_source(&pool, account_numeric, "grant_to_expire", "cycle-1").await;
    assert_eq!((300, 100, 0), (lot.1, lot.2, lot.3));
    let reservation: (i64, i64, i64, i64) = sqlx::query_as(
        "SELECT captured_amount, released_amount, forfeited_amount, status::bigint
         FROM acct_token_bank_lot_reservation WHERE tenant_id = $1 AND hold_id = $2",
    )
    .bind(TENANT)
    .bind(hold_id)
    .fetch_one(&pool)
    .await
    .expect("settled reservation");
    assert_eq!(
        (120, 0, 80, 2),
        (reservation.0, reservation.1, reservation.2, reservation.3)
    );
}

#[tokio::test]
async fn release_after_lot_expiry_forfeits_and_never_restores_available() {
    let Some(pool) = baseline_pool().await else {
        return;
    };
    migrate(&pool).await;
    let store = PostgresCommerceAccountStore::new(pool.clone());
    let first = grant(
        &store,
        "",
        None,
        USER,
        None,
        "100",
        "grant_release",
        "cycle-release",
        "release-lot",
        Some(&future(1)),
        "release-grant",
        false,
    )
    .await
    .expect("grant");
    let account_id = first.account.id.clone();
    let account_numeric = account_id.parse::<i64>().expect("account id");
    let lot_id = first.lot.id.parse::<i64>().expect("lot id");
    let held = hold(&store, &account_id, None, USER, None, "100", "release-hold")
        .await
        .expect("hold");
    let hold_uuid = expected_hold_uuid(&held).await;
    let hold_id = held.hold.id.parse::<i64>().expect("hold id");
    sqlx::query(
        "UPDATE acct_token_bank_lot SET expires_at = now() - interval '1 minute' WHERE id = $1",
    )
    .bind(lot_id)
    .execute(&pool)
    .await
    .expect("expire lot");

    let released = release(&store, &hold_uuid, "release-after-expiry")
        .await
        .expect("release succeeds but forfeits");
    assert_eq!("released", released.hold.status);
    assert_eq!((0, 0), account_balances(&pool, account_numeric).await);
    let lot = lot_by_source(&pool, account_numeric, "grant_release", "cycle-release").await;
    assert_eq!((100, 0, 0, 3), (lot.1, lot.2, lot.3, lot.4));
    let reservation: (i64, i64, i64, i64) = sqlx::query_as(
        "SELECT captured_amount, released_amount, forfeited_amount, status::bigint
         FROM acct_token_bank_lot_reservation WHERE tenant_id = $1 AND hold_id = $2",
    )
    .bind(TENANT)
    .bind(hold_id)
    .fetch_one(&pool)
    .await
    .expect("forfeited reservation");
    assert_eq!(
        (0, 0, 100, 4),
        (reservation.0, reservation.1, reservation.2, reservation.3)
    );
}

#[tokio::test]
async fn expired_hold_sweep_after_lot_expiry_forfeits_and_keeps_aggregate_consistent() {
    let Some(pool) = baseline_pool().await else {
        return;
    };
    migrate(&pool).await;
    let store = PostgresCommerceAccountStore::new(pool.clone());
    let granted = grant(
        &store,
        "",
        None,
        USER,
        None,
        "100",
        "grant_sweep",
        "cycle-sweep",
        "sweep-lot",
        Some(&future(1)),
        "sweep-grant",
        false,
    )
    .await
    .expect("grant");
    let account_id = granted.account.id.clone();
    let account_numeric = account_id.parse::<i64>().expect("account id");
    let hold_outcome = hold(&store, &account_id, None, USER, None, "100", "sweep-hold")
        .await
        .expect("hold");
    let hold_id = hold_outcome.hold.id.parse::<i64>().expect("hold id");
    sqlx::query("UPDATE acct_hold SET expires_at = now() - interval '1 minute' WHERE id = $1")
        .bind(hold_id)
        .execute(&pool)
        .await
        .expect("expire hold");
    sqlx::query("UPDATE acct_token_bank_lot SET expires_at = now() - interval '1 minute' WHERE account_id = $1")
        .bind(account_numeric)
        .execute(&pool)
        .await
        .expect("expire lot");

    let swept = store.sweep_expired_holds().await.expect("hold sweep");
    assert_eq!(1, swept.expired_hold_count);
    assert_eq!((0, 0), account_balances(&pool, account_numeric).await);
    let lot = lot_by_source(&pool, account_numeric, "grant_sweep", "cycle-sweep").await;
    assert_eq!((100, 0, 0, 3), (lot.1, lot.2, lot.3, lot.4));
    let reservation: (i64, i64, i64) = sqlx::query_as(
        "SELECT released_amount, forfeited_amount, status::bigint
         FROM acct_token_bank_lot_reservation WHERE tenant_id = $1 AND hold_id = $2",
    )
    .bind(TENANT)
    .bind(hold_id)
    .fetch_one(&pool)
    .await
    .expect("swept reservation");
    assert_eq!(
        (0, 100, 4),
        (reservation.0, reservation.1, reservation.2),
        "the hold sweep uses the same lot-expiry forfeit rule"
    );
}

#[tokio::test]
async fn concurrent_last_unit_hold_race_has_exactly_one_winner() {
    let Some(pool) = baseline_pool().await else {
        return;
    };
    migrate(&pool).await;
    let store = PostgresCommerceAccountStore::new(pool.clone());
    let granted = grant(
        &store,
        "",
        None,
        USER,
        None,
        "100",
        "grant_race",
        "cycle-race",
        "race-lot",
        None,
        "race-grant",
        false,
    )
    .await
    .expect("grant");
    let account_id = granted.account.id.clone();
    let account_numeric = account_id.parse::<i64>().expect("account id");

    let left_store = PostgresCommerceAccountStore::new(pool.clone());
    let right_store = PostgresCommerceAccountStore::new(pool.clone());
    let left = {
        let account_id = account_id.clone();
        async move {
            hold(
                &left_store,
                &account_id,
                None,
                USER,
                None,
                "100",
                "race-left",
            )
            .await
        }
    };
    let right = {
        let account_id = account_id.clone();
        async move {
            hold(
                &right_store,
                &account_id,
                None,
                USER,
                None,
                "100",
                "race-right",
            )
            .await
        }
    };
    let (left_result, right_result) = tokio::join!(left, right);
    let successes = [left_result.as_ref(), right_result.as_ref()]
        .iter()
        .filter(|result| result.is_ok())
        .count();
    assert_eq!(1, successes, "exactly one last-unit hold may win");
    for result in [&left_result, &right_result] {
        if let Err(error) = result {
            assert_eq!(&CommerceServiceErrorKind::InsufficientBalance, error.kind());
        }
    }
    assert_eq!((0, 100), account_balances(&pool, account_numeric).await);
    assert_eq!((0, 100), lot_totals(&pool, account_numeric).await);
    let reservation_count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM acct_token_bank_lot_reservation WHERE tenant_id = $1",
    )
    .bind(TENANT)
    .fetch_one(&pool)
    .await
    .expect("reservation count");
    assert_eq!(1, reservation_count);
}

#[tokio::test]
async fn cap_forfeits_only_unreserved_remaining_of_the_specified_cap_eligible_source() {
    let Some(pool) = baseline_pool().await else {
        return;
    };
    migrate(&pool).await;
    let store = PostgresCommerceAccountStore::new(pool.clone());
    let team = grant(
        &store,
        "",
        None,
        USER,
        None,
        "1000",
        "team_seat_credit",
        "sub-2:cycle-2026-12",
        "team-base",
        Some(&future(30)),
        "cap-team-grant",
        true,
    )
    .await
    .expect("team grant");
    let account_id = team.account.id.clone();
    let account_numeric = account_id.parse::<i64>().expect("account id");
    let _ = grant(
        &store,
        &account_id,
        None,
        USER,
        None,
        "500",
        "token_bank_purchase_credit",
        "order-9",
        "paid-topup",
        None,
        "cap-paid-grant",
        false,
    )
    .await
    .expect("paid grant");
    let held = hold(&store, &account_id, None, USER, None, "300", "cap-hold")
        .await
        .expect("hold");
    let hold_uuid = expected_hold_uuid(&held).await;
    assert_eq!((1200, 300), account_balances(&pool, account_numeric).await);

    let capped = cap(
        &store,
        &account_id,
        None,
        USER,
        None,
        "team_seat_credit",
        "sub-2:cycle-2026-12",
        "100",
        "cap-run-1",
    )
    .await
    .expect("cap team credit");
    assert_eq!("600", capped.forfeited_amount);
    assert_eq!("100", capped.remaining_total);
    assert_eq!((600, 300), account_balances(&pool, account_numeric).await);
    let team_lot = lot_by_source(
        &pool,
        account_numeric,
        "team_seat_credit",
        "sub-2:cycle-2026-12",
    )
    .await;
    assert_eq!((1000, 100, 300), (team_lot.1, team_lot.2, team_lot.3));
    let paid_lot = lot_by_source(
        &pool,
        account_numeric,
        "token_bank_purchase_credit",
        "order-9",
    )
    .await;
    assert_eq!((500, 500, 0), (paid_lot.1, paid_lot.2, paid_lot.3));

    let replay = cap(
        &store,
        &account_id,
        None,
        USER,
        None,
        "team_seat_credit",
        "sub-2:cycle-2026-12",
        "100",
        "cap-run-1",
    )
    .await
    .expect("cap replay");
    assert!(replay.replayed);
    assert_eq!("600", replay.forfeited_amount);
    assert_eq!((600, 300), account_balances(&pool, account_numeric).await);

    let paid_cap = cap(
        &store,
        &account_id,
        None,
        USER,
        None,
        "token_bank_purchase_credit",
        "order-9",
        "0",
        "cap-paid-attempt",
    )
    .await
    .expect_err("paid top-up lots are not cap-eligible");
    assert_eq!(&CommerceServiceErrorKind::NotFound, paid_cap.kind());
    let paid_lot = lot_by_source(
        &pool,
        account_numeric,
        "token_bank_purchase_credit",
        "order-9",
    )
    .await;
    assert_eq!((500, 500, 0), (paid_lot.1, paid_lot.2, paid_lot.3));

    let settled = settle(&store, &hold_uuid, None, "cap-hold-settle")
        .await
        .expect("reservation made before cap is honored");
    assert_eq!("settled", settled.hold.status);
    assert_eq!((600, 0), account_balances(&pool, account_numeric).await);
    let team_lot = lot_by_source(
        &pool,
        account_numeric,
        "team_seat_credit",
        "sub-2:cycle-2026-12",
    )
    .await;
    assert_eq!((1000, 100, 0), (team_lot.1, team_lot.2, team_lot.3));
    let cap_ledger: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM acct_ledger_entry
         WHERE tenant_id = $1 AND business_type = 'token_bank_cap_forfeit'",
    )
    .bind(TENANT)
    .fetch_one(&pool)
    .await
    .expect("cap ledger count");
    assert_eq!(
        1, cap_ledger,
        "cap replay must not write another ledger row"
    );
}

#[tokio::test]
async fn cap_target_stays_an_upper_bound_when_a_pre_cap_hold_is_released() {
    let Some(pool) = baseline_pool().await else {
        return;
    };
    migrate(&pool).await;
    let store = PostgresCommerceAccountStore::new(pool.clone());
    let expires = future(30);
    let granted = grant(
        &store,
        "",
        None,
        USER,
        None,
        "1000",
        "team_seat_credit",
        "sub-3:cycle-2026-12",
        "cap-release-base",
        Some(&expires),
        "cap-release-grant",
        true,
    )
    .await
    .expect("grant");
    let account_id = granted.account.id.clone();
    let account_numeric = account_id.parse::<i64>().expect("account id");
    let held = hold(
        &store,
        &account_id,
        None,
        USER,
        None,
        "900",
        "cap-release-hold",
    )
    .await
    .expect("hold before cap");
    let hold_uuid = expected_hold_uuid(&held).await;
    let hold_id = held.hold.id.parse::<i64>().expect("hold id");
    assert_eq!((100, 900), account_balances(&pool, account_numeric).await);

    let capped = cap(
        &store,
        &account_id,
        None,
        USER,
        None,
        "team_seat_credit",
        "sub-3:cycle-2026-12",
        "100",
        "cap-release-cap",
    )
    .await
    .expect("cap to 100");
    assert_eq!("0", capped.forfeited_amount);
    let cap_target: Option<i64> = sqlx::query_scalar(
        "SELECT cap_target_remaining FROM acct_token_bank_lot
         WHERE tenant_id = $1 AND account_id = $2 AND source_id = 'sub-3:cycle-2026-12'",
    )
    .bind(TENANT)
    .bind(account_numeric)
    .fetch_one(&pool)
    .await
    .expect("cap target");
    assert_eq!(Some(100), cap_target);

    let released = release(&store, &hold_uuid, "cap-release-release")
        .await
        .expect("release pre-cap hold");
    assert_eq!("released", released.hold.status);
    assert_eq!((100, 0), account_balances(&pool, account_numeric).await);
    let reservation: (i64, i64, i64) = sqlx::query_as(
        "SELECT released_amount, forfeited_amount, status::bigint
         FROM acct_token_bank_lot_reservation WHERE tenant_id = $1 AND hold_id = $2",
    )
    .bind(TENANT)
    .bind(hold_id)
    .fetch_one(&pool)
    .await
    .expect("capped release reservation");
    assert_eq!(
        (0, 900, 4),
        (reservation.0, reservation.1, reservation.2),
        "a released reservation above the cap target is forfeited"
    );
    let lot = lot_by_source(
        &pool,
        account_numeric,
        "team_seat_credit",
        "sub-3:cycle-2026-12",
    )
    .await;
    assert_eq!((1000, 100, 0), (lot.1, lot.2, lot.3));

    let _ = grant(
        &store,
        &account_id,
        None,
        USER,
        None,
        "50",
        "team_seat_credit",
        "sub-3:cycle-2026-12",
        "cap-release-expansion",
        Some(&expires),
        "cap-release-expansion-grant",
        true,
    )
    .await
    .expect("expansion grant");
    let raised_target: Option<i64> = sqlx::query_scalar(
        "SELECT cap_target_remaining FROM acct_token_bank_lot
         WHERE tenant_id = $1 AND account_id = $2 AND source_id = 'sub-3:cycle-2026-12'",
    )
    .bind(TENANT)
    .bind(account_numeric)
    .fetch_one(&pool)
    .await
    .expect("raised cap target");
    assert_eq!(
        Some(150),
        raised_target,
        "a same-source expansion keeps the old cap and raises it by the new grant"
    );
    assert_eq!((150, 0), account_balances(&pool, account_numeric).await);

    let recapped = cap(
        &store,
        &account_id,
        None,
        USER,
        None,
        "team_seat_credit",
        "sub-3:cycle-2026-12",
        "100",
        "cap-release-recap",
    )
    .await
    .expect("recap after expansion");
    assert_eq!("50", recapped.forfeited_amount);
    assert_eq!((100, 0), account_balances(&pool, account_numeric).await);
}

#[tokio::test]
async fn expire_sweep_zeroes_only_unreserved_remaining_and_keeps_reservations() {
    let Some(pool) = baseline_pool().await else {
        return;
    };
    migrate(&pool).await;
    let store = PostgresCommerceAccountStore::new(pool.clone());
    let granted = grant(
        &store,
        "",
        None,
        USER,
        None,
        "1000",
        "grant_expiring",
        "cycle-expire",
        "expire-lot",
        Some(&future(1)),
        "expire-grant",
        false,
    )
    .await
    .expect("grant");
    let account_id = granted.account.id.clone();
    let account_numeric = account_id.parse::<i64>().expect("account id");
    let lot_id = granted.lot.id.parse::<i64>().expect("lot id");
    let held = hold(&store, &account_id, None, USER, None, "300", "expire-hold")
        .await
        .expect("hold");
    let hold_uuid = expected_hold_uuid(&held).await;
    sqlx::query(
        "UPDATE acct_token_bank_lot SET expires_at = now() - interval '1 minute' WHERE id = $1",
    )
    .bind(lot_id)
    .execute(&pool)
    .await
    .expect("expire lot");

    let outcome = expire(&store, None, Some(USER), Some(&account_id), "expire-run-1")
        .await
        .expect("expire sweep");
    assert_eq!(1, outcome.expired_lot_count);
    assert_eq!("700", outcome.expired_amount_total);
    assert_eq!((0, 300), account_balances(&pool, account_numeric).await);
    let lot = lot_by_source(&pool, account_numeric, "grant_expiring", "cycle-expire").await;
    assert_eq!((1000, 0, 300, 1), (lot.1, lot.2, lot.3, lot.4));
    let ledger_count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM acct_ledger_entry
         WHERE tenant_id = $1 AND business_type = 'token_bank_expire' AND amount = 700",
    )
    .bind(TENANT)
    .fetch_one(&pool)
    .await
    .expect("expire ledger");
    assert_eq!(1, ledger_count);

    let replay = expire(&store, None, Some(USER), Some(&account_id), "expire-run-1")
        .await
        .expect("expire replay");
    assert!(replay.replayed);
    assert_eq!("700", replay.expired_amount_total);
    let again = expire(&store, None, Some(USER), Some(&account_id), "expire-run-2")
        .await
        .expect("second sweep");
    assert_eq!(0, again.expired_lot_count);
    let ledger_count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM acct_ledger_entry
         WHERE tenant_id = $1 AND business_type = 'token_bank_expire'",
    )
    .bind(TENANT)
    .fetch_one(&pool)
    .await
    .expect("expire ledger after replay");
    assert_eq!(1, ledger_count);

    let settled = settle(&store, &hold_uuid, None, "expire-hold-settle")
        .await
        .expect("reservation may settle after lot expiry");
    assert_eq!("settled", settled.hold.status);
    assert_eq!((0, 0), account_balances(&pool, account_numeric).await);
    let lot = lot_by_source(&pool, account_numeric, "grant_expiring", "cycle-expire").await;
    assert_eq!((1000, 0, 0, 3), (lot.1, lot.2, lot.3, lot.4));
}

#[tokio::test]
async fn legacy_append_credit_creates_a_default_lot_and_debit_consumes_fifo() {
    let Some(pool) = baseline_pool().await else {
        return;
    };
    migrate(&pool).await;
    let store = PostgresCommerceAccountStore::new(pool.clone());

    let mut credit = AppendLedgerEntryCommand::new(
        &TENANT.to_string(),
        None,
        "",
        &USER.to_string(),
        CommerceAccountAssetType::TokenBank,
        None,
        CommerceLedgerDirection::Credit,
        money("100"),
        "token_bank_grant",
        "legacy-tx-1",
        "legacy-req-1",
        "legacy-credit-1",
    )
    .expect("legacy credit");
    credit.expires_at = None;
    let outcome = store
        .append_ledger_entry(credit.clone(), hash("legacy-hash-1"))
        .await
        .expect("legacy credit append");
    let account_id = outcome.account.id.clone();
    let account_numeric = account_id.parse::<i64>().expect("account id");
    let lot = lot_by_source(
        &pool,
        account_numeric,
        "token_bank_grant",
        "legacy-credit-1",
    )
    .await;
    assert_eq!((100, 100, 0, 1), (lot.1, lot.2, lot.3, lot.4));
    let replay = store
        .append_ledger_entry(credit, hash("legacy-hash-1"))
        .await
        .expect("legacy replay");
    assert!(replay.replayed);
    let credit_rows: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM acct_ledger_entry WHERE tenant_id = $1 AND direction = 'CREDIT'",
    )
    .bind(TENANT)
    .fetch_one(&pool)
    .await
    .expect("legacy credit count");
    assert_eq!(1, credit_rows, "legacy replay must not double-credit");

    let expiring = AppendLedgerEntryCommand::with_options(
        &TENANT.to_string(),
        None,
        &account_id,
        &USER.to_string(),
        CommerceAccountAssetType::TokenBank,
        None,
        CommerceLedgerDirection::Credit,
        money("50"),
        "token_bank_grant",
        "legacy-tx-2",
        "legacy-req-2",
        "legacy-credit-2",
        Some(&future(3)),
        None,
    )
    .expect("expiring legacy credit");
    store
        .append_ledger_entry(expiring, hash("legacy-hash-2"))
        .await
        .expect("expiring legacy credit append");
    assert_eq!((150, 0), account_balances(&pool, account_numeric).await);

    let debit = AppendLedgerEntryCommand::new(
        &TENANT.to_string(),
        None,
        &account_id,
        &USER.to_string(),
        CommerceAccountAssetType::TokenBank,
        None,
        CommerceLedgerDirection::Debit,
        money("120"),
        "token_bank_debit",
        "legacy-tx-3",
        "legacy-req-3",
        "legacy-debit-1",
    )
    .expect("legacy debit");
    store
        .append_ledger_entry(debit, hash("legacy-hash-3"))
        .await
        .expect("legacy debit append");
    assert_eq!((30, 0), account_balances(&pool, account_numeric).await);
    let expiring_lot = lot_by_source(
        &pool,
        account_numeric,
        "token_bank_grant",
        "legacy-credit-1",
    )
    .await;
    assert_eq!(
        (100, 30, 0),
        (expiring_lot.1, expiring_lot.2, expiring_lot.3)
    );
    let earlier = lot_by_source(
        &pool,
        account_numeric,
        "token_bank_grant",
        "legacy-credit-2",
    )
    .await;
    assert_eq!((50, 0, 0), (earlier.1, earlier.2, earlier.3));
    sqlx::query(
        "UPDATE acct_token_bank_lot SET expires_at = now() - interval '1 minute'
         WHERE tenant_id = $1 AND account_id = $2 AND source_id = 'legacy-credit-1'",
    )
    .bind(TENANT)
    .bind(account_numeric)
    .execute(&pool)
    .await
    .expect("expire the remaining legacy lot");

    let too_large = AppendLedgerEntryCommand::new(
        &TENANT.to_string(),
        None,
        &account_id,
        &USER.to_string(),
        CommerceAccountAssetType::TokenBank,
        None,
        CommerceLedgerDirection::Debit,
        money("10"),
        "token_bank_debit",
        "legacy-tx-4",
        "legacy-req-4",
        "legacy-debit-2",
    )
    .expect("oversized legacy debit");
    let error = store
        .append_ledger_entry(too_large, hash("legacy-hash-4"))
        .await
        .expect_err("debit above usable lots must fail");
    assert_eq!(&CommerceServiceErrorKind::InsufficientBalance, error.kind());
    assert_eq!((30, 0), account_balances(&pool, account_numeric).await);
}

#[tokio::test]
async fn transfer_moves_token_bank_lots_and_preserves_expiry() {
    let Some(pool) = baseline_pool().await else {
        return;
    };
    migrate(&pool).await;
    let store = PostgresCommerceAccountStore::new(pool.clone());
    let expires = future(5);
    let source = grant(
        &store,
        "",
        Some(ORG),
        USER,
        Some(("USER", "GENERAL")),
        "500",
        "grant_transfer",
        "transfer-source",
        "transfer-lot",
        Some(&expires),
        "transfer-grant-a",
        false,
    )
    .await
    .expect("source grant");
    let source_account = source.account.id.clone();
    let source_numeric = source_account.parse::<i64>().expect("source account id");
    let destination = grant(
        &store,
        "",
        Some(ORG),
        OTHER_USER,
        Some(("USER", "GENERAL")),
        "10",
        "grant_transfer",
        "destination-existing",
        "destination-lot",
        None,
        "transfer-grant-b",
        false,
    )
    .await
    .expect("destination grant");
    let destination_account = destination.account.id.clone();
    let destination_numeric = destination_account
        .parse::<i64>()
        .expect("destination account id");

    let command = sdkwork_account_service::CreateAccountTransferCommand::new(
        &TENANT.to_string(),
        Some(&ORG.to_string()),
        &source_account,
        &destination_account,
        &USER.to_string(),
        CommerceAccountAssetType::TokenBank,
        money("100"),
        "token_bank_transfer",
        "transfer-business-1",
        "transfer-req-1",
        "transfer-idem-1",
    )
    .expect("transfer command");
    store
        .create_account_transfer(command, hash("transfer-hash-1"))
        .await
        .expect("token bank transfer");
    assert_eq!((400, 0), account_balances(&pool, source_numeric).await);
    assert_eq!((110, 0), account_balances(&pool, destination_numeric).await);
    assert_eq!((400, 0), lot_totals(&pool, source_numeric).await);
    assert_eq!((110, 0), lot_totals(&pool, destination_numeric).await);
    let moved: (i64, Option<chrono::DateTime<Utc>>) = sqlx::query_as(
        "SELECT remaining_amount, expires_at FROM acct_token_bank_lot
         WHERE tenant_id = $1 AND account_id = $2 AND source_type = 'token_bank_transfer'",
    )
    .bind(TENANT)
    .bind(destination_numeric)
    .fetch_one(&pool)
    .await
    .expect("moved lot");
    assert_eq!(100, moved.0);
    assert!(
        moved.1.is_some(),
        "transfer must preserve the source lot expiry"
    );
}

#[tokio::test]
async fn account_owned_sweep_expires_due_personal_and_team_lots_once() {
    let Some(pool) = baseline_pool().await else {
        return;
    };
    migrate(&pool).await;
    let store = PostgresCommerceAccountStore::new(pool.clone());
    let personal = grant(
        &store,
        "",
        None,
        USER,
        None,
        "500",
        "personal_grant",
        "personal-cycle-1",
        "personal-expire-posting",
        Some(&future(1)),
        "personal-expire-grant",
        false,
    )
    .await
    .expect("grant the personal wallet lot");
    let team = grant(
        &store,
        "",
        Some(ORG),
        ORG,
        Some(("ORGANIZATION", "GENERAL")),
        "200",
        "team_seat_credit",
        "sub-1:cycle-2026-12",
        "team-expire-posting",
        Some(&future(1)),
        "team-expire-grant",
        true,
    )
    .await
    .expect("grant the organization team-credit lot");
    let personal_account = personal.account.id.parse::<i64>().expect("personal account id");
    let team_account = team.account.id.parse::<i64>().expect("team account id");
    let personal_lot = personal.lot.id.parse::<i64>().expect("personal lot id");
    let team_lot = team.lot.id.parse::<i64>().expect("team lot id");
    sqlx::query(
        "UPDATE acct_token_bank_lot
         SET expires_at = now() - interval '1 minute'
         WHERE id = $1 OR id = $2",
    )
    .bind(personal_lot)
    .bind(team_lot)
    .execute(&pool)
    .await
    .expect("make both lots due");
    assert_eq!(
        vec![TENANT.to_string()],
        store
            .list_tenants_with_due_token_bank_lots()
            .await
            .expect("enumerate verified tenants with due lots")
    );
    assert_eq!((500, 0), account_balances(&pool, personal_account).await);
    assert_eq!((200, 0), account_balances(&pool, team_account).await);

    let swept = store
        .sweep_expired_token_bank_lots(SweepExpiredTokenBankLotsCommand {
            tenant_id: TENANT.to_string(),
            owner_user_id: None,
        })
        .await
        .expect("account-owned due-lot sweep");
    assert_eq!(2, swept.expired_lot_count);
    assert_eq!("700", swept.expired_amount_total);
    assert_eq!(
        2, swept.tenant_groups_checked,
        "personal and organization wallets are separate groups"
    );
    assert_eq!((0, 0), account_balances(&pool, personal_account).await);
    assert_eq!((0, 0), account_balances(&pool, team_account).await);
    assert_eq!((0, 0), lot_totals(&pool, personal_account).await);
    assert_eq!((0, 0), lot_totals(&pool, team_account).await);
    let ledger_count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM acct_ledger_entry
         WHERE tenant_id = $1 AND business_type = 'token_bank_expire'",
    )
    .bind(TENANT)
    .fetch_one(&pool)
    .await
    .expect("count expiry ledger entries");
    assert_eq!(2, ledger_count);

    let replay = store
        .sweep_expired_token_bank_lots(SweepExpiredTokenBankLotsCommand {
            tenant_id: TENANT.to_string(),
            owner_user_id: None,
        })
        .await
        .expect("second due-lot sweep");
    assert_eq!(0, replay.expired_lot_count);
    assert_eq!("0", replay.expired_amount_total);
    assert_eq!(0, replay.tenant_groups_checked);
    assert!(store
        .list_tenants_with_due_token_bank_lots()
        .await
        .expect("enumerate tenants after the sweep")
        .is_empty());
    let ledger_after: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM acct_ledger_entry
         WHERE tenant_id = $1 AND business_type = 'token_bank_expire'",
    )
    .bind(TENANT)
    .fetch_one(&pool)
    .await
    .expect("count expiry ledger entries after replay");
    assert_eq!(
        ledger_count, ledger_after,
        "a second sweep must not expire or audit any lot twice"
    );
}
