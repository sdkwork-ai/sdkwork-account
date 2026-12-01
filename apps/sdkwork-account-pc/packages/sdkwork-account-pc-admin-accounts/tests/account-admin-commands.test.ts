import assert from "node:assert/strict";
import { it } from "vitest";

import {
  createSdkworkAccountAdminService,
  type SdkworkAccountAdminClient,
  type SdkworkAccountAdminHold,
} from "../src/account-admin-service.ts";
import {
  basisPoints,
  formatBasisPoints,
  formatExactDecimal,
  formatExactInteger,
  holdStatusTone,
  ledgerDirectionSign,
  sortByOwnerThenAsset,
  sumExactIntegers,
  toAccountAdminFailure,
} from "../src/format.ts";

interface Captured {
  settle?: { holdId: string; body: unknown };
  release?: { holdId: string; body: unknown };
  expireHolds?: unknown;
  holdsList?: unknown;
  adjustmentPoints?: unknown;
  adjustmentCash?: unknown;
  lotExpiry?: unknown;
  healthCalls?: number;
  outbox?: unknown;
}

/**
 * A client double covering the command surface.
 *
 * The fake deliberately answers unknown-shaped payloads: the service is
 * responsible for normalising whatever the backend returns, so the test asserts
 * the normaliser instead of the transport.
 */
function fakeClient(captured: Captured, responses: {
  holdMutation?: unknown;
  holds?: readonly SdkworkAccountAdminHold[];
  adjustment?: unknown;
  lotExpiry?: unknown;
  health?: unknown;
} = {}): SdkworkAccountAdminClient {
  const noPage = { items: [], pageInfo: { mode: "offset" as const, page: 1, pageSize: 50, totalItems: "0", hasMore: false } };
  return {
    wallet: {
      walletAccounts: { async list() { return { items: [] }; } },
      walletLedgerEntries: { async list() { return noPage; } },
      pointsLots: {
        async list() { return noPage; },
        async expire(body: unknown) {
          captured.lotExpiry = body;
          return responses.lotExpiry ?? { expiredLots: "0", expiredPoints: "0" };
        },
      },
      holds: {
        async list(params?: unknown) {
          captured.holdsList = params;
          return {
            items: responses.holds ?? [],
            pageInfo: { mode: "offset" as const, page: 1, pageSize: 50, totalItems: "0", hasMore: false },
          };
        },
        async settle(holdId: string, body: unknown) {
          captured.settle = { holdId, body };
          return responses.holdMutation ?? {
            accepted: true,
            replayed: false,
            hold: {
              id: holdId,
              status: "settled",
              amount: "1000",
              settledAmount: "850",
              releasedAmount: "150",
            },
            account: null,
          };
        },
        async release(holdId: string, body: unknown) {
          captured.release = { holdId, body };
          return responses.holdMutation ?? { accepted: true, replayed: false, hold: null, account: null };
        },
        async expire(body: unknown) {
          captured.expireHolds = body;
          return { expired: "0" };
        },
      },
      adjustments: {
        points: {
          async create(body: unknown) {
            captured.adjustmentPoints = body;
            return responses.adjustment ?? { accepted: true, replayed: false };
          },
        },
        cash: {
          async create(body: unknown) {
            captured.adjustmentCash = body;
            return responses.adjustment ?? { accepted: true, replayed: false };
          },
        },
      },
      billingPolicies: {
        async authorize() {
          return { decision: "admit" as const, holdPoints: "0" };
        },
        async list() { return noPage; },
        async create() { return null; },
        async activate() { return null; },
        async deactivate() { return null; },
      },
      billingPolicy: { async resolve() { return null; } },
      outbox: {
        async dispatch(body?: unknown) {
          captured.outbox = body;
          return { dispatched: 0 };
        },
      },
      health: {
        async retrieve() {
          captured.healthCalls = (captured.healthCalls ?? 0) + 1;
          return responses.health ?? { status: "ok", databaseReady: true, version: "1.4.0" };
        },
      },
    },
    tokenBank: {
      credits: { async create() { return {}; } },
      debits: { async create() { return {}; } },
      grants: { async create() { return {}; } },
      reversals: { async create() { return {}; } },
      holds: { async create() { return {}; } },
      transfers: { async create() { return {}; } },
    },
  };
}

function hold(overrides: Partial<SdkworkAccountAdminHold> = {}): SdkworkAccountAdminHold {
  return {
    id: "9001",
    uuid: "hold-9001",
    tenantId: "100001",
    organizationId: null,
    accountId: "1000001",
    ownerUserId: "5001",
    assetType: "token_bank",
    amount: "1000",
    settledAmount: "0",
    releasedAmount: "0",
    status: "held",
    businessType: "chat_completion",
    businessNo: "biz-1",
    requestNo: "req-1",
    expiresAt: null,
    settledAt: null,
    releasedAt: null,
    createdAt: "2026-01-01T00:00:00Z",
    updatedAt: "2026-01-01T00:00:00Z",
    ...overrides,
  };
}

it("the reservation listing forwards filters and paging in camelCase", async () => {
  const captured: Captured = {};
  const service = createSdkworkAccountAdminService(
    fakeClient(captured, { holds: [hold(), hold({ id: "9002", status: "settled" })] }),
  );

  const result = await service.listHolds(
    { ownerUserId: "5001", organizationId: "0", assetType: "token_bank" },
    { status: "held", page: 2, pageSize: 25, accountId: "1000001" },
  );

  const params = captured.holdsList as Record<string, unknown>;
  assert.equal(params.ownerUserId, "5001");
  assert.equal(params.organizationId, "0");
  assert.equal(params.assetType, "token_bank");
  assert.equal(params.accountId, "1000001");
  assert.equal(params.status, "held");
  assert.equal(params.page, 2);
  assert.equal(params.pageSize, 25);
  assert.equal("page_size" in params, false, "the generated client owns the wire name");
  assert.equal(result.items.length, 2);
});

it("the reservation listing omits filters the caller did not set", async () => {
  const captured: Captured = {};
  const service = createSdkworkAccountAdminService(fakeClient(captured));

  await service.listHolds({}, { page: 1 });

  const params = captured.holdsList as Record<string, unknown>;
  for (const key of ["ownerUserId", "organizationId", "assetType", "accountId", "status"]) {
    assert.equal(params[key], undefined, `${key} must stay unset so the backend applies its own default`);
  }
});

it("settling a hold sends the measured amount with its own idempotency key", async () => {  const captured: Captured = {};
  const service = createSdkworkAccountAdminService(fakeClient(captured));
  const result = await service.settleHold({
    holdId: "9001",
    tenantId: "100001",
    settledAmount: "850",
    requestNo: "req-1",
    idempotencyKey: "idem-1",
  });

  assert.equal(captured.settle?.holdId, "9001");
  const body = captured.settle?.body as Record<string, unknown>;
  assert.equal(body.settledAmount, "850");
  assert.equal(body.requestNo, "req-1");
  assert.equal(body.idempotencyKey, "idem-1");
  assert.equal(body.tenantId, "100001");
  assert.equal(result.hold?.status, "settled");
});

it("a released reservation reports the returned amount from the backend", async () => {
  const captured: Captured = {};
  const service = createSdkworkAccountAdminService(fakeClient(captured, {
    holdMutation: {
      accepted: true,
      replayed: true,
      hold: { id: "9001", status: "released", amount: "1000", settledAmount: "0", releasedAmount: "1000" },
      account: null,
    },
  }));
  const result = await service.releaseHold({
    holdId: "9001",
    tenantId: "100001",
    requestNo: "req-1",
    idempotencyKey: "idem-1",
  });
  assert.equal(result.replayed, true, "a replay must stay visible to the operator");
  assert.equal(result.hold?.releasedAmount, "1000");
  const body = captured.release?.body as Record<string, unknown>;
  assert.equal(body.idempotencyKey, "idem-1");
});

it("a points adjustment routes to the points endpoint and keeps amounts as strings", async () => {
  const captured: Captured = {};
  const service = createSdkworkAccountAdminService(fakeClient(captured, {
    adjustment: {
      accepted: true,
      replayed: false,
      ledgerEntry: { id: "77", transactionNo: "TXN-1", balanceAfter: "5000" },
    },
  }));
  const result = await service.postAdjustment({
    assetType: "points",
    tenantId: "100001",
    ownerUserId: "5001",
    direction: "credit",
    amount: "1000",
    businessType: "goodwill_credit",
    transactionNo: "TXN-1",
    requestNo: "req-2",
    idempotencyKey: "idem-2",
  });

  const body = captured.adjustmentPoints as Record<string, unknown>;
  assert.equal(captured.adjustmentCash, undefined, "a points adjustment must not touch the cash endpoint");
  assert.equal(body.amount, "1000");
  assert.equal(typeof body.amount, "string");
  assert.equal(body.direction, "credit");
  assert.equal(body.businessType, "goodwill_credit");
  assert.equal(result.ledgerEntryId, "77");
  assert.equal(result.balanceAfter, "5000");
});

it("a cash adjustment routes to the cash endpoint and carries the currency", async () => {
  const captured: Captured = {};
  const service = createSdkworkAccountAdminService(fakeClient(captured));
  await service.postAdjustment({
    assetType: "cash",
    tenantId: "100001",
    ownerUserId: "5001",
    direction: "debit",
    amount: "100",
    businessType: "refund_correction",
    transactionNo: "TXN-2",
    requestNo: "req-3",
    idempotencyKey: "idem-3",
    currencyCode: "USD",
  });

  const body = captured.adjustmentCash as Record<string, unknown>;
  assert.equal(captured.adjustmentPoints, undefined);
  assert.equal(body.currencyCode, "USD");
  assert.equal(body.direction, "debit");
});

it("lot expiry and outbox dispatch report what the backend returned", async () => {
  const captured: Captured = {};
  const service = createSdkworkAccountAdminService(fakeClient(captured, {
    lotExpiry: { expiredLots: "3", expiredPoints: "1200" },
  }));

  const expiry = await service.expirePointsLots("100001");
  assert.deepEqual(captured.lotExpiry, { tenantId: "100001" });
  assert.equal(expiry.expiredLots, "3");
  assert.equal(expiry.expiredPoints, "1200");

  await service.dispatchOutbox(100);
  assert.deepEqual(captured.outbox, { batchSize: 100 });
});

it("health normalisation keeps the service vocabulary and scalar details", async () => {
  const captured: Captured = {};
  const service = createSdkworkAccountAdminService(fakeClient(captured, {
    health: { status: "degraded", database_ready: false, version: "1.4.0", nested: { ignored: true } },
  }));
  const health = await service.loadHealth();
  assert.equal(health.status, "degraded");
  assert.equal(health.databaseReady, false);
  assert.equal(health.details.version, "1.4.0");
  assert.equal("nested" in health.details, false);
  assert.equal(captured.healthCalls, 1);
});

it("exact integer formatting never rounds past the safe integer limit", () => {
  const huge = "9223372036854775807";
  assert.equal(formatExactInteger(huge, "en-US"), "9,223,372,036,854,775,807");
  assert.equal(formatExactInteger("-1250000", "en-US"), "-1,250,000");
  assert.equal(sumExactIntegers(["9223372036854775807", "9223372036854775807"]), "18446744073709551614");
});

it("decimal formatting keeps four-place cash values readable", () => {
  assert.equal(formatExactDecimal("12345678.9000", 2, "en-US"), "12,345,678.90");
  assert.equal(formatExactDecimal("0.005", 2, "en-US"), "0.00");
  assert.equal(formatExactDecimal("not-a-number", 2, "en-US"), "not-a-number");
});

it("basis points distinguish an empty wallet from a zero share", () => {
  assert.equal(basisPoints("0", "0"), null);
  assert.equal(basisPoints("1", "4"), 2500);
  assert.equal(formatBasisPoints(null), "—");
  assert.equal(formatBasisPoints(2500), "25.00%");
});

it("hold and ledger vocabulary maps to a tone and a sign", () => {
  assert.equal(holdStatusTone("open"), "warning");
  assert.equal(holdStatusTone("settled"), "positive");
  assert.equal(ledgerDirectionSign("credit"), "+");
  assert.equal(ledgerDirectionSign("debit"), "−");
});

it("accounts are grouped by owner then asset for display", () => {
  const ordered = sortByOwnerThenAsset([
    { ownerUserId: "2002", assetType: "points" },
    { ownerUserId: "1001", assetType: "token_bank" },
    { ownerUserId: "1001", assetType: "cash" },
  ]);
  assert.deepEqual(
    ordered.map((row) => `${row.ownerUserId}:${row.assetType}`),
    ["1001:cash", "1001:token_bank", "2002:points"],
  );
});

it("a problem detail becomes an operator message with its trace id", () => {
  const failure = toAccountAdminFailure({
    detail: "insufficient balance",
    code: 40201,
    traceId: "trace-1",
  });
  assert.equal(failure.message, "insufficient balance");
  assert.equal(failure.code, 40201);
  assert.equal(failure.traceId, "trace-1");
  assert.equal(toAccountAdminFailure(new Error("boom")).message, "boom");
});
