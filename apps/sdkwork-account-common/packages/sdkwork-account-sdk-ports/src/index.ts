export const APP_ACCOUNT_METHOD_TREE = {
  accounts: {
    current: {
      summary: { retrieve: true },
    },
  },
  billing: {
    history: { list: true },
  },
  wallet: {
    overview: { retrieve: true },
    portfolio: { list: true },
    accounts: {
      list: true,
      cash: { retrieve: true },
      points: { retrieve: true },
    },
    ledgerEntries: {
      list: true,
      retrieve: true,
      cash: { list: true },
      points: { list: true },
      allocations: { list: true },
    },
    points: {
      summary: { retrieve: true },
      lots: { list: true },
    },
    holds: {
      list: true,
      retrieve: true,
    },
  },
  tokenBank: {
    account: { retrieve: true },
    overview: { retrieve: true },
    ledgerEntries: {
      list: true,
    },
    holds: {
      list: true,
    },
  },
} as const;

/**
 * Backend-admin method tree the account backend service facade is built from.
 *
 * The tree is a template, not a document: {@link ClientFromMethodTree} turns every
 * leaf into an SDK method, so a marker whose path does not exist on the wire
 * silently becomes a call that fails at request time. Every path here therefore
 * names a resource defined by `apis/backend-api/account/account-backend-api.openapi.json`
 * and carried by the generated `@sdkwork/account-backend-sdk` client. Where the
 * generator folds two wire resources into one nested client resource
 * (`wallet/points_lots` + `wallet/points/lots/expire` → `wallet.points.lots`,
 * `wallet/billing_policy` → `wallet.billingPolicies.resolve`), the template keeps
 * the wire-shaped name and
 * `createSdkworkAccountBackendService` maps it onto the generated path, so callers
 * can address either spelling.
 *
 * A template that drops a surface makes it `undefined` on the built service, and
 * every caller then crashes on a property of `undefined` (the account centre
 * overview reported exactly that for `wallet.walletAccounts`). Add a surface here
 * only after the corresponding operation exists on the wire.
 */
export const BACKEND_ACCOUNT_METHOD_TREE = {
  wallet: {
    health: {
      retrieve: true,
    },
    outbox: {
      dispatch: true,
    },
    // The admin adjustment form posts through the asset-specific endpoints
    // (`wallet/adjustments/cash|points`); the shared `adjustments.create` stays
    // available for callers that address the generic route.
    adjustments: {
      create: true,
      cash: { create: true },
      points: { create: true },
    },
    holds: {
      create: true,
      list: true,
      settle: true,
      release: true,
      expire: true,
    },
    points: {
      reconciliation: true,
    },
    // Wire name of the allowance-lot resource. The generated client folds
    // `wallet/points_lots` and `wallet/points/lots/expire` into `points.lots`;
    // `createSdkworkAccountBackendService` maps this name onto that path.
    pointsLots: {
      list: true,
      expire: true,
    },
    transfers: {
      create: true,
    },
    // Wallet reads the account centre ledger, directory and allowance screens
    // depend on. Without these markers the built service exposes only command
    // verbs and those pages fail on an undefined surface.
    accounts: {
      list: true,
    },
    // Name the account centre admin panel calls (`client.wallet.walletAccounts.list`)
    // for the wallet-account rows. The generated client exposes the same read as
    // `wallet.accounts.list`, so the backend transport aliases `accounts` here.
    walletAccounts: {
      list: true,
    },
    ledgerEntries: {
      list: true,
    },
    walletLedgerEntries: {
      list: true,
    },
    billingPolicies: {
      authorize: true,
      list: true,
      create: true,
      activate: true,
      deactivate: true,
    },
    // Wire name of the single-policy read (`wallet/billing_policy`). The
    // generated client folds it into `billingPolicies.resolve`.
    billingPolicy: {
      resolve: true,
    },
  },
  tokenBank: {
    credits: { create: true },
    debits: { create: true },
    grants: { create: true },
    reversals: { create: true },
    holds: {
      create: true,
      settle: true,
      release: true,
    },
    transfers: {
      create: true,
    },
  },
} as const;

export type AccountRequestParams = Record<string, unknown>;
export type AccountSdkResponse<T> = Promise<
  T | { code: number; data: T; traceId?: string }
>;
export type AccountSdkMethod = (...args: any[]) => AccountSdkResponse<any>;

type MethodTree = {
  readonly [key: string]: true | MethodTree;
};

export type ClientFromMethodTree<TTree extends MethodTree> = {
  readonly [TKey in keyof TTree]: TTree[TKey] extends true
    ? AccountSdkMethod
    : TTree[TKey] extends MethodTree
      ? ClientFromMethodTree<TTree[TKey]>
      : never;
};

export type AccountAppSdkClient = {
  commerce: ClientFromMethodTree<typeof APP_ACCOUNT_METHOD_TREE>;
};

export type AccountBackendSdkClient = {
  commerce: ClientFromMethodTree<typeof BACKEND_ACCOUNT_METHOD_TREE>;
};
