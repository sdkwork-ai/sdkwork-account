import type { ReactNode } from "react";

/**
 * Presentational primitives shared by every account centre screen.
 *
 * They carry no business meaning beyond layout, the design-system surface, and
 * the data states every operator table needs (loading, empty, failure). Styling
 * uses host design-system classes only: this package defines no global tokens and
 * no layout of its own, so a host theme (light, dark, compact) applies unchanged.
 */

/** Page frame: one title, one supporting line, one action row. */
export function AdminSection({
  title,
  subtitle,
  actions,
  children,
}: {
  title: string;
  subtitle?: string;
  actions?: ReactNode;
  children: ReactNode;
}) {
  return (
    <section className="flex min-h-0 flex-col gap-4">
      <header className="flex flex-wrap items-start justify-between gap-3">
        <div className="flex min-w-0 flex-col gap-1">
          <h1 className="text-lg font-semibold text-slate-900 dark:text-white">{title}</h1>
          {subtitle === undefined ? null : (
            <p className="max-w-3xl text-sm text-slate-500 dark:text-slate-400">{subtitle}</p>
          )}
        </div>
        {actions === undefined ? null : <div className="flex shrink-0 items-center gap-2">{actions}</div>}
      </header>
      {children}
    </section>
  );
}

/** Blocks a screen while its first read is in flight. Announced to assistive tech. */
export function AdminLoading({ children }: { children: ReactNode }) {
  return (
    <div
      role="status"
      aria-live="polite"
      className="flex items-center gap-2 rounded-lg border border-slate-200 bg-white px-4 py-3 text-sm text-slate-500 dark:border-white/10 dark:bg-[#17191f] dark:text-slate-400"
    >
      <span aria-hidden="true" className="h-3.5 w-3.5 animate-spin rounded-full border-2 border-slate-300 border-t-transparent dark:border-slate-600 dark:border-t-transparent" />
      {children}
    </div>
  );
}

/**
 * A failure an operator must act on.
 *
 * `traceId` is rendered whenever the backend supplied one: it is the only handle
 * support and the server log share, so a page that hides it makes every incident
 * conversation longer.
 */
export function AdminFailure({
  label,
  message,
  traceId,
  onRetry,
  retryLabel,
}: {
  label: string;
  message: string;
  traceId?: string | null;
  onRetry?: () => void;
  retryLabel?: string;
}) {
  return (
    <div
      role="alert"
      className="flex flex-wrap items-start justify-between gap-3 rounded-lg border border-red-300 bg-red-50 px-4 py-3 text-sm text-red-700 dark:border-red-500/40 dark:bg-red-500/10 dark:text-red-300"
    >
      <div className="flex min-w-0 flex-col gap-0.5">
        <span className="font-medium">{label}</span>
        <span className="break-words">{message}</span>
        {traceId === undefined || traceId === null || traceId === "" ? null : (
          <span className="font-mono text-xs opacity-80">traceId: {traceId}</span>
        )}
      </div>
      {onRetry === undefined ? null : (
        <button type="button" className="shrink-0 font-medium underline" onClick={onRetry}>
          {retryLabel ?? label}
        </button>
      )}
    </div>
  );
}

/** A read that succeeded and returned nothing. Never an error state. */
export function AdminEmpty({ children, action }: { children: ReactNode; action?: ReactNode }) {
  return (
    <div className="flex flex-col items-center gap-2 rounded-lg border border-dashed border-slate-300 px-4 py-10 text-center text-sm text-slate-500 dark:border-white/15 dark:text-slate-400">
      <p>{children}</p>
      {action}
    </div>
  );
}

/** A neutral informational line with no error semantics. */
export function AdminNotice({ children, tone = "info" }: { children: ReactNode; tone?: "info" | "warning" }) {
  const toneClassName = tone === "warning"
    ? "border-amber-300 bg-amber-50 text-amber-800 dark:border-amber-500/40 dark:bg-amber-500/10 dark:text-amber-300"
    : "border-slate-200 bg-slate-50 text-slate-600 dark:border-white/10 dark:bg-white/5 dark:text-slate-300";
  return (
    <p className={`rounded-lg border px-4 py-3 text-sm ${toneClassName}`}>
      {children}
    </p>
  );
}

export interface AdminTableColumn {
  /** Human column header. */
  label: string;
  /** Right-align numeric columns (amounts, counts). */
  align?: "left" | "right";
  /** Hide below the `lg` breakpoint; use for secondary detail. */
  secondary?: boolean;
}

/**
 * Dense operator table.
 *
 * Horizontal overflow is contained by the wrapper instead of the page so a wide
 * ledger never introduces a page-level scrollbar, and every cell is a plain
 * `td`: sorting, paging and filtering belong to the server, not to the table.
 */
export function AdminTable({
  columns,
  children,
  caption,
}: {
  columns: readonly AdminTableColumn[];
  children: ReactNode;
  caption?: string;
}) {
  return (
    <div className="min-h-0 overflow-x-auto rounded-lg border border-slate-200 bg-white dark:border-white/10 dark:bg-[#17191f]">
      <table className="w-full min-w-full border-collapse text-left text-sm">
        {caption === undefined ? null : <caption className="sr-only">{caption}</caption>}
        <thead>
          <tr className="border-b border-slate-200 text-xs uppercase tracking-wide text-slate-500 dark:border-white/10 dark:text-slate-400">
            {columns.map((column) => (
              <th
                key={column.label}
                scope="col"
                className={[
                  "whitespace-nowrap px-4 py-2.5 font-medium",
                  column.align === "right" ? "text-right" : "text-left",
                  column.secondary ? "hidden lg:table-cell" : "",
                ].join(" ").trim()}
              >
                {column.label}
              </th>
            ))}
          </tr>
        </thead>
        <tbody className="divide-y divide-slate-100 dark:divide-white/5">{children}</tbody>
      </table>
    </div>
  );
}

/** One body row matching the `AdminTable` column list above. */
export function AdminTableRow({ children }: { children: ReactNode }) {
  return <tr className="text-slate-700 hover:bg-slate-50 dark:text-slate-200 dark:hover:bg-white/5">{children}</tr>;
}

/** One cell; `align` mirrors `AdminTableColumn.align`. */
export function AdminTableCell({
  children,
  align = "left",
  secondary = false,
  mono = false,
}: {
  children: ReactNode;
  align?: "left" | "right";
  secondary?: boolean;
  mono?: boolean;
}) {
  return (
    <td
      className={[
        "px-4 py-2.5 align-middle",
        align === "right" ? "text-right tabular-nums" : "text-left",
        mono ? "font-mono text-xs" : "",
        secondary ? "hidden lg:table-cell" : "",
      ].join(" ").trim()}
    >
      {children}
    </td>
  );
}

/** A single headline figure. */
export function AdminMetric({
  label,
  value,
  hint,
  tone = "neutral",
}: {
  label: string;
  value: string;
  hint?: string;
  tone?: "neutral" | "positive" | "warning" | "critical";
}) {
  const valueClassName = {
    neutral: "text-slate-900 dark:text-white",
    positive: "text-emerald-600 dark:text-emerald-400",
    warning: "text-amber-600 dark:text-amber-400",
    critical: "text-red-600 dark:text-red-400",
  }[tone];
  return (
    <div className="flex min-w-0 flex-col gap-1 rounded-lg border border-slate-200 bg-white px-4 py-3 dark:border-white/10 dark:bg-[#17191f]">
      <span className="truncate text-xs font-medium text-slate-500 dark:text-slate-400">{label}</span>
      <span className={`truncate text-xl font-semibold tabular-nums ${valueClassName}`}>{value}</span>
      {hint === undefined ? null : (
        <span className="truncate text-xs text-slate-400 dark:text-slate-500">{hint}</span>
      )}
    </div>
  );
}

/** Neutral status pill; colour is never the only signal because the label is the state name. */
export function AdminBadge({
  children,
  tone = "neutral",
}: {
  children: ReactNode;
  tone?: "neutral" | "positive" | "warning" | "critical" | "info";
}) {
  const toneClassName = {
    neutral: "bg-slate-100 text-slate-600 ring-slate-200 dark:bg-white/10 dark:text-slate-300 dark:ring-white/10",
    positive: "bg-emerald-50 text-emerald-700 ring-emerald-200 dark:bg-emerald-500/10 dark:text-emerald-300 dark:ring-emerald-500/30",
    warning: "bg-amber-50 text-amber-700 ring-amber-200 dark:bg-amber-500/10 dark:text-amber-300 dark:ring-amber-500/30",
    critical: "bg-red-50 text-red-700 ring-red-200 dark:bg-red-500/10 dark:text-red-300 dark:ring-red-500/30",
    info: "bg-sky-50 text-sky-700 ring-sky-200 dark:bg-sky-500/10 dark:text-sky-300 dark:ring-sky-500/30",
  }[tone];
  return (
    <span className={`inline-flex items-center rounded px-1.5 py-0.5 text-xs font-medium ring-1 ring-inset ${toneClassName}`}>
      {children}
    </span>
  );
}

/** Primary, secondary and destructive buttons with one sizing rule. */
export function AdminButton({
  children,
  onClick,
  type = "button",
  variant = "secondary",
  disabled = false,
  busy = false,
  title,
}: {
  children: ReactNode;
  onClick?: () => void;
  type?: "button" | "submit";
  variant?: "primary" | "secondary" | "danger";
  disabled?: boolean;
  busy?: boolean;
  title?: string;
}) {
  const variantClassName = {
    primary: "bg-lobster-500 text-white hover:bg-lobster-600 disabled:bg-lobster-500/50",
    secondary: "border border-slate-300 bg-white text-slate-700 hover:bg-slate-50 dark:border-white/15 dark:bg-white/5 dark:text-slate-200 dark:hover:bg-white/10",
    danger: "border border-red-300 bg-white text-red-600 hover:bg-red-50 dark:border-red-500/40 dark:bg-transparent dark:text-red-300 dark:hover:bg-red-500/10",
  }[variant];
  return (
    <button
      aria-busy={busy || undefined}
      className={`inline-flex items-center gap-1.5 rounded-md px-3 py-1.5 text-sm font-medium transition-colors disabled:cursor-not-allowed disabled:opacity-60 ${variantClassName}`}
      disabled={disabled || busy}
      onClick={onClick}
      title={title}
      type={type}
    >
      {children}
    </button>
  );
}

/** A labelled form control with a hint and an inline error. */
export function AdminField({
  label,
  hint,
  error,
  children,
}: {
  label: string;
  hint?: string;
  error?: string;
  children: ReactNode;
}) {
  return (
    <label className="flex min-w-0 flex-col gap-1">
      <span className="text-xs font-medium text-slate-600 dark:text-slate-300">{label}</span>
      {children}
      {hint === undefined ? null : (
        <span className="text-xs text-slate-400 dark:text-slate-500">{hint}</span>
      )}
      {error === undefined ? null : (
        <span className="text-xs text-red-600 dark:text-red-400">{error}</span>
      )}
    </label>
  );
}

/** Shared input styling so every text field in the module matches. */
export const ADMIN_INPUT_CLASS_NAME =
  "h-9 w-full rounded-md border border-slate-300 bg-white px-2.5 text-sm text-slate-900 placeholder:text-slate-400 focus:border-lobster-500 focus:outline-none focus:ring-1 focus:ring-lobster-500 dark:border-white/15 dark:bg-[#101216] dark:text-white dark:placeholder:text-slate-500";

/** Shared select styling. */
export const ADMIN_SELECT_CLASS_NAME = `${ADMIN_INPUT_CLASS_NAME} pr-8`;

/** Shared textarea styling. */
export const ADMIN_TEXTAREA_CLASS_NAME =
  "min-h-20 w-full rounded-md border border-slate-300 bg-white px-2.5 py-2 text-sm text-slate-900 placeholder:text-slate-400 focus:border-lobster-500 focus:outline-none focus:ring-1 focus:ring-lobster-500 dark:border-white/15 dark:bg-[#101216] dark:text-white dark:placeholder:text-slate-500";

/** Footer paging bar for server-paged tables. */
export function AdminPager({
  page,
  pageSize,
  totalItems,
  hasMore,
  onPageChange,
  disabled = false,
  label,
  pageSizeLabel,
}: {
  page: number;
  pageSize: number;
  totalItems?: number;
  hasMore: boolean;
  onPageChange: (page: number) => void;
  disabled?: boolean;
  label: string;
  pageSizeLabel: string;
}) {
  const firstItem = totalItems === 0 ? 0 : (page - 1) * pageSize + 1;
  const lastItem = totalItems === undefined ? page * pageSize : Math.min(page * pageSize, totalItems);
  return (
    <div className="flex flex-wrap items-center justify-between gap-2 text-sm text-slate-500 dark:text-slate-400">
      <span>
        {pageSizeLabel.replace("{first}", String(firstItem)).replace("{last}", String(lastItem))}
        {totalItems === undefined ? "" : label.replace("{total}", String(totalItems))}
      </span>
      <div className="flex items-center gap-2">
        <button
          aria-label="Previous page"
          className="rounded-md border border-slate-300 px-2 py-1 disabled:opacity-50 dark:border-white/15"
          disabled={disabled || page <= 1}
          onClick={() => onPageChange(page - 1)}
          type="button"
        >
          ‹
        </button>
        <span className="tabular-nums">{page}</span>
        <button
          aria-label="Next page"
          className="rounded-md border border-slate-300 px-2 py-1 disabled:opacity-50 dark:border-white/15"
          disabled={disabled || !hasMore}
          onClick={() => onPageChange(page + 1)}
          type="button"
        >
          ›
        </button>
      </div>
    </div>
  );
}
