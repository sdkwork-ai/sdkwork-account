use sdkwork_contract_service::{CommerceMoney, CommerceServiceError};

use super::{optional_text, required_bounded_text, required_text};

/// Source type used by team seat subscription grants. Base and expansion seats
/// for one subscription cycle share `source_id`, so they aggregate into one
/// cap-able pool while keeping distinct posting references.
pub const TOKEN_BANK_LOT_SOURCE_TEAM_SEAT_CREDIT: &str = "team_seat_credit";
/// Source type of the lot that backfills an existing positive Token Bank wallet.
pub const TOKEN_BANK_LOT_SOURCE_OPENING_BALANCE: &str = "opening_balance";

/// Grants Token Bank credit into one source-scoped lot in the same transaction
/// as the ledger entry and the aggregate balance change.
///
/// The pair `(source_type, source_id)` identifies the cap pool. `posting_ref`
/// is the unique business reference of this individual grant; replaying it
/// with a different idempotency key is a conflict rather than a second credit.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct GrantTokenBankLotCommand {
    pub tenant_id: String,
    pub organization_id: Option<String>,
    pub account_id: String,
    pub owner_user_id: String,
    pub owner_type: Option<String>,
    pub account_purpose: Option<String>,
    pub amount: CommerceMoney,
    pub source_type: String,
    pub source_id: String,
    pub posting_ref: String,
    pub expires_at: Option<String>,
    pub cap_eligible: bool,
    pub business_type: String,
    pub transaction_no: String,
    pub request_no: String,
    pub idempotency_key: String,
}

impl GrantTokenBankLotCommand {
    /// Validates the grant identity before persistence.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        tenant_id: &str,
        organization_id: Option<&str>,
        account_id: &str,
        owner_user_id: &str,
        amount: CommerceMoney,
        source_type: &str,
        source_id: &str,
        posting_ref: &str,
        expires_at: Option<&str>,
        transaction_no: &str,
        request_no: &str,
        idempotency_key: &str,
    ) -> Result<Self, CommerceServiceError> {
        Ok(Self {
            tenant_id: required_text("tenant_id", tenant_id)?,
            organization_id: optional_text(organization_id),
            account_id: optional_text(Some(account_id)).unwrap_or_default(),
            owner_user_id: required_text("owner_user_id", owner_user_id)?,
            owner_type: None,
            account_purpose: None,
            amount,
            source_type: required_bounded_text("source_type", source_type, 64)?,
            source_id: required_bounded_text("source_id", source_id, 200)?,
            posting_ref: required_bounded_text("posting_ref", posting_ref, 200)?,
            expires_at: optional_text(expires_at),
            cap_eligible: false,
            business_type: "token_bank_grant".to_owned(),
            transaction_no: required_text("transaction_no", transaction_no)?,
            request_no: required_text("request_no", request_no)?,
            idempotency_key: required_text("idempotency_key", idempotency_key)?,
        })
    }

    /// Marks this source pool as a candidate for source-scoped cap/forfeit.
    /// Paid top-ups, transfers and opening balances stay non-cappable.
    pub fn with_cap_eligible(mut self, cap_eligible: bool) -> Self {
        self.cap_eligible = cap_eligible;
        self
    }

    /// Sets the account subject for non-user wallets (for example ORG/BUDGET).
    pub fn with_account_subject(mut self, owner_type: &str, account_purpose: &str) -> Self {
        self.owner_type = Some(owner_type.to_string());
        self.account_purpose = Some(account_purpose.to_string());
        self
    }

    /// Overrides the canonical business type (`token_bank_grant` by default).
    pub fn with_business_type(mut self, business_type: &str) -> Result<Self, CommerceServiceError> {
        crate::validation::validate_ledger_business_type(business_type)?;
        self.business_type = business_type.trim().to_owned();
        Ok(self)
    }
}

/// Lowers the unreserved remaining amount of one source-scoped lot pool to an
/// absolute target. Outstanding hold reservations are never touched and the
/// lot must have been granted as cap-eligible.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CapTokenBankLotSourceCommand {
    pub tenant_id: String,
    pub organization_id: Option<String>,
    pub account_id: String,
    pub owner_user_id: String,
    pub owner_type: Option<String>,
    pub account_purpose: Option<String>,
    pub source_type: String,
    pub source_id: String,
    /// Absolute target for the sum of unreserved `remaining_amount` of the pool.
    pub target_remaining_amount: CommerceMoney,
    pub request_no: String,
    pub idempotency_key: String,
    pub actor_user_id: Option<String>,
}

impl CapTokenBankLotSourceCommand {
    /// Validates the source-scoped cap request before persistence.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        tenant_id: &str,
        organization_id: Option<&str>,
        account_id: &str,
        owner_user_id: &str,
        source_type: &str,
        source_id: &str,
        target_remaining_amount: CommerceMoney,
        request_no: &str,
        idempotency_key: &str,
    ) -> Result<Self, CommerceServiceError> {
        Ok(Self {
            tenant_id: required_text("tenant_id", tenant_id)?,
            organization_id: optional_text(organization_id),
            account_id: optional_text(Some(account_id)).unwrap_or_default(),
            owner_user_id: required_text("owner_user_id", owner_user_id)?,
            owner_type: None,
            account_purpose: None,
            source_type: required_bounded_text("source_type", source_type, 64)?,
            source_id: required_bounded_text("source_id", source_id, 200)?,
            target_remaining_amount,
            request_no: required_text("request_no", request_no)?,
            idempotency_key: required_text("idempotency_key", idempotency_key)?,
            actor_user_id: None,
        })
    }

    /// Sets the account subject for non-user wallets (for example ORG/BUDGET).
    pub fn with_account_subject(mut self, owner_type: &str, account_purpose: &str) -> Self {
        self.owner_type = Some(owner_type.to_string());
        self.account_purpose = Some(account_purpose.to_string());
        self
    }
}

/// Idempotent expiry processing for Token Bank lots: only the unreserved
/// remaining amount of lots whose `expires_at` has passed is removed.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ExpireTokenBankLotsCommand {
    pub tenant_id: String,
    pub organization_id: Option<String>,
    pub owner_user_id: Option<String>,
    pub account_id: Option<String>,
    pub request_no: String,
    pub idempotency_key: String,
}

impl ExpireTokenBankLotsCommand {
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

/// Account-owned periodic sweep over one verified tenant's due Token Bank
/// lots. The tenant is mandatory; only the wallet-owner filter is optional.
/// A platform worker enumerates tenant ids explicitly and calls this
/// tenant-scoped operation once per tenant, including personal user wallets
/// that the membership service does not own.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SweepExpiredTokenBankLotsCommand {
    pub tenant_id: String,
    pub owner_user_id: Option<String>,
}

impl SweepExpiredTokenBankLotsCommand {
    pub fn new(
        tenant_id: &str,
        owner_user_id: Option<&str>,
    ) -> Result<Self, CommerceServiceError> {
        Ok(Self {
            tenant_id: required_text("tenant_id", tenant_id)?,
            owner_user_id: optional_text(owner_user_id),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn money(value: &str) -> CommerceMoney {
        CommerceMoney::new(value).expect("valid money")
    }

    #[test]
    fn grant_command_requires_a_source_identity_and_defaults_non_cappable() {
        let command = GrantTokenBankLotCommand::new(
            "1",
            Some("2"),
            "",
            "3",
            money("100"),
            "team_seat_credit",
            "sub:cycle",
            "posting-1",
            None,
            "tx-1",
            "request-1",
            "idem-1",
        )
        .expect("valid grant");
        assert_eq!("token_bank_grant", command.business_type);
        assert!(!command.cap_eligible);
        assert!(command.with_cap_eligible(true).cap_eligible);

        let error = GrantTokenBankLotCommand::new(
            "1",
            Some("2"),
            "",
            "3",
            money("100"),
            " ",
            "sub:cycle",
            "posting-1",
            None,
            "tx-1",
            "request-1",
            "idem-1",
        )
        .expect_err("blank source_type must be rejected");
        assert_eq!("validation", error.code());
    }

    #[test]
    fn cap_command_accepts_zero_and_rejects_negative_targets() {
        let zero = CapTokenBankLotSourceCommand::new(
            "1",
            Some("2"),
            "",
            "3",
            "team_seat_credit",
            "sub:cycle",
            money("0"),
            "request-1",
            "idem-1",
        )
        .expect("zero cap target");
        assert_eq!("0", zero.target_remaining_amount.as_str());
        assert!(CommerceMoney::new("-1").is_err());
    }

    #[test]
    fn sweep_command_requires_a_verified_tenant() {
        assert!(SweepExpiredTokenBankLotsCommand::new("   ", None).is_err());
        let command = SweepExpiredTokenBankLotsCommand::new("100001", Some("3001"))
            .expect("tenant-scoped sweep command");
        assert_eq!("100001", command.tenant_id);
        assert_eq!(Some("3001".to_owned()), command.owner_user_id);
    }
}
