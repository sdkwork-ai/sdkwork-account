use sdkwork_account_service::{AppendLedgerEntryCommand, CompensateLedgerFenceCommand};
use sdkwork_contract_service::{CommerceAccountAssetType, CommerceLedgerDirection, CommerceMoney};

fn credit() -> AppendLedgerEntryCommand {
    AppendLedgerEntryCommand::new(
        "1",
        Some("2"),
        "",
        "3",
        CommerceAccountAssetType::Cash,
        Some("CNY"),
        CommerceLedgerDirection::Credit,
        CommerceMoney::new("100").expect("money"),
        "order_credit",
        "tx-1",
        "request-1",
        "credit-1",
    )
    .expect("credit command")
}

#[test]
fn append_defaults_to_unfenced_and_credit_accepts_a_complete_fence() {
    let command = credit();
    assert_eq!(command.fencing_key, None);
    assert_eq!(command.fence_resource_id, None);
    let command = command
        .with_fence("generation-1", "order-1")
        .expect("fenced credit");
    assert_eq!(command.fencing_key.as_deref(), Some("generation-1"));
    assert_eq!(command.fence_resource_id.as_deref(), Some("order-1"));
}

#[test]
fn debit_cannot_be_fenced() {
    let mut command = credit();
    command.direction = CommerceLedgerDirection::Debit;
    assert!(command.with_fence("generation-1", "order-1").is_err());
}

#[test]
fn compensation_validates_required_identity_and_distinct_generations() {
    let command = CompensateLedgerFenceCommand::new(
        "1",
        "2",
        "3",
        "order-1",
        "generation-1",
        "credit-1",
        Some("generation-2"),
        "compensation-request-1",
        "compensation-1",
    )
    .expect("compensation command");
    assert_eq!(
        command.superseded_by_fencing_key.as_deref(),
        Some("generation-2")
    );
    assert!(CompensateLedgerFenceCommand::new(
        "1",
        "2",
        "3",
        "order-1",
        "generation-1",
        "credit-1",
        Some("generation-1"),
        "compensation-request-1",
        "compensation-1",
    )
    .is_err());
    assert!(CompensateLedgerFenceCommand::new(
        "",
        "2",
        "3",
        "order-1",
        "generation-1",
        "credit-1",
        None,
        "compensation-request-1",
        "compensation-1",
    )
    .is_err());
}

#[test]
fn fence_commands_enforce_persistence_length_limits() {
    assert!(credit().with_fence(&"a".repeat(201), "order-1").is_err());
    assert!(credit()
        .with_fence("generation-1", &"a".repeat(201))
        .is_err());
    assert!(CompensateLedgerFenceCommand::new(
        "1",
        "2",
        "3",
        "order-1",
        &"a".repeat(201),
        "credit-1",
        None,
        "compensation-request-1",
        "compensation-1",
    )
    .is_err());
    assert!(CompensateLedgerFenceCommand::new(
        "1",
        "2",
        "3",
        "order-1",
        "generation-1",
        "credit-1",
        None,
        &"a".repeat(129),
        "compensation-1",
    )
    .is_err());
}
