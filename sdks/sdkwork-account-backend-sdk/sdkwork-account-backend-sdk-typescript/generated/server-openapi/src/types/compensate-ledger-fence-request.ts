export interface CompensateLedgerFenceRequest {
  tenantId: string;
  organizationId: string;
  ownerUserId: string;
  resourceId: string;
  fencingKey: string;
  compensatesIdempotencyKey: string;
  supersededByFencingKey?: string;
  requestNo: string;
  idempotencyKey: string;
}
