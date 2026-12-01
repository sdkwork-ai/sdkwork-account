/**
 * Shared value presentation for the account centre.
 *
 * Two rules drive this module:
 *   1. Money and points never round through a JavaScript `number`. They are exact
 *      integers on the wire (`int64` as a string), so every conversion here works
 *      on `BigInt` and formats at the last moment.
 *   2. An operator reads a business state name, not a raw enum or status code, so
 *      every vocabulary is mapped once here instead of per page.
 */

/** Points/cash values travel as decimal strings; anything else renders unchanged. */
function toBigInt(value: string): bigint | null {
  const text = value.trim();
  if (text === "" || !/^-?[0-9]+$/u.test(text)) {
    return null;
  }
  try {
    return BigInt(text);
  } catch {
    return null;
  }
}

/** Groups a decimal integer string with the locale's separators, exactly. */
export function formatExactInteger(value: string, locale: "zh-CN" | "en-US"): string {
  const exact = toBigInt(value);
  if (exact === null) {
    return value;
  }
  const separator = locale === "zh-CN" ? "," : ",";
  const negative = exact < 0n;
  const digits = (negative ? -exact : exact).toString();
  const grouped = digits.replace(/\B(?=(\d{3})+(?!\d))/gu, separator);
  return negative ? `-${grouped}` : grouped;
}

/**
 * Formats a fixed-point decimal string (cash balances carry 4 decimals on the
 * wire) to the given fraction digits without going through `Number`.
 */
export function formatExactDecimal(value: string, fractionDigits = 2, locale: "zh-CN" | "en-US" = "en-US"): string {
  const match = /^(-?)([0-9]+)(?:\.([0-9]+))?$/u.exec(value.trim());
  if (!match) {
    return value;
  }
  const [, sign, integerPart = "0", fractionPart = ""] = match;
  const rounded = roundFraction(fractionPart, fractionDigits);
  const integer = formatExactInteger(`${sign}${integerPart}`, locale);
  if (fractionDigits === 0) {
    return rounded.carry === 1n ? formatExactInteger((BigInt(`${sign}${integerPart}` || "0") + 1n).toString(), locale) : integer;
  }
  return `${integer}${locale === "zh-CN" ? "." : "."}${rounded.text}`;
}

function roundFraction(fractionPart: string, fractionDigits: number): { text: string; carry: bigint } {
  if (fractionDigits <= 0) {
    return { text: "", carry: fractionPart.slice(0, 1) >= "5" ? 1n : 0n };
  }
  const padded = fractionPart.padEnd(fractionDigits + 1, "0");
  const kept = padded.slice(0, fractionDigits);
  const next = padded.charAt(fractionDigits);
  return { text: kept, carry: Number(next) >= 5 ? 1n : 0n };
}

/** Percentage of a whole, in basis points, rendered without rounding an amount. */
export function formatBasisPoints(bps: number | null): string {
  if (bps === null || !Number.isFinite(bps)) {
    return "—";
  }
  return `${(bps / 100).toFixed(2)}%`;
}

/**
 * Derives basis points between two exact integer strings.
 *
 * Returns `null` when the denominator is zero, which is a different operator fact
 * than "0%": nothing is allocated yet.
 */
export function basisPoints(part: string, whole: string): number | null {
  const numerator = toBigInt(part);
  const denominator = toBigInt(whole);
  if (numerator === null || denominator === null || denominator === 0n) {
    return null;
  }
  const scaled = (numerator * 10_000n) / denominator;
  return Number(scaled);
}

/** Sums exact integer strings; non-numeric input contributes nothing. */
export function sumExactIntegers(values: Iterable<string>): string {
  let total = 0n;
  for (const value of values) {
    const exact = toBigInt(value);
    if (exact !== null) {
      total += exact;
    }
  }
  return total.toString();
}

/** Shortens a long identifier for a table cell while keeping the full value in `title`. */
export function shortId(value: string, visible = 8): string {
  if (value.length <= visible * 2) {
    return value;
  }
  return `${value.slice(0, visible)}…${value.slice(-4)}`;
}

/** Formats an ISO timestamp in the operator's locale and timezone. */
export function formatTimestamp(value: string | null | undefined, locale: "zh-CN" | "en-US"): string {
  if (value === null || value === undefined || value.trim() === "") {
    return "—";
  }
  const parsed = new Date(value);
  if (Number.isNaN(parsed.getTime())) {
    return value;
  }
  return new Intl.DateTimeFormat(locale, {
    dateStyle: "medium",
    timeStyle: "short",
  }).format(parsed);
}

/**
 * Orders accounts for display: the owner first, then the asset family.
 *
 * The backend already returns them in that order for one owner, but an operator
 * reading a multi-owner response (organization scope) needs the grouping to be a
 * property of the view rather than of the transport.
 */
export function sortByOwnerThenAsset<T extends { ownerUserId: string; assetType: string }>(
  accounts: readonly T[],
): T[] {
  return [...accounts].sort((left, right) => {
    if (left.ownerUserId !== right.ownerUserId) {
      return left.ownerUserId.localeCompare(right.ownerUserId);
    }
    return left.assetType.localeCompare(right.assetType);
  });
}

/** Wallet asset kinds; the labels live in the message bundle. */
export const ACCOUNT_ASSET_TYPES = ["cash", "points", "token_bank"] as const;
export type AccountAssetType = (typeof ACCOUNT_ASSET_TYPES)[number];

/** Wallet owner kinds accepted by the backend. */
export const ACCOUNT_OWNER_TYPES = ["USER", "ORGANIZATION"] as const;
export type AccountOwnerType = (typeof ACCOUNT_OWNER_TYPES)[number];

/** Hold lifecycle states the operator can observe. */
export type AccountHoldStatus = "open" | "settled" | "released" | "expired" | string;

/**
 * Tone for a hold state.
 *
 * `open` is the only state that still reserves money, so it is the only one that
 * gets a warning tone: an open hold is what makes a funded wallet refuse a request.
 */
export function holdStatusTone(status: AccountHoldStatus): "positive" | "warning" | "neutral" | "info" {
  switch (status) {
    case "open":
      return "warning";
    case "settled":
      return "positive";
    case "released":
      return "info";
    default:
      return "neutral";
  }
}

/** Ledger directions with the sign the operator expects to read. */
export function ledgerDirectionSign(direction: string): "+" | "−" {
  return direction === "credit" ? "+" : "−";
}

/**
 * Human-readable message for a failed service call.
 *
 * Generated SDKs throw a typed `ProblemDetail`-shaped error; anything else is an
 * unexpected transport failure and is surfaced as its message so the operator is
 * never shown an empty error state.
 */
export interface AccountAdminFailure {
  message: string;
  traceId: string | null;
  code: number | null;
}

export function toAccountAdminFailure(cause: unknown): AccountAdminFailure {
  if (typeof cause === "object" && cause !== null) {
    const candidate = cause as { detail?: unknown; title?: unknown; message?: unknown; traceId?: unknown; code?: unknown };
    const detail = typeof candidate.detail === "string"
      ? candidate.detail
      : typeof candidate.title === "string"
        ? candidate.title
        : typeof candidate.message === "string"
          ? candidate.message
          : null;
    const code = typeof candidate.code === "number" ? candidate.code : null;
    const traceId = typeof candidate.traceId === "string" ? candidate.traceId : null;
    if (detail !== null) {
      return { message: detail, traceId, code };
    }
  }
  if (cause instanceof Error) {
    return { message: cause.message, traceId: null, code: null };
  }
  return { message: String(cause), traceId: null, code: null };
}
