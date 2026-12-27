/**
 * Account centre administration service.
 *
 * The service owns orchestration and response normalisation for the operator
 * surface; it never constructs a transport. A caller injects the generated
 * backend SDK client (or a fake with the same shape), which keeps the package
 * testable and satisfies the backend-UI rule that business code holds no raw
 * HTTP, no manual auth headers and no generated-SDK edits.
 *
 * Every amount crossing this boundary is a string: token-bank points are exact
 * integers and must not round through a JavaScript number. The one exception is
 * the estimate sent to the simulator, where the wire contract is an `int64`
 * number and the value is bounded well below the safe-integer limit.
 */

/** One wallet account row. */
export interface SdkworkAccountAdminWalletAccount {
  id: string;
  uuid: string;
  tenantId: string;
  organizationId: string | null;
  ownerUserId: string;
  assetType: "cash" | "points" | "token_bank";
  currencyCode: string | null;
  availableAmount: string;
  frozenAmount: string;
  pendingAmount: string;
  status: string;
  version: string;
}

/** Paging metadata shared by the list operations. */
export interface SdkworkAccountAdminPageInfo {
  mode: "offset" | "cursor";
  page?: number;
  pageSize?: number;
  totalItems?: string;
  hasMore?: boolean;
}

/** One ledger entry. */
export interface SdkworkAccountAdminLedgerEntry {
  id: string;
  uuid: string;
  accountId: string;
  tenantId: string;
  organizationId: string | null;
  ownerUserId: string;
  assetType: "cash" | "points" | "token_bank";
  direction: "credit" | "debit";
  amount: string;
  balanceBefore: string;
  balanceAfter: string;
  businessType: string;
  transactionNo: string;
  requestNo: string;
  idempotencyKey: string;
  createdAt: string;
}

/** One allowance points lot. */
export interface SdkworkAccountAdminPointsLot {
  id: string;
  uuid: string;
  accountId: string;
  grantedAmount: string;
  remainingAmount: string;
  sourceType: string;
  sourceId: string;
  expiresAt: string | null;
  status: string;
  createdAt: string;
  updatedAt: string;
}

/** One reservation a request placed on a wallet and has not settled yet. */
export interface SdkworkAccountAdminHold {
  id: string;
  uuid: string;
  tenantId: string;
  organizationId: string | null;
  accountId: string;
  ownerUserId: string;
  assetType: "cash" | "points" | "token_bank";
  amount: string;
  settledAmount: string;
  releasedAmount: string;
  status: string;
  businessType: string;
  businessNo: string;
  requestNo: string;
  expiresAt: string | null;
  settledAt: string | null;
  releasedAt: string | null;
  createdAt: string;
  updatedAt: string;
}

/** Outcome of a hold settlement or release. */
export interface SdkworkAccountAdminHoldMutation {
  accepted: boolean;
  replayed: boolean;
  hold: SdkworkAccountAdminHold | null;
  account: SdkworkAccountAdminWalletAccount | null;
}

/** Outcome of a manual credit/debit adjustment. */
export interface SdkworkAccountAdminAdjustment {
  accepted: boolean;
  replayed: boolean;
  ledgerEntryId: string | null;
  transactionNo: string | null;
  balanceAfter: string | null;
}

/** Result of expiring due allowance lots. */
export interface SdkworkAccountAdminLotExpiry {
  expiredLots: string;
  expiredPoints: string;
}

/**
 * Control-tower health snapshot.
 *
 * `status` is the account service's own string (for example `ok` or `degraded`),
 * reported verbatim so the operator sees the source vocabulary instead of a
 * translation of it.
 */
export interface SdkworkAccountAdminHealth {
  status: string;
  databaseReady: boolean | null;
  details: Readonly<Record<string, string>>;
}

/** Admission decision vocabulary returned by the simulator. */
export type SdkworkAccountAdmissionDecision = "admit" | "deferred" | "free" | "reject";

/** Result of the admission simulation. */
export interface SdkworkAccountAdminAdmission {
  decision: SdkworkAccountAdmissionDecision;
  holdPoints: string;
  rejectCode?: string | null;
  policyId?: string | null;
}

/** Subject a read or simulation applies to. */
export interface SdkworkAccountAdminScope {
  organizationId?: string | null;
  ownerUserId?: string;
  ownerType?: "USER" | "ORGANIZATION";
  assetType?: "cash" | "points" | "token_bank";
}

/** Paging request shared by the list operations. */
export interface SdkworkAccountAdminPageRequest {
  page?: number;
  pageSize?: number;
  cursor?: string;
}

/** One stored billing policy revision. */
export interface SdkworkAccountAdminBillingPolicy {
  id: string;
  uuid: string;
  tenantId: string;
  organizationId: string;
  policyCode: string;
  name: string;
  scopeType: number;
  scopeId: string;
  priority: number;
  revision: string;
  status: number;
  chargeMode: string;
  settlementMode: string;
  prechargeRatio: string;
  outputTokenCeiling: string;
  inputTokenSource: string;
  holdTtlSeconds: string;
  minHoldPoints: string;
  maxHoldShare: string;
  admissionMode: string;
  overdraftEnvelopePoints: string;
  creditLimitPoints: string;
  allowancePeriod: string | null;
  allowanceQuota: string | null;
  allowanceResetMode: string | null;
  overagePolicy: string;
  effectiveFrom: string;
  effectiveTo: string | null;
  updatedAt: string;
}

/** Fields an operator can set when storing a policy revision. */
export interface SdkworkAccountAdminBillingPolicyInput {
  organizationId?: string | null;
  scopeType: number;
  scopeId?: string;
  priority?: number;
  policyCode: string;
  name: string;
  chargeMode: string;
  settlementMode: string;
  prechargeRatio: string;
  outputTokenCeiling: number;
  holdTtlSeconds: number;
  minHoldPoints?: number;
  maxHoldShare: string;
  admissionMode: string;
  overdraftEnvelopePoints?: number;
  creditLimitPoints?: number;
  overagePolicy: string;
  effectiveFrom?: string | null;
  effectiveTo?: string | null;
}

/** A preview of what a settlement would have to deduct, before it is written. */
export interface SdkworkAccountAdminSettlementPreview {
  holdId: string;
  amount: string;
  settledAmount: string;
  releasableAmount: string;
}

/** The generated backend SDK surface this service consumes. */
export interface SdkworkAccountAdminClient {
  wallet: {
    walletAccounts: {
      list(params?: unknown): Promise<{
        items: readonly SdkworkAccountAdminWalletAccount[];
      }>;
    };
    walletLedgerEntries: {
      list(params?: unknown): Promise<{
        items: readonly SdkworkAccountAdminLedgerEntry[];
        pageInfo: SdkworkAccountAdminPageInfo;
      }>;
    };
    pointsLots: {
      list(params?: unknown): Promise<{
        items: readonly SdkworkAccountAdminPointsLot[];
        pageInfo: SdkworkAccountAdminPageInfo;
      }>;
      expire(body: unknown): Promise<unknown>;
    };
    holds: {
      list(params?: unknown): Promise<{
        items: readonly SdkworkAccountAdminHold[];
        pageInfo: SdkworkAccountAdminPageInfo;
      }>;
      settle(holdId: string, body: unknown): Promise<unknown>;
      release(holdId: string, body: unknown): Promise<unknown>;
      expire(body: unknown): Promise<unknown>;
    };
    adjustments: {
      points: { create(body: unknown): Promise<unknown> };
      cash: { create(body: unknown): Promise<unknown> };
    };
    billingPolicies: {
      authorize(body: unknown): Promise<SdkworkAccountAdminAdmission>;
      list(params?: unknown): Promise<{
        items: readonly SdkworkAccountAdminBillingPolicy[];
        pageInfo: SdkworkAccountAdminPageInfo;
      }>;
      create(body: unknown): Promise<SdkworkAccountAdminBillingPolicy | null>;
      activate(policyId: string): Promise<SdkworkAccountAdminBillingPolicy | null>;
      deactivate(policyId: string): Promise<SdkworkAccountAdminBillingPolicy | null>;
    };
    billingPolicy: {
      resolve(params?: unknown): Promise<SdkworkAccountAdminBillingPolicy | null>;
    };
    outbox: {
      dispatch(body?: unknown): Promise<unknown>;
    };
    health: {
      retrieve(): Promise<unknown>;
    };
  };
  tokenBank: {
    credits: { create(body: unknown): Promise<unknown> };
    debits: { create(body: unknown): Promise<unknown> };
    grants: { create(body: unknown): Promise<unknown> };
    reversals: { create(body: unknown): Promise<unknown> };
    holds: { create(body: unknown): Promise<unknown> };
    transfers: { create(body: unknown): Promise<unknown> };
  };
}

/** Snapshot an operator sees on the account centre overview. */
export interface SdkworkAccountAdminOverview {
  accounts: readonly SdkworkAccountAdminWalletAccount[];
  /** Sum of available token-bank points across the accounts. */
  availablePoints: string;
  /** Sum of frozen token-bank points across the accounts. */
  frozenPoints: string;
  /** Frozen share of the wallet, in basis points, or `null` when it is empty. */
  frozenShareBps: number | null;
  /** Sum of spendable cash across the accounts, per currency. */
  cashByCurrency: Readonly<Record<string, string>>;
  /** Number of points lots with a remaining amount. */
  activeLotCount: number;
}

function toPoints(value: string | null | undefined): bigint {
  if (value === null || value === undefined) return 0n;
  const text = String(value).trim();
  if (text === "") return 0n;
  try {
    return BigInt(text);
  } catch {
    return 0n;
  }
}

function readRecord(value: unknown): Record<string, unknown> {
  return typeof value === "object" && value !== null ? (value as Record<string, unknown>) : {};
}

function readString(record: Record<string, unknown>, key: string): string | null {
  const value = record[key];
  return typeof value === "string" ? value : null;
}

function readBoolean(record: Record<string, unknown>, key: string): boolean | null {
  const value = record[key];
  return typeof value === "boolean" ? value : null;
}

/**
 * Reads the account service health payload.
 *
 * The generated type for this route is the operation's `item`; the service only
 * depends on the two facts an operator acts on (are we healthy, is the database
 * reachable) plus any scalar detail the service chose to publish.
 */
function normalizeHealth(value: unknown): SdkworkAccountAdminHealth {
  const record = readRecord(value);
  const details: Record<string, string> = {};
  for (const [key, entry] of Object.entries(record)) {
    if (typeof entry === "string" || typeof entry === "number" || typeof entry === "boolean") {
      details[key] = String(entry);
    }
  }
  return {
    status: readString(record, "status") ?? "unknown",
    databaseReady:
      readBoolean(record, "databaseReady")
      ?? readBoolean(record, "database_ready")
      ?? readBoolean(record, "databaseOk"),
    details,
  };
}

/**
 * Reads a hold mutation result.
 *
 * Settle and release answer with `WalletHoldMutationResult`; a replay answers the
 * same row, so `replayed` is surfaced to the operator instead of being collapsed
 * into success.
 */
function normalizeHoldMutation(value: unknown): SdkworkAccountAdminHoldMutation {
  const record = readRecord(value);
  const holdRecord = record.hold === undefined || record.hold === null ? null : readRecord(record.hold);
  const accountRecord = record.account === undefined || record.account === null ? null : readRecord(record.account);
  return {
    accepted: readBoolean(record, "accepted") ?? true,
    replayed: readBoolean(record, "replayed") ?? false,
    hold: holdRecord === null ? null : (holdRecord as unknown as SdkworkAccountAdminHold),
    account: accountRecord === null ? null : (accountRecord as unknown as SdkworkAccountAdminWalletAccount),
  };
}

function normalizeAdjustment(value: unknown): SdkworkAccountAdminAdjustment {
  const record = readRecord(value);
  const ledgerEntry = record.ledgerEntry === undefined || record.ledgerEntry === null
    ? null
    : readRecord(record.ledgerEntry);
  return {
    accepted: readBoolean(record, "accepted") ?? true,
    replayed: readBoolean(record, "replayed") ?? false,
    ledgerEntryId: ledgerEntry === null ? null : readString(ledgerEntry, "id"),
    transactionNo: ledgerEntry === null ? null : readString(ledgerEntry, "transactionNo"),
    balanceAfter: ledgerEntry === null ? null : readString(ledgerEntry, "balanceAfter"),
  };
}

function normalizeLotExpiry(value: unknown): SdkworkAccountAdminLotExpiry {
  const record = readRecord(value);
  return {
    expiredLots: readString(record, "expiredLots") ?? readString(record, "expired_lots") ?? "0",
    expiredPoints: readString(record, "expiredPoints") ?? readString(record, "expired_points") ?? "0",
  };
}

/**
 * Builds the account centre service over an injected generated client.
 *
 * Reads are normalised here so views never do arithmetic on strings. The overview
 * reports the frozen share because that figure is what the production incident
 * needed and nobody could see: a wallet that looks funded can still refuse every
 * request when its frozen share is high.
 */
export function createSdkworkAccountAdminService(client: SdkworkAccountAdminClient) {
  async function listAccounts(
    scope: SdkworkAccountAdminScope,
  ): Promise<readonly SdkworkAccountAdminWalletAccount[]> {
    const result = await client.wallet.walletAccounts.list({
      organizationId: scope.organizationId ?? undefined,
      ownerUserId: scope.ownerUserId,
      ownerType: scope.ownerType,
      assetType: scope.assetType,
    });
    return result.items;
  }

  return {
    listAccounts,

    /** Computes the account centre overview from the wallet rows. */
    async loadOverview(scope: SdkworkAccountAdminScope): Promise<SdkworkAccountAdminOverview> {
      const [accounts, lots] = await Promise.all([
        listAccounts(scope),
        client.wallet.pointsLots.list({
          organizationId: scope.organizationId ?? undefined,
          ownerUserId: scope.ownerUserId,
          ownerType: scope.ownerType,
          pageSize: 200,
        }),
      ]);
      let available = 0n;
      let frozen = 0n;
      const cashByCurrency: Record<string, bigint> = {};
      for (const account of accounts) {
        if (account.assetType === "token_bank") {
          available += toPoints(account.availableAmount);
          frozen += toPoints(account.frozenAmount);
          continue;
        }
        if (account.assetType === "cash") {
          const currency = account.currencyCode ?? "—";
          cashByCurrency[currency] = (cashByCurrency[currency] ?? 0n) + toPoints(account.availableAmount);
        }
      }
      const total = available + frozen;
      return {
        accounts,
        availablePoints: available.toString(),
        frozenPoints: frozen.toString(),
        frozenShareBps: total > 0n ? Number((frozen * 10_000n) / total) : null,
        cashByCurrency: Object.fromEntries(
          Object.entries(cashByCurrency).map(([currency, amount]) => [currency, amount.toString()]),
        ),
        activeLotCount: lots.items.filter((lot) => toPoints(lot.remainingAmount) > 0n).length,
      };
    },

    /** Lists ledger entries for one owner. */
    async listLedgerEntries(
      scope: SdkworkAccountAdminScope,
      page: SdkworkAccountAdminPageRequest = {},
    ): Promise<{
      items: readonly SdkworkAccountAdminLedgerEntry[];
      pageInfo: SdkworkAccountAdminPageInfo;
    }> {
      return client.wallet.walletLedgerEntries.list({
        organizationId: scope.organizationId ?? undefined,
        ownerUserId: scope.ownerUserId,
        ownerType: scope.ownerType,
        assetType: scope.assetType,
        cursor: page.cursor,
        page: page.page,
        // The generated client takes camelCase and maps it to the `page_size`
        // wire parameter, so the service must not send the wire name itself.
        pageSize: page.pageSize,
      });
    },

    /** Lists allowance points lots for one owner. */
    async listPointsLots(
      scope: SdkworkAccountAdminScope,
      page: SdkworkAccountAdminPageRequest = {},
    ): Promise<{
      items: readonly SdkworkAccountAdminPointsLot[];
      pageInfo: SdkworkAccountAdminPageInfo;
    }> {
      return client.wallet.pointsLots.list({
        organizationId: scope.organizationId ?? undefined,
        ownerUserId: scope.ownerUserId,
        ownerType: scope.ownerType,
        page: page.page,
        pageSize: page.pageSize,
      });
    },

    /**
     * Lists one owner's reservations, newest first.
     *
     * This is what turns the operations console from "settle the id I already had"
     * into "find the reservation that is still freezing this customer's money".
     * `status: "held"` is the filter an operator reaches for first: it is the only
     * state that still occupies available balance.
     */
    async listHolds(
      scope: SdkworkAccountAdminScope,
      page: SdkworkAccountAdminPageRequest & {
        accountId?: string;
        status?: "held" | "settled" | "released" | "expired";
      } = {},
    ): Promise<{
      items: readonly SdkworkAccountAdminHold[];
      pageInfo: SdkworkAccountAdminPageInfo;
    }> {
      return client.wallet.holds.list({
        organizationId: scope.organizationId ?? undefined,
        ownerUserId: scope.ownerUserId,
        ownerType: scope.ownerType,
        accountId: page.accountId,
        assetType: scope.assetType,
        status: page.status,
        page: page.page,
        pageSize: page.pageSize,
      });
    },

    /**
     * Settles a reservation with the measured amount.
     *
     * Settlement is the only operation that turns a hold into a real deduction, so
     * the command carries its own idempotency key: retrying a settle after a
     * timeout must replay the first result instead of charging twice.
     */
    async settleHold(request: {
      holdId: string;
      tenantId: string;
      settledAmount: string;
      requestNo: string;
      idempotencyKey: string;
    }): Promise<SdkworkAccountAdminHoldMutation> {
      const value = await client.wallet.holds.settle(request.holdId, {
        tenantId: request.tenantId,
        settledAmount: request.settledAmount,
        requestNo: request.requestNo,
        idempotencyKey: request.idempotencyKey,
      });
      return normalizeHoldMutation(value);
    },

    /** Releases a reservation in full, returning the frozen amount to available. */
    async releaseHold(request: {
      holdId: string;
      tenantId: string;
      requestNo: string;
      idempotencyKey: string;
    }): Promise<SdkworkAccountAdminHoldMutation> {
      const value = await client.wallet.holds.release(request.holdId, {
        tenantId: request.tenantId,
        requestNo: request.requestNo,
        idempotencyKey: request.idempotencyKey,
      });
      return normalizeHoldMutation(value);
    },

    /**
     * Expires every due reservation for one tenant.
     *
     * This is normally the worker's job; the operator surface exposes it for the
     * aftermath of a worker outage, when frozen balances must be released before
     * the queue drains.
     */
    async expireHolds(tenantId: string): Promise<void> {
      await client.wallet.holds.expire({ tenantId });
    },

    /**
     * Posts a manual ledger adjustment.
     *
     * The account service validates the business type; the console never invents
     * one. Cash and points go through their dedicated endpoints because the two
     * asset families have different storage and different audit expectations.
     */
    async postAdjustment(request: {
      assetType: "cash" | "points" | "token_bank";
      tenantId: string;
      organizationId?: string | null;
      ownerUserId: string;
      direction: "credit" | "debit";
      amount: string;
      businessType: string;
      transactionNo: string;
      requestNo: string;
      idempotencyKey: string;
      currencyCode?: string | null;
      expiresAt?: string | null;
      accountId?: string | null;
    }): Promise<SdkworkAccountAdminAdjustment> {
      const body = {
        tenantId: request.tenantId,
        organizationId: request.organizationId ?? undefined,
        ownerUserId: request.ownerUserId,
        accountId: request.accountId ?? undefined,
        assetType: request.assetType,
        currencyCode: request.currencyCode ?? undefined,
        direction: request.direction,
        amount: request.amount,
        businessType: request.businessType,
        transactionNo: request.transactionNo,
        requestNo: request.requestNo,
        idempotencyKey: request.idempotencyKey,
        expiresAt: request.expiresAt ?? undefined,
      };
      const value = request.assetType === "cash"
        ? await client.wallet.adjustments.cash.create(body)
        : request.assetType === "points"
          ? await client.wallet.adjustments.points.create(body)
          : await client.wallet.adjustments.points.create(body);
      return normalizeAdjustment(value);
    },

    /** Expires every allowance lot whose expiry has passed for one tenant. */
    async expirePointsLots(tenantId: string): Promise<SdkworkAccountAdminLotExpiry> {
      const value = await client.wallet.pointsLots.expire({ tenantId });
      return normalizeLotExpiry(value);
    },

    /** Reads the account service health so an operator can tell "zero" from "down". */
    async loadHealth(): Promise<SdkworkAccountAdminHealth> {
      return normalizeHealth(await client.wallet.health.retrieve());
    },

    /**
     * Drains one outbox batch.
     *
     * Ledger facts leave the account service through the outbox; a stalled
     * dispatcher means every downstream consumer is stale while the ledger looks
     * correct. The console surfaces the drain so that gap is visible and fixable.
     */
    async dispatchOutbox(batchSize?: number): Promise<void> {
      await client.wallet.outbox.dispatch(batchSize === undefined ? undefined : { batchSize });
    },

    /**
     * Asks the account side what it would decide for an estimated charge.
     *
     * This is the diagnostic that turns a support ticket ("the balance is
     * sufficient but the request failed") into one sentence: the decision, the
     * amount it would freeze, and the reject reason when it refuses.
     */
    async simulateAdmission(request: {
      scope: SdkworkAccountAdminScope;
      estimatedPoints: string;
      walletOwnerId?: string | null;
    }): Promise<SdkworkAccountAdminAdmission> {
      return client.wallet.billingPolicies.authorize({
        organizationId: request.scope.organizationId ?? undefined,
        ownerUserId: request.scope.ownerUserId ?? "",
        // The wire contract types this field as an int64 number; point amounts in
        // this console stay far below `Number.MAX_SAFE_INTEGER`.
        estimatedPoints: Number(request.estimatedPoints),
        walletOwnerType: request.scope.ownerType,
        walletOwnerId: request.walletOwnerId ?? undefined,
      });
    },

    /** Lists stored billing policy revisions for the operator surface. */
    async listPolicies(
      scope: SdkworkAccountAdminScope,
      page: SdkworkAccountAdminPageRequest & { scopeType?: number; status?: number } = {},
    ): Promise<{
      items: readonly SdkworkAccountAdminBillingPolicy[];
      pageInfo: SdkworkAccountAdminPageInfo;
    }> {
      return client.wallet.billingPolicies.list({
        organizationId: scope.organizationId ?? undefined,
        scopeType: page.scopeType,
        status: page.status,
        page: page.page,
        pageSize: page.pageSize,
      });
    },

    /**
     * Resolves the policy that governs one subject right now.
     *
     * A `null` row is meaningful: it means no stored policy applies and the
     * documented platform defaults govern the subject.
     */
    async resolvePolicy(scope: SdkworkAccountAdminScope): Promise<SdkworkAccountAdminBillingPolicy | null> {
      return client.wallet.billingPolicy.resolve({
        organizationId: scope.organizationId ?? undefined,
        ownerUserId: scope.ownerUserId ?? "",
        apiKeyId: undefined,
      });
    },

    /**
     * Stores the next revision of a policy.
     *
     * The account service retires the previous live revision in the same
     * transaction, so this call replaces the policy for its (scope, priority)
     * instead of stacking two live rows.
     */
    async upsertPolicy(input: SdkworkAccountAdminBillingPolicyInput): Promise<SdkworkAccountAdminBillingPolicy | null> {
      return client.wallet.billingPolicies.create({
        organizationId: input.organizationId ?? undefined,
        scopeType: input.scopeType,
        scopeId: input.scopeId ?? "",
        priority: input.priority,
        policyCode: input.policyCode,
        name: input.name,
        chargeMode: input.chargeMode,
        settlementMode: input.settlementMode,
        prechargeRatio: input.prechargeRatio,
        outputTokenCeiling: input.outputTokenCeiling,
        holdTtlSeconds: input.holdTtlSeconds,
        minHoldPoints: input.minHoldPoints,
        maxHoldShare: input.maxHoldShare,
        admissionMode: input.admissionMode,
        overdraftEnvelopePoints: input.overdraftEnvelopePoints,
        creditLimitPoints: input.creditLimitPoints,
        overagePolicy: input.overagePolicy,
        effectiveFrom: input.effectiveFrom ?? undefined,
        effectiveTo: input.effectiveTo ?? undefined,
      });
    },

    /** Enables a stored policy revision. */
    async activatePolicy(policyId: string): Promise<SdkworkAccountAdminBillingPolicy | null> {
      return client.wallet.billingPolicies.activate(policyId);
    },

    /** Retires a stored policy revision and frees its scope slot. */
    async deactivatePolicy(policyId: string): Promise<SdkworkAccountAdminBillingPolicy | null> {
      return client.wallet.billingPolicies.deactivate(policyId);
    },
  };
}

export type SdkworkAccountAdminService = ReturnType<typeof createSdkworkAccountAdminService>;
