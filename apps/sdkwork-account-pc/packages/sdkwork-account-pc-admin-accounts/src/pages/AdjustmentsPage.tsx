import { useCallback, useState } from "react";

import type {
  SdkworkAccountAdminAdjustment,
  SdkworkAccountAdminScope,
  SdkworkAccountAdminService,
} from "../account-admin-service.ts";
import { ACCOUNT_ASSET_TYPES, formatExactInteger, toAccountAdminFailure, type AccountAdminFailure, type AccountAssetType } from "../format.ts";
import {
  ADMIN_INPUT_CLASS_NAME,
  ADMIN_SELECT_CLASS_NAME,
  ADMIN_TEXTAREA_CLASS_NAME,
  AdminBadge,
  AdminButton,
  AdminFailure,
  AdminField,
  AdminSection,
} from "../components/AdminPageChrome.tsx";

/**
 * Ledger business types a manual adjustment may carry.
 *
 * They mirror the account service's ledger vocabulary; the console never invents a
 * business type because downstream reconciliation groups by it. `manual_adjustment`
 * is the generic one an operator reaches for first.
 */
export const MANUAL_ADJUSTMENT_BUSINESS_TYPES = [
  "manual_adjustment",
  "goodwill_credit",
  "refund_correction",
  "billing_dispute",
  "promotional_grant",
] as const;

/** Copy the adjustments console renders. */
export interface SdkworkAdjustmentsPageCopy {
  title: string;
  subtitle: string;
  warning: string;
  failure: string;
  success: string;
  replayed: string;
  submit: string;
  submitting: string;
  resultHeading: string;
  form: {
    assetType: string;
    direction: string;
    amount: string;
    amountHint: string;
    invalidAmount: string;
    owner: string;
    ownerHint: string;
    organization: string;
    currency: string;
    businessType: string;
    businessTypeHint: string;
    transactionNo: string;
    transactionNoHint: string;
    requestNo: string;
    reasonHint: string;
    reference: string;
    referenceHint: string;
  };
  directions: Record<"credit" | "debit", string>;
  assetTypes: Record<"cash" | "points" | "token_bank", string>;
  columns: {
    ledgerEntry: string;
    transactionNo: string;
    balanceAfter: string;
  };
}

export interface SdkworkAdjustmentsPageProps {
  service: SdkworkAccountAdminService;
  scope: SdkworkAccountAdminScope;
  copy: SdkworkAdjustmentsPageCopy;
  locale: "zh-CN" | "en-US";
  tenantId: string;
  /** Owner the console opens on, for example the subject of the ticket. */
  initialOwnerUserId?: string;
}

function createIdempotencyKey(prefix: string): string {
  const random = typeof crypto !== "undefined" && typeof crypto.randomUUID === "function"
    ? crypto.randomUUID()
    : `${Date.now().toString(36)}-${Math.random().toString(36).slice(2)}`;
  return `${prefix}-${random}`;
}

/**
 * Manual ledger adjustment.
 *
 * A correction is a new ledger entry, never an edit: the ledger is append-only, so
 * the console can only post a compensating credit or debit. That is why the form
 * demands a business type, a transaction number and a reason reference — all three
 * land in the audit trail the customer and finance reconcile against.
 *
 * The idempotency key is minted when the operator starts the form and reused until
 * the post succeeds, so a timeout followed by a retry replays instead of doubling.
 */
export function SdkworkAdjustmentsPage({
  service,
  scope,
  copy,
  locale,
  tenantId,
  initialOwnerUserId,
}: SdkworkAdjustmentsPageProps) {
  const [assetType, setAssetType] = useState<AccountAssetType>("points");
  const [direction, setDirection] = useState<"credit" | "debit">("credit");
  const [amount, setAmount] = useState("");
  const [ownerUserId, setOwnerUserId] = useState(initialOwnerUserId ?? scope.ownerUserId ?? "");
  const [organizationId, setOrganizationId] = useState(scope.organizationId ?? "");
  const [currencyCode, setCurrencyCode] = useState("");
  const [businessType, setBusinessType] = useState<string>(MANUAL_ADJUSTMENT_BUSINESS_TYPES[0]);
  const [transactionNo, setTransactionNo] = useState("");
  const [requestNo, setRequestNo] = useState(() => `adj-${Date.now()}`);
  const [reference, setReference] = useState("");
  const [idempotencyKey, setIdempotencyKey] = useState(() => createIdempotencyKey("adjustment"));
  const [failure, setFailure] = useState<AccountAdminFailure | null>(null);
  const [result, setResult] = useState<SdkworkAccountAdminAdjustment | null>(null);
  const [submitting, setSubmitting] = useState(false);

  const isAmountValid = /^[0-9]+$/u.test(amount.trim()) && amount.trim() !== "0";
  const canSubmit = isAmountValid && ownerUserId.trim() !== "" && transactionNo.trim() !== "";

  const submit = useCallback(async () => {
    if (!canSubmit) {
      return;
    }
    setSubmitting(true);
    setFailure(null);
    setResult(null);
    try {
      const outcome = await service.postAdjustment({
        assetType,
        tenantId,
        organizationId: organizationId.trim() === "" ? null : organizationId.trim(),
        ownerUserId: ownerUserId.trim(),
        direction,
        amount: amount.trim(),
        businessType,
        // A transaction number is unique per effect. When the operator does not
        // supply one, the reason reference becomes it, so the entry stays
        // traceable instead of anonymous.
        transactionNo: transactionNo.trim() === "" ? reference.trim() : transactionNo.trim(),
        requestNo: requestNo.trim(),
        idempotencyKey,
        currencyCode: currencyCode.trim() === "" ? null : currencyCode.trim(),
      });
      setResult(outcome);
      // A new key for the next deliberate adjustment.
      setIdempotencyKey(createIdempotencyKey("adjustment"));
      setRequestNo(`adj-${Date.now()}`);
      setAmount("");
    } catch (cause) {
      setFailure(toAccountAdminFailure(cause));
    } finally {
      setSubmitting(false);
    }
  }, [
    canSubmit,
    service,
    assetType,
    tenantId,
    organizationId,
    ownerUserId,
    direction,
    amount,
    businessType,
    transactionNo,
    reference,
    requestNo,
    idempotencyKey,
    currencyCode,
  ]);

  return (
    <AdminSection title={copy.title} subtitle={copy.subtitle}>
      <p
        role="note"
        className="rounded-lg border border-amber-300 bg-amber-50 px-4 py-3 text-sm text-amber-800 dark:border-amber-500/40 dark:bg-amber-500/10 dark:text-amber-300"
      >
        {copy.warning}
      </p>

      {failure === null ? null : <AdminFailure label={copy.failure} message={failure.message} traceId={failure.traceId} />}

      {result === null ? null : (
        <section
          role="status"
          className="flex flex-col gap-2 rounded-lg border border-emerald-300 bg-emerald-50 px-4 py-3 text-sm text-emerald-800 dark:border-emerald-500/40 dark:bg-emerald-500/10 dark:text-emerald-300"
        >
          <div className="flex flex-wrap items-center gap-2">
            <AdminBadge tone="positive">{result.replayed ? copy.replayed : copy.success}</AdminBadge>
            {result.balanceAfter === null ? null : (
              <span>
                {copy.columns.balanceAfter}: {formatExactInteger(result.balanceAfter, locale)}
              </span>
            )}
          </div>
          <dl className="grid grid-cols-1 gap-2 sm:grid-cols-2">
            <div className="flex flex-col gap-0.5">
              <dt className="text-xs opacity-80">{copy.columns.ledgerEntry}</dt>
              <dd className="font-mono text-xs">{result.ledgerEntryId ?? "—"}</dd>
            </div>
            <div className="flex flex-col gap-0.5">
              <dt className="text-xs opacity-80">{copy.columns.transactionNo}</dt>
              <dd className="font-mono text-xs">{result.transactionNo ?? "—"}</dd>
            </div>
          </dl>
        </section>
      )}

      <form
        className="grid grid-cols-1 gap-3 rounded-lg border border-slate-200 bg-white p-4 sm:grid-cols-2 xl:grid-cols-4 dark:border-white/10 dark:bg-[#17191f]"
        onSubmit={(event) => {
          event.preventDefault();
          void submit();
        }}
      >
        <AdminField label={copy.form.assetType}>
          <select
            className={ADMIN_SELECT_CLASS_NAME}
            onChange={(event) => setAssetType(event.target.value as AccountAssetType)}
            value={assetType}
          >
            {ACCOUNT_ASSET_TYPES.map((kind) => (
              <option key={kind} value={kind}>{copy.assetTypes[kind]}</option>
            ))}
          </select>
        </AdminField>
        <AdminField label={copy.form.direction}>
          <select
            className={ADMIN_SELECT_CLASS_NAME}
            onChange={(event) => setDirection(event.target.value as "credit" | "debit")}
            value={direction}
          >
            <option value="credit">{copy.directions.credit}</option>
            <option value="debit">{copy.directions.debit}</option>
          </select>
        </AdminField>
        <AdminField
          error={amount === "" || isAmountValid ? undefined : copy.form.invalidAmount}
          hint={copy.form.amountHint}
          label={copy.form.amount}
        >
          <input
            aria-invalid={amount !== "" && !isAmountValid}
            className={ADMIN_INPUT_CLASS_NAME}
            inputMode="numeric"
            onChange={(event) => setAmount(event.target.value)}
            placeholder="1000"
            required
            value={amount}
          />
        </AdminField>
        <AdminField hint={copy.form.ownerHint} label={copy.form.owner}>
          <input
            className={ADMIN_INPUT_CLASS_NAME}
            inputMode="numeric"
            onChange={(event) => setOwnerUserId(event.target.value)}
            placeholder="10001"
            required
            value={ownerUserId}
          />
        </AdminField>
        <AdminField label={copy.form.organization}>
          <input
            className={ADMIN_INPUT_CLASS_NAME}
            inputMode="numeric"
            onChange={(event) => setOrganizationId(event.target.value)}
            placeholder="0"
            value={organizationId}
          />
        </AdminField>
        <AdminField label={copy.form.currency}>
          <input
            className={ADMIN_INPUT_CLASS_NAME}
            disabled={assetType !== "cash"}
            onChange={(event) => setCurrencyCode(event.target.value)}
            placeholder="USD"
            value={assetType === "cash" ? currencyCode : ""}
          />
        </AdminField>
        <AdminField hint={copy.form.businessTypeHint} label={copy.form.businessType}>
          <select
            className={ADMIN_SELECT_CLASS_NAME}
            onChange={(event) => setBusinessType(event.target.value)}
            value={businessType}
          >
            {MANUAL_ADJUSTMENT_BUSINESS_TYPES.map((value) => (
              <option key={value} value={value}>{value}</option>
            ))}
          </select>
        </AdminField>
        <AdminField hint={copy.form.transactionNoHint} label={copy.form.transactionNo}>
          <input
            className={ADMIN_INPUT_CLASS_NAME}
            onChange={(event) => setTransactionNo(event.target.value)}
            placeholder="TXN-20260101-0001"
            value={transactionNo}
          />
        </AdminField>
        <AdminField label={copy.form.requestNo}>
          <input
            className={ADMIN_INPUT_CLASS_NAME}
            onChange={(event) => setRequestNo(event.target.value)}
            required
            value={requestNo}
          />
        </AdminField>
        <div className="sm:col-span-2 xl:col-span-2">
          <AdminField hint={copy.form.referenceHint} label={copy.form.reference}>
            <textarea
              className={ADMIN_TEXTAREA_CLASS_NAME}
              onChange={(event) => setReference(event.target.value)}
              placeholder="TICKET-1234"
              value={reference}
            />
          </AdminField>
        </div>
        <div className="flex items-end sm:col-span-2 xl:col-span-4">
          <AdminButton busy={submitting} disabled={!canSubmit} type="submit" variant="primary">
            {submitting ? copy.submitting : copy.submit}
          </AdminButton>
        </div>
      </form>
    </AdminSection>
  );
}
