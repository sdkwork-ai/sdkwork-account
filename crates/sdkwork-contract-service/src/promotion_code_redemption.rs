//! Stable, public failure taxonomy for coupon-code redemption.
//!
//! The owning APIs (`sdkwork-order-app-api` and `sdkwork-promotion-app-api`)
//! publish these codes on `ProblemDetail.code`. They are domain codes in the
//! `60000`-`69999` range required by `API_SPEC.md` section 15.3, so a client can
//! branch on a stable number instead of parsing human-readable text.
//!
//! The same catalog is the source for the support-facing
//! `promotion_code_redemption_attempt.failure_code` ledger taxonomy. Keeping the
//! wire code, HTTP status, title, user-safe detail, i18n key, retry hint, and
//! ledger code together prevents the API and support evidence from drifting.

/// Public coupon-code redemption failure codes.
///
/// Codes occupy a dedicated `611xx` block so they never collide with platform
/// result codes or the unrelated WeChat `610xx` failure codes.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(i32)]
pub enum PromotionCodeRedemptionFailure {
    /// No usable code exists for the caller's tenant and current organization.
    CodeUnavailable = 61101,
    /// The code is valid, but it belongs to a different organization.
    CodeOrganizationMismatch = 61102,
    /// The code exists but its validity window has not started.
    CodeNotStarted = 61103,
    /// The code existed but its validity window has ended.
    CodeExpired = 61104,
    /// The code is not active (disabled, voided, or otherwise unavailable).
    CodeDisabled = 61105,
    /// Campaign stock or the code-level issue cap has been exhausted.
    IssueLimitReached = 61106,
    /// Another account already redeemed this single-use code.
    CodeAlreadyRedeemed = 61107,
    /// This account already redeemed this single-use code.
    CodeAlreadyRedeemedBySubject = 61108,
    /// This account reached the campaign's per-user redemption cap.
    SubjectLimitReached = 61109,
    /// The idempotency key is bound to a different coupon request.
    IdempotencyConflict = 61110,
    /// Another request with the same idempotency key is still running.
    RedemptionInProgress = 61111,
    /// The offer's coupon benefit is invalid or cannot be applied.
    BenefitInvalid = 61112,
    /// The caller exceeded the failed-redemption rate limit.
    RateLimited = 61113,
    /// A coupon already in the caller's wallet is no longer redeemable.
    ClaimedCouponNotRedeemable = 61114,
    /// A coupon already in the caller's wallet has expired.
    ClaimedCouponExpired = 61115,
    /// The account does not satisfy the campaign's audience rule.
    AudienceNotEligible = 61116,
    /// The coupon was consumed, but benefit delivery failed after redemption.
    /// Retrying the same idempotent request is safe.
    BenefitDeliveryFailed = 61117,
    /// The server-side benefit changed between preview and redemption.
    BenefitChanged = 61118,
    /// The coupon is city-restricted and the caller supplied no city code.
    CityRequired = 61119,
    /// The supplied city is outside the coupon's configured city scope.
    CityNotEligible = 61120,
}

impl PromotionCodeRedemptionFailure {
    /// Complete catalog; tests assert every entry has distinct code and ledger
    /// metadata and that the documented message table covers the whole set.
    pub const ALL: [Self; 20] = [
        Self::CodeUnavailable,
        Self::CodeOrganizationMismatch,
        Self::CodeNotStarted,
        Self::CodeExpired,
        Self::CodeDisabled,
        Self::IssueLimitReached,
        Self::CodeAlreadyRedeemed,
        Self::CodeAlreadyRedeemedBySubject,
        Self::SubjectLimitReached,
        Self::IdempotencyConflict,
        Self::RedemptionInProgress,
        Self::BenefitInvalid,
        Self::RateLimited,
        Self::ClaimedCouponNotRedeemable,
        Self::ClaimedCouponExpired,
        Self::AudienceNotEligible,
        Self::BenefitDeliveryFailed,
        Self::BenefitChanged,
        Self::CityRequired,
        Self::CityNotEligible,
    ];

    pub const fn code(self) -> i32 {
        self as i32
    }

    /// Stable symbolic name for docs and generated contract descriptions.
    pub const fn symbol(self) -> &'static str {
        match self {
            Self::CodeUnavailable => "PROMOTION_CODE_UNAVAILABLE",
            Self::CodeOrganizationMismatch => "PROMOTION_CODE_ORGANIZATION_MISMATCH",
            Self::CodeNotStarted => "PROMOTION_CODE_NOT_STARTED",
            Self::CodeExpired => "PROMOTION_CODE_EXPIRED",
            Self::CodeDisabled => "PROMOTION_CODE_DISABLED",
            Self::IssueLimitReached => "PROMOTION_CODE_ISSUE_LIMIT_REACHED",
            Self::CodeAlreadyRedeemed => "PROMOTION_CODE_ALREADY_REDEEMED",
            Self::CodeAlreadyRedeemedBySubject => "PROMOTION_CODE_ALREADY_REDEEMED_BY_SUBJECT",
            Self::SubjectLimitReached => "PROMOTION_CODE_SUBJECT_LIMIT_REACHED",
            Self::IdempotencyConflict => "PROMOTION_CODE_IDEMPOTENCY_CONFLICT",
            Self::RedemptionInProgress => "PROMOTION_CODE_REDEMPTION_IN_PROGRESS",
            Self::BenefitInvalid => "PROMOTION_CODE_BENEFIT_INVALID",
            Self::RateLimited => "PROMOTION_CODE_RATE_LIMITED",
            Self::ClaimedCouponNotRedeemable => "PROMOTION_CLAIMED_COUPON_NOT_REDEEMABLE",
            Self::ClaimedCouponExpired => "PROMOTION_CLAIMED_COUPON_EXPIRED",
            Self::AudienceNotEligible => "PROMOTION_CODE_AUDIENCE_NOT_ELIGIBLE",
            Self::BenefitDeliveryFailed => "PROMOTION_CODE_BENEFIT_DELIVERY_FAILED",
            Self::BenefitChanged => "PROMOTION_CODE_BENEFIT_CHANGED",
            Self::CityRequired => "PROMOTION_CODE_CITY_REQUIRED",
            Self::CityNotEligible => "PROMOTION_CODE_CITY_NOT_ELIGIBLE",
        }
    }

    /// HTTP status that belongs with the code. Domain codes are allowed to
    /// carry any appropriate 4xx/5xx status; the pair is part of the contract.
    pub const fn http_status(self) -> u16 {
        match self {
            Self::RateLimited => 429,
            Self::BenefitDeliveryFailed => 503,
            Self::BenefitInvalid => 422,
            _ => 409,
        }
    }

    pub const fn title(self) -> &'static str {
        match self {
            Self::CodeUnavailable => "Coupon code unavailable",
            Self::CodeOrganizationMismatch => "Coupon belongs to another organization",
            Self::CodeNotStarted => "Coupon not active yet",
            Self::CodeExpired => "Coupon expired",
            Self::CodeDisabled => "Coupon disabled",
            Self::IssueLimitReached => "Coupon redemption limit reached",
            Self::CodeAlreadyRedeemed => "Coupon already redeemed",
            Self::CodeAlreadyRedeemedBySubject => "Coupon already redeemed by this account",
            Self::SubjectLimitReached => "Account redemption limit reached",
            Self::IdempotencyConflict => "Coupon idempotency conflict",
            Self::RedemptionInProgress => "Coupon redemption in progress",
            Self::BenefitInvalid => "Coupon benefit invalid",
            Self::RateLimited => "Coupon redemption rate limited",
            Self::ClaimedCouponNotRedeemable => "Wallet coupon not redeemable",
            Self::ClaimedCouponExpired => "Wallet coupon expired",
            Self::AudienceNotEligible => "Coupon audience not eligible",
            Self::BenefitDeliveryFailed => "Coupon redeemed but benefit not delivered",
            Self::BenefitChanged => "Coupon benefit changed",
            Self::CityRequired => "Coupon city required",
            Self::CityNotEligible => "Coupon not available in this city",
        }
    }

    /// Client-safe explanation. It never includes another tenant's or
    /// organization's identifiers and never echoes the submitted code.
    pub const fn detail(self) -> &'static str {
        match self {
            Self::CodeUnavailable => {
                "The coupon code is invalid or unavailable for this account and scope."
            }
            Self::CodeOrganizationMismatch => {
                "This coupon belongs to a different organization. Switch to the organization that issued it and try again."
            }
            Self::CodeNotStarted => {
                "This coupon is not active yet. Try again after its validity period begins."
            }
            Self::CodeExpired => "This coupon has expired.",
            Self::CodeDisabled => "This coupon has been disabled and can no longer be redeemed.",
            Self::IssueLimitReached => "This coupon has reached its redemption limit.",
            Self::CodeAlreadyRedeemed => "This coupon has already been redeemed.",
            Self::CodeAlreadyRedeemedBySubject => {
                "This coupon has already been redeemed by this account."
            }
            Self::SubjectLimitReached => {
                "This account has reached the redemption limit for this coupon."
            }
            Self::IdempotencyConflict => {
                "This Idempotency-Key was already used with a different coupon request."
            }
            Self::RedemptionInProgress => {
                "Another redemption request for this Idempotency-Key is still in progress. Retry shortly."
            }
            Self::BenefitInvalid => {
                "This coupon's benefit configuration is invalid. Please contact support."
            }
            Self::RateLimited => "Too many coupon redemption attempts. Try again later.",
            Self::ClaimedCouponNotRedeemable => {
                "The coupon in this account's wallet is no longer redeemable."
            }
            Self::ClaimedCouponExpired => "The coupon in this account's wallet has expired.",
            Self::AudienceNotEligible => "This account is not eligible for this coupon.",
            Self::BenefitDeliveryFailed => {
                "The coupon was consumed and the order was created, but the benefit was not delivered. Retry with the same Idempotency-Key; retrying will not consume another coupon."
            }
            Self::BenefitChanged => {
                "The coupon benefit changed before it could be redeemed. Refresh the coupon and try again."
            }
            Self::CityRequired => {
                "This coupon can only be redeemed in supported cities. Provide the current city code and try again."
            }
            Self::CityNotEligible => "This coupon is not available for the provided city.",
        }
    }

    /// Stable localization hook exposed on `ProblemDetail.i18nKey`.
    ///
    /// The benefit-delivery key is the existing client contract and must stay
    /// stable so already-deployed clients continue to recognize the
    /// post-consumption state while they migrate from `50302` to `61117`.
    pub const fn i18n_key(self) -> &'static str {
        match self {
            Self::BenefitDeliveryFailed => "orders.coupon_redemptions.benefit_delivery_failed",
            Self::CodeUnavailable => "errors.result.61101",
            Self::CodeOrganizationMismatch => "errors.result.61102",
            Self::CodeNotStarted => "errors.result.61103",
            Self::CodeExpired => "errors.result.61104",
            Self::CodeDisabled => "errors.result.61105",
            Self::IssueLimitReached => "errors.result.61106",
            Self::CodeAlreadyRedeemed => "errors.result.61107",
            Self::CodeAlreadyRedeemedBySubject => "errors.result.61108",
            Self::SubjectLimitReached => "errors.result.61109",
            Self::IdempotencyConflict => "errors.result.61110",
            Self::RedemptionInProgress => "errors.result.61111",
            Self::BenefitInvalid => "errors.result.61112",
            Self::RateLimited => "errors.result.61113",
            Self::ClaimedCouponNotRedeemable => "errors.result.61114",
            Self::ClaimedCouponExpired => "errors.result.61115",
            Self::AudienceNotEligible => "errors.result.61116",
            Self::BenefitChanged => "errors.result.61118",
            Self::CityRequired => "errors.result.61119",
            Self::CityNotEligible => "errors.result.61120",
        }
    }

    /// Stable string stored in the support evidence ledger
    /// (`promotion_code_redemption_attempt.failure_code`).
    pub const fn ledger_code(self) -> &'static str {
        match self {
            Self::CodeUnavailable => "code_unavailable",
            Self::CodeOrganizationMismatch => "code_organization_mismatch",
            Self::CodeNotStarted => "code_not_started",
            Self::CodeExpired => "code_expired",
            Self::CodeDisabled => "code_disabled",
            Self::IssueLimitReached => "issue_limit_reached",
            Self::CodeAlreadyRedeemed => "code_already_redeemed",
            Self::CodeAlreadyRedeemedBySubject => "code_already_redeemed_by_subject",
            Self::SubjectLimitReached => "per_user_limit_reached",
            Self::IdempotencyConflict => "idempotency_conflict",
            Self::RedemptionInProgress => "redemption_in_progress",
            Self::BenefitInvalid => "benefit_invalid",
            Self::RateLimited => "rate_limited",
            Self::ClaimedCouponNotRedeemable => "coupon_not_redeemable",
            Self::ClaimedCouponExpired => "coupon_expired",
            Self::AudienceNotEligible => "audience_not_eligible",
            Self::BenefitDeliveryFailed => "benefit_delivery_failed",
            Self::BenefitChanged => "benefit_changed",
            Self::CityRequired => "city_required",
            Self::CityNotEligible => "city_not_eligible",
        }
    }

    /// Whether repeating the same idempotent request may later succeed.
    pub const fn retryable(self) -> bool {
        matches!(
            self,
            Self::CodeNotStarted
                | Self::RedemptionInProgress
                | Self::RateLimited
                | Self::BenefitDeliveryFailed
        )
    }

    /// Maps the internal guard message to its public code.
    ///
    /// The redemption guards are the only producers of these exact messages.
    /// This table is the single allowed message-based boundary: below the
    /// repository every caller consumes the stamped enum, never raw text.
    pub fn from_rejection_message(message: &str) -> Option<Self> {
        match message {
            "promotion code is invalid or unavailable" => Some(Self::CodeUnavailable),
            "promotion code belongs to a different organization" => {
                Some(Self::CodeOrganizationMismatch)
            }
            "promotion code is not active yet" => Some(Self::CodeNotStarted),
            "promotion code has expired" => Some(Self::CodeExpired),
            "promotion code is disabled" => Some(Self::CodeDisabled),
            "promotion code has reached its issue limit" => Some(Self::IssueLimitReached),
            "promotion code has already been redeemed" => Some(Self::CodeAlreadyRedeemed),
            "promotion code was already redeemed by this account" => {
                Some(Self::CodeAlreadyRedeemedBySubject)
            }
            "promotion code subject receive limit has been reached" => {
                Some(Self::SubjectLimitReached)
            }
            "idempotency key was used with a different promotion code redemption request" => {
                Some(Self::IdempotencyConflict)
            }
            "coupon redemption request was replayed with a different code" => {
                Some(Self::IdempotencyConflict)
            }
            "idempotency key was replayed with a different coupon code" => {
                Some(Self::IdempotencyConflict)
            }
            "another promotion code redemption request is in progress for this idempotency key" => {
                Some(Self::RedemptionInProgress)
            }
            "too many coupon redemption attempts; try again later" => Some(Self::RateLimited),
            "claimed user coupon is no longer redeemable" => Some(Self::ClaimedCouponNotRedeemable),
            "claimed user coupon has expired" => Some(Self::ClaimedCouponExpired),
            "promotion coupon audience is not eligible" => Some(Self::AudienceNotEligible),
            "coupon benefit changed before fulfillment" => Some(Self::BenefitChanged),
            "promotion code requires a cityCode to redeem" => Some(Self::CityRequired),
            "promotion code is not available in this city" => Some(Self::CityNotEligible),
            _ => None,
        }
    }

    /// Resolves a numeric wire code back to its catalog member.
    pub const fn from_code(code: i32) -> Option<Self> {
        match code {
            61101 => Some(Self::CodeUnavailable),
            61102 => Some(Self::CodeOrganizationMismatch),
            61103 => Some(Self::CodeNotStarted),
            61104 => Some(Self::CodeExpired),
            61105 => Some(Self::CodeDisabled),
            61106 => Some(Self::IssueLimitReached),
            61107 => Some(Self::CodeAlreadyRedeemed),
            61108 => Some(Self::CodeAlreadyRedeemedBySubject),
            61109 => Some(Self::SubjectLimitReached),
            61110 => Some(Self::IdempotencyConflict),
            61111 => Some(Self::RedemptionInProgress),
            61112 => Some(Self::BenefitInvalid),
            61113 => Some(Self::RateLimited),
            61114 => Some(Self::ClaimedCouponNotRedeemable),
            61115 => Some(Self::ClaimedCouponExpired),
            61116 => Some(Self::AudienceNotEligible),
            61117 => Some(Self::BenefitDeliveryFailed),
            61118 => Some(Self::BenefitChanged),
            61119 => Some(Self::CityRequired),
            61120 => Some(Self::CityNotEligible),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn catalog_ids_are_unique_domain_codes_and_round_trip() {
        let mut codes = BTreeSet::new();
        let mut symbols = BTreeSet::new();
        let mut ledger_codes = BTreeSet::new();
        for failure in PromotionCodeRedemptionFailure::ALL {
            assert!((60000..=69999).contains(&failure.code()));
            assert!(
                codes.insert(failure.code()),
                "duplicate code {}",
                failure.code()
            );
            assert!(symbols.insert(failure.symbol()), "duplicate symbol");
            assert!(
                ledger_codes.insert(failure.ledger_code()),
                "duplicate ledger code"
            );
            assert_eq!(
                PromotionCodeRedemptionFailure::from_code(failure.code()),
                Some(failure)
            );
            assert!(!failure.title().trim().is_empty());
            assert!(!failure.detail().trim().is_empty());
            assert!(!failure.i18n_key().trim().is_empty());
        }
    }

    #[test]
    fn failure_statuses_use_only_supported_http_families() {
        for failure in PromotionCodeRedemptionFailure::ALL {
            let status = failure.http_status();
            assert!(
                matches!(status, 409 | 422 | 429 | 503),
                "{} must have an explicit supported status",
                failure.symbol()
            );
        }
    }

    #[test]
    fn every_redemption_guard_message_maps_to_a_catalog_code() {
        let messages = [
            ("promotion code is invalid or unavailable", 61101),
            ("promotion code belongs to a different organization", 61102),
            ("promotion code is not active yet", 61103),
            ("promotion code has expired", 61104),
            ("promotion code is disabled", 61105),
            ("promotion code has reached its issue limit", 61106),
            ("promotion code has already been redeemed", 61107),
            ("promotion code was already redeemed by this account", 61108),
            (
                "promotion code subject receive limit has been reached",
                61109,
            ),
            (
                "idempotency key was used with a different promotion code redemption request",
                61110,
            ),
            (
                "another promotion code redemption request is in progress for this idempotency key",
                61111,
            ),
            (
                "too many coupon redemption attempts; try again later",
                61113,
            ),
            ("claimed user coupon is no longer redeemable", 61114),
            ("claimed user coupon has expired", 61115),
            ("promotion coupon audience is not eligible", 61116),
            ("coupon benefit changed before fulfillment", 61118),
            (
                "coupon redemption request was replayed with a different code",
                61110,
            ),
            (
                "idempotency key was replayed with a different coupon code",
                61110,
            ),
            ("promotion code requires a cityCode to redeem", 61119),
            ("promotion code is not available in this city", 61120),
        ];
        for (message, code) in messages {
            assert_eq!(
                PromotionCodeRedemptionFailure::from_rejection_message(message).map(|f| f.code()),
                Some(code),
                "unmapped guard message: {message}"
            );
        }
    }

    #[test]
    fn service_error_carries_the_typed_failure_without_changing_flavour() {
        let error = crate::CommerceServiceError::conflict(
            "promotion code belongs to a different organization",
        )
        .with_promotion_code_redemption_failure(
            PromotionCodeRedemptionFailure::CodeOrganizationMismatch,
        );
        assert_eq!(error.kind(), &crate::CommerceServiceErrorKind::Conflict);
        assert_eq!(error.code(), "conflict");
        assert_eq!(
            error.promotion_code_redemption_failure(),
            Some(PromotionCodeRedemptionFailure::CodeOrganizationMismatch)
        );
        assert_eq!(
            error
                .promotion_code_redemption_failure()
                .map(|failure| failure.code()),
            Some(61102)
        );

        let untagged = crate::CommerceServiceError::conflict("not a coupon failure");
        assert_eq!(untagged.promotion_code_redemption_failure(), None);
    }
}
