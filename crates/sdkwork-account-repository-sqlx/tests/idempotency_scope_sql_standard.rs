//! Source-level guard for owner-scoped account idempotency records.
//!
//! Every read, insert, reclaim, and completion of `acct_idempotency_record`
//! must carry exact `(tenant_id, organization_id)` ownership so one
//! organization cannot observe, reclaim, or complete another organization's
//! idempotency key within the same tenant (PAYMENT_SCOPE_SPEC §5/§7,
//! DATABASE_SPEC §16.5).

const SOURCES: &[(&str, &str)] = &[
    ("postgres_hold.rs", include_str!("../src/postgres_hold.rs")),
    ("postgres_account.rs", include_str!("../src/postgres_account.rs")),
    (
        "postgres_points_ops.rs",
        include_str!("../src/postgres_points_ops.rs"),
    ),
    (
        "postgres_token_bank_lots.rs",
        include_str!("../src/postgres_token_bank_lots.rs"),
    ),
];

#[test]
fn every_account_idempotency_statement_binds_organization_scope() {
    for (name, raw) in SOURCES {
        let source = raw.replace("\r\n", "\n");
        for (index, segment) in source.split("acct_idempotency_record").enumerate().skip(1) {
            let statement: String = segment.chars().take(700).collect();
            assert!(
                statement.contains("organization_id"),
                "{name}: acct_idempotency_record statement #{index} omits organization_id: {statement}"
            );
        }
    }
}

#[test]
fn account_idempotency_public_helpers_accept_organization_scope() {
    let hold_source = include_str!("../src/postgres_hold.rs").replace("\r\n", "\n");
    assert!(hold_source.contains(
        "pub(crate) async fn insert_idempotency_scoped_public(\n    tx: &mut Transaction<'_, Postgres>,\n    tenant_id: i64,\n    organization_id: i64,"
    ));
    assert!(hold_source.contains(
        "pub(crate) async fn reclaim_idempotency_scoped_public(\n    tx: &mut Transaction<'_, Postgres>,\n    tenant_id: i64,\n    organization_id: i64,"
    ));
    assert!(hold_source.contains(
        "pub(crate) async fn load_idempotency_scoped_public(\n    tx: &mut Transaction<'_, Postgres>,\n    tenant_id: i64,\n    organization_id: i64,"
    ));
}
