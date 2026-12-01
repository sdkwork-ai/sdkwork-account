/**
 * Package-local operator messages for the account centre.
 *
 * Layout follows I18N_SPEC §6.1: one fragment per capability slice, per locale,
 * under `i18n/<locale>/commerce/accounts/`. The host owns language selection;
 * this package owns the copy so a view never hardcodes an operator-facing string.
 */
import { accountsAdminOverview as overviewZh } from './zh-CN/commerce/accounts/overview.ts';
import { accountsAdminDirectory as directoryZh } from './zh-CN/commerce/accounts/directory.ts';
import { accountsAdminLedger as ledgerZh } from './zh-CN/commerce/accounts/ledger.ts';
import { accountsAdminAllowances as allowancesZh } from './zh-CN/commerce/accounts/allowances.ts';
import { accountsAdminReservations as reservationsZh } from './zh-CN/commerce/accounts/reservations.ts';
import { accountsAdminAdjustments as adjustmentsZh } from './zh-CN/commerce/accounts/adjustments.ts';
import { accountsAdminPolicy as policyZh } from './zh-CN/commerce/accounts/policy.ts';
import { accountsAdminSimulate as simulateZh } from './zh-CN/commerce/accounts/simulate.ts';
import { accountsAdminOperations as operationsZh } from './zh-CN/commerce/accounts/operations.ts';
import { accountsAdminRoutes as routesZh } from './zh-CN/commerce/accounts/routes.ts';
import { accountsAdminOverview as overviewEn } from './en-US/commerce/accounts/overview.ts';
import { accountsAdminDirectory as directoryEn } from './en-US/commerce/accounts/directory.ts';
import { accountsAdminLedger as ledgerEn } from './en-US/commerce/accounts/ledger.ts';
import { accountsAdminAllowances as allowancesEn } from './en-US/commerce/accounts/allowances.ts';
import { accountsAdminReservations as reservationsEn } from './en-US/commerce/accounts/reservations.ts';
import { accountsAdminAdjustments as adjustmentsEn } from './en-US/commerce/accounts/adjustments.ts';
import { accountsAdminPolicy as policyEn } from './en-US/commerce/accounts/policy.ts';
import { accountsAdminSimulate as simulateEn } from './en-US/commerce/accounts/simulate.ts';
import { accountsAdminOperations as operationsEn } from './en-US/commerce/accounts/operations.ts';
import { accountsAdminRoutes as routesEn } from './en-US/commerce/accounts/routes.ts';

export type SdkworkAccountsAdminLocale = "zh-CN" | "en-US";

/**
 * Widens literal copy so any locale satisfies the same bundle type.
 *
 * The fragments are `as const` (they are catalogs, and literal keys catch typos),
 * but a locale bundle must not be pinned to another locale's exact strings.
 */
type WidenStrings<T> = {
  [K in keyof T]: T[K] extends string ? string : WidenStrings<T[K]>;
};

export interface SdkworkAccountsAdminMessages {
  overview: WidenStrings<typeof overviewZh>;
  directory: WidenStrings<typeof directoryZh>;
  ledger: WidenStrings<typeof ledgerZh>;
  allowances: WidenStrings<typeof allowancesZh>;
  reservations: WidenStrings<typeof reservationsZh>;
  adjustments: WidenStrings<typeof adjustmentsZh>;
  policy: WidenStrings<typeof policyZh>;
  simulate: WidenStrings<typeof simulateZh>;
  operations: WidenStrings<typeof operationsZh>;
  routes: WidenStrings<typeof routesZh>;
}

export const SDKWORK_ACCOUNTS_ADMIN_MESSAGES: Record<SdkworkAccountsAdminLocale, SdkworkAccountsAdminMessages> = {
  "zh-CN": {
    overview: overviewZh,
    directory: directoryZh,
    ledger: ledgerZh,
    allowances: allowancesZh,
    reservations: reservationsZh,
    adjustments: adjustmentsZh,
    policy: policyZh,
    simulate: simulateZh,
    operations: operationsZh,
    routes: routesZh,
  },
  "en-US": {
    overview: overviewEn,
    directory: directoryEn,
    ledger: ledgerEn,
    allowances: allowancesEn,
    reservations: reservationsEn,
    adjustments: adjustmentsEn,
    policy: policyEn,
    simulate: simulateEn,
    operations: operationsEn,
    routes: routesEn,
  },
};

/**
 * Resolves the bundle for a host locale.
 *
 * The host passes its i18next language, which may be a regional variant of a
 * supported locale (`zh-Hans-CN`) or a locale this package does not translate. The
 * lookup therefore normalises by language subtag and falls back to English, so a
 * Russian operator reads English copy instead of seeing raw keys.
 */
export function resolveSdkworkAccountsAdminLocale(locale: string | null | undefined): SdkworkAccountsAdminLocale {
  const normalized = (locale ?? "").trim().toLowerCase();
  if (normalized === "" || normalized === "en" || normalized.startsWith("en-")) {
    return "en-US";
  }
  if (normalized === "zh" || normalized.startsWith("zh-")) {
    return "zh-CN";
  }
  return "en-US";
}

/** Returns the message bundle for a locale, falling back to English. */
export function accountsAdminMessages(locale: string | null | undefined): SdkworkAccountsAdminMessages {
  return SDKWORK_ACCOUNTS_ADMIN_MESSAGES[resolveSdkworkAccountsAdminLocale(locale)];
}
