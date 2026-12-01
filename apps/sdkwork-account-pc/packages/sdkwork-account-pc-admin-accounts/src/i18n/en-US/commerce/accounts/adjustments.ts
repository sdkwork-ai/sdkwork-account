/** en-US · commerce/accounts/adjustments. */
export const accountsAdminAdjustments = {
  "title": "Manual adjustment",
  "subtitle": "The ledger is append-only: a correction is a compensating entry, and history is never rewritten.",
  "warning": "An adjustment changes the customer's spendable balance and enters the audit trail. Confirm the ticket, business type and amount before submitting; it cannot be undone, only offset by another entry.",
  "failure": "Adjustment failed",
  "success": "Adjustment posted",
  "replayed": "Idempotent replay: this business reference was already posted and nothing was charged twice.",
  "submit": "Post adjustment",
  "submitting": "Posting…",
  "resultHeading": "Result",
  "form": {
    "assetType": "Asset",
    "direction": "Direction",
    "amount": "Amount",
    "amountHint": "An integer; cash is booked in the currency's minor unit.",
    "invalidAmount": "The amount must be an integer greater than 0.",
    "owner": "Subject id",
    "ownerHint": "The user id to adjust.",
    "organization": "Organization id",
    "currency": "Currency",
    "businessType": "Business type",
    "businessTypeHint": "Drives ledger grouping and downstream reconciliation; do not add values casually.",
    "transactionNo": "Business reference",
    "transactionNoHint": "Reuse the same reference when retrying the same business event.",
    "requestNo": "Request no.",
    "reasonHint": "Ticket, approval or explanation, kept for audit.",
    "reference": "Reason / ticket",
    "referenceHint": "When empty, the business reference is taken from this value."
  },
  "directions": {
    "credit": "Credit (+)",
    "debit": "Debit (−)"
  },
  "assetTypes": {
    "cash": "Cash",
    "points": "Points",
    "token_bank": "Compute credits"
  },
  "columns": {
    "ledgerEntry": "Ledger entry",
    "transactionNo": "Business reference",
    "balanceAfter": "Balance after"
  }
} as const;
