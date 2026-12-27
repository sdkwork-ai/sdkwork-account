#!/usr/bin/env node
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../..');
const files = [
  'crates/sdkwork-account-repository-sqlx/src/postgres_account.rs',
  'crates/sdkwork-account-repository-sqlx/src/postgres_billing.rs',
  'crates/sdkwork-account-repository-sqlx/src/postgres_billing_policy.rs',
  'crates/sdkwork-account-repository-sqlx/src/postgres_hold.rs',
];
for (const file of files) {
  const text = readFileSync(path.join(ROOT, file), 'utf8');
  assert.doesNotMatch(text, /COUNT\(\s*\*\s*\)\s+OVER\s*\(/i, `${file} must not use COUNT(*) OVER()`);
  assert.doesNotMatch(text, /LIST_TOTAL_SQL_COLUMN/, `${file} must not read window totals`);
  assert.match(text, /SELECT COUNT\(\*\)/i, `${file} must execute a separate filtered count`);
}
const billing = readFileSync(path.join(ROOT, files[1]), 'utf8');
assert.match(billing, /whether\s+the\s+filtered\s+set|Count the filtered set separately/);
const hold = readFileSync(path.join(ROOT, files[3]), 'utf8');
assert.match(hold, /ORDER BY hold\.created_at DESC, hold\.id DESC/);
process.stdout.write('account-list-query-shape.contract.test.mjs passed\n');
