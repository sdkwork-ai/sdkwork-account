#!/usr/bin/env node
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../..');
const baseline = readFileSync(path.join(ROOT, 'database/ddl/baseline/postgres/0001_account_baseline.sql'), 'utf8');
const up = readFileSync(path.join(ROOT, 'database/migrations/postgres/0010_account_outbox_owner_scope.up.sql'), 'utf8');

assert.ok(up.includes('ALTER TABLE acct_outbox_event\n    ADD COLUMN IF NOT EXISTS organization_id BIGINT NOT NULL DEFAULT 0;'));
assert.ok(up.includes('SET organization_id = account.organization_id\nFROM acct_account AS account\nWHERE account.id = event.aggregate_id'));
assert.ok(up.includes('DROP CONSTRAINT IF EXISTS uk_acct_outbox_event_key;'));
assert.ok(up.includes('UNIQUE (tenant_id, organization_id, event_key)'));
assert.ok(up.includes('ON acct_outbox_event (tenant_id, organization_id, status, next_retry_at)'));

assert.ok(baseline.includes('-- folded migration: migrations/postgres/0010_account_outbox_owner_scope.up.sql'), 'baseline missing folded 0010 block');
assert.ok(baseline.includes('organization_id BIGINT NOT NULL DEFAULT 0,\n    aggregate_type VARCHAR(64) NOT NULL,'), 'baseline acct_outbox_event missing organization_id');
assert.ok(baseline.includes('CONSTRAINT uk_acct_outbox_event_key UNIQUE (tenant_id, organization_id, event_key)'), 'baseline outbox key not owner-inclusive');
assert.ok(!baseline.includes('CONSTRAINT uk_acct_outbox_event_key UNIQUE (event_key)'), 'baseline retains tenant-wide outbox key');
assert.ok(baseline.includes('ON acct_outbox_event (tenant_id, organization_id, status, next_retry_at)'));

process.stdout.write('0010_account_outbox_owner_scope.contract.test.mjs passed\n');
