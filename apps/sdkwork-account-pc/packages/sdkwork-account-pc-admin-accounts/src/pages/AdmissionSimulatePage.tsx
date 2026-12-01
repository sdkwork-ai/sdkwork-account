import { useState } from "react";

import type {
  SdkworkAccountAdminAdmission,
  SdkworkAccountAdminScope,
  SdkworkAccountAdminService,
} from "../account-admin-service.ts";
import { ACCOUNT_OWNER_TYPES, formatExactInteger, toAccountAdminFailure, type AccountAdminFailure, type AccountOwnerType } from "../format.ts";
import {
  ADMIN_INPUT_CLASS_NAME,
  ADMIN_SELECT_CLASS_NAME,
  AdminBadge,
  AdminButton,
  AdminFailure,
  AdminField,
  AdminSection,
} from "../components/AdminPageChrome.tsx";

/** Copy the simulator renders; kept as props so the host owns localization. */
export interface SdkworkAdmissionSimulateCopy {
  title: string;
  subtitle: string;
  loading: string;
  ownerLabel: string;
  ownerHint: string;
  ownerTypeLabel: string;
  walletOwnerIdLabel: string;
  walletOwnerIdHint: string;
  estimateLabel: string;
  estimateHint: string;
  submit: string;
  submitting: string;
  failure: string;
  invalidEstimate: string;
  resultHeading: string;
  decisionLabel: string;
  holdLabel: string;
  rejectCodeLabel: string;
  policyLabel: string;
  hint: string;
  ownerTypes: Record<"USER" | "ORGANIZATION", string>;
  decisions: Record<"admit" | "deferred" | "free" | "reject", string>;
}

export interface SdkworkAdmissionSimulatePageProps {
  service: SdkworkAccountAdminService;
  defaultScope: SdkworkAccountAdminScope;
  copy: SdkworkAdmissionSimulateCopy;
  locale: "zh-CN" | "en-US";
}

function decisionTone(decision: SdkworkAccountAdminAdmission["decision"]): "positive" | "warning" | "info" | "critical" {
  switch (decision) {
    case "admit":
      return "positive";
    case "deferred":
      return "warning";
    case "free":
      return "info";
    default:
      return "critical";
  }
}

/**
 * Admission simulator.
 *
 * An operator pastes the estimated charge of a failing request and reads what the
 * account side would decide: the amount it would freeze and, when it refuses, the
 * reason. Nothing is charged and no hold is created, so it is safe to run against
 * a live subject — this is the "why did a funded wallet get a 402" answer, and it
 * is the first thing a support engineer runs before touching a billing policy.
 */
export function SdkworkAdmissionSimulatePage({
  service,
  defaultScope,
  copy,
  locale,
}: SdkworkAdmissionSimulatePageProps) {
  const [ownerUserId, setOwnerUserId] = useState(defaultScope.ownerUserId ?? "");
  const [ownerType, setOwnerType] = useState<AccountOwnerType>(defaultScope.ownerType ?? "USER");
  const [walletOwnerId, setWalletOwnerId] = useState("");
  const [estimatedPoints, setEstimatedPoints] = useState("");
  const [result, setResult] = useState<SdkworkAccountAdminAdmission | null>(null);
  const [failure, setFailure] = useState<AccountAdminFailure | null>(null);
  const [validationError, setValidationError] = useState<string | null>(null);
  const [submitting, setSubmitting] = useState(false);

  async function submit(event: { preventDefault(): void }) {
    event.preventDefault();
    const estimate = estimatedPoints.trim();
    if (!/^[0-9]+$/u.test(estimate) || estimate === "0") {
      setValidationError(copy.invalidEstimate);
      return;
    }
    setValidationError(null);
    setSubmitting(true);
    setFailure(null);
    try {
      setResult(
        await service.simulateAdmission({
          scope: {
            ownerUserId: ownerUserId.trim(),
            ownerType,
            organizationId: defaultScope.organizationId ?? null,
          },
          estimatedPoints: estimate,
          walletOwnerId: walletOwnerId.trim() === "" ? null : walletOwnerId.trim(),
        }),
      );
    } catch (cause) {
      setResult(null);
      setFailure(toAccountAdminFailure(cause));
    } finally {
      setSubmitting(false);
    }
  }

  return (
    <AdminSection title={copy.title} subtitle={copy.subtitle}>
      <form
        className="grid grid-cols-1 gap-3 rounded-lg border border-slate-200 bg-white p-4 sm:grid-cols-2 xl:grid-cols-4 dark:border-white/10 dark:bg-[#17191f]"
        onSubmit={(event) => void submit(event)}
      >
        <AdminField hint={copy.ownerHint} label={copy.ownerLabel}>
          <input
            className={ADMIN_INPUT_CLASS_NAME}
            inputMode="numeric"
            onChange={(event) => setOwnerUserId(event.target.value)}
            placeholder="10001"
            required
            value={ownerUserId}
          />
        </AdminField>
        <AdminField label={copy.ownerTypeLabel}>
          <select
            className={ADMIN_SELECT_CLASS_NAME}
            onChange={(event) => setOwnerType(event.target.value as AccountOwnerType)}
            value={ownerType}
          >
            {ACCOUNT_OWNER_TYPES.map((kind) => (
              <option key={kind} value={kind}>{copy.ownerTypes[kind]}</option>
            ))}
          </select>
        </AdminField>
        <AdminField hint={copy.walletOwnerIdHint} label={copy.walletOwnerIdLabel}>
          <input
            className={ADMIN_INPUT_CLASS_NAME}
            inputMode="numeric"
            onChange={(event) => setWalletOwnerId(event.target.value)}
            placeholder="0"
            value={walletOwnerId}
          />
        </AdminField>
        <AdminField error={validationError ?? undefined} hint={copy.estimateHint} label={copy.estimateLabel}>
          <input
            aria-invalid={validationError !== null}
            className={ADMIN_INPUT_CLASS_NAME}
            inputMode="numeric"
            onChange={(event) => setEstimatedPoints(event.target.value)}
            placeholder="1000"
            required
            value={estimatedPoints}
          />
        </AdminField>
        <div className="flex items-end sm:col-span-2 xl:col-span-4">
          <AdminButton busy={submitting} type="submit" variant="primary">
            {submitting ? copy.submitting : copy.submit}
          </AdminButton>
        </div>
      </form>

      {failure === null ? null : <AdminFailure label={copy.failure} message={failure.message} traceId={failure.traceId} />}

      {result === null ? (
        <p className="text-sm text-slate-500 dark:text-slate-400">{copy.hint}</p>
      ) : (
        <section className="flex flex-col gap-3 rounded-lg border border-slate-200 bg-white p-4 dark:border-white/10 dark:bg-[#17191f]">
          <h2 className="text-sm font-semibold text-slate-700 dark:text-slate-200">{copy.resultHeading}</h2>
          <dl className="grid grid-cols-1 gap-3 sm:grid-cols-2 xl:grid-cols-4" data-decision={result.decision}>
            <div className="flex flex-col gap-1">
              <dt className="text-xs text-slate-500 dark:text-slate-400">{copy.decisionLabel}</dt>
              <dd>
                <AdminBadge tone={decisionTone(result.decision)}>
                  {copy.decisions[result.decision] ?? result.decision}
                </AdminBadge>
              </dd>
            </div>
            <div className="flex flex-col gap-1">
              <dt className="text-xs text-slate-500 dark:text-slate-400">{copy.holdLabel}</dt>
              <dd className="text-sm font-medium tabular-nums text-slate-900 dark:text-white">
                {formatExactInteger(result.holdPoints, locale)}
              </dd>
            </div>
            <div className="flex flex-col gap-1">
              <dt className="text-xs text-slate-500 dark:text-slate-400">{copy.rejectCodeLabel}</dt>
              <dd className="font-mono text-sm text-slate-900 dark:text-white">{result.rejectCode ?? "—"}</dd>
            </div>
            <div className="flex flex-col gap-1">
              <dt className="text-xs text-slate-500 dark:text-slate-400">{copy.policyLabel}</dt>
              <dd className="font-mono text-sm text-slate-900 dark:text-white">{result.policyId ?? "—"}</dd>
            </div>
          </dl>
        </section>
      )}
    </AdminSection>
  );
}
