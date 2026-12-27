//! Source-level guard for owner-scoped double-entry journals.
//!
//! Every `acct_journal` header and `acct_journal_line` row must bind exact
//! `(tenant_id, organization_id)` ownership so journal business/idempotency keys
//! and lines cannot collide or leak across owners within one tenant
//! (PAYMENT_SCOPE_SPEC §5/§7, DATABASE_SPEC §16.5).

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
fn every_journal_insert_binds_owner_scope() {
    for (name, raw) in SOURCES {
        let source = raw.replace("\r\n", "\n");
        for head in ["INSERT INTO acct_journal_line", "INSERT INTO acct_journal"] {
            let mut rest = source.as_str();
            while let Some(index) = rest.find(head) {
                let statement: String = rest[index..].chars().take(900).collect();
                assert!(
                    statement.contains("organization_id"),
                    "{name}: `{head}` omits organization_id: {statement}"
                );
                if head.ends_with("_line") {
                    assert!(
                        statement.contains("tenant_id"),
                        "{name}: `{head}` omits tenant_id: {statement}"
                    );
                }
                rest = &rest[index + head.len()..];
            }
        }
    }
}
