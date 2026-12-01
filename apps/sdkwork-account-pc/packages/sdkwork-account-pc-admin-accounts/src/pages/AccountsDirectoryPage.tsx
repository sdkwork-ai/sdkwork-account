import { useCallback, useEffect, useState } from "react";

import type {
  SdkworkAccountAdminScope,
  SdkworkAccountAdminService,
  SdkworkAccountAdminWalletAccount,
} from "../account-admin-service.ts";
import {
  ACCOUNT_ASSET_TYPES,
  ACCOUNT_OWNER_TYPES,
  formatExactDecimal,
  formatExactInteger,
  sortByOwnerThenAsset,
  toAccountAdminFailure,
  type AccountAdminFailure,
  type AccountAssetType,
  type AccountOwnerType,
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
  AdminSection,
  AdminTable,
  AdminTableCell,
  AdminTableRow,
} from "../components/AdminPageChrome.tsx";

/** Copy the directory page renders. */
export interface SdkworkAccountsDirectoryPageCopy {
  title: string;
  subtitle: string;
  search: string;
  reset: string;
  loading: string;
  retry: string;
  empty: string;
  emptyFiltered: string;
  failure: string;
  summary: string;
  filters: {
    owner: string;
    ownerHint: string;
    organization: string;
    organizationHint: string;
    ownerType: string;
    assetType: string;
    all: string;
  };
  ownerTypes: Record<"USER" | "ORGANIZATION", string>;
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

export interface SdkworkAccountsDirectoryPageProps {
  service: SdkworkAccountAdminService;
  scope: SdkworkAccountAdminScope;
  copy: SdkworkAccountsDirectoryPageCopy;
  locale: "zh-CN" | "en-US";
  /** Focuses one owner: used by the overview and by deep-linked support tickets. */
  initialOwnerUserId?: string;
  onOpenLedger?: (ownerUserId: string) => void;
}

interface DirectoryFilters {
  ownerUserId: string;
  organizationId: string;
  ownerType: "" | AccountOwnerType;
  assetType: "" | AccountAssetType;
}

function toFilters(scope: SdkworkAccountAdminScope, initialOwnerUserId?: string): DirectoryFilters {
  return {
    ownerUserId: initialOwnerUserId ?? scope.ownerUserId ?? "",
    organizationId: scope.organizationId ?? "",
    ownerType: scope.ownerType ?? "",
    assetType: scope.assetType ?? "",
  };
}

/**
 * Reads one page of wallet accounts for the requested owner.
 *
 * There is no cross-owner account directory in the account contract: the backend
 * answers `accounts.list` for the caller's owner (or the organization scope in the
 * token). The page therefore states that requirement up front instead of showing
 * the operator's own wallet under a heading that promises everyone's.
 */
async function loadAccounts(
  service: SdkworkAccountAdminService,
  filters: DirectoryFilters,
): Promise<readonly SdkworkAccountAdminWalletAccount[]> {
  const ownerUserId = filters.ownerUserId.trim();
  if (ownerUserId === "" && filters.organizationId.trim() === "") {
    return [];
  }
  return service.listAccounts({
    ownerUserId: ownerUserId === "" ? undefined : ownerUserId,
    organizationId: filters.organizationId.trim() === "" ? undefined : filters.organizationId.trim(),
    ownerType: filters.ownerType === "" ? undefined : filters.ownerType,
    assetType: filters.assetType === "" ? undefined : filters.assetType,
  });
}

/** Formats a balance in the unit that matches its asset family. */
function formatBalance(account: SdkworkAccountAdminWalletAccount, amount: string, locale: "zh-CN" | "en-US"): string {
  return account.assetType === "cash" ? formatExactDecimal(amount, 2, locale) : formatExactInteger(amount, locale);
}

/**
 * Wallet account lookup.
 *
 * The overview answers "how much is frozen"; this page answers "which wallet is
 * it". An operator narrows by owner and organization, then follows one account
 * into its ledger, which is the action a support ticket actually needs.
 */
export function SdkworkAccountsDirectoryPage({
  service,
  scope,
  copy,
  locale,
  initialOwnerUserId,
  onOpenLedger,
}: SdkworkAccountsDirectoryPageProps) {
  const [filters, setFilters] = useState<DirectoryFilters>(() => toFilters(scope, initialOwnerUserId));
  const [accounts, setAccounts] = useState<readonly SdkworkAccountAdminWalletAccount[]>([]);
  const [failure, setFailure] = useState<AccountAdminFailure | null>(null);
  const [loading, setLoading] = useState(false);
  const [hasSearched, setHasSearched] = useState(false);

  const runSearch = useCallback(async (next: DirectoryFilters) => {
    setLoading(true);
    setFailure(null);
    setHasSearched(true);
    try {
      setAccounts(await loadAccounts(service, next));
    } catch (cause) {
      setAccounts([]);
      setFailure(toAccountAdminFailure(cause));
    } finally {
      setLoading(false);
    }
  }, [service]);

  useEffect(() => {
    setFilters(toFilters(scope, initialOwnerUserId));
  }, [scope, initialOwnerUserId]);

  // A deep link (an overview row, a support ticket) arrives with the owner already
  // chosen; issuing the read on that first render keeps the page from asking the
  // operator to press the same button twice.
  useEffect(() => {
    const initial = toFilters(scope, initialOwnerUserId);
    if (initial.ownerUserId.trim() === "" && initial.organizationId.trim() === "") {
      return;
    }
    void runSearch(initial);
  }, [runSearch, scope, initialOwnerUserId]);

  const orderedAccounts = sortByOwnerThenAsset(accounts);

  return (
    <AdminSection
      title={copy.title}
      subtitle={copy.subtitle}
      actions={(
        <AdminButton busy={loading} onClick={() => void runSearch(filters)} variant="primary">
          {copy.search}
        </AdminButton>
      )}
    >
      <form
        className="grid grid-cols-1 gap-3 rounded-lg border border-slate-200 bg-white p-4 sm:grid-cols-2 xl:grid-cols-4 dark:border-white/10 dark:bg-[#17191f]"
        onSubmit={(event) => {
          event.preventDefault();
          void runSearch(filters);
        }}
      >
        <AdminField hint={copy.filters.ownerHint} label={copy.filters.owner}>
          <input
            className={ADMIN_INPUT_CLASS_NAME}
            inputMode="numeric"
            onChange={(event) => setFilters({ ...filters, ownerUserId: event.target.value })}
            placeholder="10001"
            value={filters.ownerUserId}
          />
        </AdminField>
        <AdminField hint={copy.filters.organizationHint} label={copy.filters.organization}>
          <input
            className={ADMIN_INPUT_CLASS_NAME}
            inputMode="numeric"
            onChange={(event) => setFilters({ ...filters, organizationId: event.target.value })}
            placeholder="0"
            value={filters.organizationId}
          />
        </AdminField>
        <AdminField label={copy.filters.ownerType}>
          <select
            className={ADMIN_SELECT_CLASS_NAME}
            onChange={(event) => setFilters({ ...filters, ownerType: event.target.value as DirectoryFilters["ownerType"] })}
            value={filters.ownerType}
          >
            <option value="">{copy.filters.all}</option>
            {ACCOUNT_OWNER_TYPES.map((ownerType) => (
              <option key={ownerType} value={ownerType}>{copy.ownerTypes[ownerType]}</option>
            ))}
          </select>
        </AdminField>
        <AdminField label={copy.filters.assetType}>
          <select
            className={ADMIN_SELECT_CLASS_NAME}
            onChange={(event) => setFilters({ ...filters, assetType: event.target.value as DirectoryFilters["assetType"] })}
            value={filters.assetType}
          >
            <option value="">{copy.filters.all}</option>
            {ACCOUNT_ASSET_TYPES.map((assetType) => (
              <option key={assetType} value={assetType}>{copy.assetTypes[assetType]}</option>
            ))}
          </select>
        </AdminField>
      </form>

      {failure === null ? null : (
        <AdminFailure
          label={copy.failure}
          message={failure.message}
          onRetry={() => void runSearch(filters)}
          retryLabel={copy.retry}
          traceId={failure.traceId}
        />
      )}

      {loading ? <AdminLoading>{copy.loading}</AdminLoading> : null}

      {!loading && orderedAccounts.length === 0 ? (
        <AdminEmpty>{hasSearched ? copy.emptyFiltered : copy.empty}</AdminEmpty>
      ) : null}

      {orderedAccounts.length === 0 ? null : (
        <>
          <p className="text-sm text-slate-500 dark:text-slate-400">
            {copy.summary.replace("{count}", String(orderedAccounts.length))}
          </p>
          <AdminTable
            caption={copy.title}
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
            {orderedAccounts.map((account) => (
              <AdminTableRow key={account.id}>
                <AdminTableCell>
                  {onOpenLedger === undefined ? (
                    <span className="font-mono text-xs">{account.ownerUserId}</span>
                  ) : (
                    <button
                      className="font-mono text-xs text-lobster-600 underline-offset-2 hover:underline dark:text-lobster-400"
                      onClick={() => onOpenLedger(account.ownerUserId)}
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
                <AdminTableCell align="right">{formatBalance(account, account.availableAmount, locale)}</AdminTableCell>
                <AdminTableCell align="right">{formatBalance(account, account.frozenAmount, locale)}</AdminTableCell>
                <AdminTableCell align="right" secondary>{formatBalance(account, account.pendingAmount, locale)}</AdminTableCell>
                <AdminTableCell>
                  <AdminBadge tone={account.status === "active" ? "positive" : "neutral"}>{account.status}</AdminBadge>
                </AdminTableCell>
              </AdminTableRow>
            ))}
          </AdminTable>
        </>
      )}
    </AdminSection>
  );
}
