use std::future::Future;
use std::pin::Pin;

use crate::{
    AccountLedgerQuery, AccountSummary, AccountSummaryQuery, AppendLedgerEntryCommand,
    AppendLedgerEntryOutcome, BillingAuthorizationQuery, BillingHistoryItem,
    BillingHistoryListQuery, BillingPolicyItem, BillingPolicyResolveQuery,
    CapTokenBankLotSourceCommand, CapTokenBankLotSourceOutcome, CompensateLedgerFenceCommand,
    CompensateLedgerFenceOutcome, ExpireTokenBankLotsCommand, ExpireTokenBankLotsOutcome,
    GrantTokenBankLotCommand, GrantTokenBankLotOutcome, LedgerEntryDraft, StoreListPage,
    TeamServiceAvailability, TeamServiceAvailabilityQuery,
    WalletAccountItem, WalletAccountListQuery, WalletOperation, WalletOperationQuery,
    WalletOverview, WalletTransactionDetailQuery, WalletTransactionItem,
    WalletTransactionListQuery,
};
use sdkwork_contract_service::CommerceRequestHash;
use sdkwork_contract_service::CommerceServiceError;

pub trait AccountRepositoryPort {
    fn retrieve_summary(
        &self,
        query: &AccountSummaryQuery,
    ) -> Result<AccountSummary, CommerceServiceError>;

    fn append_ledger_entry(&self, draft: &LedgerEntryDraft) -> Result<(), CommerceServiceError>;
}

pub trait AccountWalletReadPort {
    fn retrieve_summary(
        &self,
        query: &AccountLedgerQuery,
    ) -> Result<AccountSummary, CommerceServiceError>;

    fn list_wallet_accounts(
        &self,
        query: &WalletAccountListQuery,
    ) -> Result<Vec<WalletAccountItem>, CommerceServiceError>;

    fn retrieve_wallet_overview(
        &self,
        query: &WalletAccountListQuery,
    ) -> Result<WalletOverview, CommerceServiceError>;

    fn list_wallet_transactions(
        &self,
        query: &WalletTransactionListQuery,
    ) -> Result<StoreListPage<WalletTransactionItem>, CommerceServiceError>;

    fn retrieve_wallet_transaction(
        &self,
        query: &WalletTransactionDetailQuery,
    ) -> Result<Option<WalletTransactionItem>, CommerceServiceError>;

    fn retrieve_wallet_operation(
        &self,
        query: &WalletOperationQuery,
    ) -> Result<Option<WalletOperation>, CommerceServiceError>;
}

pub trait AccountLedgerWritePort {
    fn append_ledger_entry(
        &self,
        command: &AppendLedgerEntryCommand,
        request_hash: &CommerceRequestHash,
    ) -> Result<AppendLedgerEntryOutcome, CommerceServiceError>;
}

/// Async ledger append boundary for dependent services that settle against
/// the account ledger from their own async flows (e.g. Cloud Router usage
/// settlement). Repository implementations own the concrete connection; the
/// consumer depends on this port only.
pub type AccountLedgerAppendFuture<'a> = Pin<
    Box<dyn Future<Output = Result<AppendLedgerEntryOutcome, CommerceServiceError>> + Send + 'a>,
>;

pub trait AccountLedgerAppendPort: Send + Sync + std::fmt::Debug {
    fn append_ledger_entry<'a>(
        &'a self,
        command: AppendLedgerEntryCommand,
        request_hash: CommerceRequestHash,
    ) -> AccountLedgerAppendFuture<'a>;
}

/// Async, transactionally fenced compensation of a cross-service ledger credit.
pub type AccountLedgerFenceCompensationFuture<'a> = Pin<
    Box<
        dyn Future<Output = Result<CompensateLedgerFenceOutcome, CommerceServiceError>> + Send + 'a,
    >,
>;

pub trait AccountLedgerFenceCompensationPort: Send + Sync + std::fmt::Debug {
    fn compensate_ledger_fence<'a>(
        &'a self,
        command: CompensateLedgerFenceCommand,
        request_hash: CommerceRequestHash,
    ) -> AccountLedgerFenceCompensationFuture<'a>;
}

pub trait BillingHistoryReadPort {
    fn list_billing_history(
        &self,
        query: &BillingHistoryListQuery,
    ) -> Result<StoreListPage<BillingHistoryItem>, CommerceServiceError>;
}

pub const ACCOUNT_REPOSITORY_PORT: &str = "account.repository";
pub const ACCOUNT_WALLET_READ_PORT: &str = "account.wallet.read";
pub const ACCOUNT_LEDGER_WRITE_PORT: &str = "account.ledger.write";
pub const ACCOUNT_LEDGER_APPEND_PORT: &str = "account.ledger.append";
pub const ACCOUNT_LEDGER_FENCE_COMPENSATION_PORT: &str = "account.ledger.fence.compensation";
pub const BILLING_HISTORY_READ_PORT: &str = "billing.history.read";
pub const IDEMPOTENCY_REPOSITORY_PORT: &str = "idempotency.repository";

/// Async billing-policy resolution boundary.
///
/// The routing runtime links this crate and resolves the funding policy for each
/// invocation on its own async path, so the port is async exactly like
/// [`AccountLedgerAppendPort`]: the repository owns the connection, the consumer
/// depends on this trait only, and neither side learns about the other's storage.
pub type BillingPolicyResolveFuture<'a> = Pin<
    Box<dyn Future<Output = Result<Option<BillingPolicyItem>, CommerceServiceError>> + Send + 'a>,
>;

pub trait BillingPolicyResolvePort: Send + Sync + std::fmt::Debug {
    fn resolve_billing_policy<'a>(
        &'a self,
        query: BillingPolicyResolveQuery,
    ) -> BillingPolicyResolveFuture<'a>;
}

pub const BILLING_POLICY_RESOLVE_PORT: &str = "billing.policy.resolve";
pub const BILLING_POLICY_STORE_PORT: &str = "billing.policy.store";

pub type TokenBankLotGrantFuture<'a> = Pin<
    Box<dyn Future<Output = Result<GrantTokenBankLotOutcome, CommerceServiceError>> + Send + 'a>,
>;
pub type TokenBankLotCapFuture<'a> = Pin<
    Box<
        dyn Future<Output = Result<CapTokenBankLotSourceOutcome, CommerceServiceError>> + Send + 'a,
    >,
>;
pub type TokenBankLotExpireFuture<'a> = Pin<
    Box<dyn Future<Output = Result<ExpireTokenBankLotsOutcome, CommerceServiceError>> + Send + 'a>,
>;

/// Async Token Bank lot boundary for other modules (for example membership
/// issuing seat credits and capping a subscription cycle). The repository owns
/// the connection and transaction; callers only issue typed commands.
pub trait AccountTokenBankLotPort: Send + Sync + std::fmt::Debug {
    fn grant_token_bank_lot<'a>(
        &'a self,
        command: GrantTokenBankLotCommand,
        request_hash: CommerceRequestHash,
    ) -> TokenBankLotGrantFuture<'a>;

    fn cap_token_bank_lot_source<'a>(
        &'a self,
        command: CapTokenBankLotSourceCommand,
        request_hash: CommerceRequestHash,
    ) -> TokenBankLotCapFuture<'a>;

    fn expire_token_bank_lots<'a>(
        &'a self,
        command: ExpireTokenBankLotsCommand,
        request_hash: CommerceRequestHash,
    ) -> TokenBankLotExpireFuture<'a>;
}

pub const ACCOUNT_TOKEN_BANK_LOT_PORT: &str = "account.token_bank.lot";

/// Async admission boundary.
///
/// The routing runtime links this crate and asks the account side to decide one
/// request: the account side resolves the funding policy, reads the wallet
/// snapshot and applies [`crate::domain::authorize`], so neither side duplicates
/// the funding rules.
pub type BillingAdmissionFuture<'a> =
    Pin<Box<dyn Future<Output = Result<BillingAdmission, CommerceServiceError>> + Send + 'a>>;

pub use sdkwork_contract_service::BillingAdmission;

pub trait BillingAdmissionPort: Send + Sync + std::fmt::Debug {
    fn authorize_billing<'a>(
        &'a self,
        query: BillingAuthorizationQuery,
    ) -> BillingAdmissionFuture<'a>;
}

pub const BILLING_ADMISSION_PORT: &str = "billing.admission";

/// Async account-owned team service availability boundary.
///
/// Consumers (for example membership seat allocation) ask the account domain
/// instead of reading Token Bank lots or billing-policy rows themselves.
pub type TeamServiceAvailabilityFuture<'a> = Pin<
    Box<
        dyn Future<Output = Result<TeamServiceAvailability, CommerceServiceError>> + Send + 'a,
    >,
>;

pub trait TeamServiceAvailabilityPort: Send + Sync + std::fmt::Debug {
    fn team_service_availability<'a>(
        &'a self,
        query: TeamServiceAvailabilityQuery,
    ) -> TeamServiceAvailabilityFuture<'a>;
}

pub const TEAM_SERVICE_AVAILABILITY_PORT: &str = "team.service.availability";
