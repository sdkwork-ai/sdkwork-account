/** zh-CN · commerce/accounts/ledger. */
export const accountsAdminLedger = {
  "title": "账本流水",
  "subtitle": "每一笔资金变动一行，含变动后余额；对账、争议与退款核查都以这里为准。",
  "refresh": "刷新",
  "loading": "正在加载账本流水…",
  "retry": "重试",
  "empty": "该主体在所选资产类型下暂无流水记录。",
  "blankScopeNotice": "账本按主体查询：请填写主体 ID，或使用组织 ID 限定范围。",
  "failure": "加载失败",
  "pageSize": "本页 {first}–{last}",
  "pageLabel": " / 共 {total} 条",
  "filters": {
    "owner": "主体 ID",
    "ownerHint": "用户 ID；账本权威按该主体返回。",
    "organization": "组织 ID",
    "assetType": "资产类型",
    "all": "全部",
    "apply": "查询"
  },
  "columns": {
    "createdAt": "时间",
    "direction": "方向",
    "assetType": "资产类型",
    "amount": "变动金额",
    "balanceAfter": "变动后余额",
    "businessType": "业务类型",
    "requestNo": "请求号"
  },
  "assetTypes": {
    "cash": "现金",
    "points": "积分",
    "token_bank": "算力额度"
  },
  "directions": {
    "credit": "入账",
    "debit": "出账"
  }
} as const;
