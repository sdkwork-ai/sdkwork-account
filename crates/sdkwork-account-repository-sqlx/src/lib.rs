pub mod postgres_account;
pub mod postgres_billing;
pub mod postgres_billing_policy;
mod postgres_hold;
mod postgres_points_ops;
mod postgres_token_bank_lots;
pub mod store;

pub use postgres_account::PostgresCommerceAccountStore;
pub use postgres_billing::PostgresCommerceBillingHistoryStore;
pub use postgres_billing_policy::PostgresBillingPolicyStore;
pub use postgres_hold::{take_allowance_lots, AllowanceConsumption};

use sdkwork_contract_service::{CommerceRequestHash, CommerceServiceError};
use sdkwork_utils_rust::sha256_hash;

pub fn hold_request_hash(body: &str) -> Result<CommerceRequestHash, CommerceServiceError> {
    CommerceRequestHash::new(&sha256_hash(body.as_bytes()))
}
