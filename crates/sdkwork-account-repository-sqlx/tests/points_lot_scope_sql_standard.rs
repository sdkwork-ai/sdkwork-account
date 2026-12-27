//! Source-level guard for owner-scoped points lots and allocations.
//!
//! Every points lot asset row and allocation row must bind exact
//! `(tenant_id, organization_id)` ownership so one organization cannot spend,
//! expire, list, or reconcile another organization's points credits
//! (PAYMENT_SCOPE_SPEC §5/§7, DATABASE_SPEC §16.5).

const SOURCES: &[(&str, &str)] = &[
    ("postgres_hold.rs", include_str!("../src/postgres_hold.rs")),
    ("postgres_account.rs", include_str!("../src/postgres_account.rs")),
    (
        "postgres_points_ops.rs",
        include_str!("../src/postgres_points_ops.rs"),
    ),
    (
        "postgres_billing_policy.rs",
        include_str!("../src/postgres_billing_policy.rs"),
    ),
    (
        "store/account_summary.rs",
        include_str!("../src/store/account_summary.rs"),
    ),
];

const STATEMENT_HEADS: &[&str] = &[
    "FROM acct_points_lot",
    "INSERT INTO acct_points_lot",
    "UPDATE acct_points_lot",
];

#[test]
fn every_points_lot_statement_binds_organization_scope() {
    for (name, raw) in SOURCES {
        let source = raw.replace("\r\n", "\n");
        for head in STATEMENT_HEADS {
            let mut rest = source.as_str();
            while let Some(index) = rest.find(head) {
                let statement: String = rest[index..].chars().take(700).collect();
                assert!(
                    statement.contains("organization_id"),
                    "{name}: `{head}` statement omits organization_id: {statement}"
                );
                rest = &rest[index + head.len()..];
            }
        }
    }
}

#[test]
fn points_lot_allowance_entry_points_require_organization_scope() {
    let hold_source = include_str!("../src/postgres_hold.rs").replace("\r\n", "\n");
    assert!(hold_source.contains("pub async fn take_allowance_lots(\n    tx: &mut sqlx::Transaction<'_, Postgres>,\n    tenant_id: i64,\n    organization_id: i64,"));
    assert!(hold_source.contains("async fn plan_allowance_consumption(\n    tx: &mut sqlx::Transaction<'_, Postgres>,\n    tenant_id: i64,\n    organization_id: i64,"));
    assert!(hold_source.contains("async fn apply_allowance_consumption(\n    tx: &mut sqlx::Transaction<'_, Postgres>,\n    tenant_id: i64,\n    organization_id: i64,"));
}
