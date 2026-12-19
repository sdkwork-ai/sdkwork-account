use sdkwork_account_database_host::{
    bootstrap_account_database_from_env, bootstrap_account_database_host_with_pool,
    AccountDatabaseHost,
};
use sdkwork_account_repository_sqlx::PostgresCommerceAccountStore;
use sdkwork_account_service::SweepExpiredTokenBankLotsCommand;
use sdkwork_database_sqlx::DatabasePool;
use std::sync::Once;

pub struct AccountServiceHost {
    database: AccountDatabaseHost,
}

impl AccountServiceHost {
    pub async fn new() -> Self {
        Self::from_env()
            .await
            .expect("account service host bootstrap failed")
    }

    pub async fn from_env() -> Result<Self, String> {
        let database = bootstrap_account_database_from_env().await?;
        Ok(Self { database })
    }

    /// Build the account service host on a shared pool owned by the consuming
    /// host (same-origin dependency composition). Mirrors the membership
    /// `MembershipServiceHost::from_pool` pattern; the consuming host already
    /// owns the database lifecycle for this pool.
    pub async fn from_pool(pool: &DatabasePool) -> Result<Self, String> {
        let database = bootstrap_account_database_host_with_pool(pool).await?;
        Ok(Self { database })
    }

    pub fn database_pool(&self) -> &DatabasePool {
        self.database.pool()
    }

    pub fn database_module(&self) -> std::sync::Arc<sdkwork_database_spi::DefaultDatabaseModule> {
        self.database.module()
    }

    pub async fn close_database_pool(&self) {
        self.database.pool().close().await;
    }

    /// Account-owned periodic sweep of every due Token Bank lot. The worker
    /// enumerates the verified tenant ids explicitly and runs the tenant-bound
    /// sweep once per tenant; it never uses a nullable tenant filter. Personal
    /// and other non-team wallets are accounted for here, not by the membership
    /// service's team-credit worker. The sweep is idempotent: it expires only
    /// the still-active due remainder and updates the wallet aggregate plus the
    /// ledger through the existing account expiry path.
    #[allow(irrefutable_let_patterns)]
    pub fn spawn_token_bank_lot_expiry_worker(&self) {
        let Some(pool) = self.database.pool().as_postgres() else {
            tracing::warn!("account token bank lot expiry worker requires a PostgreSQL pool; skipped");
            return;
        };
        let pool = pool.clone();
        let interval_seconds = std::env::var("ACCOUNT_TOKEN_BANK_LOT_SWEEP_INTERVAL_SECONDS")
            .ok()
            .and_then(|value| value.trim().parse::<u64>().ok())
            .filter(|value| *value > 0)
            .unwrap_or(DEFAULT_TOKEN_BANK_LOT_SWEEP_INTERVAL_SECONDS);
        static SPAWNED: Once = Once::new();
        SPAWNED.call_once(|| {
            tracing::info!(interval_seconds, "spawning account token bank lot expiry worker");
            tokio::spawn(async move {
                let store = PostgresCommerceAccountStore::new(pool);
                loop {
                    match store.list_tenants_with_due_token_bank_lots().await {
                        Ok(tenants) => {
                            let mut tenant_groups_checked = 0i64;
                            let mut expired_lot_count = 0i64;
                            let mut expired_amount_total = 0i128;
                            for tenant in tenants {
                                let command = SweepExpiredTokenBankLotsCommand {
                                    tenant_id: tenant.clone(),
                                    owner_user_id: None,
                                };
                                match store.sweep_expired_token_bank_lots(command).await {
                                    Ok(outcome) => {
                                        tenant_groups_checked += outcome.tenant_groups_checked;
                                        expired_lot_count += outcome.expired_lot_count;
                                        expired_amount_total +=
                                            outcome.expired_amount_total.parse::<i128>().unwrap_or(0);
                                    }
                                    Err(error) => {
                                        tracing::warn!(
                                            tenant_id = %tenant,
                                            error_code = error.code(),
                                            "account token bank lot expiry sweep failed for tenant"
                                        );
                                    }
                                }
                            }
                            if expired_lot_count > 0 {
                                tracing::info!(
                                    tenant_groups = tenant_groups_checked,
                                    expired_lot_count,
                                    expired_amount_total = %expired_amount_total,
                                    "account token bank lot expiry sweep completed"
                                );
                            }
                        }
                        Err(error) => {
                            tracing::warn!(
                                error_code = error.code(),
                                "account token bank lot expiry tenant enumeration failed"
                            );
                        }
                    }
                    tokio::time::sleep(std::time::Duration::from_secs(interval_seconds)).await;
                }
            });
        });
    }
}

/// Default account-owned token bank lot expiry sweep interval (seconds).
const DEFAULT_TOKEN_BANK_LOT_SWEEP_INTERVAL_SECONDS: u64 = 300;

#[cfg(test)]
mod tests {
    use super::DEFAULT_TOKEN_BANK_LOT_SWEEP_INTERVAL_SECONDS;

    #[test]
    fn token_bank_lot_sweep_interval_defaults_to_five_minutes() {
        assert_eq!(DEFAULT_TOKEN_BANK_LOT_SWEEP_INTERVAL_SECONDS, 300);
    }
}
