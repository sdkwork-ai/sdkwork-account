/** en-US · commerce/accounts/overview. */
export const accountsAdminOverview = {
  "title": "Account overview",
  "subtitle": "Available balance, frozen balance and the frozen share. A high frozen share refuses concurrent requests even when the total balance looks funded.",
  "refresh": "Refresh",
  "loading": "Loading the account snapshot…",
  "retry": "Retry",
  "availableLabel": "Available points",
  "frozenLabel": "Frozen points",
  "frozenShareLabel": "Frozen share",
  "lotsLabel": "Active allowance lots",
  "accountsHeading": "Wallets",
  "empty": "This subject has no wallet account yet.",
  "failure": "Could not load",
  "blankScopeNotice": "Pick a subject in the account directory, or narrow by organization id. The account API returns the wallets inside the current token scope; it never pages across subjects.",
  "frozenWarning": "The frozen share is at or above 30%: a new request has very little headroom left and admission may refuse it. Clear expired reservations in Frozen reservations first.",
  "columns": {
    "owner": "Subject",
    "asset": "Asset",
    "currency": "Currency",
    "available": "Available",
    "frozen": "Frozen",
    "pending": "Pending",
    "status": "Status"
  },
  "assetTypes": {
    "cash": "Cash",
    "points": "Points",
    "token_bank": "Compute credits"
  }
} as const;
