/** en-US · commerce/accounts/policy. */
export const accountsAdminPolicy = {
  "title": "Billing policy",
  "subtitle": "A policy only decides where the money comes from and how much one request may reserve; settlement always charges measured usage.",
  "refresh": "Refresh",
  "loading": "Loading billing policies…",
  "retry": "Retry",
  "empty": "No stored policy; the documented platform defaults govern this subject.",
  "failure": "Operation failed",
  "saved": "New policy revision saved",
  "save": "Save as new revision",
  "saving": "Saving",
  "activate": "Activate",
  "deactivate": "Deactivate",
  "effectiveHeading": "Effective policy",
  "effectiveDefaults": "No stored policy matches, so the documented platform defaults govern this subject.",
  "policyHeading": "Policy revisions",
  "columns": {
    "code": "Code",
    "scope": "Scope",
    "mode": "Funding mode",
    "ratio": "Reserve ratio",
    "ceiling": "Output ceiling",
    "revision": "Revision",
    "status": "Status",
    "actions": "Actions",
    "updatedAt": "Updated"
  },
  "scopeTypes": {
    "0": "Platform default",
    "1": "Tenant",
    "2": "Organization",
    "3": "User",
    "4": "API key"
  },
  "chargeModes": {
    "prepaid_balance": "Prepaid balance",
    "credit_line": "Credit line",
    "postpaid_invoice": "Postpaid invoice",
    "plan_allowance": "Plan allowance",
    "free_trial": "Free trial",
    "byok": "BYOK"
  },
  "settlementModes": {
    "synchronous": "Synchronous",
    "deferred": "Deferred",
    "periodic": "Periodic"
  },
  "admissionModes": {
    "strict": "Strict",
    "lenient": "Lenient",
    "open": "Open"
  },
  "overagePolicies": {
    "allow_receivable": "Allow receivable",
    "reject": "Reject",
    "downgrade": "Downgrade"
  },
  "form": {
    "heading": "Policy parameters",
    "hint": "Saving stores a new revision and retires the previous live one for the same scope, so history stays auditable and rollback is a re-activation.",
    "code": "Policy code",
    "name": "Name",
    "chargeMode": "Funding mode",
    "settlementMode": "Settlement mode",
    "prechargeRatio": "Reserve ratio",
    "prechargeRatioHint": "A decimal between 0 and 1 with at most 4 places; 1.0000 reserves the whole estimate.",
    "outputTokenCeiling": "Output token ceiling",
    "killSwitchHint": "Zero admits every request for free and freezes nothing.",
    "holdTtlSeconds": "Reservation TTL (seconds)",
    "maxHoldShare": "Max reserve share",
    "maxHoldShareHint": "A decimal between 0 and 1 with at most 4 places; one request may freeze at most this share of available balance.",
    "minHoldPoints": "Minimum reserve",
    "admissionMode": "Admission mode",
    "overdraftEnvelopePoints": "Overdraft envelope",
    "creditLimitPoints": "Credit limit",
    "overagePolicy": "Overage policy",
    "scopeType": "Scope type",
    "scopeId": "Scope id",
    "priority": "Priority"
  }
} as const;
