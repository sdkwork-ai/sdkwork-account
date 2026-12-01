/**
 * Route contribution for an admin host.
 *
 * Mirrors the host pattern used by the Cloud Router console
 * (`src/admin/*HostMount.tsx` consumes each admin package's route records): the
 * host owns navigation, layout and permission checks, while this package declares
 * what it can render.
 *
 * The account application in this repository is the end-user wallet surface and
 * therefore does not mount these records; the platform admin host does.
 */

import { ACCOUNTS_ADMIN_PERMISSION_MATRIX } from "./permissions.ts";
import { sdkworkAccountPcAdminAccountsRoutes, type SdkworkAccountsAdminScreen } from "./routes.ts";

/** Permission a host checks before rendering a read-only account-centre route. */
export const ACCOUNTS_ADMIN_READ_PERMISSION = ACCOUNTS_ADMIN_PERMISSION_MATRIX.overview;
/** Permission a host checks before rendering the policy editor. */
export const ACCOUNTS_ADMIN_MANAGE_PERMISSION = ACCOUNTS_ADMIN_PERMISSION_MATRIX.policy;

/** One route the admin host may mount for the account centre. */
export interface SdkworkAccountsAdminRouteRecord {
  /** Absolute admin path, e.g. `/admin/accounts/overview`. */
  path: string;
  /** Machine key into this package's message bundle (`routes.<screen>.title`). */
  titleKey: string;
  /** Screen key the host maps to a view element. */
  screen: SdkworkAccountsAdminScreen;
  /** Permission the host must verify before rendering the route. */
  requiredPermission: string;
  /** Admin package that provides the view. */
  adminPackage: "@sdkwork/account-pc-admin-accounts";
  /** Backend SDK family the view reads. */
  backendSdkFamily: "sdkwork-account-backend-sdk";
}

/**
 * Records a host can mount directly.
 *
 * Reads (`overview`, `directory`, `ledger`, `allowances`) share one read
 * permission; every screen that changes money or funding rules carries its own
 * finer permission, so an operator can be granted the lookup and denied the write.
 */
export const ACCOUNTS_ADMIN_ROUTE_RECORDS: readonly SdkworkAccountsAdminRouteRecord[] =
  sdkworkAccountPcAdminAccountsRoutes.map((route) => ({
    path: route.path,
    titleKey: route.titleKey,
    screen: route.screen,
    requiredPermission: ACCOUNTS_ADMIN_PERMISSION_MATRIX[route.screen],
    adminPackage: "@sdkwork/account-pc-admin-accounts",
    backendSdkFamily: "sdkwork-account-backend-sdk",
  }));

/** Path permission hints for a host that resolves routes from a prefix table. */
export const ACCOUNTS_ADMIN_PERMISSION_HINTS: readonly {
  pathPrefix: string;
  requiredPermission: string;
}[] = ACCOUNTS_ADMIN_ROUTE_RECORDS.map((record) => ({
  pathPrefix: record.path,
  requiredPermission: record.requiredPermission,
}));

export type SdkworkAccountsAdminRouteId = (typeof sdkworkAccountPcAdminAccountsRoutes)[number]["id"];
