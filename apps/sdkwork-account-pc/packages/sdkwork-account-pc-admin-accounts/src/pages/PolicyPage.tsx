import { useCallback, useEffect, useMemo, useState } from "react";

import type {
  SdkworkAccountAdminBillingPolicy,
  SdkworkAccountAdminBillingPolicyInput,
  SdkworkAccountAdminScope,
  SdkworkAccountAdminService,
} from "../account-admin-service.ts";
import { formatExactInteger, formatTimestamp, toAccountAdminFailure, type AccountAdminFailure } from "../format.ts";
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

/** Copy the policy editor renders. */
export interface SdkworkPolicyPageCopy {
  title: string;
  subtitle: string;
  refresh: string;
  loading: string;
  retry: string;
  empty: string;
  failure: string;
  saved: string;
  save: string;
  saving: string;
  activate: string;
  deactivate: string;
  effectiveHeading: string;
  effectiveDefaults: string;
  policyHeading: string;
  columns: {
    code: string;
    scope: string;
    mode: string;
    ratio: string;
    ceiling: string;
    revision: string;
    status: string;
    actions: string;
    updatedAt: string;
  };
  scopeTypes: Record<"0" | "1" | "2" | "3" | "4", string>;
  chargeModes: Record<string, string>;
  settlementModes: Record<string, string>;
  admissionModes: Record<string, string>;
  overagePolicies: Record<string, string>;
  form: {
    heading: string;
    hint: string;
    code: string;
    name: string;
    chargeMode: string;
    settlementMode: string;
    prechargeRatio: string;
    prechargeRatioHint: string;
    outputTokenCeiling: string;
    killSwitchHint: string;
    holdTtlSeconds: string;
    maxHoldShare: string;
    maxHoldShareHint: string;
    minHoldPoints: string;
    admissionMode: string;
    overdraftEnvelopePoints: string;
    creditLimitPoints: string;
    overagePolicy: string;
    scopeType: string;
    scopeId: string;
    priority: string;
  };
}

export interface SdkworkPolicyPageProps {
  service: SdkworkAccountAdminService;
  scope: SdkworkAccountAdminScope;
  copy: SdkworkPolicyPageCopy;
  locale: "zh-CN" | "en-US";
  /** Initial form values; the host may prefill from the effective policy. */
  initialInput?: Partial<SdkworkAccountAdminBillingPolicyInput>;
}

const SCOPE_TYPES = [0, 1, 2, 3, 4] as const;
const CHARGE_MODES = [
  "prepaid_balance",
  "credit_line",
  "postpaid_invoice",
  "plan_allowance",
  "free_trial",
  "byok",
] as const;
const SETTLEMENT_MODES = ["synchronous", "deferred", "periodic"] as const;
const ADMISSION_MODES = ["strict", "lenient", "open"] as const;
const OVERAGE_POLICIES = ["allow_receivable", "reject", "downgrade"] as const;

const DEFAULT_INPUT: SdkworkAccountAdminBillingPolicyInput = {
  scopeType: 3,
  policyCode: "user-policy",
  name: "User policy",
  chargeMode: "prepaid_balance",
  settlementMode: "synchronous",
  prechargeRatio: "1.0000",
  outputTokenCeiling: 32768,
  holdTtlSeconds: 1800,
  maxHoldShare: "0.2500",
  admissionMode: "strict",
  overagePolicy: "allow_receivable",
};

/**
 * A ratio the resolver accepts.
 *
 * `precharge_ratio` is `NUMERIC(10,4)` between 0 and 1 in the account schema. The
 * console validates it before the call so a typo produces an inline message instead
 * of a 400 the operator has to decode from a problem detail.
 */
function isValidRatio(value: string): boolean {
  return /^0(\.[0-9]{1,4})?$|^1(\.0{1,4})?$/u.test(value.trim());
}

/**
 * Billing policy editor.
 *
 * A policy is a funding rule, so the page states the two things an operator must
 * never confuse: where the money comes from (`chargeMode`) and how much a single
 * request may reserve (`prechargeRatio`, `outputTokenCeiling`, `maxHoldShare`).
 * Saving supersedes the previous revision instead of editing it in place, which is
 * what makes an audit trail and a rollback possible.
 */
export function SdkworkPolicyPage({ service, scope, copy, locale, initialInput }: SdkworkPolicyPageProps) {
  const [policies, setPolicies] = useState<readonly SdkworkAccountAdminBillingPolicy[]>([]);
  const [effective, setEffective] = useState<SdkworkAccountAdminBillingPolicy | null>(null);
  const [input, setInput] = useState<SdkworkAccountAdminBillingPolicyInput>({ ...DEFAULT_INPUT, ...initialInput });
  const [failure, setFailure] = useState<AccountAdminFailure | null>(null);
  const [savedAt, setSavedAt] = useState<string | null>(null);
  const [loading, setLoading] = useState(true);
  const [saving, setSaving] = useState(false);

  const ratioError = isValidRatio(input.prechargeRatio) ? undefined : copy.form.prechargeRatioHint;
  const shareError = isValidRatio(input.maxHoldShare) ? undefined : copy.form.maxHoldShareHint;

  const load = useCallback(async () => {
    setLoading(true);
    setFailure(null);
    try {
      const [page, resolved] = await Promise.all([
        service.listPolicies(scope, { pageSize: 50 }),
        service.resolvePolicy(scope),
      ]);
      setPolicies(page.items);
      setEffective(resolved);
    } catch (cause) {
      setFailure(toAccountAdminFailure(cause));
    } finally {
      setLoading(false);
    }
  }, [service, scope]);

  useEffect(() => {
    void load();
  }, [load]);

  async function save(event: { preventDefault(): void }) {
    event.preventDefault();
    if (ratioError !== undefined || shareError !== undefined) {
      return;
    }
    setSaving(true);
    setFailure(null);
    setSavedAt(null);
    try {
      await service.upsertPolicy({ ...input, organizationId: scope.organizationId ?? null });
      setSavedAt(new Date().toISOString());
      await load();
    } catch (cause) {
      setFailure(toAccountAdminFailure(cause));
    } finally {
      setSaving(false);
    }
  }

  async function toggle(policy: SdkworkAccountAdminBillingPolicy) {
    setFailure(null);
    try {
      if (policy.status === 1) {
        await service.deactivatePolicy(policy.id);
      } else {
        await service.activatePolicy(policy.id);
      }
      await load();
    } catch (cause) {
      setFailure(toAccountAdminFailure(cause));
    }
  }

  const sortedPolicies = useMemo(
    () => [...policies].sort((left, right) => {
      if (left.status !== right.status) {
        return right.status - left.status;
      }
      if (left.scopeType !== right.scopeType) {
        return left.scopeType - right.scopeType;
      }
      return left.priority - right.priority;
    }),
    [policies],
  );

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
      {failure === null ? null : (
        <AdminFailure
          label={copy.failure}
          message={failure.message}
          onRetry={() => void load()}
          retryLabel={copy.retry}
          traceId={failure.traceId}
        />
      )}

      {savedAt === null ? null : (
        <p
          role="status"
          className="rounded-lg border border-emerald-300 bg-emerald-50 px-4 py-3 text-sm text-emerald-700 dark:border-emerald-500/40 dark:bg-emerald-500/10 dark:text-emerald-300"
        >
          {copy.saved} · {formatTimestamp(savedAt, locale)}
        </p>
      )}

      <section className="flex flex-col gap-2 rounded-lg border border-slate-200 bg-white p-4 dark:border-white/10 dark:bg-[#17191f]">
        <h2 className="text-sm font-semibold text-slate-700 dark:text-slate-200">{copy.effectiveHeading}</h2>
        {effective === null ? (
          <p className="text-sm text-slate-500 dark:text-slate-400">{copy.effectiveDefaults}</p>
        ) : (
          <div className="flex flex-wrap items-center gap-2 text-sm">
            <AdminBadge tone="positive">{effective.policyCode}</AdminBadge>
            <span className="text-slate-600 dark:text-slate-300">
              {copy.chargeModes[effective.chargeMode] ?? effective.chargeMode}
            </span>
            <span className="font-mono text-xs text-slate-500 dark:text-slate-400">
              rev {effective.revision} · {effective.prechargeRatio} × · {formatExactInteger(effective.outputTokenCeiling, locale)}
            </span>
          </div>
        )}
      </section>

      <form
        className="grid grid-cols-1 gap-3 rounded-lg border border-slate-200 bg-white p-4 sm:grid-cols-2 xl:grid-cols-4 dark:border-white/10 dark:bg-[#17191f]"
        onSubmit={(event) => void save(event)}
      >
        <div className="sm:col-span-2 xl:col-span-4">
          <h2 className="text-sm font-semibold text-slate-700 dark:text-slate-200">{copy.form.heading}</h2>
          <p className="text-xs text-slate-500 dark:text-slate-400">{copy.form.hint}</p>
        </div>
        <AdminField label={copy.form.code}>
          <input
            className={ADMIN_INPUT_CLASS_NAME}
            onChange={(event) => setInput({ ...input, policyCode: event.target.value })}
            required
            value={input.policyCode}
          />
        </AdminField>
        <AdminField label={copy.form.name}>
          <input
            className={ADMIN_INPUT_CLASS_NAME}
            onChange={(event) => setInput({ ...input, name: event.target.value })}
            required
            value={input.name}
          />
        </AdminField>
        <AdminField label={copy.form.scopeType}>
          <select
            className={ADMIN_SELECT_CLASS_NAME}
            onChange={(event) => setInput({ ...input, scopeType: Number(event.target.value) })}
            value={String(input.scopeType)}
          >
            {SCOPE_TYPES.map((scopeType) => (
              <option key={scopeType} value={String(scopeType)}>
                {copy.scopeTypes[String(scopeType) as keyof typeof copy.scopeTypes] ?? String(scopeType)}
              </option>
            ))}
          </select>
        </AdminField>
        <AdminField label={copy.form.scopeId}>
          <input
            className={ADMIN_INPUT_CLASS_NAME}
            inputMode="numeric"
            onChange={(event) => setInput({ ...input, scopeId: event.target.value })}
            placeholder="0"
            value={input.scopeId ?? ""}
          />
        </AdminField>
        <AdminField label={copy.form.chargeMode}>
          <select
            className={ADMIN_SELECT_CLASS_NAME}
            onChange={(event) => setInput({ ...input, chargeMode: event.target.value })}
            value={input.chargeMode}
          >
            {CHARGE_MODES.map((mode) => (
              <option key={mode} value={mode}>{copy.chargeModes[mode] ?? mode}</option>
            ))}
          </select>
        </AdminField>
        <AdminField label={copy.form.settlementMode}>
          <select
            className={ADMIN_SELECT_CLASS_NAME}
            onChange={(event) => setInput({ ...input, settlementMode: event.target.value })}
            value={input.settlementMode}
          >
            {SETTLEMENT_MODES.map((mode) => (
              <option key={mode} value={mode}>{copy.settlementModes[mode] ?? mode}</option>
            ))}
          </select>
        </AdminField>
        <AdminField error={ratioError} hint={copy.form.prechargeRatioHint} label={copy.form.prechargeRatio}>
          <input
            aria-invalid={ratioError !== undefined}
            className={ADMIN_INPUT_CLASS_NAME}
            onChange={(event) => setInput({ ...input, prechargeRatio: event.target.value })}
            required
            value={input.prechargeRatio}
          />
        </AdminField>
        <AdminField label={copy.form.outputTokenCeiling}>
          <input
            className={ADMIN_INPUT_CLASS_NAME}
            inputMode="numeric"
            min={1}
            onChange={(event) => setInput({ ...input, outputTokenCeiling: Number(event.target.value) })}
            required
            type="number"
            value={input.outputTokenCeiling}
          />
        </AdminField>
        <AdminField error={shareError} hint={copy.form.maxHoldShareHint} label={copy.form.maxHoldShare}>
          <input
            aria-invalid={shareError !== undefined}
            className={ADMIN_INPUT_CLASS_NAME}
            onChange={(event) => setInput({ ...input, maxHoldShare: event.target.value })}
            required
            value={input.maxHoldShare}
          />
        </AdminField>
        <AdminField label={copy.form.minHoldPoints}>
          <input
            className={ADMIN_INPUT_CLASS_NAME}
            inputMode="numeric"
            onChange={(event) => setInput({ ...input, minHoldPoints: Number(event.target.value || 0) })}
            type="number"
            value={input.minHoldPoints ?? 0}
          />
        </AdminField>
        <AdminField label={copy.form.holdTtlSeconds}>
          <input
            className={ADMIN_INPUT_CLASS_NAME}
            inputMode="numeric"
            min={1}
            onChange={(event) => setInput({ ...input, holdTtlSeconds: Number(event.target.value) })}
            required
            type="number"
            value={input.holdTtlSeconds}
          />
        </AdminField>
        <AdminField label={copy.form.admissionMode}>
          <select
            className={ADMIN_SELECT_CLASS_NAME}
            onChange={(event) => setInput({ ...input, admissionMode: event.target.value })}
            value={input.admissionMode}
          >
            {ADMISSION_MODES.map((mode) => (
              <option key={mode} value={mode}>{copy.admissionModes[mode] ?? mode}</option>
            ))}
          </select>
        </AdminField>
        <AdminField label={copy.form.overagePolicy}>
          <select
            className={ADMIN_SELECT_CLASS_NAME}
            onChange={(event) => setInput({ ...input, overagePolicy: event.target.value })}
            value={input.overagePolicy}
          >
            {OVERAGE_POLICIES.map((policy) => (
              <option key={policy} value={policy}>{copy.overagePolicies[policy] ?? policy}</option>
            ))}
          </select>
        </AdminField>
        <AdminField label={copy.form.overdraftEnvelopePoints}>
          <input
            className={ADMIN_INPUT_CLASS_NAME}
            inputMode="numeric"
            onChange={(event) => setInput({ ...input, overdraftEnvelopePoints: Number(event.target.value || 0) })}
            type="number"
            value={input.overdraftEnvelopePoints ?? 0}
          />
        </AdminField>
        <AdminField label={copy.form.creditLimitPoints}>
          <input
            className={ADMIN_INPUT_CLASS_NAME}
            inputMode="numeric"
            onChange={(event) => setInput({ ...input, creditLimitPoints: Number(event.target.value || 0) })}
            type="number"
            value={input.creditLimitPoints ?? 0}
          />
        </AdminField>
        <AdminField label={copy.form.priority}>
          <input
            className={ADMIN_INPUT_CLASS_NAME}
            inputMode="numeric"
            onChange={(event) => setInput({ ...input, priority: Number(event.target.value || 100) })}
            type="number"
            value={input.priority ?? 100}
          />
        </AdminField>
        <div className="flex items-end sm:col-span-2 xl:col-span-2">
          <AdminButton busy={saving} type="submit" variant="primary">
            {saving ? copy.saving : copy.save}
          </AdminButton>
        </div>
      </form>

      <h2 className="text-sm font-semibold text-slate-700 dark:text-slate-200">{copy.policyHeading}</h2>

      {loading && policies.length === 0 ? <AdminLoading>{copy.loading}</AdminLoading> : null}

      {!loading && sortedPolicies.length === 0 ? <AdminEmpty>{copy.empty}</AdminEmpty> : null}

      {sortedPolicies.length === 0 ? null : (
        <AdminTable
          caption={copy.policyHeading}
          columns={[
            { label: copy.columns.code },
            { label: copy.columns.scope },
            { label: copy.columns.mode },
            { label: copy.columns.ratio, align: "right" },
            { label: copy.columns.ceiling, align: "right", secondary: true },
            { label: copy.columns.revision, align: "right", secondary: true },
            { label: copy.columns.updatedAt, secondary: true },
            { label: copy.columns.status },
            { label: copy.columns.actions, align: "right" },
          ]}
        >
          {sortedPolicies.map((policy) => (
            <AdminTableRow key={policy.id}>
              <AdminTableCell mono>{policy.policyCode}</AdminTableCell>
              <AdminTableCell>
                {copy.scopeTypes[String(policy.scopeType) as keyof typeof copy.scopeTypes] ?? String(policy.scopeType)}
                {policy.scopeId === "0" ? null : <span className="ml-1 text-xs text-slate-400">#{policy.scopeId}</span>}
              </AdminTableCell>
              <AdminTableCell>{copy.chargeModes[policy.chargeMode] ?? policy.chargeMode}</AdminTableCell>
              <AdminTableCell align="right">{policy.prechargeRatio}</AdminTableCell>
              <AdminTableCell align="right" secondary>{formatExactInteger(policy.outputTokenCeiling, locale)}</AdminTableCell>
              <AdminTableCell align="right" secondary>{policy.revision}</AdminTableCell>
              <AdminTableCell secondary>{formatTimestamp(policy.updatedAt, locale)}</AdminTableCell>
              <AdminTableCell>
                <AdminBadge tone={policy.status === 1 ? "positive" : "neutral"}>
                  {policy.status === 1 ? copy.activate : copy.deactivate}
                </AdminBadge>
              </AdminTableCell>
              <AdminTableCell align="right">
                <AdminButton
                  onClick={() => void toggle(policy)}
                  variant={policy.status === 1 ? "danger" : "secondary"}
                >
                  {policy.status === 1 ? copy.deactivate : copy.activate}
                </AdminButton>
              </AdminTableCell>
            </AdminTableRow>
          ))}
        </AdminTable>
      )}
    </AdminSection>
  );
}
