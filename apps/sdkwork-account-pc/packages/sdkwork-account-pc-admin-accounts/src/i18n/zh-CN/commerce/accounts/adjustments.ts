/** zh-CN · commerce/accounts/adjustments. */
export const accountsAdminAdjustments = {
  "title": "人工调账",
  "subtitle": "账本只能追加：修正通过一对反向分录完成，历史流水永不改写。",
  "warning": "调账会直接改变客户可用余额并进入审计轨道。请先确认工单、业务类型与金额，再提交；提交后不可撤销，只能再补一笔反向分录。",
  "failure": "调账失败",
  "success": "调账已入账",
  "replayed": "幂等重放：该业务流水号此前已入账，本次未重复记账。",
  "submit": "提交调账",
  "submitting": "提交中…",
  "resultHeading": "结果",
  "form": {
    "assetType": "资产类型",
    "direction": "方向",
    "amount": "金额",
    "amountHint": "整数；现金按最小货币单位记账。",
    "invalidAmount": "金额必须是大于 0 的整数。",
    "owner": "主体 ID",
    "ownerHint": "需要调账的用户 ID。",
    "organization": "组织 ID",
    "currency": "币种",
    "businessType": "业务类型",
    "businessTypeHint": "决定账本分组与下游对账口径，不可随意新增。",
    "transactionNo": "业务流水号",
    "transactionNoHint": "同一笔业务重试请复用同一流水号。",
    "requestNo": "请求号",
    "reasonHint": "工单号、审批单号或说明，用于审计追溯。",
    "reference": "原因/工单",
    "referenceHint": "留空时业务流水号取该值。"
  },
  "directions": {
    "credit": "入账（+）",
    "debit": "出账（−）"
  },
  "assetTypes": {
    "cash": "现金",
    "points": "积分",
    "token_bank": "算力额度"
  },
  "columns": {
    "ledgerEntry": "账本分录",
    "transactionNo": "业务流水号",
    "balanceAfter": "变动后余额"
  }
} as const;
