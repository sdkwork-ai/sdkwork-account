# SDKWork Account Changelog

Status: active
Owner: SDKWork maintainers
Specs: DOCUMENTATION_SPEC.md, RELEASE_SPEC.md

## Unreleased

### Added

- Added the shared `PromotionCodeRedemptionFailure` catalog (`61101`–`61118`)
  and an optional typed coupon-redemption failure on `CommerceServiceError`.
  Order and promotion services can now carry the stable public code across the
  service/repository boundary instead of re-classifying messages at each route.

The public API authority documentation lives in
`sdkwork-order/docs/changelogs/CHANGELOG.md` and
`sdkwork-promotion/docs/changelogs/CHANGELOG.md`.

### Verification

- `cargo test -p sdkwork-contract-service`
