//! Source-level guard for hold/transfer organization scope.
//!
//! A hold release/settle or transfer must bind exact `(tenant_id,
//! organization_id)` ownership; reverting to a tenant-only UUID/id lookup
//! would let one organization mutate another organization's funds within the
//! same tenant (PAYMENT_SCOPE_SPEC §5, DATABASE_SPEC §16).

#[test]
fn hold_and_transfer_repository_sql_binds_exact_organization_scope() {
    let hold_source = include_str!("../src/postgres_hold.rs").replace("\r\n", "\n");
    assert!(hold_source.contains("WHERE tenant_id = $1 AND organization_id = $2 AND uuid = $3"));
    assert!(hold_source.contains("WHERE tenant_id = $1 AND organization_id = $2 AND idempotency_key = $3"));
    assert!(!hold_source.contains("WHERE tenant_id = $1 AND uuid = $2"));
    assert!(hold_source.contains("transfer accounts must belong to the authenticated organization scope"));
    assert!(hold_source.contains("hold replay account does not match the authenticated organization scope"));
}

#[test]
fn hold_routes_use_verified_subject_organization_not_request_scope() {
    let router_source = include_str!("../../sdkwork-routes-account-backend-api/src/hold_router.rs")
        .replace("\r\n", "\n");
    assert!(router_source.contains("resolved_hold_organization(iam_context.as_ref())"));
    assert!(router_source.contains("with_organization_id(organization_id)"));
    assert!(router_source.contains("ensure_requested_hold_organization"));
    assert!(
        router_source.matches("Some(organization_id)").count() >= 3,
        "create hold, expire holds and transfer must bind verified organization scope"
    );
}
