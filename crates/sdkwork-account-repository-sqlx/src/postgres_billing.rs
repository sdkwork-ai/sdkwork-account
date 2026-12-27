use sdkwork_account_service::{BillingHistoryItem, BillingHistoryListQuery, StoreListPage};
use sdkwork_contract_service::CommerceServiceError;
use sdkwork_utils_rust::LIST_TOTAL_SQL_COLUMN;
use sqlx::{PgPool, Row};

use crate::postgres_account::integer_cell;
use crate::store::{
    finalize_list_page, format_i64, optional_org_string, org_id_from_option, parse_subject_i64,
    resolve_list_sql_paging, store_error, OWNER_TYPE_USER,
};

#[derive(Debug, Clone)]
pub struct PostgresCommerceBillingHistoryStore {
    pool: PgPool,
}

impl PostgresCommerceBillingHistoryStore {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    pub async fn list_billing_history(
        &self,
        query: BillingHistoryListQuery,
    ) -> Result<StoreListPage<BillingHistoryItem>, CommerceServiceError> {
        let tenant_id = parse_subject_i64("tenant_id", &query.tenant_id)?;
        let organization_id = org_id_from_option(query.organization_id.as_deref())?;
        let owner_id = parse_subject_i64("owner_user_id", &query.owner_user_id)?;
        let paging = resolve_list_sql_paging(query.page, query.page_size, query.cursor.as_deref())?;

        let rows = if let Some(cursor) = paging.keyset_before {
            sqlx::query(sqlx::AssertSqlSafe(format!(
                r#"
                SELECT id, tenant_id, organization_id, owner_id, history_no, history_type,
                       direction, asset_code,
                       CAST(amount AS TEXT) AS amount,
                       currency_code, points_delta, status, title, reference_no, source_type,
                       source_id, related_order_id, related_order_no, payment_method,
                       CAST(occurred_at AS TEXT) AS occurred_at,
                       COUNT(*) OVER() AS {LIST_TOTAL_SQL_COLUMN}
                FROM acct_billing_history
                WHERE tenant_id = $1
                  AND organization_id = $2
                  AND owner_type = $3
                  AND owner_id = $4
                  AND ($5::text IS NULL OR history_type = $5)
                  AND ($6::text IS NULL OR CAST(status AS TEXT) = $6)
                  AND occurred_at < $7
                ORDER BY occurred_at DESC, id DESC
                LIMIT $8
                "#
            )))
            .bind(tenant_id)
            .bind(organization_id)
            .bind(query.owner_type.as_deref().unwrap_or(OWNER_TYPE_USER))
            .bind(owner_id)
            .bind(query.history_type.as_deref())
            .bind(query.status.as_deref())
            .bind(cursor)
            .bind(paging.fetch_limit)
            .fetch_all(&self.pool)
            .await
        } else {
            sqlx::query(sqlx::AssertSqlSafe(format!(
                r#"
                SELECT id, tenant_id, organization_id, owner_id, history_no, history_type,
                       direction, asset_code,
                       CAST(amount AS TEXT) AS amount,
                       currency_code, points_delta, status, title, reference_no, source_type,
                       source_id, related_order_id, related_order_no, payment_method,
                       CAST(occurred_at AS TEXT) AS occurred_at,
                       COUNT(*) OVER() AS {LIST_TOTAL_SQL_COLUMN}
                FROM acct_billing_history
                WHERE tenant_id = $1
                  AND organization_id = $2
                  AND owner_type = $3
                  AND owner_id = $4
                  AND ($5::text IS NULL OR history_type = $5)
                  AND ($6::text IS NULL OR CAST(status AS TEXT) = $6)
                ORDER BY occurred_at DESC, id DESC
                LIMIT $7 OFFSET $8
                "#
            )))
            .bind(tenant_id)
            .bind(organization_id)
            .bind(query.owner_type.as_deref().unwrap_or(OWNER_TYPE_USER))
            .bind(owner_id)
            .bind(query.history_type.as_deref())
            .bind(query.status.as_deref())
            .bind(paging.fetch_limit)
            .bind(paging.sql_offset)
            .fetch_all(&self.pool)
            .await
        }
        .map_err(|error| store_error("failed to list billing history", error))?;

        let total_items = rows
            .first()
            .map(|row| integer_cell(row, LIST_TOTAL_SQL_COLUMN))
            .unwrap_or(0);
        let items: Result<Vec<_>, _> = rows.iter().map(map_billing_history_item).collect();
        Ok(finalize_list_page(
            items?,
            paging.params.page_size,
            total_items,
        ))
    }
}

fn map_billing_history_item(
    row: &sqlx::postgres::PgRow,
) -> Result<BillingHistoryItem, CommerceServiceError> {
    BillingHistoryItem::new(
        &format_i64(row.try_get::<i64, _>("id").unwrap_or_default()),
        &format_i64(row.try_get::<i64, _>("tenant_id").unwrap_or_default()),
        optional_org_string(row.try_get::<i64, _>("organization_id").unwrap_or_default())
            .as_deref(),
        &format_i64(row.try_get::<i64, _>("owner_id").unwrap_or_default()),
        &string_cell(row, "history_no"),
        &string_cell(row, "history_type"),
        &string_cell(row, "direction"),
        &string_cell(row, "asset_code"),
        &format_i64(row.try_get::<i64, _>("amount").unwrap_or_default()),
        optional_string_cell(row, "currency_code").as_deref(),
        row.try_get::<i64, _>("points_delta").unwrap_or_default(),
        &format_i64(row.try_get::<i64, _>("status").unwrap_or_default()),
        &string_cell(row, "title"),
        optional_string_cell(row, "reference_no").as_deref(),
        &string_cell(row, "source_type"),
        &format_i64(row.try_get::<i64, _>("source_id").unwrap_or_default()),
        row.try_get::<Option<i64>, _>("related_order_id")
            .ok()
            .flatten()
            .map(format_i64)
            .as_deref(),
        optional_string_cell(row, "related_order_no").as_deref(),
        optional_string_cell(row, "payment_method").as_deref(),
        &string_cell(row, "occurred_at"),
    )
}

fn string_cell(row: &sqlx::postgres::PgRow, column: &str) -> String {
    row.try_get::<String, _>(column).unwrap_or_default()
}

fn optional_string_cell(row: &sqlx::postgres::PgRow, column: &str) -> Option<String> {
    row.try_get::<Option<String>, _>(column).ok().flatten()
}
