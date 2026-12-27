#!/usr/bin/env node
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../..');
const baseline = readFileSync(path.join(ROOT, 'database/ddl/baseline/postgres/0001_account_baseline.sql'), 'utf8');
const up = readFileSync(path.join(ROOT, 'database/migrations/postgres/0008_account_points_lot_owner_scope.up.sql'), 'utf8');

assert.ok(up.includes('ALTER TABLE acct_points_lot\n    ADD COLUMN IF NOT EXISTS organization_id BIGINT NOT NULL DEFAULT 0;'));
assert.ok(up.includes('ALTER TABLE acct_points_lot_allocation\n    ADD COLUMN IF NOT EXISTS organization_id BIGINT NOT NULL DEFAULT 0;'));
assert.ok(up.includes('SET organization_id = account.organization_id\nFROM acct_account AS account\nWHERE account.id = lot.account_id'));
assert.ok(up.includes('SET organization_id = account.organization_id\nFROM acct_account AS account\nWHERE account.id = allocation.account_id'));
assert.ok(up.includes('UNIQUE (tenant_id, organization_id, ledger_id, lot_id)'));
assert.ok(up.includes('ON acct_points_lot (tenant_id, organization_id, account_id, expires_at)'));
assert.ok(up.includes('ON acct_points_lot_allocation (tenant_id, organization_id, ledger_id)'));

assert.ok(baseline.includes('-- folded migration: migrations/postgres/0008_account_points_lot_owner_scope.up.sql'), 'baseline missing folded 0008 block');
const lotTable = baseline.slice(baseline.indexOf('CREATE TABLE IF NOT EXISTS acct_points_lot ('), baseline.indexOf('CREATE TABLE IF NOT EXISTS acct_points_lot_allocation ('));
assert.ok(lotTable.includes('organization_id BIGINT NOT NULL DEFAULT 0,'), 'baseline acct_points_lot missing organization_id');
const allocationTable = baseline.slice(baseline.indexOf('CREATE TABLE IF NOT EXISTS acct_points_lot_allocation ('), baseline.indexOf('CREATE TABLE IF NOT EXISTS acct_token_bank_exchange_rate ('));
assert.ok(allocationTable.includes('organization_id BIGINT NOT NULL DEFAULT 0,'), 'baseline acct_points_lot_allocation missing organization_id');
assert.ok(allocationTable.includes('UNIQUE (tenant_id, organization_id, ledger_id, lot_id)'), 'baseline allocation key not owner-inclusive');
assert.ok(baseline.includes('ON acct_points_lot (tenant_id, organization_id, account_id, expires_at)'));
assert.ok(baseline.includes('ON acct_points_lot_allocation (tenant_id, organization_id, ledger_id)'));

process.stdout.write('0008_account_points_lot_owner_scope.contract.test.mjs passed\n');
