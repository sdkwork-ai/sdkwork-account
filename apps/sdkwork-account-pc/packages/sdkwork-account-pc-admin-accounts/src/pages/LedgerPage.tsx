import { useCallback, useEffect, useState } from "react";

import type {
  SdkworkAccountAdminLedgerEntry,
  SdkworkAccountAdminPageInfo,
  SdkworkAccountAdminScope,
  SdkworkAccountAdminService,
} from "../account-admin-service.ts";
import {
  ACCOUNT_ASSET_TYPES,
  formatExactDecimal,
  formatExactInteger,
  formatTimestamp,
  ledgerDirectionSign,
  shortId,
  toAccountAdminFailure,
  type AccountAdminFailure,
  type AccountAssetType,
} from "../format.ts";
import {
  ADMIN_INPUT_CLASS_NAME,
  ADMIN_SELECT_CLASS_NAME,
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

/** Copy the ledger page renders. */
export interface SdkworkLedgerPageCopy {
  title: string;
  subtitle: string;
  refresh: string;
  loading: string;
  retry: string;
  empty: string;
  blankScopeNotice: string;
  failure: string;
  pageSize: string;
  pageLabel: string;
  filters: {
    owner: string;
    ownerHint: string;
    organization: string;
    assetType: string;
    all: string;
    apply: string;
  };
  columns: {
    createdAt: string;
    direction: string;
    assetType: string;
    amount: string;
    balanceAfter: string;
    businessType: string;
    requestNo: string;
  };
  assetTypes: Record<"cash" | "points" | "token_bank", string>;
  directions: Record<"credit" | "debit", string>;
}

export interface SdkworkLedgerPageProps {
  service: SdkworkAccountAdminService;
  scope: SdkworkAccountAdminScope;
  copy: SdkworkLedgerPageCopy;
  locale: "zh-CN" | "en-US";
  /** Owner a deep link focuses, for example the row an operator clicked. */
  initialOwnerUserId?: string;
}

/**
 * Ledger view.
 *
 * Every wallet movement is one row, so an operator can reconcile a support report
 * against real debits and credits instead of trusting a balance snapshot. The page
 * is server-paged: a busy wallet produces far more rows than one screen, and the
 * account contract already exposes `page`/`page_size` for it.
 */
export function SdkworkLedgerPage({
  service,
  scope,
  copy,
  locale,
  initialOwnerUserId,
}: SdkworkLedgerPageProps) {
  const [ownerUserId, setOwnerUserId] = useState(initialOwnerUserId ?? scope.ownerUserId ?? "");
  const [organizationId, setOrganizationId] = useState(scope.organizationId ?? "");
  const [assetType, setAssetType] = useState<"" | AccountAssetType>(scope.assetType ?? "");
  const [entries, setEntries] = useState<readonly SdkworkAccountAdminLedgerEntry[]>([]);
  const [pageInfo, setPageInfo] = useState<SdkworkAccountAdminPageInfo | null>(null);
  const [page, setPage] = useState(1);
  const [failure, setFailure] = useState<AccountAdminFailure | null>(null);
  const [loading, setLoading] = useState(false);

  useEffect(() => {
    setOwnerUserId(initialOwnerUserId ?? scope.ownerUserId ?? "");
    setOrganizationId(scope.organizationId ?? "");
    setAssetType(scope.assetType ?? "");
    setPage(1);
  }, [scope, initialOwnerUserId]);

  const load = useCallback(
    async (target: number) => {
      const owner = ownerUserId.trim();
      const organization = organizationId.trim();
      if (owner === "" && organization === "") {
        setEntries([]);
        setPageInfo(null);
        return;
      }
      setLoading(true);
      setFailure(null);
      try {
        const result = await service.listLedgerEntries(
          {
            ownerUserId: owner === "" ? undefined : owner,
            organizationId: organization === "" ? undefined : organization,
            assetType: assetType === "" ? undefined : assetType,
          },
          { page: target, pageSize: PAGE_SIZE },
        );
        setEntries(result.items);
        setPageInfo(result.pageInfo);
      } catch (cause) {
        setEntries([]);
        setPageInfo(null);
        setFailure(toAccountAdminFailure(cause));
      } finally {
        setLoading(false);
      }
    },
    [service, ownerUserId, organizationId, assetType],
  );

  useEffect(() => {
    void load(page);
  }, [load, page]);

  const isBlankScope = ownerUserId.trim() === "" && organizationId.trim() === "";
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
        <AdminField label={copy.filters.assetType}>
          <select
            className={ADMIN_SELECT_CLASS_NAME}
            onChange={(event) => {
              setAssetType(event.target.value as "" | AccountAssetType);
              setPage(1);
            }}
            value={assetType}
          >
            <option value="">{copy.filters.all}</option>
            {ACCOUNT_ASSET_TYPES.map((kind) => (
              <option key={kind} value={kind}>{copy.assetTypes[kind]}</option>
            ))}
          </select>
        </AdminField>
        <div className="flex items-end">
          <AdminButton type="submit" variant="primary">{copy.filters.apply}</AdminButton>
        </div>
      </form>

      {isBlankScope ? (
        <p className="rounded-lg border border-slate-200 bg-slate-50 px-4 py-3 text-sm text-slate-600 dark:border-white/10 dark:bg-white/5 dark:text-slate-300">
          {copy.blankScopeNotice}
        </p>
      ) : null}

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

      {!loading && !isBlankScope && entries.length === 0 ? <AdminEmpty>{copy.empty}</AdminEmpty> : null}

      {entries.length === 0 ? null : (
        <>
          <AdminTable
            caption={copy.title}
            columns={[
              { label: copy.columns.createdAt },
              { label: copy.columns.direction },
              { label: copy.columns.assetType, secondary: true },
              { label: copy.columns.amount, align: "right" },
              { label: copy.columns.balanceAfter, align: "right" },
              { label: copy.columns.businessType, secondary: true },
              { label: copy.columns.requestNo, secondary: true },
            ]}
          >
            {entries.map((entry) => (
              <AdminTableRow key={entry.id}>
                <AdminTableCell>{formatTimestamp(entry.createdAt, locale)}</AdminTableCell>
                <AdminTableCell>
                  <AdminBadge tone={entry.direction === "credit" ? "positive" : "info"}>
                    {ledgerDirectionSign(entry.direction)} {copy.directions[entry.direction] ?? entry.direction}
                  </AdminBadge>
                </AdminTableCell>
                <AdminTableCell secondary>{copy.assetTypes[entry.assetType] ?? entry.assetType}</AdminTableCell>
                <AdminTableCell align="right">
                  {entry.assetType === "cash"
                    ? formatExactDecimal(entry.amount, 2, locale)
                    : formatExactInteger(entry.amount, locale)}
                </AdminTableCell>
                <AdminTableCell align="right">
                  {entry.assetType === "cash"
                    ? formatExactDecimal(entry.balanceAfter, 2, locale)
                    : formatExactInteger(entry.balanceAfter, locale)}
                </AdminTableCell>
                <AdminTableCell secondary mono>{entry.businessType}</AdminTableCell>
                <AdminTableCell secondary mono>
                  <span title={entry.requestNo}>{shortId(entry.requestNo, 10)}</span>
                </AdminTableCell>
              </AdminTableRow>
            ))}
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
