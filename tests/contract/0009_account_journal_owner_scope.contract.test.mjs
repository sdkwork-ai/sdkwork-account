#!/usr/bin/env node
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../..');
const baseline = readFileSync(path.join(ROOT, 'database/ddl/baseline/postgres/0001_account_baseline.sql'), 'utf8');
const up = readFileSync(path.join(ROOT, 'database/migrations/postgres/0009_account_journal_owner_scope.up.sql'), 'utf8');

assert.ok(up.includes('ALTER TABLE acct_journal\n    ADD COLUMN IF NOT EXISTS organization_id BIGINT NOT NULL DEFAULT 0;'));
assert.ok(up.includes('ALTER TABLE acct_journal_line\n    ADD COLUMN IF NOT EXISTS tenant_id BIGINT NOT NULL DEFAULT 0;'));
assert.ok(up.includes('ALTER TABLE acct_journal_line\n    ADD COLUMN IF NOT EXISTS organization_id BIGINT NOT NULL DEFAULT 0;'));
assert.ok(up.includes('UNIQUE (tenant_id, organization_id, idempotency_key)'));
assert.ok(up.includes('UNIQUE (tenant_id, organization_id, business_no)'));
assert.ok(up.includes('ON acct_journal_line (tenant_id, organization_id, journal_id)'));

assert.ok(baseline.includes('-- folded migration: migrations/postgres/0009_account_journal_owner_scope.up.sql'), 'baseline missing folded 0009 block');
const journalTable = baseline.slice(baseline.indexOf('CREATE TABLE IF NOT EXISTS acct_journal ('), baseline.indexOf('CREATE TABLE IF NOT EXISTS acct_journal_line ('));
assert.ok(journalTable.includes('organization_id BIGINT NOT NULL DEFAULT 0,'), 'baseline acct_journal missing organization_id');
assert.ok(journalTable.includes('UNIQUE (tenant_id, organization_id, idempotency_key)'), 'baseline journal idempotency key not owner-inclusive');
assert.ok(journalTable.includes('UNIQUE (tenant_id, organization_id, business_no)'), 'baseline journal business key not owner-inclusive');
const lineTable = baseline.slice(baseline.indexOf('CREATE TABLE IF NOT EXISTS acct_journal_line ('), baseline.indexOf('CREATE TABLE IF NOT EXISTS acct_ledger_entry ('));
assert.ok(lineTable.includes('tenant_id BIGINT NOT NULL DEFAULT 0,'), 'baseline acct_journal_line missing tenant_id');
assert.ok(lineTable.includes('organization_id BIGINT NOT NULL DEFAULT 0,'), 'baseline acct_journal_line missing organization_id');
assert.ok(baseline.includes('ON acct_journal_line (tenant_id, organization_id, journal_id)'));

process.stdout.write('0009_account_journal_owner_scope.contract.test.mjs passed\n');
