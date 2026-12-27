#!/usr/bin/env node
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../..');
const baseline = readFileSync(path.join(ROOT, 'database/ddl/baseline/postgres/0001_account_baseline.sql'), 'utf8');
const up = readFileSync(path.join(ROOT, 'database/migrations/postgres/0006_account_owner_inclusive_keys.up.sql'), 'utf8');

const expected = [
  ['acct_billing_history', 'uk_acct_billing_history_no', 'tenant_id, organization_id, history_no'],
  ['acct_hold', 'uk_acct_hold_business_no', 'tenant_id, organization_id, business_no'],
  ['acct_hold', 'uk_acct_hold_idempotency', 'tenant_id, organization_id, idempotency_key'],
  ['acct_ledger_entry', 'uk_acct_ledger_entry_business_no', 'tenant_id, organization_id, business_no'],
  ['acct_ledger_entry', 'uk_acct_ledger_entry_idempotency', 'tenant_id, organization_id, idempotency_key'],
  ['acct_ledger_fulfillment_fence_event', 'uk_acct_ledger_fulfillment_fence_event_idempotency', 'tenant_id, organization_id, idempotency_key'],
  ['acct_token_bank_lot_posting', 'uk_acct_token_bank_lot_posting_ref', 'tenant_id, organization_id, posting_ref'],
  ['acct_token_bank_lot_reservation', 'uk_acct_token_bank_lot_reservation_hold_lot', 'tenant_id, organization_id, hold_id, lot_id'],
  ['acct_token_bank_settlement_snapshot', 'uk_acct_token_bank_settlement_snapshot_no', 'tenant_id, organization_id, settlement_no'],
  ['acct_transfer', 'uk_acct_transfer_business_no', 'tenant_id, organization_id, business_no'],
  ['acct_transfer', 'uk_acct_transfer_idempotency', 'tenant_id, organization_id, idempotency_key'],
];

assert.ok(baseline.includes('-- folded migration: migrations/postgres/0006_account_owner_inclusive_keys.up.sql'), 'baseline missing folded 0006 block');
for (const [table, constraint, columns] of expected) {
  assert.ok(up.includes(`ALTER TABLE ${table}\n    DROP CONSTRAINT IF EXISTS ${constraint};`), `migration 0006 missing drop for ${constraint}`);
  assert.ok(up.includes(`ALTER TABLE ${table}\n    ADD CONSTRAINT ${constraint}\n    UNIQUE (${columns});`), `migration 0006 missing owner-inclusive constraint for ${constraint}`);
  assert.ok(baseline.includes(`ALTER TABLE ${table}\n    ADD CONSTRAINT ${constraint}\n    UNIQUE (${columns});`), `baseline missing owner-inclusive end state for ${constraint}`);
}

process.stdout.write(`0006_account_owner_inclusive_keys.contract.test.mjs passed (${expected.length} constraints)\n`);
