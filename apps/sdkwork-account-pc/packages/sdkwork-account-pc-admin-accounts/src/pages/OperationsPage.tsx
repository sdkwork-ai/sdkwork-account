import { useCallback, useEffect, useState } from "react";

import type {
  SdkworkAccountAdminHealth,
  SdkworkAccountAdminLotExpiry,
  SdkworkAccountAdminService,
} from "../account-admin-service.ts";
import { formatExactInteger, toAccountAdminFailure, type AccountAdminFailure } from "../format.ts";
import {
  AdminBadge,
  AdminButton,
  AdminFailure,
  AdminLoading,
  AdminMetric,
  AdminSection,
} from "../components/AdminPageChrome.tsx";

/** Copy the operations page renders. */
export interface SdkworkOperationsPageCopy {
  title: string;
  subtitle: string;
  refresh: string;
  loading: string;
  retry: string;
  failure: string;
  healthHeading: string;
  healthHint: string;
  healthStatus: string;
  healthDatabase: string;
  healthDetails: string;
  healthDetailEmpty: string;
  maintenanceHeading: string;
  maintenanceHint: string;
  expireLotsAction: string;
  expireLotsBusy: string;
  expireLotsDone: string;
  dispatchAction: string;
  dispatchBusy: string;
  dispatchDone: string;
  maintenanceFailure: string;
  expiredLots: string;
  expiredPoints: string;
  healthy: string;
  degraded: string;
  unknown: string;
  yes: string;
  no: string;
}

export interface SdkworkOperationsPageProps {
  service: SdkworkAccountAdminService;
  copy: SdkworkOperationsPageCopy;
  locale: "zh-CN" | "en-US";
  tenantId: string;
}

/**
 * Control tower.
 *
 * Two facts separate a healthy zero from an outage: whether the account service
 * answers its health probe, and whether ledger facts are leaving through the
 * outbox. The maintenance actions here exist for the aftermath of a worker outage —
 * expiring due allowance lots and draining the outbox batch by batch — and each one
 * reports its own outcome so a partial recovery is visible.
 */
export function SdkworkOperationsPage({ service, copy, locale, tenantId }: SdkworkOperationsPageProps) {
  const [health, setHealth] = useState<SdkworkAccountAdminHealth | null>(null);
  const [healthFailure, setHealthFailure] = useState<AccountAdminFailure | null>(null);
  const [loading, setLoading] = useState(true);
  const [lotExpiry, setLotExpiry] = useState<SdkworkAccountAdminLotExpiry | null>(null);
  const [busyAction, setBusyAction] = useState<"expireLots" | "dispatch" | null>(null);
  const [maintenanceFailure, setMaintenanceFailure] = useState<AccountAdminFailure | null>(null);
  const [notice, setNotice] = useState<string | null>(null);

  const loadHealth = useCallback(async () => {
    setLoading(true);
    setHealthFailure(null);
    try {
      setHealth(await service.loadHealth());
    } catch (cause) {
      setHealth(null);
      setHealthFailure(toAccountAdminFailure(cause));
    } finally {
      setLoading(false);
    }
  }, [service]);

  useEffect(() => {
    void loadHealth();
  }, [loadHealth]);

  const expireLots = useCallback(async () => {
    setBusyAction("expireLots");
    setMaintenanceFailure(null);
    setNotice(null);
    try {
      const outcome = await service.expirePointsLots(tenantId);
      setLotExpiry(outcome);
      setNotice(copy.expireLotsDone);
    } catch (cause) {
      setMaintenanceFailure(toAccountAdminFailure(cause));
    } finally {
      setBusyAction(null);
    }
  }, [service, tenantId, copy]);

  const dispatchOutbox = useCallback(async () => {
    setBusyAction("dispatch");
    setMaintenanceFailure(null);
    setNotice(null);
    try {
      await service.dispatchOutbox();
      setNotice(copy.dispatchDone);
    } catch (cause) {
      setMaintenanceFailure(toAccountAdminFailure(cause));
    } finally {
      setBusyAction(null);
    }
  }, [service, copy]);

  const healthTone = health === null
    ? "unknown"
    : health.status.toLowerCase() === "ok" || health.status.toLowerCase() === "healthy"
      ? "healthy"
      : "degraded";

  return (
    <AdminSection
      title={copy.title}
      subtitle={copy.subtitle}
      actions={(
        <AdminButton busy={loading} onClick={() => void loadHealth()}>
          {copy.refresh}
        </AdminButton>
      )}
    >
      <section className="flex flex-col gap-3">
        <div>
          <h2 className="text-sm font-semibold text-slate-700 dark:text-slate-200">{copy.healthHeading}</h2>
          <p className="text-xs text-slate-500 dark:text-slate-400">{copy.healthHint}</p>
        </div>

        {loading && health === null ? <AdminLoading>{copy.loading}</AdminLoading> : null}

        {healthFailure === null ? null : (
          <AdminFailure
            label={copy.failure}
            message={healthFailure.message}
            onRetry={() => void loadHealth()}
            retryLabel={copy.retry}
            traceId={healthFailure.traceId}
          />
        )}

        {health === null ? null : (
          <>
            <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
              <div className="flex flex-col gap-2 rounded-lg border border-slate-200 bg-white px-4 py-3 dark:border-white/10 dark:bg-[#17191f]">
                <span className="text-xs font-medium text-slate-500 dark:text-slate-400">{copy.healthStatus}</span>
                <span>
                  <AdminBadge tone={healthTone === "healthy" ? "positive" : healthTone === "degraded" ? "critical" : "neutral"}>
                    {healthTone === "healthy" ? copy.healthy : healthTone === "degraded" ? copy.degraded : copy.unknown}
                  </AdminBadge>
                  <span className="ml-2 font-mono text-xs text-slate-500 dark:text-slate-400">{health.status}</span>
                </span>
              </div>
              <div className="flex flex-col gap-2 rounded-lg border border-slate-200 bg-white px-4 py-3 dark:border-white/10 dark:bg-[#17191f]">
                <span className="text-xs font-medium text-slate-500 dark:text-slate-400">{copy.healthDatabase}</span>
                <span>
                  <AdminBadge tone={health.databaseReady === true ? "positive" : health.databaseReady === false ? "critical" : "neutral"}>
                    {health.databaseReady === true ? copy.yes : health.databaseReady === false ? copy.no : copy.unknown}
                  </AdminBadge>
                </span>
              </div>
            </div>

            <div className="flex flex-col gap-2 rounded-lg border border-slate-200 bg-white p-4 dark:border-white/10 dark:bg-[#17191f]">
              <h3 className="text-xs font-medium text-slate-500 dark:text-slate-400">{copy.healthDetails}</h3>
              {Object.keys(health.details).length === 0 ? (
                <p className="text-sm text-slate-500 dark:text-slate-400">{copy.healthDetailEmpty}</p>
              ) : (
                <dl className="grid grid-cols-1 gap-2 sm:grid-cols-2 xl:grid-cols-3">
                  {Object.entries(health.details).map(([key, value]) => (
                    <div className="flex min-w-0 flex-col gap-0.5" key={key}>
                      <dt className="truncate font-mono text-xs text-slate-500 dark:text-slate-400">{key}</dt>
                      <dd className="truncate text-sm text-slate-900 dark:text-white" title={value}>{value}</dd>
                    </div>
                  ))}
                </dl>
              )}
            </div>
          </>
        )}
      </section>

      <section className="flex flex-col gap-3">
        <div>
          <h2 className="text-sm font-semibold text-slate-700 dark:text-slate-200">{copy.maintenanceHeading}</h2>
          <p className="text-xs text-slate-500 dark:text-slate-400">{copy.maintenanceHint}</p>
        </div>

        {maintenanceFailure === null ? null : (
          <AdminFailure label={copy.maintenanceFailure} message={maintenanceFailure.message} traceId={maintenanceFailure.traceId} />
        )}
        {notice === null ? null : (
          <p
            role="status"
            className="rounded-lg border border-emerald-300 bg-emerald-50 px-4 py-3 text-sm text-emerald-700 dark:border-emerald-500/40 dark:bg-emerald-500/10 dark:text-emerald-300"
          >
            {notice}
          </p>
        )}

        {lotExpiry === null ? null : (
          <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
            <AdminMetric label={copy.expiredLots} value={formatExactInteger(lotExpiry.expiredLots, locale)} />
            <AdminMetric label={copy.expiredPoints} value={formatExactInteger(lotExpiry.expiredPoints, locale)} />
          </div>
        )}

        <div className="flex flex-wrap gap-2">
          <AdminButton busy={busyAction === "expireLots"} onClick={() => void expireLots()} variant="primary">
            {busyAction === "expireLots" ? copy.expireLotsBusy : copy.expireLotsAction}
          </AdminButton>
          <AdminButton busy={busyAction === "dispatch"} onClick={() => void dispatchOutbox()} variant="secondary">
            {busyAction === "dispatch" ? copy.dispatchBusy : copy.dispatchAction}
          </AdminButton>
        </div>
      </section>
    </AdminSection>
  );
}
