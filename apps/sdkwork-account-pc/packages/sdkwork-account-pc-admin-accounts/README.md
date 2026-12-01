# @sdkwork/account-pc-admin-accounts

Account centre administration for the SDKWork account service.

- Surface: `backend-admin` (`/backend/v3/api`, generated backend SDK)
- Domain: `commerce` / capability `accounts`
- Routes: `/admin/accounts/overview`, `/directory`, `/ledger`, `/allowances`,
  `/reservations`, `/adjustments`, `/policy`, `/simulate`, `/operations`

## What it owns

The operator surface over the account ledger of record, laid out as the workflow
an operator actually follows rather than as the API happens to be shaped:

| Screen | Question it answers | Backend operations |
| --- | --- | --- |
| Overview | How much of this wallet is frozen right now? | `wallet/walletAccounts.list`, `wallet/pointsLots.list` |
| Directory | Which wallet is the one on this ticket? | `wallet/walletAccounts.list` |
| Ledger | What actually moved, and what was the balance after? | `wallet/walletLedgerEntries.list` |
| Allowance lots | Which credits expire, and when? | `wallet/pointsLots.list` |
| Frozen reservations | Why is a funded wallet still refused? | `wallet/holds.list`, `wallet/holds.settle`, `wallet/holds.release`, `wallet/holds.expire` |
| Manual adjustment | How is a disputed charge corrected? | `wallet/adjustments/{points,cash}` |
| Billing policy | Where does the money come from, how much is reserved? | `wallet/billingPolicies.{list,create,activate,deactivate}`, `wallet/billingPolicy.resolve` |
| Admission simulation | Would this charge be admitted, and what would it freeze? | `wallet/billingPolicies.authorize` |
| Reconciliation & operations | Is the service up, and is the backlog draining? | `wallet/health.retrieve`, `wallet/pointsLots.expire`, `wallet/outbox.dispatch` |

## What it must not own

- wallet arithmetic or admission rules (the account service decides; this package
  only calls it and renders the answer);
- unit prices, price books or catalogue defaults (pricing owner);
- recharge catalogue or exchange rates (recharge owner in the same service);
- cross-owner account discovery: the account contract has no backend account
  directory, so the lookup screens require a subject or organization id and say so.

## Money rules

- Every amount is an exact integer on the wire (`int64` as a string). Nothing in
  this package converts an amount, an id or a sequence through `number`; grouping
  and summing go through `BigInt` in `format.ts`.
- The only `Number(...)` conversion is the admission simulator's estimate, whose
  wire contract is a bounded `int64` number well below `Number.MAX_SAFE_INTEGER`.
- Commands that change money carry a per-action idempotency key and request number;
  retrying after a timeout replays instead of charging twice.

## Wiring

The service takes an injected generated backend client
(`createSdkworkAccountAdminService(client)`); views receive the service through
props. No raw `fetch`, no manual auth headers, no edits to generated SDK output.

## Accessibility and appearance

Views use host design-system classes only (light and dark, no package-local
tokens). Status is always spelled out in text next to its colour, every table has a
caption, every form control has a label, and every error state is announced through
`role="alert"` with the backend `traceId` attached for support.
