/** en-US · commerce/accounts/simulate. */
export const accountsAdminSimulate = {
  "title": "Admission simulation",
  "subtitle": "Enter the estimated points of one request and read what the account side would decide and freeze — nothing is frozen or charged.",
  "loading": "Simulating…",
  "ownerLabel": "Subject id",
  "ownerHint": "The user the request runs as.",
  "ownerTypeLabel": "Subject kind",
  "walletOwnerIdLabel": "Wallet owner id",
  "walletOwnerIdHint": "Organization id for team billing; leave empty to use the subject's own wallet.",
  "estimateLabel": "Estimated points",
  "estimateHint": "The compute credits this request would settle at.",
  "submit": "Simulate",
  "submitting": "Simulating",
  "failure": "Simulation failed",
  "invalidEstimate": "The estimate must be an integer of at least 1.",
  "resultHeading": "Simulation result",
  "decisionLabel": "Decision",
  "holdLabel": "Points to freeze",
  "rejectCodeLabel": "Reject reason",
  "policyLabel": "Effective policy",
  "hint": "Enter a subject and simulate; this answers the “funded wallet, refused request” ticket directly.",
  "ownerTypes": {
    "USER": "User",
    "ORGANIZATION": "Organization"
  },
  "decisions": {
    "admit": "Admit",
    "deferred": "Admit (settle later)",
    "free": "Admit (no charge)",
    "reject": "Reject"
  }
} as const;
