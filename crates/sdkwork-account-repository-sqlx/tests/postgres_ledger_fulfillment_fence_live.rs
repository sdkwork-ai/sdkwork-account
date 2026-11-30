//! Live PostgreSQL checks for cross-service ledger fulfillment fencing.
//! Skipped unless SDKWORK_ACCOUNT_TEST_DATABASE_URL is set.

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use sdkwork_account_repository_sqlx::PostgresCommerceAccountStore;
use sdkwork_account_service::{
    AppendLedgerEntryCommand, CompensateLedgerFenceCommand, CompensateLedgerFenceOutcome,
};
use sdkwork_contract_service::{
    CommerceAccountAssetType, CommerceLedgerDirection, CommerceMoney, CommerceRequestHash,
};
use sqlx::postgres::PgConnectOptions;
use sqlx::postgres::PgPoolOptions;
use sqlx::PgPool;
use std::str::FromStr;

static SCHEMA_SEQUENCE: AtomicU64 = AtomicU64::new(0);

async fn connect() -> Option<PgPool> {
    let url = std::env::var("SDKWORK_ACCOUNT_TEST_DATABASE_URL").ok()?;
    let admin = match PgPoolOptions::new().max_connections(1).connect(&url).await {
        Ok(pool) => pool,
        Err(error) => panic!("SDKWORK_ACCOUNT_TEST_DATABASE_URL is set but unusable: {error}"),
    };
    let sequence = SCHEMA_SEQUENCE.fetch_add(1, Ordering::Relaxed);
    let schema = format!("account_fence_{}_{}", std::process::id(), sequence);
    sqlx::query(sqlx::AssertSqlSafe(format!("CREATE SCHEMA {schema}")))
        .execute(&admin)
        .await
        .expect("create isolated account fence schema");
    let options = PgConnectOptions::from_str(&url)
        .expect("parse account test database URL")
        .options([("search_path", schema.as_str())]);
    let pool = PgPoolOptions::new()
        .max_connections(4)
        .connect_with(options)
        .await
        .expect("connect isolated account fence schema");
    sqlx::raw_sql(include_str!(
        "../../../database/ddl/baseline/postgres/0001_account_baseline.sql"
    ))
    .execute(&pool)
    .await
    .expect("apply account baseline");
    sqlx::raw_sql(include_str!(
        "../../../database/migrations/postgres/0003_acct_ledger_fulfillment_fence.up.sql"
    ))
    .execute(&pool)
    .await
    .expect("apply account fence migration");
    admin.close().await;
    Some(pool)
}

fn identity() -> (String, String, String) {
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock")
        .as_nanos();
    let tenant = 8_000_000_000_000_000_000_i128 + (nonce % 1_000_000_000_000_000_000) as i128;
    (
        (tenant).to_string(),
        format!("fence-{nonce}"),
        tenant.to_string(),
    )
}

fn hash(value: &str) -> CommerceRequestHash {
    CommerceRequestHash::new(value).expect("request hash")
}

fn credit(
    tenant: &str,
    owner: &str,
    resource: &str,
    generation: &str,
    key: &str,
) -> AppendLedgerEntryCommand {
    AppendLedgerEntryCommand::new(
        tenant,
        Some("0"),
        "",
        owner,
        CommerceAccountAssetType::Cash,
        Some("CNY"),
        CommerceLedgerDirection::Credit,
        CommerceMoney::new("100").expect("amount"),
        "order_credit",
        &format!("credit-transaction-{key}"),
        &format!("credit-request-{key}"),
        key,
    )
    .expect("credit command")
    .with_fence(generation, resource)
    .expect("fenced credit")
}

fn compensation(
    tenant: &str,
    owner: &str,
    resource: &str,
    generation: &str,
    credit_key: &str,
    key: &str,
    successor: Option<&str>,
) -> CompensateLedgerFenceCommand {
    CompensateLedgerFenceCommand::new(
        tenant,
        "0",
        owner,
        resource,
        generation,
        credit_key,
        successor,
        &format!("compensation-request-{key}"),
        key,
    )
    .expect("compensation command")
}

async fn fence_state(
    pool: &PgPool,
    tenant: &str,
    owner: &str,
) -> (String, i64, Option<i64>, Option<i64>) {
    sqlx::query_as(
        "SELECT status, version, credit_ledger_id, compensation_ledger_id
         FROM acct_ledger_fulfillment_fence WHERE tenant_id = $1 AND owner_id = $2",
    )
    .bind(tenant.parse::<i64>().expect("tenant"))
    .bind(owner.parse::<i64>().expect("owner"))
    .fetch_one(pool)
    .await
    .expect("fence state")
}

async fn counts(pool: &PgPool, tenant: &str) -> (i64, i64, i64) {
    sqlx::query_as(
        "SELECT COUNT(*) FILTER (WHERE direction = 'CREDIT'),
                COUNT(*) FILTER (WHERE direction = 'DEBIT'),
                COUNT(*) FROM acct_ledger_entry WHERE tenant_id = $1",
    )
    .bind(tenant.parse::<i64>().expect("tenant"))
    .fetch_one(pool)
    .await
    .expect("ledger counts")
}

#[tokio::test]
async fn concurrent_old_credit_and_compensation_are_serialized_by_the_fence() {
    let Some(pool) = connect().await else {
        return;
    };
    let (tenant, resource, owner) = identity();
    let (credit_store, compensation_store) = (
        PostgresCommerceAccountStore::new(pool.clone()),
        PostgresCommerceAccountStore::new(pool.clone()),
    );
    let credit_command = credit(&tenant, &owner, &resource, "generation-1", "credit-race");
    let compensation_command = compensation(
        &tenant,
        &owner,
        &resource,
        "generation-1",
        "credit-race",
        "compensation-race",
        None,
    );
    let (credit_result, compensation_result) = tokio::join!(
        credit_store.append_ledger_entry(credit_command, hash("credit-race-hash")),
        compensation_store
            .compensate_ledger_fence(compensation_command, hash("compensation-race-hash")),
    );
    let (credits, debits, total) = counts(&pool, &tenant).await;
    match (credit_result, compensation_result) {
        (Ok(_), Ok(outcome)) => {
            assert!(outcome.credit_applied);
            assert_eq!((1, 1, 2), (credits, debits, total));
        }
        (Err(_), Ok(outcome)) => {
            assert!(!outcome.credit_applied);
            assert_eq!(outcome.compensation_ledger_entry_id, None);
            assert_eq!((0, 0, 0), (credits, debits, total));
            assert!(credit_store.append_ledger_entry(
                credit(&tenant, &owner, &resource, "generation-1", "credit-race"),
                hash("credit-race-hash"),
            ).await.is_err(), "a late old-generation credit must be rejected");
        }
        (credit_result, compensation_result) => panic!(
            "unexpected race outcome: credit={credit_result:?}, compensation={compensation_result:?}"
        ),
    }
}

#[tokio::test]
async fn absent_credit_compensates_without_account_or_ledger_and_rejects_late_credit() {
    let Some(pool) = connect().await else {
        return;
    };
    let (tenant, resource, owner) = identity();
    let store = PostgresCommerceAccountStore::new(pool.clone());
    let outcome = store
        .compensate_ledger_fence(
            compensation(
                &tenant,
                &owner,
                &resource,
                "generation-1",
                "absent-credit",
                "absent-compensation",
                None,
            ),
            hash("absent-hash"),
        )
        .await
        .expect("no-op compensation");
    assert_eq!(
        CompensateLedgerFenceOutcome {
            accepted: true,
            replayed: false,
            credit_applied: false,
            compensation_ledger_entry_id: None,
        },
        outcome
    );
    assert_eq!((0, 0, 0), counts(&pool, &tenant).await);
    let account_count: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM acct_account WHERE tenant_id = $1")
            .bind(tenant.parse::<i64>().expect("tenant"))
            .fetch_one(&pool)
            .await
            .expect("account count");
    assert_eq!(0, account_count);
    assert!(store
        .append_ledger_entry(
            credit(&tenant, &owner, &resource, "generation-1", "absent-credit"),
            hash("late-hash"),
        )
        .await
        .is_err());
    assert_eq!((0, 0, 0), counts(&pool, &tenant).await);
    assert_eq!(
        ("compensated".to_owned(), 1, None, None),
        fence_state(&pool, &tenant, &owner).await
    );
}

#[tokio::test]
async fn present_credit_gets_exactly_one_debit_and_semantic_replays_do_not_debit_again() {
    let Some(pool) = connect().await else {
        return;
    };
    let (tenant, resource, owner) = identity();
    let store = PostgresCommerceAccountStore::new(pool.clone());
    store
        .append_ledger_entry(
            credit(&tenant, &owner, &resource, "generation-1", "present-credit"),
            hash("present-credit-hash"),
        )
        .await
        .expect("credit");
    let first = store
        .compensate_ledger_fence(
            compensation(
                &tenant,
                &owner,
                &resource,
                "generation-1",
                "present-credit",
                "present-compensation",
                None,
            ),
            hash("present-compensation-hash"),
        )
        .await
        .expect("compensation");
    assert!(first.credit_applied);
    assert!(first.compensation_ledger_entry_id.is_some());
    let replay = store
        .compensate_ledger_fence(
            compensation(
                &tenant,
                &owner,
                &resource,
                "generation-1",
                "present-credit",
                "semantic-replay",
                None,
            ),
            hash("semantic-replay-hash"),
        )
        .await
        .expect("semantic replay");
    assert!(replay.replayed);
    assert_eq!(
        first.compensation_ledger_entry_id,
        replay.compensation_ledger_entry_id
    );
    assert_eq!((1, 1, 2), counts(&pool, &tenant).await);
    let (_, _, credit_id, compensation_id) = fence_state(&pool, &tenant, &owner).await;
    assert_eq!(
        first.compensation_ledger_entry_id.as_deref(),
        compensation_id.map(|id| id.to_string()).as_deref()
    );
    assert!(credit_id.is_some());
    let debit: (String, Option<i64>) = sqlx::query_as(
        "SELECT business_type, reversed_ledger_id FROM acct_ledger_entry
         WHERE tenant_id = $1 AND direction = 'DEBIT'",
    )
    .bind(tenant.parse::<i64>().expect("tenant"))
    .fetch_one(&pool)
    .await
    .expect("compensation debit");
    assert_eq!("order_credit:compensation", debit.0);
    assert_eq!(credit_id, debit.1);
    store
        .compensate_ledger_fence(
            compensation(
                &tenant,
                &owner,
                &resource,
                "generation-1",
                "present-credit",
                "explicit-recovery",
                Some("generation-2"),
            ),
            hash("explicit-recovery-hash"),
        )
        .await
        .expect("explicit recovery supersedes without debit");
    assert_eq!("superseded", fence_state(&pool, &tenant, &owner).await.0);
    assert_eq!((1, 1, 2), counts(&pool, &tenant).await);
}

#[tokio::test]
async fn identical_compensation_replay_is_idempotent_and_hash_conflicts_are_rejected() {
    let Some(pool) = connect().await else {
        return;
    };
    let (tenant, resource, owner) = identity();
    let store = PostgresCommerceAccountStore::new(pool.clone());
    store
        .append_ledger_entry(
            credit(&tenant, &owner, &resource, "generation-1", "replay-credit"),
            hash("replay-credit-hash"),
        )
        .await
        .expect("credit");
    let command = compensation(
        &tenant,
        &owner,
        &resource,
        "generation-1",
        "replay-credit",
        "replay-compensation",
        None,
    );
    let first = store
        .compensate_ledger_fence(command.clone(), hash("replay-hash"))
        .await
        .expect("compensation");
    let replay = store
        .compensate_ledger_fence(command, hash("replay-hash"))
        .await
        .expect("replay");
    assert!(!first.replayed);
    assert!(replay.replayed);
    assert_eq!(
        first.compensation_ledger_entry_id,
        replay.compensation_ledger_entry_id
    );
    assert!(store
        .compensate_ledger_fence(
            compensation(
                &tenant,
                &owner,
                &resource,
                "generation-1",
                "replay-credit",
                "replay-compensation",
                None
            ),
            hash("different-request-hash"),
        )
        .await
        .is_err());
    assert_eq!((1, 1, 2), counts(&pool, &tenant).await);
}

#[tokio::test]
async fn compensated_fence_can_supersede_and_only_the_successor_credit_is_accepted() {
    let Some(pool) = connect().await else {
        return;
    };
    let (tenant, resource, owner) = identity();
    let store = PostgresCommerceAccountStore::new(pool.clone());
    store
        .append_ledger_entry(
            credit(&tenant, &owner, &resource, "generation-1", "old-credit"),
            hash("old-credit-hash"),
        )
        .await
        .expect("old credit");
    let recovered = store
        .compensate_ledger_fence(
            compensation(
                &tenant,
                &owner,
                &resource,
                "generation-1",
                "old-credit",
                "supersede-compensation",
                Some("generation-2"),
            ),
            hash("supersede-hash"),
        )
        .await
        .expect("superseding compensation");
    assert!(recovered.credit_applied);
    assert_eq!("superseded", fence_state(&pool, &tenant, &owner).await.0);
    store
        .append_ledger_entry(
            credit(&tenant, &owner, &resource, "generation-2", "new-credit"),
            hash("new-credit-hash"),
        )
        .await
        .expect("successor credit");
    assert!(store
        .append_ledger_entry(
            credit(
                &tenant,
                &owner,
                &resource,
                "generation-1",
                "late-old-credit"
            ),
            hash("late-old-hash"),
        )
        .await
        .is_err());
    assert_eq!((2, 1, 3), counts(&pool, &tenant).await);
    assert_eq!("active", fence_state(&pool, &tenant, &owner).await.0);
}

#[tokio::test]
async fn tenant_scopes_isolate_fences_credit_lookup_and_compensation_events() {
    let Some(pool) = connect().await else {
        return;
    };
    let (tenant_a, resource, owner) = identity();
    let tenant_b = (tenant_a.parse::<i64>().expect("tenant") + 1).to_string();
    let store = PostgresCommerceAccountStore::new(pool.clone());
    store
        .append_ledger_entry(
            credit(
                &tenant_a,
                &owner,
                &resource,
                "generation-1",
                "tenant-credit",
            ),
            hash("tenant-credit-hash"),
        )
        .await
        .expect("tenant A credit");
    let isolated = store
        .compensate_ledger_fence(
            compensation(
                &tenant_b,
                &owner,
                &resource,
                "generation-1",
                "tenant-credit",
                "tenant-compensation",
                None,
            ),
            hash("tenant-compensation-hash"),
        )
        .await
        .expect("tenant B no-op compensation");
    assert!(!isolated.credit_applied);
    assert_eq!((1, 0, 1), counts(&pool, &tenant_a).await);
    assert_eq!((0, 0, 0), counts(&pool, &tenant_b).await);
    assert_eq!("active", fence_state(&pool, &tenant_a, &owner).await.0);
    assert_eq!("compensated", fence_state(&pool, &tenant_b, &owner).await.0);
}

#[tokio::test]
async fn organization_scopes_isolate_credit_lookup_and_compensation() {
    let Some(pool) = connect().await else {
        return;
    };
    let (tenant, resource, owner) = identity();
    let store = PostgresCommerceAccountStore::new(pool.clone());
    let mut organization_credit = credit(
        &tenant,
        &owner,
        &resource,
        "generation-1",
        "organization-credit",
    );
    organization_credit.organization_id = Some("7".to_owned());
    store
        .append_ledger_entry(organization_credit, hash("organization-credit-hash"))
        .await
        .expect("organization credit");
    let mut other_organization_compensation = compensation(
        &tenant,
        &owner,
        &resource,
        "generation-1",
        "organization-credit",
        "other-organization-compensation",
        None,
    );
    other_organization_compensation.organization_id = "8".to_owned();
    let outcome = store
        .compensate_ledger_fence(
            other_organization_compensation,
            hash("other-organization-compensation-hash"),
        )
        .await
        .expect("isolated organization no-op compensation");
    assert!(!outcome.credit_applied);
    assert_eq!((1, 0, 1), counts(&pool, &tenant).await);
    let statuses: Vec<(i64, String)> = sqlx::query_as(
        "SELECT organization_id, status FROM acct_ledger_fulfillment_fence
         WHERE tenant_id = $1 AND owner_id = $2 ORDER BY organization_id",
    )
    .bind(tenant.parse::<i64>().expect("tenant"))
    .bind(owner.parse::<i64>().expect("owner"))
    .fetch_all(&pool)
    .await
    .expect("organization fence states");
    assert_eq!(
        vec![(7, "active".to_owned()), (8, "compensated".to_owned())],
        statuses
    );
}
