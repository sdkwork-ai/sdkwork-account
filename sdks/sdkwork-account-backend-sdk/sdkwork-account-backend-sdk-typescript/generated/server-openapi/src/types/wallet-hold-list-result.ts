import type { PageInfo } from './page-info';
import type { WalletHoldListItem } from './wallet-hold-list-item';

/** Wallet reservation list result schema exposed by the account service. */
export interface WalletHoldListResult {
  code: 0;
  data: { items: WalletHoldListItem[]; pageInfo: PageInfo; };
  traceId: string;
}
