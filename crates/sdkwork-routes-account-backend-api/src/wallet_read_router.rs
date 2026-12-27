//! Backend read surface of the account centre.
//!
//! Balance, ledger, allowance lots and reservations are account data, so the
//! operator views are served by the account domain under the `wallet` surface.
//! Every query is scoped by the authenticated tenant; the caller picks the wallet
//! owner (personal user or team organization) and this router never widens that
//! scope.

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use axum::extract::{Extension, Query, State};
use axum::response::Response;
use axum::routing::get;
use axum::Router;
use serde::{Deserialize, Serialize};
use sqlx::PgPool;

use sdkwork_account_repository_sqlx::PostgresCommerceAccountStore;
use sdkwork_account_service::{
    AccountHoldItem, AccountHoldListQuery, PointsLotItem, PointsLotListQuery, StoreListPage,
    WalletAccountItem, WalletAccountListQuery, WalletTransactionItem, WalletTransactionListQuery,
};
use sdkwork_contract_service::{CommerceAccountAssetType, CommerceServiceError};
use sdkwork_iam_context_service::IamAppContext;
use sdkwork_web_core::WebRequestContext;

use crate::api_response::{map_service_error, success_item, unauthorized, validation};
use crate::subject::{
    backend_runtime_subject_from_extension, ensure_backend_organization_allowed,
    ensure_backend_owner_user_allowed, resolved_backend_organization_scope,
};

pub type CommerceWalletReadFuture<'a, T> =
    Pin<Box<dyn Future<Output = Result<T, CommerceServiceError>> + Send + 'a>>;

/// Read boundary for the account centre, so tests can substitute a fake.
pub trait CommerceWalletReadStore: Send + Sync {
    fn list_wallet_accounts<'a>(
        &'a self,
        query: WalletAccountListQuery,
    ) -> CommerceWalletReadFuture<'a, Vec<WalletAccountItem>>;

    fn list_wallet_transactions<'a>(
        &'a self,
        query: WalletTransactionListQuery,
    ) -> CommerceWalletReadFuture<'a, StoreListPage<WalletTransactionItem>>;

    fn list_points_lots<'a>(
        &'a self,
        query: PointsLotListQuery,
    ) -> CommerceWalletReadFuture<'a, StoreListPage<PointsLotItem>>;

    /// Lists the reservations of one owner.
    ///
    /// Without this an operator could only act on a reservation whose id they
    /// already had, which made "which reservation is holding this customer's money
    /// right now" unanswerable from the console.
    fn list_account_holds<'a>(
        &'a self,
        query: AccountHoldListQuery,
    ) -> CommerceWalletReadFuture<'a, StoreListPage<AccountHoldItem>>;
}

impl CommerceWalletReadStore for PostgresCommerceAccountStore {
    fn list_wallet_accounts<'a>(
        &'a self,
        query: WalletAccountListQuery,
    ) -> CommerceWalletReadFuture<'a, Vec<WalletAccountItem>> {
        Box::pin(
            async move { PostgresCommerceAccountStore::list_wallet_accounts(self, query).await },
        )
    }

    fn list_wallet_transactions<'a>(
        &'a self,
        query: WalletTransactionListQuery,
    ) -> CommerceWalletReadFuture<'a, StoreListPage<WalletTransactionItem>> {
        Box::pin(async move {
            PostgresCommerceAccountStore::list_wallet_transactions(self, query).await
        })
    }

    fn list_points_lots<'a>(
        &'a self,
        query: PointsLotListQuery,
    ) -> CommerceWalletReadFuture<'a, StoreListPage<PointsLotItem>> {
        Box::pin(async move { PostgresCommerceAccountStore::list_points_lots(self, query).await })
    }

    fn list_account_holds<'a>(
        &'a self,
        query: AccountHoldListQuery,
    ) -> CommerceWalletReadFuture<'a, StoreListPage<AccountHoldItem>> {
        Box::pin(async move { PostgresCommerceAccountStore::list_account_holds(self, query).await })
    }
}

#[derive(Clone)]
struct BackendWalletReadState {
    store: Arc<dyn CommerceWalletReadStore>,
}

#[derive(Debug, Default, Deserialize)]
struct WalletAccountsQueryRequest {
    #[serde(default, alias = "organizationId")]
    organization_id: Option<String>,
    #[serde(default, alias = "ownerUserId")]
    owner_user_id: Option<String>,
    #[serde(default, alias = "ownerType")]
    owner_type: Option<String>,
    #[serde(default, alias = "assetType")]
    asset_type: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
struct WalletTransactionsQueryRequest {
    #[serde(default, alias = "organizationId")]
    organization_id: Option<String>,
    #[serde(default, alias = "ownerUserId")]
    owner_user_id: Option<String>,
    #[serde(default, alias = "ownerType")]
    owner_type: Option<String>,
    #[serde(default, alias = "assetType")]
    asset_type: Option<String>,
    #[serde(default, alias = "accountId")]
    account_id: Option<String>,
    #[serde(default)]
    cursor: Option<String>,
    #[serde(default)]
    page: Option<i64>,
    /// The GET wire uses snake_case for paging, per the paging standard.
    #[serde(default, rename = "page_size")]
    page_size: Option<i64>,
}

#[derive(Debug, Default, Deserialize)]
struct WalletPointsLotsQueryRequest {
    #[serde(default, alias = "organizationId")]
    organization_id: Option<String>,
    #[serde(default, alias = "ownerUserId")]
    owner_user_id: Option<String>,
    #[serde(default, alias = "ownerType")]
    owner_type: Option<String>,
    #[serde(default)]
    page: Option<i64>,
    #[serde(default, rename = "page_size")]
    page_size: Option<i64>,
}

/// Query for the reservation listing.
///
/// `API_SPEC.md` §14.1/§16.6 requires `lower_snake_case` query parameter names, so
/// this new operation publishes `owner_user_id`, `account_id`, `asset_type`,
/// `organization_id` and `page_size`. The camelCase the older wallet read
/// operations use for their *filters* is still bound as an alias: a browser or an
/// operator script that copies a filter from `/wallet/ledger_entries` would
/// otherwise be silently ignored, and a silently ignored owner filter would list
/// the caller's own reservations under a teammate's name.
///
/// `pageSize` is deliberately **not** accepted even as an alias — §16.6 forbids it
/// as a query name outright, and `check-pagination.mjs` enforces that.
#[derive(Debug, Default, Deserialize)]
struct WalletHoldsQueryRequest {
    #[serde(default, alias = "organizationId")]
    organization_id: Option<String>,
    #[serde(default, alias = "ownerUserId")]
    owner_user_id: Option<String>,
    #[serde(default, alias = "ownerType")]
    owner_type: Option<String>,
    #[serde(default, alias = "accountId")]
    account_id: Option<String>,
    #[serde(default, alias = "assetType")]
    asset_type: Option<String>,
    /// `held` (open), `settled`, `released` or `expired`.
    #[serde(default)]
    status: Option<String>,
    #[serde(default)]
    page: Option<i64>,
    #[serde(default, rename = "page_size")]
    page_size: Option<i64>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct WalletPageInfoResponse {
    mode: String,
    page: i64,
    page_size: i64,
    #[serde(with = "sdkwork_utils_rust::serde_int64")]
    total_items: i64,
    has_more: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct WalletAccountResponse {
    id: String,
    uuid: String,
    tenant_id: String,
    organization_id: Option<String>,
    owner_user_id: String,
    asset_type: String,
    currency_code: Option<String>,
    available_amount: String,
    frozen_amount: String,
    pending_amount: String,
    status: String,
    #[serde(with = "sdkwork_utils_rust::serde_int64")]
    version: i64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct WalletAccountsResponse {
    items: Vec<WalletAccountResponse>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct WalletTransactionResponse {
    id: String,
    uuid: String,
    account_id: String,
    tenant_id: String,
    organization_id: Option<String>,
    owner_user_id: String,
    asset_type: String,
    direction: String,
    amount: String,
    balance_before: String,
    balance_after: String,
    business_type: String,
    transaction_no: String,
    request_no: String,
    idempotency_key: String,
    created_at: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct WalletTransactionsResponse {
    items: Vec<WalletTransactionResponse>,
    page_info: WalletPageInfoResponse,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct WalletPointsLotResponse {
    id: String,
    uuid: String,
    account_id: String,
    #[serde(with = "sdkwork_utils_rust::serde_int64")]
    granted_points: i64,
    #[serde(with = "sdkwork_utils_rust::serde_int64")]
    remaining_points: i64,
    source_type: String,
    source_id: String,
    expires_at: Option<String>,
    status: String,
    created_at: String,
    updated_at: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct WalletPointsLotsResponse {
    items: Vec<WalletPointsLotResponse>,
    page_info: WalletPageInfoResponse,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct WalletHoldResponse {
    id: String,
    uuid: String,
    tenant_id: String,
    organization_id: Option<String>,
    account_id: String,
    owner_user_id: String,
    asset_type: String,
    amount: String,
    settled_amount: String,
    released_amount: String,
    status: String,
    business_type: String,
    business_no: String,
    request_no: String,
    expires_at: Option<String>,
    settled_at: Option<String>,
    released_at: Option<String>,
    #[serde(with = "sdkwork_utils_rust::serde_int64")]
    version: i64,
    created_at: String,
    updated_at: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct WalletHoldsResponse {
    items: Vec<WalletHoldResponse>,
    page_info: WalletPageInfoResponse,
}

fn web_context(context: Option<Extension<WebRequestContext>>) -> Option<WebRequestContext> {
    context.map(|Extension(context)| context)
}

fn parse_asset_type(value: Option<&str>) -> Result<Option<CommerceAccountAssetType>, String> {
    match value.map(str::trim).filter(|value| !value.is_empty()) {
        None => Ok(None),
        Some("cash") => Ok(Some(CommerceAccountAssetType::Cash)),
        Some("points") => Ok(Some(CommerceAccountAssetType::Points)),
        Some("token_bank") => Ok(Some(CommerceAccountAssetType::TokenBank)),
        Some(other) => Err(format!("unknown assetType {other:?}")),
    }
}

fn page_info(
    page: i64,
    page_size: i64,
    total_items: i64,
    has_more: bool,
) -> WalletPageInfoResponse {
    WalletPageInfoResponse {
        mode: "offset".to_owned(),
        page,
        page_size,
        total_items: total_items.max(0),
        has_more,
    }
}

fn paging(page: Option<i64>, page_size: Option<i64>) -> (i64, i64) {
    (
        page.unwrap_or(1).max(1),
        page_size.unwrap_or(50).clamp(1, 200),
    )
}

fn resolve_read_owner_scope(
    context: &IamAppContext,
    requested_organization_id: Option<&str>,
    requested_owner_user_id: Option<&str>,
) -> Result<(String, String), String> {
    let resolved_organization_id = resolved_backend_organization_scope(context)?;
    if let Some(requested_organization_id) = requested_organization_id
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        ensure_backend_organization_allowed(context, requested_organization_id)?;
    }
    let owner_user_id = match requested_owner_user_id
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        Some(owner_user_id) => {
            ensure_backend_owner_user_allowed(context, owner_user_id)?;
            owner_user_id.to_owned()
        }
        None => context.user_id.trim().to_owned(),
    };
    Ok((resolved_organization_id, owner_user_id))
}

async fn list_wallet_accounts(
    State(state): State<BackendWalletReadState>,
    context: Option<Extension<IamAppContext>>,
    web: Option<Extension<WebRequestContext>>,
    Query(query): Query<WalletAccountsQueryRequest>,
) -> Response {
    let web = web_context(web);
    let Some(Extension(context)) = context else {
        return unauthorized(web.as_ref(), "authenticated runtime context is required");
    };
    let subject = match backend_runtime_subject_from_extension(Some(Extension(context.clone()))) {
        Ok(subject) => subject,
        Err(detail) => return unauthorized(web.as_ref(), detail),
    };
    let asset_type = match parse_asset_type(query.asset_type.as_deref()) {
        Ok(value) => value,
        Err(detail) => return validation(web.as_ref(), detail),
    };
    let (resolved_organization_id, owner_user_id) = match resolve_read_owner_scope(
        &context,
        query.organization_id.as_deref(),
        query.owner_user_id.as_deref(),
    ) {
        Ok(scope) => scope,
        Err(message) => return validation(web.as_ref(), message),
    };
    let listed = state
        .store
        .list_wallet_accounts(WalletAccountListQuery {
            asset_type,
            organization_id: Some(resolved_organization_id),
            owner_user_id,
            tenant_id: subject.tenant_id.clone(),
            owner_type: query.owner_type,
        })
        .await;
    match listed {
        Ok(items) => success_item(
            web.as_ref(),
            WalletAccountsResponse {
                items: items.into_iter().map(map_account).collect(),
            },
        ),
        Err(error) => map_service_error(web.as_ref(), error),
    }
}

async fn list_wallet_transactions(
    State(state): State<BackendWalletReadState>,
    context: Option<Extension<IamAppContext>>,
    web: Option<Extension<WebRequestContext>>,
    Query(query): Query<WalletTransactionsQueryRequest>,
) -> Response {
    let web = web_context(web);
    let Some(Extension(context)) = context else {
        return unauthorized(web.as_ref(), "authenticated runtime context is required");
    };
    let subject = match backend_runtime_subject_from_extension(Some(Extension(context.clone()))) {
        Ok(subject) => subject,
        Err(detail) => return unauthorized(web.as_ref(), detail),
    };
    let asset_type = match parse_asset_type(query.asset_type.as_deref()) {
        Ok(value) => value,
        Err(detail) => return validation(web.as_ref(), detail),
    };
    let (page, page_size) = paging(query.page, query.page_size);
    let (resolved_organization_id, owner_user_id) = match resolve_read_owner_scope(
        &context,
        query.organization_id.as_deref(),
        query.owner_user_id.as_deref(),
    ) {
        Ok(scope) => scope,
        Err(message) => return validation(web.as_ref(), message),
    };
    let listed = state
        .store
        .list_wallet_transactions(WalletTransactionListQuery {
            account_id: query.account_id,
            asset_type,
            cursor: query.cursor,
            organization_id: Some(resolved_organization_id),
            owner_user_id,
            page: Some(page),
            page_size: Some(page_size),
            tenant_id: subject.tenant_id.clone(),
            owner_type: query.owner_type,
        })
        .await;
    match listed {
        Ok(result) => success_item(
            web.as_ref(),
            WalletTransactionsResponse {
                items: result.items.into_iter().map(map_transaction).collect(),
                page_info: page_info(page, page_size, result.total_items, result.has_more),
            },
        ),
        Err(error) => map_service_error(web.as_ref(), error),
    }
}

async fn list_wallet_points_lots(
    State(state): State<BackendWalletReadState>,
    context: Option<Extension<IamAppContext>>,
    web: Option<Extension<WebRequestContext>>,
    Query(query): Query<WalletPointsLotsQueryRequest>,
) -> Response {
    let web = web_context(web);
    let Some(Extension(context)) = context else {
        return unauthorized(web.as_ref(), "authenticated runtime context is required");
    };
    let subject = match backend_runtime_subject_from_extension(Some(Extension(context.clone()))) {
        Ok(subject) => subject,
        Err(detail) => return unauthorized(web.as_ref(), detail),
    };
    let (page, page_size) = paging(query.page, query.page_size);
    let (resolved_organization_id, owner_user_id) = match resolve_read_owner_scope(
        &context,
        query.organization_id.as_deref(),
        query.owner_user_id.as_deref(),
    ) {
        Ok(scope) => scope,
        Err(message) => return validation(web.as_ref(), message),
    };
    let listed = state
        .store
        .list_points_lots(PointsLotListQuery {
            organization_id: Some(resolved_organization_id),
            owner_user_id,
            page: Some(page),
            page_size: Some(page_size),
            tenant_id: subject.tenant_id.clone(),
            owner_type: query.owner_type,
        })
        .await;
    match listed {
        Ok(result) => success_item(
            web.as_ref(),
            WalletPointsLotsResponse {
                items: result.items.into_iter().map(map_points_lot).collect(),
                page_info: page_info(page, page_size, result.total_items, result.has_more),
            },
        ),
        Err(error) => map_service_error(web.as_ref(), error),
    }
}

/// Lists one owner's reservations.
///
/// The operator surface needs this to answer "which reservation is holding this
/// customer's money right now": settle and release both take a hold id, and before
/// this route the only way to obtain one was to have kept it from the original
/// request. The owner resolution mirrors the ledger and lot reads — an explicit
/// owner id, otherwise the authenticated operator — and the tenant always comes
/// from the token.
async fn list_wallet_holds(
    State(state): State<BackendWalletReadState>,
    context: Option<Extension<IamAppContext>>,
    web: Option<Extension<WebRequestContext>>,
    Query(query): Query<WalletHoldsQueryRequest>,
) -> Response {
    let web = web_context(web);
    let Some(Extension(context)) = context else {
        return unauthorized(web.as_ref(), "authenticated runtime context is required");
    };
    let subject = match backend_runtime_subject_from_extension(Some(Extension(context.clone()))) {
        Ok(subject) => subject,
        Err(detail) => return unauthorized(web.as_ref(), detail),
    };
    let asset_type = match parse_asset_type(query.asset_type.as_deref()) {
        Ok(value) => value,
        Err(detail) => return validation(web.as_ref(), detail),
    };
    let status = match query
        .status
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        None => None,
        Some(value) => match normalize_hold_status_filter(value) {
            Some(normalized) => Some(normalized),
            None => {
                return validation(
                    web.as_ref(),
                    format!(
                        "unknown status {value:?}: expected held, settled, released or expired"
                    ),
                )
            }
        },
    };
    let (page, page_size) = paging(query.page, query.page_size);
    let (resolved_organization_id, owner_user_id) = match resolve_read_owner_scope(
        &context,
        query.organization_id.as_deref(),
        query.owner_user_id.as_deref(),
    ) {
        Ok(scope) => scope,
        Err(message) => return validation(web.as_ref(), message),
    };
    let listed = state
        .store
        .list_account_holds(AccountHoldListQuery {
            account_id: query.account_id,
            asset_type,
            organization_id: Some(resolved_organization_id),
            owner_user_id,
            page: Some(page),
            page_size: Some(page_size),
            status,
            tenant_id: subject.tenant_id.clone(),
            owner_type: query.owner_type,
        })
        .await;
    match listed {
        Ok(result) => success_item(
            web.as_ref(),
            WalletHoldsResponse {
                items: result.items.into_iter().map(map_hold).collect(),
                page_info: page_info(page, page_size, result.total_items, result.has_more),
            },
        ),
        Err(error) => map_service_error(web.as_ref(), error),
    }
}

/// Accepts the vocabulary the operator reads and returns the store's storage value.
///
/// The repository maps status names to `acct_hold` status codes and silently falls
/// back to "held" for anything it does not recognise. That fallback is correct for
/// internal callers but wrong at an HTTP boundary: a typo would quietly list open
/// reservations instead of failing. The route therefore rejects an unknown status.
fn normalize_hold_status_filter(value: &str) -> Option<String> {
    match value.trim().to_ascii_lowercase().as_str() {
        "held" | "open" => Some("held".to_owned()),
        "settled" => Some("settled".to_owned()),
        "released" => Some("released".to_owned()),
        "expired" => Some("expired".to_owned()),
        _ => None,
    }
}

fn map_account(item: WalletAccountItem) -> WalletAccountResponse {
    WalletAccountResponse {
        id: item.id,
        uuid: item.uuid,
        tenant_id: item.tenant_id,
        organization_id: item.organization_id,
        owner_user_id: item.owner_user_id,
        asset_type: item.asset_type.as_str().to_owned(),
        currency_code: item.currency_code,
        available_amount: item.available_amount.as_str().to_owned(),
        frozen_amount: item.frozen_amount.as_str().to_owned(),
        pending_amount: item.pending_amount.as_str().to_owned(),
        status: item.status,
        version: item.version,
    }
}

fn map_transaction(item: WalletTransactionItem) -> WalletTransactionResponse {
    WalletTransactionResponse {
        id: item.id,
        uuid: item.uuid,
        account_id: item.account_id,
        tenant_id: item.tenant_id,
        organization_id: item.organization_id,
        owner_user_id: item.owner_user_id,
        asset_type: item.asset_type.as_str().to_owned(),
        direction: item.direction.as_str().to_owned(),
        amount: item.amount.as_str().to_owned(),
        balance_before: item.balance_before.as_str().to_owned(),
        balance_after: item.balance_after.as_str().to_owned(),
        business_type: item.business_type,
        transaction_no: item.transaction_no,
        request_no: item.request_no,
        idempotency_key: item.idempotency_key,
        created_at: item.created_at,
    }
}

fn map_hold(item: AccountHoldItem) -> WalletHoldResponse {
    WalletHoldResponse {
        id: item.id,
        uuid: item.uuid,
        tenant_id: item.tenant_id,
        organization_id: item.organization_id,
        account_id: item.account_id,
        owner_user_id: item.owner_user_id,
        asset_type: item.asset_type,
        amount: item.amount.as_str().to_owned(),
        settled_amount: item.settled_amount.as_str().to_owned(),
        released_amount: item.released_amount.as_str().to_owned(),
        status: item.status,
        business_type: item.business_type,
        business_no: item.business_no,
        request_no: item.request_no,
        expires_at: item.expires_at,
        settled_at: item.settled_at,
        released_at: item.released_at,
        version: item.version,
        created_at: item.created_at,
        updated_at: item.updated_at,
    }
}

fn map_points_lot(item: PointsLotItem) -> WalletPointsLotResponse {
    WalletPointsLotResponse {
        id: item.id,
        uuid: item.uuid,
        account_id: item.account_id,
        granted_points: item.granted_points,
        remaining_points: item.remaining_points,
        source_type: item.source_type,
        source_id: item.source_id,
        expires_at: item.expires_at,
        status: item.status,
        created_at: item.created_at,
        updated_at: item.updated_at,
    }
}

pub fn backend_wallet_read_router_with_postgres_pool(pool: PgPool) -> Router {
    build_backend_wallet_read_router(Arc::new(PostgresCommerceAccountStore::new(pool)))
}

pub fn build_backend_wallet_read_router(store: Arc<dyn CommerceWalletReadStore>) -> Router {
    Router::new()
        .route("/backend/v3/api/wallet/accounts", get(list_wallet_accounts))
        .route(
            "/backend/v3/api/wallet/ledger_entries",
            get(list_wallet_transactions),
        )
        .route(
            "/backend/v3/api/wallet/points_lots",
            get(list_wallet_points_lots),
        )
        .route("/backend/v3/api/wallet/holds", get(list_wallet_holds))
        .with_state(BackendWalletReadState { store })
}
