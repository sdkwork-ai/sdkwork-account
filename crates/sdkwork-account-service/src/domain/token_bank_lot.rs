use super::WalletTransactionItem;

/// Account-owned Token Bank lot. `remaining_amount` is unreserved (spendable)
/// and `reserved_amount` is frozen by active holds; both are integer smallest
/// units and their sum can never exceed `granted_amount`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TokenBankLotItem {
    pub id: String,
    pub uuid: String,
    pub tenant_id: String,
    pub organization_id: Option<String>,
    pub account_id: String,
    pub owner_type: String,
    pub owner_id: String,
    pub granted_amount: String,
    pub remaining_amount: String,
    pub reserved_amount: String,
    pub source_type: String,
    pub source_id: String,
    pub expires_at: Option<String>,
    pub status: String,
    pub cap_eligible: bool,
    /// Last absolute cap target for unreserved remaining, if the source pool was capped.
    pub cap_target_remaining: Option<String>,
    pub original_ledger_id: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

/// Stable identifiers returned after one lot posting, so a caller such as
/// membership can persist the posting result and reconcile later.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TokenBankLotPostingReceipt {
    pub posting_id: String,
    pub posting_uuid: String,
    pub posting_ref: String,
    pub lot_id: String,
    pub lot_uuid: String,
    pub account_id: String,
    pub ledger_entry_id: String,
    pub ledger_entry_uuid: String,
    pub granted_amount: String,
    pub remaining_after: String,
    pub reserved_after: String,
}

/// Result of an idempotent Token Bank grant.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct GrantTokenBankLotOutcome {
    pub replayed: bool,
    pub account: super::WalletAccountItem,
    pub ledger_entry: WalletTransactionItem,
    pub lot: TokenBankLotItem,
    pub receipt: TokenBankLotPostingReceipt,
}

/// One lot affected by a source-scoped cap.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TokenBankLotCapItem {
    pub lot_id: String,
    pub lot_uuid: String,
    pub forfeited_amount: String,
    pub remaining_after: String,
    pub reserved_after: String,
}

/// Result of an idempotent source-scoped cap/forfeit.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CapTokenBankLotSourceOutcome {
    pub accepted: bool,
    pub replayed: bool,
    pub source_type: String,
    pub source_id: String,
    pub previous_remaining_total: String,
    pub target_remaining_amount: String,
    pub remaining_total: String,
    pub forfeited_amount: String,
    pub ledger_entry_id: Option<String>,
    pub ledger_entry_uuid: Option<String>,
    pub affected_lots: Vec<TokenBankLotCapItem>,
}

/// Result of idempotent Token Bank lot expiry processing.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ExpireTokenBankLotsOutcome {
    pub accepted: bool,
    pub replayed: bool,
    pub expired_lot_count: i64,
    pub expired_amount_total: String,
}

/// Aggregate result of the account-owned due-lot sweep. A second sweep over an
/// already-swept set sees no due lots and therefore expires nothing twice.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct SweepExpiredTokenBankLotsOutcome {
    pub tenant_groups_checked: i64,
    pub expired_lot_count: i64,
    pub expired_amount_total: String,
}
