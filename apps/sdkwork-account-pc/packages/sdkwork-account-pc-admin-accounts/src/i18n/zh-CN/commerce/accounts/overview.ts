/** zh-CN · commerce/accounts/overview. */
export const accountsAdminOverview = {
  "title": "账户总览",
  "subtitle": "查看钱包可用额度、冻结额度与冻结占比；冻结占比过高时，即使总余额充足也会拒绝并发请求。",
  "refresh": "刷新",
  "loading": "正在加载账户快照…",
  "retry": "重试",
  "availableLabel": "可用算力额度",
  "frozenLabel": "冻结算力额度",
  "frozenShareLabel": "冻结占比",
  "lotsLabel": "有效额度批次",
  "accountsHeading": "账户钱包",
  "empty": "该主体暂无钱包账户。",
  "failure": "加载失败",
  "blankScopeNotice": "请从账户目录选择一个主体，或使用组织 ID 限定范围；账户接口按当前令牌的数据范围返回钱包，不会跨主体拉取。",
  "frozenWarning": "冻结占比已达三成以上：新请求的预留空间很薄，可能被准入拒绝。建议先到「冻结与预留」处理过期的预留。",
  "columns": {
    "owner": "主体",
    "asset": "资产类型",
    "currency": "币种",
    "available": "可用",
    "frozen": "冻结",
    "pending": "待处理",
    "status": "状态"
  },
  "assetTypes": {
    "cash": "现金",
    "points": "积分",
    "token_bank": "算力额度"
  }
} as const;
