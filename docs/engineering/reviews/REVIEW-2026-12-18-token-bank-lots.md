# Review: account-owned Token Bank lot subledger

Date: 2026-12-18
Scope: `sdkwork-account` plus compatibility-only literal updates in sibling
`sdkwork-partner` and `sdkwork-cloudrouter` repositories (branch `main`;
existing dirty config files preserved)

## Change

- Forward migration `database/migrations/postgres/0004_acct_token_bank_lots.up.sql`
  adds `acct_token_bank_lot`, `acct_token_bank_lot_posting` and
  `acct_token_bank_lot_reservation`, plus the baseline DDL snapshot.
- The aggregate `acct_account.available_amount` / `frozen_amount` remains the
  single spendable/frozen balance. For Token Bank wallets, the sum of lot
  `remaining_amount` equals available and the sum of `reserved_amount` equals
  frozen.
- Every existing positive Token Bank wallet is backfilled into one non-expiring
  `opening_balance` lot (`granted = available + frozen`, `remaining = available`,
  `reserved = frozen`, provenance JSON, opening posting). Active holds are
  mapped to reservations; a frozen amount without an active hold is kept as a
  frozen opening reservation with `hold_id = 0` rather than becoming spendable.
  The backfill uses `NOT EXISTS`/`ON CONFLICT DO NOTHING` and is re-runnable.
- Token Bank ledger append credits now create/increase a source-scoped lot in
  the same transaction as the ledger entry and aggregate balance. Legacy callers
  without an explicit source still get one non-expiring lot keyed by their
  idempotency key. Debits consume unreserved usable lots FEFO.
- Holds reserve lots FEFO on creation. Settlement captures only the hold's
  reservations; unused reserved amounts return to non-expired lots or are
  forfeited when the backing lot expired. Release and hold-expiry sweeps follow
  the same expiry rule. Unreserved usable shortfall returns
  `CommerceServiceErrorKind::InsufficientBalance`.
- A typed cross-module port issues grants, source-scoped caps, and expiry
  sweeps:

  ```rust
  pub trait AccountTokenBankLotPort {
      fn grant_token_bank_lot(...) -> TokenBankLotGrantFuture;
      fn cap_token_bank_lot_source(...) -> TokenBankLotCapFuture;
      fn expire_token_bank_lots(...) -> TokenBankLotExpireFuture;
  }
  ```

  `ACCOUNT_TOKEN_BANK_LOT_PORT = "account.token_bank.lot"`. The grant outcome
  includes account, ledger entry, lot and posting receipt identifiers.
- Team seat credit identity is `source_type = "team_seat_credit"` and
  `source_id = "{membership_subscription_id}:{cycle_key}"`. Base and expansion
  grants for a cycle aggregate into one lot with distinct `posting_ref`/
  idempotency keys. The pool must be granted with `cap_eligible = true`; cap
  only selects that exact source pool and never paid top-up or opening lots.
  The cap target (`cap_target_remaining`) persists as the upper bound for the
  unreserved remainder: a hold reserved before the cap is honored, but when it is
  later released, any return above the target is forfeited instead of becoming
  spendable. A new grant into the pool clears the old target until membership
  caps the new cycle composition again.
- Admission (`PostgresBillingPolicyStore::evaluate_billing`) reads live
  unexpired unreserved lot remaining for wallets that have Token Bank lots.

## Verification evidence

- `cargo check --workspace --all-targets` — passed (only pre-existing workspace
  dependency warnings; touched account crates clean).
- `cargo test --workspace` with `SDKWORK_ACCOUNT_TEST_DATABASE_URL` aimed at
  `account_legacy_live` — passed: repository unit 19, allowance lots 3, billing
  policy 5, ledger fulfillment fence 7, settlement allowance 1, new Token Bank
  lots 12; service unit 28 and all route/contract suites also passed.
- Disposable PostgreSQL cluster on `127.0.0.1:55450`; isolated schema per test
  from `postgres_token_bank_lots_live.rs`: 12/12 passed.
- Existing live repository suites against baseline schema
  `account_legacy_live`: allowance 3/3, billing policy 5/5, ledger fulfillment
  fence 7/7, settlement allowance 1/1; unit tests 19/19.
- `node ../sdkwork-specs/tools/check-database-framework-standard.mjs --root .`
  and `check-tenant-isolation-sql.mjs --root .` passed; Rust crate naming check
  reported 0 errors (7 pre-existing lib-name warnings).
- `node --test tests/static/placeholder.test.mjs` still has pre-existing
  failures (package.json verify script, OpenAPI int64/response contracts, and a
  stale contract-shape/missing sqlite fixture assertion). The files those
  failures concern were not edited except the owned-table name list and
  materialized Postgres contract this change requires.

## Sibling compatibility follow-up

`AppendLedgerEntryCommand` gained four Token Bank lot fields. Existing direct
struct literals were given explicit non-lot defaults
(`token_bank_source_type/source_id/posting_ref = None`,
`token_bank_cap_eligible = false`) without business-logic changes:

- `sdkwork-partner/crates/sdkwork-commerce-partner-repository-sqlx/src/account_adapter.rs`
  (commission credit and debit literals).
- `sdkwork-cloudrouter/services/sdkwork-cloudrouter-router-service/src/infrastructure/sql/postgres/usage_settlement_store.rs`
  (`append_user_token_bank` literal).
- `sdkwork-cloudrouter/services/sdkwork-cloudrouter-router-service/tests/postgres_usage_settlement_store_e2e.rs`
  (`append_token_bank_ledger_with_request_no` literal).

Verification: `cargo check -p sdkwork-commerce-partner-repository-sqlx` passed;
`cargo check -p sdkwork-cloudrouter-router-service --all-targets` passed
(including the test literal); `cargo check -p sdkwork-order-repository-sqlx`
passed. A workspace-wide grep found no remaining sibling
`AppendLedgerEntryCommand { ... }` literals.
- Covered: backfill granted/remaining/reserved totals and re-run, source-pool
  aggregation and replay, duplicate posting_ref conflict, FEFO + expiry
  exclusion, settlement after expiry (partial capture/forfeit), release after
  expiry, concurrent last-unit hold race, cap while a hold is outstanding,
  cap replay, paid-lot protection, persistent cap target across a pre-cap hold
  release, expiry sweep idempotency, legacy append credit/debit, transfer with
  preserved expiry, expired-hold sweep after lot expiry, pure balance invariant
  tests.

## Limitations and ownership notes

- No public HTTP route was added; membership/order/cloud-router callers use the
  typed port. HTTP exposure remains an API-owned follow-up if needed.
- Cap target is the absolute **unreserved** remaining total for the exact
  source pool. Reserved hold amounts are already excluded and are honored; a
  later release is clamped to the persisted target. A new grant clears the
  target so the caller can cap the expanded composition.
- `cap_eligible` is an explicit grant flag. Openings, legacy default lots,
  paid purchases, issue/income and transfers stay non-cappable.
- Legacy Token Bank holds with no reservation rows (for example a hold created
  before the migration in a test fixture) retain the previous settle/release
  accounting path; the migration backfills all real active holds.
- Frozen aggregate without a matching active hold is preserved as `hold_id = 0`
  reservation and is never spendable.
- Transfers consume source lots and create destination lots that preserve
  expiry; cap eligibility is not carried to the destination pool.
