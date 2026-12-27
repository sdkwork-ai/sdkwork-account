#!/usr/bin/env node
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../..');
const baseline = readFileSync(path.join(ROOT, 'database/ddl/baseline/postgres/0001_account_baseline.sql'), 'utf8');
const up = readFileSync(path.join(ROOT, 'database/migrations/postgres/0011_account_exchange_owner_scope.up.sql'), 'utf8');

for (const table of [
  'acct_token_bank_exchange_rate',
  'acct_token_bank_exchange_quote',
  'acct_token_bank_exchange_snapshot',
]) {
  assert.ok(up.includes(`ALTER TABLE ${table}\n    ADD COLUMN IF NOT EXISTS organization_id BIGINT NOT NULL DEFAULT 0;`), `migration 0011 missing ${table} organization_id`);
  assert.ok(baseline.includes(`CREATE TABLE IF NOT EXISTS ${table} (`), `baseline missing ${table}`);
}
for (const expected of [
  'UNIQUE (tenant_id, organization_id, rate_no)',
  'UNIQUE (tenant_id, organization_id, quote_no)',
  'UNIQUE (tenant_id, organization_id, idempotency_key)',
  'UNIQUE (tenant_id, organization_id, snapshot_no)',
  '(tenant_id, organization_id, from_currency_code, channel, tenant_scope, status, effective_from DESC)',
  '(tenant_id, organization_id, owner_type, owner_id, status, created_at DESC)',
  '(tenant_id, organization_id, account_id, created_at DESC)',
  '(tenant_id, organization_id, order_id, payment_id)',
]) {
  assert.ok(up.includes(expected), `migration 0011 missing ${expected}`);
  assert.ok(baseline.includes(expected), `baseline missing ${expected}`);
}
assert.ok(up.includes('SET organization_id = account.organization_id\nFROM acct_account AS account\nWHERE account.id = quote.account_id'));
assert.ok(up.includes('SET organization_id = account.organization_id\nFROM acct_account AS account\nWHERE account.id = snapshot.account_id'));
assert.ok(baseline.includes('-- folded migration: migrations/postgres/0011_account_exchange_owner_scope.up.sql'), 'baseline missing folded 0011 block');

process.stdout.write('0011_account_exchange_owner_scope.contract.test.mjs passed\n');
