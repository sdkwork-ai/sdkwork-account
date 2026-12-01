/** en-US · commerce/accounts/allowances. */
export const accountsAdminAllowances = {
  "title": "Allowance lots",
  "subtitle": "Compute credits arrive in lots that expire, so the remaining amount and the expiry date matter more than the total.",
  "refresh": "Refresh",
  "loading": "Loading allowance lots…",
  "retry": "Retry",
  "empty": "This subject has no allowance lot.",
  "failure": "Could not load",
  "pageSize": "Rows {first}–{last}",
  "pageLabel": " of {total}",
  "summary": "{remaining} remaining on this page",
  "expiringSoon": "Expiring within 7 days: {count} lot(s)",
  "expired": "Expired",
  "columns": {
    "source": "Source",
    "granted": "Granted",
    "remaining": "Remaining",
    "expiresAt": "Expires",
    "status": "Status",
    "createdAt": "Created"
  },
  "filters": {
    "owner": "Subject id",
    "ownerHint": "User id; lots are read-only here.",
    "organization": "Organization id",
    "apply": "Search"
  }
} as const;
