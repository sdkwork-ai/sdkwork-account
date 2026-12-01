import { useCallback, useEffect, useState } from "react";

import type {
  SdkworkAccountAdminService,
  SdkworkAccountAdminOverview,
  SdkworkAccountAdminScope,
} from "../account-admin-service.ts";
import { basisPoints, formatBasisPoints, formatExactDecimal, formatExactInteger, toAccountAdminFailure, type AccountAdminFailure } from "../format.ts";
import {
  AdminBadge,
  AdminButton,
  AdminEmpty,
  AdminFailure,
  AdminLoading,
  AdminMetric,
  AdminSection,
  AdminTable,
  AdminTableCell,
  AdminTableRow,
} from "../components/AdminPageChrome.tsx";

/** Copy the overview renders; kept as props so the host owns localization. */
export interface SdkworkAccountsOverviewCopy {
  title: string;
  subtitle: string;
  refresh: string;
  loading: string;
  retry: string;
  availableLabel: string;
  frozenLabel: string;
  frozenShareLabel: string;
  lotsLabel: string;
  accountsHeading: string;
  empty: string;
  failure: string;
  blankScopeNotice: string;
  frozenWarning: string;
  columns: {
    owner: string;
    asset: string;
    currency: string;
    available: string;
    frozen: string;
    pending: string;
    status: string;
  };
  assetTypes: Record<"cash" | "points" | "token_bank", string>;
}

export interface SdkworkAccountsOverviewPageProps {
  service: SdkworkAccountAdminService;
  scope: SdkworkAccountAdminScope;
  copy: SdkworkAccountsOverviewCopy;
  locale: "zh-CN" | "en-US";
  /** Opens the account directory pre-filtered for one owner. */
  onOpenOwner?: (ownerUserId: string) => void;
}

/**
 * Frozen share above which the page warns.
 *
 * At 30% frozen a wallet still passes most requests, but the burst headroom that
 * admission needs is already thin; below this line the warning would fire on every
 * healthy tenant and stop being read.
 */
const FROZEN_SHARE_WARNING_BPS = 3_000;

/**
 * Account centre overview.
 *
 * The page answers the question an operator could not answer during a production
 * incident: how much of the wallet is frozen right now. Available and frozen are
 * shown together with their ratio, because a wallet that looks funded can still
 * refuse every request when its frozen share is high.
 */
export function SdkworkAccountsOverviewPage({
  service,
  scope,
  copy,
  locale,
  onOpenOwner,
}: SdkworkAccountsOverviewPageProps) {
  const [overview, setOverview] = useState<SdkworkAccountAdminOverview | null>(null);
  const [failure, setFailure] = useState<AccountAdminFailure | null>(null);
  const [loading, setLoading] = useState(true);

  const load = useCallback(async () => {
    setLoading(true);
    setFailure(null);
    try {
      setOverview(await service.loadOverview(scope));
    } catch (cause) {
      setFailure(toAccountAdminFailure(cause));
    } finally {
      setLoading(false);
    }
  }, [service, scope]);

  useEffect(() => {
    void load();
  }, [load]);

  const frozenShareBps = overview === null
    ? null
    : overview.frozenShareBps;
  const cashEntries = Object.entries(overview?.cashByCurrency ?? {});
  const isBlankScope = (scope.organizationId ?? "") === "" && (scope.ownerUserId ?? "") === "";

  return (
    <AdminSection
      title={copy.title}
      subtitle={copy.subtitle}
      actions={(
        <AdminButton busy={loading} onClick={() => void load()}>
          {copy.refresh}
        </AdminButton>
      )}
    >
      {isBlankScope ? (
        <p className="rounded-lg border border-slate-200 bg-slate-50 px-4 py-3 text-sm text-slate-600 dark:border-white/10 dark:bg-white/5 dark:text-slate-300">
          {copy.blankScopeNotice}
        </p>
      ) : null}

      {failure === null ? null : (
        <AdminFailure
          label={copy.failure}
          message={failure.message}
          onRetry={() => void load()}
          retryLabel={copy.retry}
          traceId={failure.traceId}
        />
      )}

      {loading && overview === null ? <AdminLoading>{copy.loading}</AdminLoading> : null}

      {overview === null ? null : (
        <>
          <div className="grid grid-cols-1 gap-3 sm:grid-cols-2 xl:grid-cols-4">
            <AdminMetric
              label={copy.availableLabel}
              value={formatExactInteger(overview.availablePoints, locale)}
            />
            <AdminMetric
              label={copy.frozenLabel}
              tone={frozenShareBps !== null && frozenShareBps >= FROZEN_SHARE_WARNING_BPS ? "warning" : "neutral"}
              value={formatExactInteger(overview.frozenPoints, locale)}
            />
            <AdminMetric
              label={copy.frozenShareLabel}
              tone={frozenShareBps !== null && frozenShareBps >= FROZEN_SHARE_WARNING_BPS ? "critical" : "neutral"}
              value={formatBasisPoints(frozenShareBps)}
            />
            <AdminMetric label={copy.lotsLabel} value={formatExactInteger(String(overview.activeLotCount), locale)} />
          </div>

          {frozenShareBps !== null && frozenShareBps >= FROZEN_SHARE_WARNING_BPS ? (
            <p
              role="status"
              className="rounded-lg border border-amber-300 bg-amber-50 px-4 py-3 text-sm text-amber-800 dark:border-amber-500/40 dark:bg-amber-500/10 dark:text-amber-300"
            >
              {copy.frozenWarning}
            </p>
          ) : null}

          {cashEntries.length === 0 ? null : (
            <div className="flex flex-wrap gap-2">
              {cashEntries.map(([currency, amount]) => (
                <AdminBadge key={currency} tone="info">
                  {currency} {formatExactDecimal(amount, 2, locale)}
                </AdminBadge>
              ))}
            </div>
          )}

          <h2 className="text-sm font-semibold text-slate-700 dark:text-slate-200">{copy.accountsHeading}</h2>

          {overview.accounts.length === 0 ? (
            <AdminEmpty>{copy.empty}</AdminEmpty>
          ) : (
            <AdminTable
              caption={copy.accountsHeading}
              columns={[
                { label: copy.columns.owner },
                { label: copy.columns.asset },
                { label: copy.columns.currency, secondary: true },
                { label: copy.columns.available, align: "right" },
                { label: copy.columns.frozen, align: "right" },
                { label: copy.columns.pending, align: "right", secondary: true },
                { label: copy.columns.status },
              ]}
            >
              {overview.accounts.map((account) => {
                const frozenOfWallet = basisPoints(account.frozenAmount, account.availableAmount);
                return (
                  <AdminTableRow key={account.id}>
                    <AdminTableCell>
                      {onOpenOwner === undefined ? (
                        <span className="font-mono text-xs">{account.ownerUserId}</span>
                      ) : (
                        <button
                          className="font-mono text-xs text-lobster-600 underline-offset-2 hover:underline dark:text-lobster-400"
                          onClick={() => onOpenOwner(account.ownerUserId)}
                          type="button"
                        >
                          {account.ownerUserId}
                        </button>
                      )}
                      {account.organizationId === null ? null : (
                        <span className="ml-1 text-xs text-slate-400">/ {account.organizationId}</span>
                      )}
                    </AdminTableCell>
                    <AdminTableCell>{copy.assetTypes[account.assetType] ?? account.assetType}</AdminTableCell>
                    <AdminTableCell secondary>{account.currencyCode ?? "—"}</AdminTableCell>
                    <AdminTableCell align="right">
                      {account.assetType === "cash"
                        ? formatExactDecimal(account.availableAmount, 2, locale)
                        : formatExactInteger(account.availableAmount, locale)}
                    </AdminTableCell>
                    <AdminTableCell align="right">
                      {account.assetType === "cash"
                        ? formatExactDecimal(account.frozenAmount, 2, locale)
                        : formatExactInteger(account.frozenAmount, locale)}
                      {frozenOfWallet === null || frozenOfWallet === 0 ? null : (
                        <span className="ml-1 text-xs text-amber-600 dark:text-amber-400">
                          {formatBasisPoints(frozenOfWallet)}
                        </span>
                      )}
                    </AdminTableCell>
                    <AdminTableCell align="right" secondary>
                      {account.assetType === "cash"
                        ? formatExactDecimal(account.pendingAmount, 2, locale)
                        : formatExactInteger(account.pendingAmount, locale)}
                    </AdminTableCell>
                    <AdminTableCell>
                      <AdminBadge tone={account.status === "active" ? "positive" : "neutral"}>{account.status}</AdminBadge>
                    </AdminTableCell>
                  </AdminTableRow>
                );
              })}
            </AdminTable>
          )}
        </>
      )}
    </AdminSection>
  );
}
