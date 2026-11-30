import type { CompensateLedgerFenceData } from './compensate-ledger-fence-data';

export interface CompensateLedgerFenceResponse {
  code: 0;
  data: CompensateLedgerFenceData;
  traceId: string;
}
