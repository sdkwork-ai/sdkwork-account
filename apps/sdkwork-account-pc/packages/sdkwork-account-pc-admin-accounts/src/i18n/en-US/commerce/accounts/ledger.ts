/** en-US · commerce/accounts/ledger. */
export const accountsAdminLedger = {
  "title": "Ledger",
  "subtitle": "One row per movement with the balance after it; this is the record reconciliation, disputes and refunds are settled against.",
  "refresh": "Refresh",
  "loading": "Loading ledger entries…",
  "retry": "Retry",
  "empty": "No ledger entry for this subject and asset.",
  "blankScopeNotice": "The ledger is queried per subject: enter a subject id, or narrow by organization id.",
  "failure": "Could not load",
  "pageSize": "Rows {first}–{last}",
  "pageLabel": " of {total}",
  "filters": {
    "owner": "Subject id",
    "ownerHint": "User id; the ledger of record is returned for this subject.",
    "organization": "Organization id",
    "assetType": "Asset",
    "all": "All",
    "apply": "Search"
  },
  "columns": {
    "createdAt": "Time",
    "direction": "Direction",
    "assetType": "Asset",
    "amount": "Amount",
    "balanceAfter": "Balance after",
    "businessType": "Business type",
    "requestNo": "Request no."
  },
  "assetTypes": {
    "cash": "Cash",
    "points": "Points",
    "token_bank": "Compute credits"
  },
  "directions": {
    "credit": "Credit",
    "debit": "Debit"
  }
} as const;
