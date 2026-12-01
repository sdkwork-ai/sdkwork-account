import { useCallback, useEffect, useState } from "react";

import type {
  SdkworkAccountAdminHold,
  SdkworkAccountAdminPageInfo,
  SdkworkAccountAdminScope,
  SdkworkAccountAdminService,
} from "../account-admin-service.ts";
import {
  ACCOUNT_ASSET_TYPES,
  formatExactInteger,
  formatTimestamp,
  holdStatusTone,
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

/** Reservation states the operator can filter by. */
export const HOLD_STATUS_FILTERS = ["held", "settled", "released", "expired"] as const;
export type HoldStatusFilter = (typeof HOLD_STATUS_FILTERS)[number];

/** Copy the reservations console renders. */
export interface SdkworkReservationsPageCopy {
  title: string;
  subtitle: string;
  refresh: string;
  loading: string;
  retry: string;
  blankScopeNotice: string;
  failure: string;
  hint: string;
  pageSize: string;
  pageLabel: string;
  summary: string;
  empty: string;
  emptyOpen: string;
  settleHeading: string;
  settleHint: string;
  releaseHeading: string;
  releaseHint: string;
  maintainHeading: string;
  maintainHint: string;
  maintainAction: string;
  maintainBusy: string;
  maintainDone: string;
  maintainFailure: string;
  settledNotice: string;
  releasedNotice: string;
  replayedNotice: string;
  settle: string;
  settling: string;
  release: string;
  releasing: string;
  resultHeading: string;
  filters: {
    owner: string;
    ownerHint: string;
    organization: string;
    assetType: string;
    status: string;
    all: string;
    apply: string;
  };
  columns: {
    hold: string;
    account: string;
    owner: string;
    asset: string;
    amount: string;
    settled: string;
    released: string;
    status: string;
    expiresAt: string;
    createdAt: string;
    actions: string;
  };
  form: {
    holdId: string;
    holdIdHint: string;
    settledAmount: string;
    settledAmountHint: string;
    requestNo: string;
    requestNoHint: string;
    invalidAmount: string;
  };
  statusLabels: Record<HoldStatusFilter, string>;
}

export interface SdkworkReservationsPageProps {
  service: SdkworkAccountAdminService;
  scope: SdkworkAccountAdminScope;
  copy: SdkworkReservationsPageCopy;
  locale: "zh-CN" | "en-US";
  /** Tenant the commands are issued for. */
  tenantId: string;
  /** Hold id a deep link focuses (for example from a support ticket). */
  initialHoldId?: string;
  initialOwnerUserId?: string;
}

function createIdempotencyKey(prefix: string): string {
  const random = typeof crypto !== "undefined" && typeof crypto.randomUUID === "function"
    ? crypto.randomUUID()
    : `${Date.now().toString(36)}-${Math.random().toString(36).slice(2)}`;
  return `${prefix}-${random}`;
}

/**
 * Reservations console.
 *
 * Admission freezes points before a request runs and settles afterwards. A hold
 * that never settles is money the customer cannot spend, so this surface is the
 * operator override.
 *
 * Two things make it safe to hand to support staff:
 *   - **the list is the primary view** — the operator finds the stuck reservation
 *     instead of needing an id from the original request;
 *   - **every command carries its own idempotency key and request number**, so a
 *     retry after a network timeout replays the first outcome instead of freezing
 *     or deducting twice. The key only rotates once an action reports success.
 */
export function SdkworkReservationsPage({
  service,
  scope,
  copy,
  locale,
  tenantId,
  initialHoldId,
  initialOwnerUserId,
}: SdkworkReservationsPageProps) {
  const [ownerUserId, setOwnerUserId] = useState(initialOwnerUserId ?? scope.ownerUserId ?? "");
  const [organizationId, setOrganizationId] = useState(scope.organizationId ?? "");
  const [assetType, setAssetType] = useState<"" | AccountAssetType>(scope.assetType ?? "");
  const [status, setStatus] = useState<"" | HoldStatusFilter>("held");
  const [holds, setHolds] = useState<readonly SdkworkAccountAdminHold[]>([]);
  const [pageInfo, setPageInfo] = useState<SdkworkAccountAdminPageInfo | null>(null);
  const [page, setPage] = useState(1);

  const [selectedHold, setSelectedHold] = useState<SdkworkAccountAdminHold | null>(null);
  const [holdId, setHoldId] = useState(initialHoldId ?? "");
  const [settledAmount, setSettledAmount] = useState("");
  const [requestNo, setRequestNo] = useState(() => `adm-${Date.now()}`);
  const [idempotencyKey, setIdempotencyKey] = useState(() => createIdempotencyKey("hold"));

  const [failure, setFailure] = useState<AccountAdminFailure | null>(null);
  const [maintenanceFailure, setMaintenanceFailure] = useState<AccountAdminFailure | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [loading, setLoading] = useState(false);
  const [busyCommand, setBusyCommand] = useState<"settle" | "release" | null>(null);
  const [maintaining, setMaintaining] = useState(false);

  useEffect(() => {
    setOwnerUserId(initialOwnerUserId ?? scope.ownerUserId ?? "");
    setOrganizationId(scope.organizationId ?? "");
    setPage(1);
  }, [scope, initialOwnerUserId]);

  const resetCommandState = useCallback(() => {
    setIdempotencyKey(createIdempotencyKey("hold"));
    setRequestNo(`adm-${Date.now()}`);
  }, []);

  const isAmountValid = /^[0-9]+$/u.test(settledAmount.trim());
  const target = holdId.trim();

  const load = useCallback(
    async (targetPage: number) => {
      const owner = ownerUserId.trim();
      const organization = organizationId.trim();
      if (owner === "" && organization === "") {
        setHolds([]);
        setPageInfo(null);
        return;
      }
      setLoading(true);
      setFailure(null);
      try {
        const result = await service.listHolds(
          {
            ownerUserId: owner === "" ? undefined : owner,
            organizationId: organization === "" ? undefined : organization,
            assetType: assetType === "" ? undefined : assetType,
          },
          {
            status: status === "" ? undefined : status,
            page: targetPage,
            pageSize: PAGE_SIZE,
          },
        );
        setHolds(result.items);
        setPageInfo(result.pageInfo);
      } catch (cause) {
        setHolds([]);
        setPageInfo(null);
        setFailure(toAccountAdminFailure(cause));
      } finally {
        setLoading(false);
      }
    },
    [service, ownerUserId, organizationId, assetType, status],
  );

  useEffect(() => {
    void load(page);
  }, [load, page]);

  const selectHold = useCallback((hold: SdkworkAccountAdminHold) => {
    setSelectedHold(hold);
    setHoldId(hold.id);
    // The reserved amount is the ceiling, so it is the useful default to edit down
    // to the measured usage — never the value silently submitted on its own.
    setSettledAmount(hold.amount);
    setNotice(null);
  }, []);

  const runSettle = useCallback(async () => {
    setBusyCommand("settle");
    setFailure(null);
    setNotice(null);
    try {
      const outcome = await service.settleHold({
        holdId: target,
        tenantId,
        settledAmount: settledAmount.trim(),
        requestNo: requestNo.trim(),
        idempotencyKey,
      });
      setNotice(outcome.replayed ? copy.replayedNotice : copy.settledNotice);
      setSelectedHold(null);
      resetCommandState();
      await load(page);
    } catch (cause) {
      setFailure(toAccountAdminFailure(cause));
    } finally {
      setBusyCommand(null);
    }
  }, [service, target, tenantId, settledAmount, requestNo, idempotencyKey, copy, resetCommandState, load, page]);

  const runRelease = useCallback(async () => {
    setBusyCommand("release");
    setFailure(null);
    setNotice(null);
    try {
      const outcome = await service.releaseHold({
        holdId: target,
        tenantId,
        requestNo: requestNo.trim(),
        idempotencyKey,
      });
      setNotice(outcome.replayed ? copy.replayedNotice : copy.releasedNotice);
      setSelectedHold(null);
      resetCommandState();
      await load(page);
    } catch (cause) {
      setFailure(toAccountAdminFailure(cause));
    } finally {
      setBusyCommand(null);
    }
  }, [service, target, tenantId, requestNo, idempotencyKey, copy, resetCommandState, load, page]);

  const runMaintenance = useCallback(async () => {
    setMaintaining(true);
    setMaintenanceFailure(null);
    setNotice(null);
    try {
      await service.expireHolds(tenantId);
      setNotice(copy.maintainDone);
      await load(page);
    } catch (cause) {
      setMaintenanceFailure(toAccountAdminFailure(cause));
    } finally {
      setMaintaining(false);
    }
  }, [service, tenantId, copy, load, page]);

  const isBlankScope = ownerUserId.trim() === "" && organizationId.trim() === "";
  const openHoldCount = holds.filter((hold) => hold.status === "held").length;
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
      <p className="rounded-lg border border-slate-200 bg-slate-50 px-4 py-3 text-sm text-slate-600 dark:border-white/10 dark:bg-white/5 dark:text-slate-300">
        {copy.hint}
      </p>

      <form
        className="grid grid-cols-1 gap-3 rounded-lg border border-slate-200 bg-white p-4 sm:grid-cols-2 xl:grid-cols-5 dark:border-white/10 dark:bg-[#17191f]"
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
              <option key={kind} value={kind}>{kind}</option>
            ))}
          </select>
        </AdminField>
        <AdminField label={copy.filters.status}>
          <select
            className={ADMIN_SELECT_CLASS_NAME}
            onChange={(event) => {
              setStatus(event.target.value as "" | HoldStatusFilter);
              setPage(1);
            }}
            value={status}
          >
            <option value="">{copy.filters.all}</option>
            {HOLD_STATUS_FILTERS.map((value) => (
              <option key={value} value={value}>{copy.statusLabels[value]}</option>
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
      {maintenanceFailure === null ? null : (
        <AdminFailure
          label={copy.maintainFailure}
          message={maintenanceFailure.message}
          traceId={maintenanceFailure.traceId}
        />
      )}
      {notice === null ? null : (
        <p
          role="status"
          className="rounded-lg border border-emerald-300 bg-emerald-50 px-4 py-3 text-sm text-emerald-700 dark:border-emerald-500/40 dark:bg-emerald-500/10 dark:text-emerald-300"
        >
          {notice}
        </p>
      )}

      {loading ? <AdminLoading>{copy.loading}</AdminLoading> : null}

      {!loading && !isBlankScope && holds.length === 0 ? (
        <AdminEmpty>{status === "held" ? copy.emptyOpen : copy.empty}</AdminEmpty>
      ) : null}

      {holds.length === 0 ? null : (
        <>
          <div className="flex flex-wrap items-center gap-2 text-sm text-slate-600 dark:text-slate-300">
            <AdminBadge tone="info">{copy.summary.replace("{count}", String(holds.length))}</AdminBadge>
            {openHoldCount === 0 ? null : (
              <AdminBadge tone="warning">
                {copy.statusLabels.held}: {openHoldCount}
              </AdminBadge>
            )}
          </div>

          <AdminTable
            caption={copy.title}
            columns={[
              { label: copy.columns.hold },
              { label: copy.columns.account, secondary: true },
              { label: copy.columns.owner, secondary: true },
              { label: copy.columns.asset, secondary: true },
              { label: copy.columns.amount, align: "right" },
              { label: copy.columns.settled, align: "right", secondary: true },
              { label: copy.columns.released, align: "right", secondary: true },
              { label: copy.columns.status },
              { label: copy.columns.expiresAt, secondary: true },
              { label: copy.columns.actions, align: "right" },
            ]}
          >
            {holds.map((hold) => (
              <AdminTableRow key={hold.id}>
                <AdminTableCell mono>
                  <span title={hold.id}>{shortId(hold.id, 8)}</span>
                </AdminTableCell>
                <AdminTableCell secondary mono>{shortId(hold.accountId, 8)}</AdminTableCell>
                <AdminTableCell secondary mono>{hold.ownerUserId}</AdminTableCell>
                <AdminTableCell secondary>{hold.assetType}</AdminTableCell>
                <AdminTableCell align="right">{formatExactInteger(hold.amount, locale)}</AdminTableCell>
                <AdminTableCell align="right" secondary>{formatExactInteger(hold.settledAmount, locale)}</AdminTableCell>
                <AdminTableCell align="right" secondary>{formatExactInteger(hold.releasedAmount, locale)}</AdminTableCell>
                <AdminTableCell>
                  <AdminBadge tone={holdStatusTone(hold.status)}>{hold.status}</AdminBadge>
                </AdminTableCell>
                <AdminTableCell secondary>{formatTimestamp(hold.expiresAt, locale)}</AdminTableCell>
                <AdminTableCell align="right">
                  <AdminButton onClick={() => selectHold(hold)}>…</AdminButton>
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

      <div className="grid grid-cols-1 gap-3 lg:grid-cols-3">
        <form
          className="flex flex-col gap-3 rounded-lg border border-slate-200 bg-white p-4 dark:border-white/10 dark:bg-[#17191f]"
          onSubmit={(event) => {
            event.preventDefault();
            if (target === "" || !isAmountValid) {
              return;
            }
            void runSettle();
          }}
        >
          <div>
            <h2 className="text-sm font-semibold text-slate-700 dark:text-slate-200">{copy.settleHeading}</h2>
            <p className="text-xs text-slate-500 dark:text-slate-400">{copy.settleHint}</p>
          </div>
          {selectedHold === null ? null : (
            <p className="rounded border border-slate-200 bg-slate-50 px-2 py-1 text-xs text-slate-600 dark:border-white/10 dark:bg-white/5 dark:text-slate-300">
              {copy.columns.hold}: <span className="font-mono">{selectedHold.id}</span> ·{" "}
              {copy.columns.amount}: {formatExactInteger(selectedHold.amount, locale)}
            </p>
          )}
          <AdminField hint={copy.form.holdIdHint} label={copy.form.holdId}>
            <input
              className={ADMIN_INPUT_CLASS_NAME}
              inputMode="numeric"
              onChange={(event) => setHoldId(event.target.value)}
              placeholder="1000001"
              required
              value={holdId}
            />
          </AdminField>
          <AdminField
            error={settledAmount === "" || isAmountValid ? undefined : copy.form.invalidAmount}
            hint={copy.form.settledAmountHint}
            label={copy.form.settledAmount}
          >
            <input
              aria-invalid={settledAmount !== "" && !isAmountValid}
              className={ADMIN_INPUT_CLASS_NAME}
              inputMode="numeric"
              onChange={(event) => setSettledAmount(event.target.value)}
              placeholder="0"
              required
              value={settledAmount}
            />
          </AdminField>
          <AdminField hint={copy.form.requestNoHint} label={copy.form.requestNo}>
            <input
              className={ADMIN_INPUT_CLASS_NAME}
              onChange={(event) => setRequestNo(event.target.value)}
              required
              value={requestNo}
            />
          </AdminField>
          <AdminButton busy={busyCommand === "settle"} disabled={!isAmountValid} type="submit" variant="primary">
            {busyCommand === "settle" ? copy.settling : copy.settle}
          </AdminButton>
        </form>

        <form
          className="flex flex-col gap-3 rounded-lg border border-slate-200 bg-white p-4 dark:border-white/10 dark:bg-[#17191f]"
          onSubmit={(event) => {
            event.preventDefault();
            if (target === "") {
              return;
            }
            void runRelease();
          }}
        >
          <div>
            <h2 className="text-sm font-semibold text-slate-700 dark:text-slate-200">{copy.releaseHeading}</h2>
            <p className="text-xs text-slate-500 dark:text-slate-400">{copy.releaseHint}</p>
          </div>
          <AdminField hint={copy.form.holdIdHint} label={copy.form.holdId}>
            <input
              className={ADMIN_INPUT_CLASS_NAME}
              inputMode="numeric"
              onChange={(event) => setHoldId(event.target.value)}
              placeholder="1000001"
              required
              value={holdId}
            />
          </AdminField>
          <AdminField hint={copy.form.requestNoHint} label={copy.form.requestNo}>
            <input
              className={ADMIN_INPUT_CLASS_NAME}
              onChange={(event) => setRequestNo(event.target.value)}
              required
              value={requestNo}
            />
          </AdminField>
          <AdminButton busy={busyCommand === "release"} type="submit" variant="danger">
            {busyCommand === "release" ? copy.releasing : copy.release}
          </AdminButton>
        </form>

        <div className="flex flex-col gap-3 rounded-lg border border-slate-200 bg-white p-4 dark:border-white/10 dark:bg-[#17191f]">
          <div>
            <h2 className="text-sm font-semibold text-slate-700 dark:text-slate-200">{copy.maintainHeading}</h2>
            <p className="text-xs text-slate-500 dark:text-slate-400">{copy.maintainHint}</p>
          </div>
          <AdminButton busy={maintaining} onClick={() => void runMaintenance()} variant="secondary">
            {maintaining ? copy.maintainBusy : copy.maintainAction}
          </AdminButton>
        </div>
      </div>
    </AdminSection>
  );
}

/** Convenience predicate the host uses when it already holds a reservation row. */
export function isOpenReservation(hold: SdkworkAccountAdminHold): boolean {
  return hold.status === "held";
}
