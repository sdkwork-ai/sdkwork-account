/** zh-CN · commerce/accounts/allowances. */
export const accountsAdminAllowances = {
  "title": "额度批次",
  "subtitle": "算力额度按批次发放并可能过期，剩余量与到期时间比总额更重要。",
  "refresh": "刷新",
  "loading": "正在加载额度批次…",
  "retry": "重试",
  "empty": "该主体暂无额度批次。",
  "failure": "加载失败",
  "pageSize": "本页 {first}–{last}",
  "pageLabel": " / 共 {total} 条",
  "summary": "本页剩余合计 {remaining}",
  "expiringSoon": "7 天内到期：{count} 个批次",
  "expired": "已过期",
  "columns": {
    "source": "来源",
    "granted": "发放量",
    "remaining": "剩余量",
    "expiresAt": "到期时间",
    "status": "状态",
    "createdAt": "创建时间"
  },
  "filters": {
    "owner": "主体 ID",
    "ownerHint": "用户 ID；只读查询该主体的批次。",
    "organization": "组织 ID",
    "apply": "查询"
  }
} as const;
