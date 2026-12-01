import type { PageInfo } from './page-info';
import type { WalletHoldListItem } from './wallet-hold-list-item';

export interface WalletHoldListData {
  items: WalletHoldListItem[];
  /** Page info field on the reservation list response. */
  pageInfo: PageInfo;
}
