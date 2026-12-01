import assert from "node:assert/strict";
import { it } from "vitest";

import {
  ACCOUNTS_ADMIN_MANAGE_PERMISSION,
  ACCOUNTS_ADMIN_PERMISSION_HINTS,
  ACCOUNTS_ADMIN_READ_PERMISSION,
  ACCOUNTS_ADMIN_ROUTE_RECORDS,
} from "../src/contribution.ts";
import {
  ACCOUNTS_ADMIN_PERMISSION_MATRIX,
  SDKWORK_ACCOUNT_ADMIN_PERMISSIONS,
} from "../src/permissions.ts";
import { sdkworkAccountPcAdminAccountsRoutes } from "../src/routes.ts";

it("exposes one contribution record per declared route", () => {
  assert.equal(ACCOUNTS_ADMIN_ROUTE_RECORDS.length, sdkworkAccountPcAdminAccountsRoutes.length);
  assert.deepEqual(
    ACCOUNTS_ADMIN_ROUTE_RECORDS.map((record) => record.path),
    sdkworkAccountPcAdminAccountsRoutes.map((route) => route.path),
  );
});

it("read-only screens share the read permission and every writing screen has its own", () => {
  const readScreens = new Set(["overview", "directory", "ledger", "allowances"]);
  for (const route of sdkworkAccountPcAdminAccountsRoutes) {
    const record = ACCOUNTS_ADMIN_ROUTE_RECORDS.find((item) => item.path === route.path);
    assert.ok(record, `missing contribution for ${route.path}`);
    if (readScreens.has(route.screen)) {
      assert.equal(record.requiredPermission, ACCOUNTS_ADMIN_READ_PERMISSION, route.path);
      continue;
    }
    assert.notEqual(record.requiredPermission, ACCOUNTS_ADMIN_READ_PERMISSION, route.path);
    assert.equal(record.requiredPermission, ACCOUNTS_ADMIN_PERMISSION_MATRIX[route.screen], route.path);
  }
});

it("the policy editor and the adjustment console never share a write permission", () => {
  assert.equal(ACCOUNTS_ADMIN_MANAGE_PERMISSION, SDKWORK_ACCOUNT_ADMIN_PERMISSIONS.policiesManage);
  assert.notEqual(
    ACCOUNTS_ADMIN_PERMISSION_MATRIX.policy,
    ACCOUNTS_ADMIN_PERMISSION_MATRIX.adjustments,
  );
  assert.notEqual(
    ACCOUNTS_ADMIN_PERMISSION_MATRIX.reservations,
    ACCOUNTS_ADMIN_PERMISSION_MATRIX.operations,
  );
});

it("every permission code is a dotted wallet or billing capability code", () => {
  for (const code of Object.values(SDKWORK_ACCOUNT_ADMIN_PERMISSIONS)) {
    assert.match(code, /^(wallet|billing)\.[a-z_]+\.[a-z_]+$/u, code);
  }
});

it("permission hints cover every mountable path", () => {
  assert.equal(ACCOUNTS_ADMIN_PERMISSION_HINTS.length, ACCOUNTS_ADMIN_ROUTE_RECORDS.length);
  for (const record of ACCOUNTS_ADMIN_ROUTE_RECORDS) {
    const hint = ACCOUNTS_ADMIN_PERMISSION_HINTS.find((entry) => entry.pathPrefix === record.path);
    assert.ok(hint, record.path);
    assert.equal(hint.requiredPermission, record.requiredPermission, record.path);
  }
});

it("every record stays on the backend-admin surface and names its SDK family", () => {
  for (const record of ACCOUNTS_ADMIN_ROUTE_RECORDS) {
    assert.equal(record.adminPackage, "@sdkwork/account-pc-admin-accounts");
    assert.equal(record.backendSdkFamily, "sdkwork-account-backend-sdk");
    assert.ok(record.path.startsWith("/admin/accounts"), record.path);
  }
});
