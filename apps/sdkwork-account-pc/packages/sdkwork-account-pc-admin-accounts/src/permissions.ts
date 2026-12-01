/**
 * Permission codes for the account centre administration surface.
 *
 * Codes mirror the account service contract operation families
 * (`wallet.accounts.*`, `wallet.billing_policies.*`, `billing.admission.*`) so a
 * backend authorization change and this navigation hint never drift apart. They
 * are navigation and affordance hints only: the backend remains authoritative.
 */
export const SDKWORK_ACCOUNT_ADMIN_PERMISSIONS = {
  /** Read wallet accounts, ledger entries and allowance lots. */
  accountsRead: "wallet.accounts.read",
  /** Settle or release a reservation, and expire due allowance lots. */
  accountsOperate: "wallet.accounts.operate",
  /** Post a manual ledger adjustment. */
  accountsAdjust: "wallet.accounts.adjust",
  /** Read stored billing policies and resolve the effective one. */
  policiesRead: "wallet.billing_policies.read",
  /** Create, activate or retire a billing policy. */
  policiesManage: "wallet.billing_policies.manage",
  /** Run the admission simulation. */
  admissionSimulate: "billing.admission.read",
  /** Read service health and run outbox/expiry maintenance. */
  operationsRead: "wallet.operations.read",
} as const;

export type SdkworkAccountAdminPermission =
  (typeof SDKWORK_ACCOUNT_ADMIN_PERMISSIONS)[keyof typeof SDKWORK_ACCOUNT_ADMIN_PERMISSIONS];

/**
 * Permission each screen requires.
 *
 * The matrix is exhaustive over `SdkworkAccountsAdminScreen`, so adding a route
 * without deciding who may open it fails the type check instead of defaulting to
 * the weakest permission.
 */
export const ACCOUNTS_ADMIN_PERMISSION_MATRIX = {
  overview: SDKWORK_ACCOUNT_ADMIN_PERMISSIONS.accountsRead,
  directory: SDKWORK_ACCOUNT_ADMIN_PERMISSIONS.accountsRead,
  ledger: SDKWORK_ACCOUNT_ADMIN_PERMISSIONS.accountsRead,
  allowances: SDKWORK_ACCOUNT_ADMIN_PERMISSIONS.accountsRead,
  reservations: SDKWORK_ACCOUNT_ADMIN_PERMISSIONS.accountsOperate,
  adjustments: SDKWORK_ACCOUNT_ADMIN_PERMISSIONS.accountsAdjust,
  policy: SDKWORK_ACCOUNT_ADMIN_PERMISSIONS.policiesManage,
  simulate: SDKWORK_ACCOUNT_ADMIN_PERMISSIONS.admissionSimulate,
  operations: SDKWORK_ACCOUNT_ADMIN_PERMISSIONS.operationsRead,
} as const;
