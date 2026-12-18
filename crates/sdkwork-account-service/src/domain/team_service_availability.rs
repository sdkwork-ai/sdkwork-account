//! Account-owned enterprise team service availability.
//!
//! A team organization's paid service is available when either:
//!
//! * its live account billing policy explicitly resolves to
//!   [`ChargeMode::Byok`](sdkwork_contract_service::ChargeMode::Byok), or
//! * the organization Token Bank wallet has positive usable (unexpired,
//!   unreserved) Credits.
//!
//! Other funding modes (credit line, postpaid invoice, plan allowance, free
//! trial) do not make a team organization service-available on their own.
//! The account domain owns this read so dependants never recompute Credits
//! from `acct_*` tables.

/// Result of reading account-owned service availability for one team
/// organization.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum TeamServiceAvailability {
    /// Positive usable Token Bank Credits exist.
    CreditsAvailable { usable_points: i64 },
    /// The resolved account billing policy explicitly classifies the
    /// organization as BYOK; no Credits are required.
    ByokExempt,
    /// No usable Token Bank Credits exist and the policy is not BYOK.
    NoUsableCredits,
}
