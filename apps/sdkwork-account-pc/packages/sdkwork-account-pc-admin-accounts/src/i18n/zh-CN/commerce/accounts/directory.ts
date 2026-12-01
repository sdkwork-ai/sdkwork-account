/** zh-CN · commerce/accounts/directory. */
export const accountsAdminDirectory = {
  "title": "账户目录",
  "subtitle": "按主体与组织定位具体钱包；找到账户后可直达账本流水排查每一笔变动。",
  "search": "查询",
  "reset": "重置",
  "loading": "正在查询钱包账户…",
  "retry": "重试",
  "empty": "请填写主体 ID 或组织 ID 后查询。",
  "emptyFiltered": "没有匹配的钱包账户。",
  "failure": "查询失败",
  "summary": "共 {count} 个钱包账户",
  "filters": {
    "owner": "主体 ID",
    "ownerHint": "用户 ID；留空且填写组织 ID 时，按组织范围查询。",
    "organization": "组织 ID",
    "organizationHint": "团队计费时填组织 ID；该字段与令牌的组织范围必须一致。",
    "ownerType": "主体类型",
    "assetType": "资产类型",
    "all": "全部"
  },
  "ownerTypes": {
    "USER": "用户",
    "ORGANIZATION": "组织"
  },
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
