export interface PointsLotItem {
  id: string;
  uuid: string;
  accountId: string;
  grantedPoints: string;
  remainingPoints: string;
  sourceType: string;
  sourceId: string;
  expiresAt?: string;
  status: string;
  createdAt: string;
  updatedAt: string;
}
