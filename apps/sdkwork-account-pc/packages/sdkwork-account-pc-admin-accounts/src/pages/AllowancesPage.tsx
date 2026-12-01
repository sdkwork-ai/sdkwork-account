import { useCallback, useEffect, useState } from "react";

import type {
  SdkworkAccountAdminPageInfo,
  SdkworkAccountAdminPointsLot,
  SdkworkAccountAdminScope,
  SdkworkAccountAdminService,
} from "../account-admin-service.ts";
import { formatExactInteger, formatTimestamp, shortId, toAccountAdminFailure, type AccountAdminFailure } from "../format.ts";
import {
  ADMIN_INPUT_CLASS_NAME,
  AdminBadge,
  AdminButton,
  AdminEmpty,
  AdminFailure,
  AdminField,
  AdminLoading,
  AdminPager,
  AdminSection,
  AdminTable,
  AdminTableCell,
  AdminTableRow,
} from "../components/AdminPageChrome.tsx";

const PAGE_SIZE = 50;

/** Copy the allowance page renders. */
export interface SdkworkAllowancesPageCopy {
  title: string;
  subtitle: string;
  refresh: string;
  loading: string;
  retry: string;
  empty: string;
  failure: string;
  pageSize: string;
  pageLabel: string;
  summary: string;
  expiringSoon: string;
  expired: string;
  columns: {
    source: string;
    granted: string;
    remaining: string;
    expiresAt: string;
    status: string;
    createdAt: string;
  };
  filters: {
    owner: string;
    ownerHint: string;
    organization: string;
    apply: string;
  };
}

export interface SdkworkAllowancesPageProps {
  service: SdkworkAccountAdminService;
  scope: SdkworkAccountAdminScope;
  copy: SdkworkAllowancesPageCopy;
  locale: "zh-CN" | "en-US";
  initialOwnerUserId?: string;
}

/** Lots expiring inside this window are flagged before they are lost. */
const EXPIRING_SOON_MS = 7 * 24 * 60 * 60 * 1_000;

function expiryTone(lot: SdkworkAccountAdminPointsLot, now: number): "critical" | "warning" | "neutral" {
  if (lot.expiresAt === null || lot.expiresAt === "") {
    return "neutral";
  }
  const expiry = new Date(lot.expiresAt).getTime();
  if (Number.isNaN(expiry)) {
    return "neutral";
  }
  if (expiry <= now) {
    return "critical";
  }
  return expiry - now <= EXPIRING_SOON_MS ? "warning" : "neutral";
}

/**
 * Allowance lots view.
 *
 * Points arrive in expiring lots, so the remaining amount and the expiry of each
 * lot matter more than the account total. A lot that expires this week and a lot
 * that expires next year are the same number in a sum and a different decision for
 * an operator, which is why the page flags the near ones instead of only listing
 * them. The page is read-only on purpose: expiry is a scheduled worker fact, and
 * the console never deletes an operator's balance by hand.
 */
export function SdkworkAllowancesPage({
  service,
  scope,
  copy,
  locale,
  initialOwnerUserId,
}: SdkworkAllowancesPageProps) {
  const [ownerUserId, setOwnerUserId] = useState(initialOwnerUserId ?? scope.ownerUserId ?? "");
  const [organizationId, setOrganizationId] = useState(scope.organizationId ?? "");
  const [lots, setLots] = useState<readonly SdkworkAccountAdminPointsLot[]>([]);
  const [pageInfo, setPageInfo] = useState<SdkworkAccountAdminPageInfo | null>(null);
  const [page, setPage] = useState(1);
  const [failure, setFailure] = useState<AccountAdminFailure | null>(null);
  const [loading, setLoading] = useState(false);

  useEffect(() => {
    setOwnerUserId(initialOwnerUserId ?? scope.ownerUserId ?? "");
    setOrganizationId(scope.organizationId ?? "");
    setPage(1);
  }, [scope, initialOwnerUserId]);

  const load = useCallback(
    async (target: number) => {
      const owner = ownerUserId.trim();
      const organization = organizationId.trim();
      if (owner === "" && organization === "") {
        setLots([]);
        setPageInfo(null);
        return;
      }
      setLoading(true);
      setFailure(null);
      try {
        const result = await service.listPointsLots(
          {
            ownerUserId: owner === "" ? undefined : owner,
            organizationId: organization === "" ? undefined : organization,
          },
          { page: target, pageSize: PAGE_SIZE },
        );
        setLots(result.items);
        setPageInfo(result.pageInfo);
      } catch (cause) {
        setLots([]);
        setPageInfo(null);
        setFailure(toAccountAdminFailure(cause));
      } finally {
        setLoading(false);
      }
    },
    [service, ownerUserId, organizationId],
  );

  useEffect(() => {
    void load(page);
  }, [load, page]);

  const now = Date.now();
  const remainingTotal = lots.reduce((total, lot) => total + BigInt(lot.remainingAmount || "0"), 0n);
  const expiringCount = lots.filter((lot) => expiryTone(lot, now) !== "neutral").length;
  const totalItems = pageInfo?.totalItems === undefined ? undefined : Number(pageInfo.totalItems);

  return (
    <AdminSection
      title={copy.title}
      subtitle={copy.subtitle}
      actions={(
        <AdminButton busy={loading} onClick={() => void load(page)}>
          {copy.refresh}
        </AdminButton>
      )}
    >
      <form
        className="grid grid-cols-1 gap-3 rounded-lg border border-slate-200 bg-white p-4 sm:grid-cols-2 xl:grid-cols-4 dark:border-white/10 dark:bg-[#17191f]"
        onSubmit={(event) => {
          event.preventDefault();
          setPage(1);
          void load(1);
        }}
      >
        <AdminField hint={copy.filters.ownerHint} label={copy.filters.owner}>
          <input
            className={ADMIN_INPUT_CLASS_NAME}
            inputMode="numeric"
            onChange={(event) => {
              setOwnerUserId(event.target.value);
              setPage(1);
            }}
            placeholder="10001"
            value={ownerUserId}
          />
        </AdminField>
        <AdminField label={copy.filters.organization}>
          <input
            className={ADMIN_INPUT_CLASS_NAME}
            inputMode="numeric"
            onChange={(event) => {
              setOrganizationId(event.target.value);
              setPage(1);
            }}
            placeholder="0"
            value={organizationId}
          />
        </AdminField>
        <div className="flex items-end">
          <AdminButton type="submit" variant="primary">{copy.filters.apply}</AdminButton>
        </div>
      </form>

      {failure === null ? null : (
        <AdminFailure
          label={copy.failure}
          message={failure.message}
          onRetry={() => void load(page)}
          retryLabel={copy.retry}
          traceId={failure.traceId}
        />
      )}

      {loading ? <AdminLoading>{copy.loading}</AdminLoading> : null}

      {!loading && lots.length === 0 ? <AdminEmpty>{copy.empty}</AdminEmpty> : null}

      {lots.length === 0 ? null : (
        <>
          <div className="flex flex-wrap items-center gap-2 text-sm text-slate-600 dark:text-slate-300">
            <AdminBadge tone="info">
              {copy.summary.replace("{remaining}", formatExactInteger(remainingTotal.toString(), locale))}
            </AdminBadge>
            {expiringCount === 0 ? null : (
              <AdminBadge tone="warning">{copy.expiringSoon.replace("{count}", String(expiringCount))}</AdminBadge>
            )}
          </div>

          <AdminTable
            caption={copy.title}
            columns={[
              { label: copy.columns.source },
              { label: copy.columns.granted, align: "right" },
              { label: copy.columns.remaining, align: "right" },
              { label: copy.columns.expiresAt },
              { label: copy.columns.status },
              { label: copy.columns.createdAt, secondary: true },
            ]}
          >
            {lots.map((lot) => {
              const tone = expiryTone(lot, now);
              return (
                <AdminTableRow key={lot.id}>
                  <AdminTableCell>
                    <span className="font-mono text-xs">{lot.sourceType}</span>
                    <span className="ml-1 text-xs text-slate-400" title={lot.sourceId}>/ {shortId(lot.sourceId, 8)}</span>
                  </AdminTableCell>
                  <AdminTableCell align="right">{formatExactInteger(lot.grantedAmount, locale)}</AdminTableCell>
                  <AdminTableCell align="right">{formatExactInteger(lot.remainingAmount, locale)}</AdminTableCell>
                  <AdminTableCell>
                    {lot.expiresAt === null ? "—" : formatTimestamp(lot.expiresAt, locale)}
                    {tone === "neutral" ? null : (
                      <span className="ml-1">
                        <AdminBadge tone={tone}>{tone === "critical" ? copy.expired : copy.expiringSoon.replace("{count}", "1")}</AdminBadge>
                      </span>
                    )}
                  </AdminTableCell>
                  <AdminTableCell><AdminBadge tone={lot.status === "active" ? "positive" : "neutral"}>{lot.status}</AdminBadge></AdminTableCell>
                  <AdminTableCell secondary>{formatTimestamp(lot.createdAt, locale)}</AdminTableCell>
                </AdminTableRow>
              );
            })}
          </AdminTable>

          <AdminPager
            disabled={loading}
            hasMore={pageInfo?.hasMore === true}
            label={copy.pageLabel}
            onPageChange={setPage}
            page={page}
            pageSize={pageInfo?.pageSize ?? PAGE_SIZE}
            pageSizeLabel={copy.pageSize}
            totalItems={totalItems}
          />
        </>
      )}
    </AdminSection>
  );
}
