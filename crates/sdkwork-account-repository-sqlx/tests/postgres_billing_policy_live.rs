//! Live PostgreSQL checks for the billing policy repository.
//!
//! These tests exercise the real SQL rather than a fake store: the upsert
//! transaction, the live-row resolution, list pagination and the admission
//! evaluation against a seeded wallet. They are skipped unless
//! `SDKWORK_ACCOUNT_TEST_DATABASE_URL` points at a database with the account
//! baseline plus migrations applied (and the schema on the connection search path).
//!
//! Every test owns its own subject id (`scope_id` / `owner_id`), so the suite can
//! run in parallel without one test retiring another test's live revision. That is
//! also why the cleanup deletes only the rows a test owns.
//!
//! Run them on the build host with:
//!
//! ```bash
//! SDKWORK_ACCOUNT_TEST_DATABASE_URL='postgres://user:pass@127.0.0.1:55432/db?options=-csearch_path%3Ddb' \
//!   cargo test -p sdkwork-account-repository-sqlx --test postgres_billing_policy_live
//! ```

use std::str::FromStr;
use std::sync::atomic::{AtomicU64, Ordering};

use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use sqlx::PgPool;

use sdkwork_account_repository_sqlx::PostgresBillingPolicyStore;
use sdkwork_account_service::{
    BillingPolicyListQuery, BillingPolicyResolveQuery, TeamServiceAvailability,
    TeamServiceAvailabilityQuery, UpsertBillingPolicyCommand,
};
use sdkwork_contract_service::{
    AdmissionDecision, AdmissionRejectCode, BillingAuthorizationQuery, BillingPolicyParams,
    ChargeMode, OveragePolicy, SettlementMode,
};

const TENANT_ID: i64 = 100_001;

/// A subject id owned by a single test.
const SUBJECT_OWNERSHIP: i64 = 500_001;
const SUBJECT_REVISIONS: i64 = 500_002;
const SUBJECT_PAGING: i64 = 500_003;
const SUBJECT_ADMISSION: i64 = 500_004;
const SUBJECT_ALLOWANCE: i64 = 500_005;
const TENANT_TEAM_AVAILABILITY: i64 = 100_009;
const ORG_TEAM_AVAILABILITY: i64 = 600_009;
static TEAM_AVAILABILITY_SCHEMA_SEQUENCE: AtomicU64 = AtomicU64::new(0);

/// The paging test lists every policy of its tenant, so it owns a tenant of its own;
/// sharing one with the other tests would let their inserts shift the pages.
const TENANT_PAGING: i64 = 100_004;

async fn connect() -> Option<PgPool> {
    let url = std::env::var("SDKWORK_ACCOUNT_TEST_DATABASE_URL").ok()?;
    match PgPoolOptions::new().max_connections(2).connect(&url).await {
        Ok(pool) => Some(pool),
        Err(error) => panic!("SDKWORK_ACCOUNT_TEST_DATABASE_URL is set but unusable: {error}"),
    }
}

/// Clears only the rows a single test owns.
async fn reset_subject_for(pool: &PgPool, tenant_id: i64, owner_id: i64) {
    sqlx::query(
        "DELETE FROM acct_points_lot WHERE tenant_id = $1 AND account_id IN
             (SELECT id FROM acct_account WHERE tenant_id = $1 AND owner_id = $2)",
    )
    .bind(tenant_id)
    .bind(owner_id)
    .execute(pool)
    .await
    .expect("clear allowance lots");
    sqlx::query(
        "DELETE FROM acct_billing_policy
          WHERE tenant_id = $1 AND scope_type = 3 AND scope_id = $2",
    )
    .bind(tenant_id)
    .bind(owner_id)
    .execute(pool)
    .await
    .expect("clear billing policies for the test subject");
    sqlx::query("DELETE FROM acct_account WHERE tenant_id = $1 AND owner_id = $2")
        .bind(TENANT_ID)
        .bind(owner_id)
        .execute(pool)
        .await
        .expect("clear the seeded account");
}

fn user_policy(ratio_bps: u32, ceiling: i64) -> BillingPolicyParams {
    BillingPolicyParams {
        charge_mode: ChargeMode::PrepaidBalance,
        settlement_mode: SettlementMode::Synchronous,
        overage_policy: OveragePolicy::AllowReceivable,
        precharge_ratio_bps: ratio_bps,
        output_token_ceiling: ceiling,
        max_hold_share_bps: 2_500,
        ..BillingPolicyParams::default()
    }
}

fn upsert_command_for(
    tenant_id: i64,
    scope_id: i64,
    params: BillingPolicyParams,
) -> UpsertBillingPolicyCommand {
    UpsertBillingPolicyCommand {
        tenant_id: tenant_id.to_string(),
        organization_id: None,
        scope_type: 3,
        scope_id: scope_id.to_string(),
        priority: 100,
        policy_code: "live-test-policy".to_owned(),
        name: "Live test policy".to_owned(),
        params,
        effective_from: None,
        effective_to: None,
        actor_user_id: None,
    }
}

fn upsert_command(scope_id: i64, params: BillingPolicyParams) -> UpsertBillingPolicyCommand {
    upsert_command_for(TENANT_ID, scope_id, params)
}

fn authorization_query(scope_id: i64, estimated_points: i64) -> BillingAuthorizationQuery {
    BillingAuthorizationQuery {
        tenant_id: TENANT_ID.to_string(),
        organization_id: None,
        owner_user_id: scope_id.to_string(),
        api_key_id: None,
        estimated_points,
        wallet_owner_type: Some("USER".to_owned()),
        wallet_owner_id: Some(scope_id.to_string()),
    }
}

async fn resolve(store: &PostgresBillingPolicyStore, scope_id: i64) -> Option<BillingPolicyParams> {
    store
        .resolve_billing_policy(&BillingPolicyResolveQuery {
            tenant_id: TENANT_ID.to_string(),
            organization_id: None,
            owner_user_id: scope_id.to_string(),
            api_key_id: None,
        })
        .await
        .expect("resolve the policy")
        .map(|item| item.params().expect("stored parameters parse"))
}

#[tokio::test]
async fn a_stored_policy_is_resolved_with_its_validated_parameters() {
    let Some(pool) = connect().await else {
        return;
    };
    let store = PostgresBillingPolicyStore::new(pool.clone());
    reset_subject_for(&pool, TENANT_ID, SUBJECT_OWNERSHIP).await;

    let stored = store
        .upsert_billing_policy(&upsert_command(
            SUBJECT_OWNERSHIP,
            user_policy(2_500, 32_768),
        ))
        .await
        .expect("store the policy");
    assert_eq!(1, stored.status);

    let params = resolve(&store, SUBJECT_OWNERSHIP)
        .await
        .expect("a live policy exists");
    assert_eq!(2_500, params.precharge_ratio_bps);
    assert_eq!(32_768, params.output_token_ceiling);
}

#[tokio::test]
async fn a_second_upsert_keeps_exactly_one_live_revision() {
    let Some(pool) = connect().await else {
        return;
    };
    let store = PostgresBillingPolicyStore::new(pool.clone());
    reset_subject_for(&pool, TENANT_ID, SUBJECT_REVISIONS).await;

    store
        .upsert_billing_policy(&upsert_command(
            SUBJECT_REVISIONS,
            user_policy(2_500, 32_768),
        ))
        .await
        .expect("first revision");
    store
        .upsert_billing_policy(&upsert_command(
            SUBJECT_REVISIONS,
            user_policy(5_000, 16_384),
        ))
        .await
        .expect("second revision");

    let live: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM acct_billing_policy
          WHERE tenant_id = $1 AND scope_type = 3 AND scope_id = $2
            AND deleted_at IS NULL AND status = 1",
    )
    .bind(TENANT_ID)
    .bind(SUBJECT_REVISIONS)
    .fetch_one(&pool)
    .await
    .expect("count live rows");
    assert_eq!(1, live, "the retired revision must not stay live");

    let params = resolve(&store, SUBJECT_REVISIONS)
        .await
        .expect("one live policy");
    assert_eq!(
        5_000, params.precharge_ratio_bps,
        "resolution must return the newest live revision"
    );
}

#[tokio::test]
async fn list_pages_do_not_repeat_their_first_row() {
    let Some(pool) = connect().await else {
        return;
    };
    let store = PostgresBillingPolicyStore::new(pool.clone());
    reset_subject_for(&pool, TENANT_PAGING, SUBJECT_PAGING).await;

    for priority in 0..4 {
        let mut command =
            upsert_command_for(TENANT_PAGING, SUBJECT_PAGING, user_policy(2_000, 32_768));
        command.priority = priority;
        command.policy_code = format!("live-page-{priority}");
        store
            .upsert_billing_policy(&command)
            .await
            .expect("store page row");
    }

    let page = |page: i64| BillingPolicyListQuery {
        tenant_id: TENANT_PAGING.to_string(),
        organization_id: None,
        page: Some(page),
        page_size: Some(2),
        ..BillingPolicyListQuery::default()
    };

    let page_one = store
        .list_billing_policies(&page(1))
        .await
        .expect("page one");
    let page_two = store
        .list_billing_policies(&page(2))
        .await
        .expect("page two");

    assert_eq!(2, page_one.items.len());
    assert_eq!(2, page_two.items.len());
    let first: Vec<&str> = page_one
        .items
        .iter()
        .map(|item| item.policy_code.as_str())
        .collect();
    let second: Vec<&str> = page_two
        .items
        .iter()
        .map(|item| item.policy_code.as_str())
        .collect();
    assert_ne!(first, second, "page two must advance past the first page");
}

#[tokio::test]
async fn admission_freezes_by_estimate_and_caps_at_the_share_limit() {
    let Some(pool) = connect().await else {
        return;
    };
    let store = PostgresBillingPolicyStore::new(pool.clone());
    reset_subject_for(&pool, TENANT_ID, SUBJECT_ADMISSION).await;

    sqlx::query(
        "INSERT INTO acct_account
             (id, uuid, tenant_id, organization_id, owner_type, owner_id, asset_code,
              currency_code, account_purpose, available_amount, frozen_amount, pending_amount,
              status, version, created_at, updated_at)
         VALUES ($1, $2, $3, 0, 'USER', $4, 'token_bank',
              'TOKEN_BANK', 'GENERAL', 41459562, 33256530, 0, 1, 1, now(), now())",
    )
    .bind(next_account_id())
    .bind(format!("live-test-account-{SUBJECT_ADMISSION}"))
    .bind(TENANT_ID)
    .bind(SUBJECT_ADMISSION)
    .execute(&pool)
    .await
    .expect("seed the wallet");

    store
        .upsert_billing_policy(&upsert_command(
            SUBJECT_ADMISSION,
            user_policy(10_000, 32_768),
        ))
        .await
        .expect("store the policy");

    let normal = store
        .evaluate_billing(&authorization_query(SUBJECT_ADMISSION, 1_310_720))
        .await
        .expect("evaluate a normal charge");
    assert_eq!(
        AdmissionDecision::Admit {
            hold_points: 1_310_720
        },
        normal.decision
    );

    let oversized = store
        .evaluate_billing(&authorization_query(SUBJECT_ADMISSION, 20_971_520))
        .await
        .expect("evaluate an oversized charge");
    assert_eq!(
        AdmissionDecision::Admit {
            hold_points: 18_679_023
        },
        oversized.decision,
        "the reservation is capped by the share limit, not the estimate"
    );

    let frozen: i64 = sqlx::query_scalar(
        "SELECT frozen_amount FROM acct_account WHERE tenant_id = $1 AND owner_id = $2",
    )
    .bind(TENANT_ID)
    .bind(SUBJECT_ADMISSION)
    .fetch_one(&pool)
    .await
    .expect("read frozen amount");
    assert_eq!(33_256_530, frozen, "simulation must not move funds");
}

#[tokio::test]
async fn admission_counts_only_live_allowance_lots() {
    let Some(pool) = connect().await else {
        return;
    };
    let store = PostgresBillingPolicyStore::new(pool.clone());
    reset_subject_for(&pool, TENANT_ID, SUBJECT_ALLOWANCE).await;

    let account_id = next_account_id();
    sqlx::query(
        "INSERT INTO acct_account
             (id, uuid, tenant_id, organization_id, owner_type, owner_id, asset_code,
              currency_code, account_purpose, available_amount, frozen_amount, pending_amount,
              status, version, created_at, updated_at)
         VALUES ($1, $2, $3, 0, 'USER', $4, 'token_bank',
              'TOKEN_BANK', 'GENERAL', 0, 0, 0, 1, 1, now(), now())",
    )
    .bind(account_id)
    .bind(format!("live-allowance-account-{SUBJECT_ALLOWANCE}"))
    .bind(TENANT_ID)
    .bind(SUBJECT_ALLOWANCE)
    .execute(&pool)
    .await
    .expect("seed the allowance wallet");

    // One live plan grant, one live trial pool and one already expired grant. The
    // expiry is a bound timestamp so the statement stays static (dynamic SQL needs an
    // injection audit in this repository).
    let now = chrono::Utc::now();
    for (id, remaining, source, expires_at) in [
        (
            account_id + 1,
            3_000_000_i64,
            "plan_grant",
            now + chrono::Duration::days(30),
        ),
        (
            account_id + 2,
            1_000_000,
            "trial",
            now + chrono::Duration::days(30),
        ),
        (
            account_id + 3,
            9_000_000,
            "plan_grant",
            now - chrono::Duration::days(1),
        ),
    ] {
        sqlx::query(
            "INSERT INTO acct_points_lot
                 (id, uuid, tenant_id, account_id, granted_amount, remaining_amount,
                  source_type, source_id, expires_at, status, created_at, updated_at)
             VALUES ($1, $2, $3, $4, $5, $5, $6, 0, $7, 1, now(), now())",
        )
        .bind(id)
        .bind(format!("live-lot-{id}"))
        .bind(TENANT_ID)
        .bind(account_id)
        .bind(remaining)
        .bind(source)
        .bind(expires_at)
        .execute(&pool)
        .await
        .expect("seed the allowance lot");
    }

    let mut command = upsert_command(SUBJECT_ALLOWANCE, user_policy(10_000, 32_768));
    command.params.charge_mode = ChargeMode::PlanAllowance;
    store
        .upsert_billing_policy(&command)
        .await
        .expect("store the allowance policy");

    // The live grant funds the request; allowance credit is consumed at settlement,
    // so admission freezes nothing.
    assert_eq!(
        AdmissionDecision::Admit { hold_points: 0 },
        store
            .evaluate_billing(&authorization_query(SUBJECT_ALLOWANCE, 1_000_000))
            .await
            .expect("evaluate against the live lot")
            .decision,
    );

    // Expire every grant: an expired lot must not fund anything. With a strict
    // overage policy the rejection names the exhausted allowance rather than a
    // missing balance, because the wallet was never the funding source.
    sqlx::query(
        "UPDATE acct_points_lot SET expires_at = now() - interval '1 minute' WHERE account_id = $1",
    )
    .bind(account_id)
    .execute(&pool)
    .await
    .expect("expire the lots");
    let mut strict = command.clone();
    strict.params.overage_policy = OveragePolicy::Fail;
    store
        .upsert_billing_policy(&strict)
        .await
        .expect("store the strict allowance policy");
    assert_eq!(
        AdmissionDecision::Reject {
            code: AdmissionRejectCode::AllowanceExhausted,
        },
        store
            .evaluate_billing(&authorization_query(SUBJECT_ALLOWANCE, 1_000_000))
            .await
            .expect("evaluate against exhausted lots")
            .decision,
    );
}

#[tokio::test]
async fn team_service_availability_uses_live_lots_and_explicit_byok_policy() {
    let Some(pool) = isolated_availability_pool().await else {
        return;
    };
    let store = PostgresBillingPolicyStore::new(pool.clone());
    let tenant_id = TENANT_TEAM_AVAILABILITY;
    let organization_id = ORG_TEAM_AVAILABILITY;

    let account_id = next_account_id();
    sqlx::query(
        "INSERT INTO acct_account
             (id, uuid, tenant_id, organization_id, owner_type, owner_id, asset_code,
              currency_code, account_purpose, available_amount, frozen_amount, pending_amount,
              status, version, created_at, updated_at)
         VALUES ($1, $2, $3, $4, 'ORGANIZATION', $4, 'token_bank',
              'TOKEN_BANK', 'GENERAL', 0, 0, 0, 1, 1, now(), now())",
    )
    .bind(account_id)
    .bind(format!("live-team-wallet-{account_id}"))
    .bind(tenant_id)
    .bind(organization_id)
    .execute(&pool)
    .await
    .expect("seed organization token bank wallet");

    let mut command = UpsertBillingPolicyCommand {
        tenant_id: tenant_id.to_string(),
        organization_id: Some(organization_id.to_string()),
        scope_type: 2,
        scope_id: organization_id.to_string(),
        priority: 100,
        policy_code: "live-team-availability".to_owned(),
        name: "Live team availability".to_owned(),
        params: user_policy(10_000, 32_768),
        effective_from: None,
        effective_to: None,
        actor_user_id: None,
    };
    store
        .upsert_billing_policy(&command)
        .await
        .expect("store organization billing policy");

    let query = TeamServiceAvailabilityQuery {
        tenant_id: tenant_id.to_string(),
        organization_id: organization_id.to_string(),
    };
    assert_eq!(
        TeamServiceAvailability::NoUsableCredits,
        store
            .team_service_availability(&query)
            .await
            .expect("read availability with an empty wallet")
    );

    let lot_id = account_id + 1;
    sqlx::query(
        "INSERT INTO acct_token_bank_lot
             (id, uuid, tenant_id, organization_id, account_id, owner_type, owner_id,
              granted_amount, remaining_amount, reserved_amount, source_type, source_id,
              expires_at, status, created_at, updated_at)
         VALUES ($1, $2, $3, $4, $5, 'ORGANIZATION', $4, 5, 5, 0, 'test_lot', $6,
                 now() + interval '1 day', 1, now(), now())",
    )
    .bind(lot_id)
    .bind(format!("live-team-lot-{lot_id}"))
    .bind(tenant_id)
    .bind(organization_id)
    .bind(account_id)
    .bind(format!("live-team-source-{lot_id}"))
    .execute(&pool)
    .await
    .expect("seed live unreserved lot");
    assert_eq!(
        TeamServiceAvailability::CreditsAvailable { usable_points: 5 },
        store
            .team_service_availability(&query)
            .await
            .expect("read availability with a live lot")
    );

    // A legacy/forged user-scoped BYOK row with scope_id 0 must not be picked
    // up by the organization availability read (which has no invoking user).
    let forged_policy_id = account_id + 2;
    sqlx::query(
        "INSERT INTO acct_billing_policy
             (id, uuid, tenant_id, organization_id, policy_code, name, scope_type,
              scope_id, priority, charge_mode, effective_from)
         VALUES ($1, $2, $3, $4, 'forged-user-zero', 'Forged user zero', 3, 0,
                 999, 'byok', now())",
    )
    .bind(forged_policy_id)
    .bind(format!("forged-user-zero-{forged_policy_id}"))
    .bind(tenant_id)
    .bind(organization_id)
    .execute(&pool)
    .await
    .expect("seed the legacy user scope_id 0 edge row");
    assert_eq!(
        TeamServiceAvailability::CreditsAvailable { usable_points: 5 },
        store
            .team_service_availability(&query)
            .await
            .expect("scope_id 0 user policy must not match the org availability read")
    );
    sqlx::query("DELETE FROM acct_billing_policy WHERE id = $1")
        .bind(forged_policy_id)
        .execute(&pool)
        .await
        .expect("remove the forged zero-scope row");

    // An expired lot with unswept remaining_amount must not count.
    sqlx::query(
        "UPDATE acct_token_bank_lot SET expires_at = now() - interval '1 minute' WHERE id = $1",
    )
    .bind(lot_id)
    .execute(&pool)
    .await
    .expect("expire the lot without sweeping it");
    assert_eq!(
        TeamServiceAvailability::NoUsableCredits,
        store
            .team_service_availability(&query)
            .await
            .expect("read availability with an expired lot")
    );

    // Only an explicit organization-scoped BYOK policy bypasses Credits.
    command.params.charge_mode = ChargeMode::Byok;
    store
        .upsert_billing_policy(&command)
        .await
        .expect("store organization BYOK policy");
    assert_eq!(
        TeamServiceAvailability::ByokExempt,
        store
            .team_service_availability(&query)
            .await
            .expect("read availability under explicit BYOK")
    );
}

fn next_account_id() -> i64 {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("clock")
        .as_nanos();
    (nanos % 1_000_000_000) as i64 + 1_000
}

/// Self-contained schema so the availability query can run against a local
/// PostgreSQL without pre-migrating the caller's default search path.
async fn isolated_availability_pool() -> Option<PgPool> {
    let url = std::env::var("SDKWORK_ACCOUNT_TEST_DATABASE_URL")
        .or_else(|_| std::env::var("SDKWORK_DATABASE_URL"))
        .unwrap_or_else(|_| {
            "postgresql://sdkwork_ai_dev:sdkworkdev123@127.0.0.1:5432/sdkwork_ai_dev".to_owned()
        });
    let admin = PgPool::connect(url.trim()).await.ok()?;
    let sequence = TEAM_AVAILABILITY_SCHEMA_SEQUENCE.fetch_add(1, Ordering::Relaxed);
    let schema = format!(
        "account_team_availability_{}_{}",
        std::process::id(),
        sequence
    );
    sqlx::query(sqlx::AssertSqlSafe(format!("CREATE SCHEMA {schema}")))
        .execute(&admin)
        .await
        .expect("create isolated availability schema");
    let options = PgConnectOptions::from_str(url.trim())
        .expect("parse database URL")
        .options([("search_path", schema.as_str())]);
    let pool = PgPoolOptions::new()
        .max_connections(2)
        .connect_with(options)
        .await
        .expect("connect isolated availability schema");
    sqlx::raw_sql(include_str!(
        "../../../database/ddl/baseline/postgres/0001_account_baseline.sql"
    ))
    .execute(&pool)
    .await
    .expect("apply account baseline in isolated schema");
    admin.close().await;
    Some(pool)
}
