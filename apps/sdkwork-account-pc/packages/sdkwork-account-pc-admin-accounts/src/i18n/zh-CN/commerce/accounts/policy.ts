/** zh-CN · commerce/accounts/policy. */
export const accountsAdminPolicy = {
  "title": "计费策略",
  "subtitle": "策略只决定资金从哪里来、单笔请求最多冻结多少；结算始终按实际用量扣费。",
  "refresh": "刷新",
  "loading": "正在加载计费策略…",
  "retry": "重试",
  "empty": "暂无计费策略，当前由平台默认策略生效。",
  "failure": "操作失败",
  "saved": "已保存新版本策略",
  "save": "保存为新版本",
  "saving": "保存中",
  "activate": "启用",
  "deactivate": "停用",
  "effectiveHeading": "当前生效策略",
  "effectiveDefaults": "未命中任何已存策略，当前由平台默认策略生效。",
  "policyHeading": "策略版本",
  "columns": {
    "code": "策略代码",
    "scope": "作用域",
    "mode": "扣费模式",
    "ratio": "预扣倍率",
    "ceiling": "输出上限",
    "revision": "版本",
    "status": "状态",
    "actions": "操作",
    "updatedAt": "更新时间"
  },
  "scopeTypes": {
    "0": "平台默认",
    "1": "租户",
    "2": "组织",
    "3": "用户",
    "4": "API Key"
  },
  "chargeModes": {
    "prepaid_balance": "预付余额",
    "credit_line": "信用额度",
    "postpaid_invoice": "后付账单",
    "plan_allowance": "套餐额度",
    "free_trial": "免费试用",
    "byok": "BYOK"
  },
  "settlementModes": {
    "synchronous": "同步结算",
    "deferred": "延后结算",
    "periodic": "周期结算"
  },
  "admissionModes": {
    "strict": "严格",
    "lenient": "宽松",
    "open": "放开"
  },
  "overagePolicies": {
    "allow_receivable": "允许应收",
    "reject": "拒绝",
    "downgrade": "降级"
  },
  "form": {
    "heading": "策略参数",
    "hint": "保存即生成新版本并停用同作用域的上一版本，历史版本始终可查、可回切。",
    "code": "策略代码",
    "name": "名称",
    "chargeMode": "扣费模式",
    "settlementMode": "结算方式",
    "prechargeRatio": "预扣倍率",
    "prechargeRatioHint": "0 到 1 之间的小数，最多 4 位；1.0000 表示按估算全额预扣。",
    "outputTokenCeiling": "输出 token 上限",
    "killSwitchHint": "该值为 0 时免费放行且不冻结。",
    "holdTtlSeconds": "预留存活（秒）",
    "maxHoldShare": "最大预留占比",
    "maxHoldShareHint": "0 到 1 之间的小数，最多 4 位；单笔请求最多冻结可用余额的该比例。",
    "minHoldPoints": "最小预留额度",
    "admissionMode": "准入模式",
    "overdraftEnvelopePoints": "透支额度",
    "creditLimitPoints": "信用额度",
    "overagePolicy": "超额策略",
    "scopeType": "作用域类型",
    "scopeId": "作用域 ID",
    "priority": "优先级"
  }
} as const;
