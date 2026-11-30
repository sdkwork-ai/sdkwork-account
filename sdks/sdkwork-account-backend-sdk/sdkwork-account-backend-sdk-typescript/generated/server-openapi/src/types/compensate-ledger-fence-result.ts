export interface CompensateLedgerFenceResult {
  accepted: boolean;
  replayed: boolean;
  creditApplied: boolean;
  compensationLedgerEntryId: string | null;
}
