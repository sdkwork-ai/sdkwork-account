/** en-US · commerce/accounts/directory. */
export const accountsAdminDirectory = {
  "title": "Account directory",
  "subtitle": "Locate one wallet by subject and organization; open a wallet to inspect every movement in its ledger.",
  "search": "Search",
  "reset": "Reset",
  "loading": "Looking up wallet accounts…",
  "retry": "Retry",
  "empty": "Enter a subject id or an organization id to search.",
  "emptyFiltered": "No wallet account matches these filters.",
  "failure": "Lookup failed",
  "summary": "{count} wallet accounts",
  "filters": {
    "owner": "Subject id",
    "ownerHint": "User id. Leave empty and fill the organization id to query the organization scope.",
    "organization": "Organization id",
    "organizationHint": "Organization id for team billing; it must match the token's organization scope.",
    "ownerType": "Subject kind",
    "assetType": "Asset",
    "all": "All"
  },
  "ownerTypes": {
    "USER": "User",
    "ORGANIZATION": "Organization"
  },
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
