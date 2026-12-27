#!/usr/bin/env node
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../..');
const baseline = readFileSync(path.join(ROOT, 'database/ddl/baseline/postgres/0001_account_baseline.sql'), 'utf8');
const up = readFileSync(path.join(ROOT, 'database/migrations/postgres/0007_account_idempotency_owner_scope.up.sql'), 'utf8');

const column = 'ALTER TABLE acct_idempotency_record\n    ADD COLUMN IF NOT EXISTS organization_id BIGINT NOT NULL DEFAULT 0;';
const dropOld = 'ALTER TABLE acct_idempotency_record\n    DROP CONSTRAINT IF EXISTS uk_acct_idempotency_record_key;';
const addNew = 'ALTER TABLE acct_idempotency_record\n    ADD CONSTRAINT uk_acct_idempotency_record_key\n    UNIQUE (tenant_id, organization_id, scope, idempotency_key);';

assert.ok(up.includes(column), 'migration 0007 missing organization_id column');
assert.ok(up.includes(dropOld), 'migration 0007 missing drop of tenant-wide idempotency key');
assert.ok(up.includes(addNew), 'migration 0007 missing owner-inclusive idempotency key');
assert.ok(baseline.includes('-- folded migration: migrations/postgres/0007_account_idempotency_owner_scope.up.sql'), 'baseline missing folded 0007 block');
assert.ok(baseline.includes('organization_id BIGINT NOT NULL DEFAULT 0,\n    scope VARCHAR(128) NOT NULL,'), 'baseline acct_idempotency_record missing organization_id column');
assert.ok(baseline.includes('CONSTRAINT uk_acct_idempotency_record_key UNIQUE (tenant_id, organization_id, scope, idempotency_key)'), 'baseline missing owner-inclusive idempotency key');
assert.ok(!baseline.includes('CONSTRAINT uk_acct_idempotency_record_key UNIQUE (tenant_id, scope, idempotency_key)'), 'baseline retains tenant-wide idempotency key');

process.stdout.write('0007_account_idempotency_owner_scope.contract.test.mjs passed\n');
