//! Source-level guard for owner-scoped account outbox events.
//!
//! Outbox event inserts and keys must carry the exact
//! `(tenant_id, organization_id)` owner so two organizations using the same
//! idempotency key cannot collide on `acct_outbox_event.event_key`
//! (PAYMENT_SCOPE_SPEC §5/§7, DATABASE_SPEC §16.5).

#[test]
fn outbox_insert_and_builders_bind_owner_scope() {
    let outbox = include_str!("../src/store/outbox.rs").replace("\r\n", "\n");
    let insert = outbox
        .split("INSERT INTO acct_outbox_event")
        .nth(1)
        .expect("outbox insert statement");
    assert!(
        insert.chars().take(900).collect::<String>().contains("organization_id"),
        "acct_outbox_event insert omits organization_id"
    );
    assert!(outbox.contains("pub organization_id: i64"));
    assert!(outbox.contains("organization_id: i64,\n    aggregate_id: i64"));
    assert!(outbox.contains("organization_id: i64,\n    event_type: &str"));
    assert!(outbox.contains("format!(\"{tenant_id}:{organization_id}:{idempotency_key}:{event_type}\")"));
    assert!(outbox.contains("command.tenant_id.trim(),\n        organization_id,"));
}

#[test]
fn outbox_relay_projects_organization_scope() {
    let relay = include_str!("../src/store/outbox_relay.rs").replace("\r\n", "\n");
    assert!(relay.contains("e.organization_id"));
    assert!(relay.contains("organization_id: format_i64("));
}
