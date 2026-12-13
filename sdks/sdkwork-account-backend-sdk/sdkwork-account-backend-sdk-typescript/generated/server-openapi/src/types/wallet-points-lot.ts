export interface WalletPointsLot {
  id: string;
  uuid: string;
  accountId: string;
  /** Points granted by this lot. */
  grantedPoints: string;
  /** Points still spendable in this lot. */
  remainingPoints: string;
  sourceType: string;
  sourceId: string;
  expiresAt?: string | null;
  status: string;
  createdAt: string;
  updatedAt: string;
}
