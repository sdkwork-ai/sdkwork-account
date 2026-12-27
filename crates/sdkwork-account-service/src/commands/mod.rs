use sdkwork_contract_service::{
    CommerceAccountAssetType, CommerceLedgerDirection, CommerceMoney, CommerceServiceError,
};

mod token_bank_lot;
pub use token_bank_lot::*;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AppendLedgerEntryCommand {
    pub account_id: String,
    pub amount: CommerceMoney,
    pub asset_type: CommerceAccountAssetType,
    pub business_type: String,
    pub currency_code: Option<String>,
    pub direction: CommerceLedgerDirection,
    pub expires_at: Option<String>,
    pub idempotency_key: String,
    pub organization_id: Option<String>,
    pub owner_user_id: String,
    pub request_no: String,
    pub reversed_ledger_id: Option<String>,
    pub tenant_id: String,
    pub transaction_no: String,
    /// Owner subject kind (defaults to USER when None).
    pub owner_type: Option<String>,
    /// Account purpose (defaults to GENERAL when None).
    pub account_purpose: Option<String>,
    /// Cross-service fulfillment generation. Must be paired with `fence_resource_id`.
    pub fencing_key: Option<String>,
    /// Stable resource identity within the owner scope.
    pub fence_resource_id: Option<String>,
    /// Explicit Token Bank lot source pool. When absent a legacy Token Bank
    /// credit still gets its own non-expiring lot keyed by its idempotency key.
    pub token_bank_source_type: Option<String>,
    pub token_bank_source_id: Option<String>,
    /// Unique business reference of this individual Token Bank lot posting.
    pub token_bank_posting_ref: Option<String>,
    /// Whether the source pool may later be capped by `CapTokenBankLotSourceCommand`.
    pub token_bank_cap_eligible: bool,
}

impl AppendLedgerEntryCommand {
    /// Enables cross-service fulfillment fencing for a credit. Debits cannot be fenced.
    pub fn with_fence(
        mut self,
        fencing_key: &str,
        fence_resource_id: &str,
    ) -> Result<Self, CommerceServiceError> {
        if self.direction != CommerceLedgerDirection::Credit {
            return Err(CommerceServiceError::validation(
                "fencing_key and fence_resource_id are only valid for credit",
            ));
        }
        self.fencing_key = Some(required_bounded_text("fencing_key", fencing_key, 200)?);
        self.fence_resource_id = Some(required_bounded_text(
            "fence_resource_id",
            fence_resource_id,
            200,
        )?);
        Ok(self)
    }

    /// Set the account subject (owner type + account purpose) for non-user
    /// accounts (e.g. PARTNER settlement accounts). None keeps USER/GENERAL.
    pub fn with_account_subject(mut self, owner_type: &str, account_purpose: &str) -> Self {
        self.owner_type = Some(owner_type.to_string());
        self.account_purpose = Some(account_purpose.to_string());
        self
    }

    /// Places a Token Bank credit into an explicitly identified source pool.
    /// Base and expansion grants for one cycle share `(source_type, source_id)`
    /// and use distinct `posting_ref` values.
    pub fn with_token_bank_lot_source(
        mut self,
        source_type: &str,
        source_id: &str,
        posting_ref: &str,
    ) -> Result<Self, CommerceServiceError> {
        if self.asset_type != CommerceAccountAssetType::TokenBank
            || self.direction != CommerceLedgerDirection::Credit
        {
            return Err(CommerceServiceError::validation(
                "token_bank lot source is only valid for Token Bank credit",
            ));
        }
        self.token_bank_source_type = Some(required_bounded_text("source_type", source_type, 64)?);
        self.token_bank_source_id = Some(required_bounded_text("source_id", source_id, 200)?);
        self.token_bank_posting_ref = Some(required_bounded_text("posting_ref", posting_ref, 200)?);
        Ok(self)
    }

    /// Allows the explicitly identified Token Bank source pool to be capped.
    pub fn with_token_bank_lot_cap_eligible(mut self) -> Self {
        self.token_bank_cap_eligible = true;
        self
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CreateAccountHoldCommand {
    pub tenant_id: String,
    pub organization_id: Option<String>,
    pub owner_user_id: String,
    pub account_id: String,
    pub asset_type: CommerceAccountAssetType,
    pub amount: CommerceMoney,
    pub business_type: String,
    pub business_no: String,
    pub source_type: String,
    pub source_id: String,
    pub request_no: String,
    pub idempotency_key: String,
    pub expires_at: Option<String>,
    /// Owner subject kind (defaults to USER when None).
    pub owner_type: Option<String>,
    /// Account purpose (defaults to GENERAL when None).
    pub account_purpose: Option<String>,
}

impl CreateAccountHoldCommand {
    /// Set the account subject (owner type + account purpose) for non-user
    /// accounts (e.g. PARTNER settlement accounts). None keeps USER/GENERAL.
    pub fn with_account_subject(mut self, owner_type: &str, account_purpose: &str) -> Self {
        self.owner_type = Some(owner_type.to_string());
        self.account_purpose = Some(account_purpose.to_string());
        self
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SettleAccountHoldCommand {
    pub tenant_id: String,
    /// Verified organization scope of the caller, bound to the exact hold and
    /// account rows being captured.
    pub organization_id: Option<String>,
    pub hold_id: String,
    pub business_type: String,
    pub transaction_no: String,
    pub request_no: String,
    pub idempotency_key: String,
    /// Actual amount to capture from the hold, in the account's smallest unit.
    /// `None` keeps the historical full-hold capture; `Some` captures the amount
    /// and returns the remainder to available balance atomically.
    pub settled_amount: Option<String>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ReleaseAccountHoldCommand {
    pub tenant_id: String,
    /// Verified organization scope of the caller, bound to the exact hold and
    /// account rows being released.
    pub organization_id: Option<String>,
    pub hold_id: String,
    pub request_no: String,
    pub idempotency_key: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CreateAccountTransferCommand {
    pub tenant_id: String,
    pub organization_id: Option<String>,
    pub from_account_id: String,
    pub to_account_id: String,
    pub owner_user_id: String,
    pub asset_type: CommerceAccountAssetType,
    pub amount: CommerceMoney,
    pub business_type: String,
    pub business_no: String,
    pub request_no: String,
    pub idempotency_key: String,
}

impl CreateAccountHoldCommand {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        tenant_id: &str,
        organization_id: Option<&str>,
        account_id: &str,
        owner_user_id: &str,
        asset_type: CommerceAccountAssetType,
        amount: CommerceMoney,
        business_type: &str,
        business_no: &str,
        source_type: &str,
        source_id: &str,
        request_no: &str,
        idempotency_key: &str,
        expires_at: Option<&str>,
    ) -> Result<Self, CommerceServiceError> {
        Ok(Self {
            tenant_id: required_text("tenant_id", tenant_id)?,
            organization_id: optional_text(organization_id),
            account_id: optional_account_id(account_id),
            owner_user_id: required_text("owner_user_id", owner_user_id)?,
            asset_type,
            amount,
            business_type: required_text("business_type", business_type)?,
            business_no: required_text("business_no", business_no)?,
            source_type: required_text("source_type", source_type)?,
            source_id: required_text("source_id", source_id)?,
            request_no: required_text("request_no", request_no)?,
            idempotency_key: required_text("idempotency_key", idempotency_key)?,
            expires_at: optional_text(expires_at),
            owner_type: None,
            account_purpose: None,
        })
    }
}

impl SettleAccountHoldCommand {
    pub fn new(
        tenant_id: &str,
        hold_id: &str,
        business_type: &str,
        transaction_no: &str,
        request_no: &str,
        idempotency_key: &str,
    ) -> Result<Self, CommerceServiceError> {
        Ok(Self {
            tenant_id: required_text("tenant_id", tenant_id)?,
            organization_id: None,
            hold_id: required_text("hold_id", hold_id)?,
            business_type: required_text("business_type", business_type)?,
            transaction_no: required_text("transaction_no", transaction_no)?,
            request_no: required_text("request_no", request_no)?,
            idempotency_key: required_text("idempotency_key", idempotency_key)?,
            settled_amount: None,
        })
    }

    pub fn with_organization_id(mut self, organization_id: &str) -> Result<Self, CommerceServiceError> {
        self.organization_id = Some(required_text("organization_id", organization_id)?);
        Ok(self)
    }

    /// Captures only `settled_amount` from the hold and returns the remainder to
    /// the available balance. The repository validates
    /// `0 < settled_amount <= hold.amount` and applies the capture, remainder
    /// release, and ledger write in one transaction.
    pub fn with_settled_amount(
        mut self,
        settled_amount: &str,
    ) -> Result<Self, CommerceServiceError> {
        self.settled_amount = Some(required_text("settled_amount", settled_amount)?);
        Ok(self)
    }
}

impl ReleaseAccountHoldCommand {
    pub fn new(
        tenant_id: &str,
        hold_id: &str,
        request_no: &str,
        idempotency_key: &str,
    ) -> Result<Self, CommerceServiceError> {
        Ok(Self {
            tenant_id: required_text("tenant_id", tenant_id)?,
            organization_id: None,
            hold_id: required_text("hold_id", hold_id)?,
            request_no: required_text("request_no", request_no)?,
            idempotency_key: required_text("idempotency_key", idempotency_key)?,
        })
    }

    pub fn with_organization_id(mut self, organization_id: &str) -> Result<Self, CommerceServiceError> {
        self.organization_id = Some(required_text("organization_id", organization_id)?);
        Ok(self)
    }
}

impl CreateAccountTransferCommand {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        tenant_id: &str,
        organization_id: Option<&str>,
        from_account_id: &str,
        to_account_id: &str,
        owner_user_id: &str,
        asset_type: CommerceAccountAssetType,
        amount: CommerceMoney,
        business_type: &str,
        business_no: &str,
        request_no: &str,
        idempotency_key: &str,
    ) -> Result<Self, CommerceServiceError> {
        Ok(Self {
            tenant_id: required_text("tenant_id", tenant_id)?,
            organization_id: optional_text(organization_id),
            from_account_id: required_text("from_account_id", from_account_id)?,
            to_account_id: required_text("to_account_id", to_account_id)?,
            owner_user_id: required_text("owner_user_id", owner_user_id)?,
            asset_type,
            amount,
            business_type: required_text("business_type", business_type)?,
            business_no: required_text("business_no", business_no)?,
            request_no: required_text("request_no", request_no)?,
            idempotency_key: required_text("idempotency_key", idempotency_key)?,
        })
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ExpirePointsLotsCommand {
    pub tenant_id: String,
    pub organization_id: Option<String>,
    pub owner_user_id: Option<String>,
    pub account_id: Option<String>,
    pub request_no: String,
    pub idempotency_key: String,
}

impl ExpirePointsLotsCommand {
    pub fn new(
        tenant_id: &str,
        organization_id: Option<&str>,
        owner_user_id: Option<&str>,
        account_id: Option<&str>,
        request_no: &str,
        idempotency_key: &str,
    ) -> Result<Self, CommerceServiceError> {
        Ok(Self {
            tenant_id: required_text("tenant_id", tenant_id)?,
            organization_id: optional_text(organization_id),
            owner_user_id: optional_text(owner_user_id),
            account_id: optional_text(account_id),
            request_no: required_text("request_no", request_no)?,
            idempotency_key: required_text("idempotency_key", idempotency_key)?,
        })
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ExpireExpiredHoldsCommand {
    pub tenant_id: String,
    pub organization_id: Option<String>,
    pub owner_user_id: Option<String>,
    pub account_id: Option<String>,
    pub request_no: String,
    pub idempotency_key: String,
}

impl ExpireExpiredHoldsCommand {
    pub fn new(
        tenant_id: &str,
        organization_id: Option<&str>,
        owner_user_id: Option<&str>,
        account_id: Option<&str>,
        request_no: &str,
        idempotency_key: &str,
    ) -> Result<Self, CommerceServiceError> {
        Ok(Self {
            tenant_id: required_text("tenant_id", tenant_id)?,
            organization_id: optional_text(organization_id),
            owner_user_id: optional_text(owner_user_id),
            account_id: optional_text(account_id),
            request_no: required_text("request_no", request_no)?,
            idempotency_key: required_text("idempotency_key", idempotency_key)?,
        })
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CreatePreholdCommand {
    pub account_id: String,
    pub amount: CommerceMoney,
    pub idempotency_key: String,
    pub owner_user_id: String,
    pub request_no: String,
    pub tenant_id: String,
}

impl AppendLedgerEntryCommand {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        tenant_id: &str,
        organization_id: Option<&str>,
        account_id: &str,
        owner_user_id: &str,
        asset_type: CommerceAccountAssetType,
        currency_code: Option<&str>,
        direction: CommerceLedgerDirection,
        amount: CommerceMoney,
        business_type: &str,
        transaction_no: &str,
        request_no: &str,
        idempotency_key: &str,
    ) -> Result<Self, CommerceServiceError> {
        Self::with_options(
            tenant_id,
            organization_id,
            account_id,
            owner_user_id,
            asset_type,
            currency_code,
            direction,
            amount,
            business_type,
            transaction_no,
            request_no,
            idempotency_key,
            None,
            None,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn with_options(
        tenant_id: &str,
        organization_id: Option<&str>,
        account_id: &str,
        owner_user_id: &str,
        asset_type: CommerceAccountAssetType,
        currency_code: Option<&str>,
        direction: CommerceLedgerDirection,
        amount: CommerceMoney,
        business_type: &str,
        transaction_no: &str,
        request_no: &str,
        idempotency_key: &str,
        expires_at: Option<&str>,
        reversed_ledger_id: Option<&str>,
    ) -> Result<Self, CommerceServiceError> {
        crate::validation::validate_ledger_business_type(business_type)?;
        Ok(Self {
            account_id: optional_account_id(account_id),
            amount,
            asset_type,
            business_type: required_text("business_type", business_type)?,
            currency_code: optional_text(currency_code),
            direction,
            expires_at: optional_text(expires_at),
            idempotency_key: required_text("idempotency_key", idempotency_key)?,
            organization_id: optional_text(organization_id),
            owner_user_id: required_text("owner_user_id", owner_user_id)?,
            request_no: required_text("request_no", request_no)?,
            reversed_ledger_id: optional_text(reversed_ledger_id),
            tenant_id: required_text("tenant_id", tenant_id)?,
            transaction_no: required_text("transaction_no", transaction_no)?,
            owner_type: None,
            account_purpose: None,
            fencing_key: None,
            fence_resource_id: None,
            token_bank_source_type: None,
            token_bank_source_id: None,
            token_bank_posting_ref: None,
            token_bank_cap_eligible: false,
        })
    }
}

/// Compensates or supersedes one durable credit fulfillment generation.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CompensateLedgerFenceCommand {
    pub tenant_id: String,
    pub organization_id: String,
    pub owner_user_id: String,
    pub resource_id: String,
    pub fencing_key: String,
    pub compensates_idempotency_key: String,
    pub superseded_by_fencing_key: Option<String>,
    pub request_no: String,
    pub idempotency_key: String,
}

impl CompensateLedgerFenceCommand {
    /// Validates the subject, generation, and retry identity before persistence.
    pub fn new(
        tenant_id: &str,
        organization_id: &str,
        owner_user_id: &str,
        resource_id: &str,
        fencing_key: &str,
        compensates_idempotency_key: &str,
        superseded_by_fencing_key: Option<&str>,
        request_no: &str,
        idempotency_key: &str,
    ) -> Result<Self, CommerceServiceError> {
        let fencing_key = required_bounded_text("fencing_key", fencing_key, 200)?;
        let superseded_by_fencing_key = superseded_by_fencing_key
            .map(|key| required_bounded_text("superseded_by_fencing_key", key, 200))
            .transpose()?;
        if superseded_by_fencing_key.as_deref() == Some(fencing_key.as_str()) {
            return Err(CommerceServiceError::validation(
                "superseded_by_fencing_key must differ from fencing_key",
            ));
        }
        Ok(Self {
            tenant_id: required_text("tenant_id", tenant_id)?,
            organization_id: required_text("organization_id", organization_id)?,
            owner_user_id: required_text("owner_user_id", owner_user_id)?,
            resource_id: required_bounded_text("resource_id", resource_id, 200)?,
            fencing_key,
            compensates_idempotency_key: required_bounded_text(
                "compensates_idempotency_key",
                compensates_idempotency_key,
                200,
            )?,
            superseded_by_fencing_key,
            request_no: required_bounded_text("request_no", request_no, 128)?,
            idempotency_key: required_bounded_text("idempotency_key", idempotency_key, 200)?,
        })
    }
}

/// Result of an idempotent fence compensation, including a no-op absent credit.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CompensateLedgerFenceOutcome {
    pub accepted: bool,
    pub replayed: bool,
    pub credit_applied: bool,
    pub compensation_ledger_entry_id: Option<String>,
}

fn optional_account_id(value: &str) -> String {
    value.trim().to_string()
}

fn required_text(field_name: &str, value: &str) -> Result<String, CommerceServiceError> {
    crate::validation::require_non_empty(field_name, value)?;
    Ok(value.trim().to_string())
}

fn required_bounded_text(
    field_name: &str,
    value: &str,
    max_len: usize,
) -> Result<String, CommerceServiceError> {
    let value = required_text(field_name, value)?;
    if value.chars().count() > max_len {
        return Err(CommerceServiceError::validation(format!(
            "{field_name} must not exceed {max_len} characters",
        )));
    }
    Ok(value)
}

fn optional_text(value: Option<&str>) -> Option<String> {
    value
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

/// Creates or supersedes the live policy for one (scope, priority) pair.
///
/// A policy is versioned rather than mutated: the writer closes the previous
/// revision and inserts the next one, so an audit trail and a one-click rollback
/// both follow from the rows themselves.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct UpsertBillingPolicyCommand {
    pub tenant_id: String,
    pub organization_id: Option<String>,
    pub scope_type: i16,
    pub scope_id: String,
    pub priority: i32,
    pub policy_code: String,
    pub name: String,
    pub params: crate::domain::BillingPolicyParams,
    pub effective_from: Option<String>,
    pub effective_to: Option<String>,
    pub actor_user_id: Option<String>,
}

impl UpsertBillingPolicyCommand {
    /// Validates the command before any row is touched.
    pub fn validate(&self) -> Result<(), CommerceServiceError> {
        crate::validation::require_non_empty("policy_code", &self.policy_code)?;
        crate::validation::require_non_empty("name", &self.name)?;
        if self.scope_type != crate::queries::BILLING_POLICY_SCOPE_PLATFORM {
            if self.scope_id.trim().is_empty() {
                return Err(CommerceServiceError::validation(
                    "scope_id is required for a non-platform scope",
                ));
            }
            // `0` is the tenant-global sentinel, never a user/API-key/tenant/
            // organization subject id. Rejecting it at write time removes a
            // scoped row that resolution could later never legitimately match.
            let scope_id = self.scope_id.trim().parse::<i64>().map_err(|_| {
                CommerceServiceError::validation("scope_id must be a positive integer subject id")
            })?;
            if scope_id <= 0 {
                return Err(CommerceServiceError::validation(
                    "scope_id must be a positive integer subject id for a non-platform scope",
                ));
            }
        }
        // The table enforces `effective_to > effective_from`; checking it here turns
        // an inverted window into a validation error instead of a storage failure
        // that the caller cannot interpret.
        if let (Some(from), Some(to)) =
            (self.effective_from.as_deref(), self.effective_to.as_deref())
        {
            if !from.trim().is_empty() && !to.trim().is_empty() && to <= from {
                return Err(CommerceServiceError::validation(
                    "effective_to must be later than effective_from",
                ));
            }
        }
        self.params.validate()
    }
}

/// Enables or retires one stored policy revision.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SetBillingPolicyStatusCommand {
    pub tenant_id: String,
    pub policy_id: String,
    pub status: i16,
    pub actor_user_id: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn command(from: Option<&str>, to: Option<&str>) -> UpsertBillingPolicyCommand {
        UpsertBillingPolicyCommand {
            tenant_id: "100001".to_owned(),
            organization_id: None,
            scope_type: crate::queries::BILLING_POLICY_SCOPE_USER,
            scope_id: "5001".to_owned(),
            priority: 100,
            policy_code: "user-policy".to_owned(),
            name: "User policy".to_owned(),
            params: crate::domain::BillingPolicyParams::default(),
            effective_from: from.map(str::to_owned),
            effective_to: to.map(str::to_owned),
            actor_user_id: None,
        }
    }

    #[test]
    fn an_inverted_effective_window_is_a_validation_error() {
        // The table would reject this too; failing here keeps the caller out of a
        // storage error they cannot act on.
        let error = command(Some("2026-12-01T00:00:00Z"), Some("2026-11-01T00:00:00Z"))
            .validate()
            .expect_err("an inverted window must be rejected");
        assert!(
            error.message().contains("effective_to"),
            "unexpected message: {}",
            error.message()
        );
    }

    #[test]
    fn an_equal_effective_window_is_rejected() {
        assert!(
            command(Some("2026-12-01T00:00:00Z"), Some("2026-12-01T00:00:00Z"))
                .validate()
                .is_err()
        );
    }

    #[test]
    fn a_valid_or_open_effective_window_is_accepted() {
        command(Some("2026-11-01T00:00:00Z"), Some("2026-12-01T00:00:00Z"))
            .validate()
            .expect("an ordered window is valid");
        command(Some("2026-11-01T00:00:00Z"), None)
            .validate()
            .expect("an open-ended window is valid");
        command(None, None).validate().expect("no window is valid");
    }

    #[test]
    fn a_non_platform_scope_requires_a_scope_id() {
        let mut blank = command(None, None);
        blank.scope_id = "   ".to_owned();
        assert!(blank.validate().is_err());
    }

    #[test]
    fn a_non_platform_scope_rejects_the_zero_sentinel_subject_id() {
        let mut zero = command(None, None);
        zero.scope_id = "0".to_owned();
        assert!(zero.validate().is_err());
        for scope_type in [
            crate::queries::BILLING_POLICY_SCOPE_USER,
            crate::queries::BILLING_POLICY_SCOPE_API_KEY,
        ] {
            let mut scoped = command(None, None);
            scoped.scope_type = scope_type;
            scoped.scope_id = "0".to_owned();
            assert!(
                scoped.validate().is_err(),
                "scope_type {scope_type} must reject scope_id 0"
            );
        }
    }
}
