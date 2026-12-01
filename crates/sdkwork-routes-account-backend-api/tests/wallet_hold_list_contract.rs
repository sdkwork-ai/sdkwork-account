//! Contract guard for the reservation listing the operator console depends on.
//!
//! The console used to be able to settle or release a reservation only when it
//! already held the id, which meant a frozen balance nobody could find. These tests
//! pin the operation that fixes that: its query vocabulary, its paging envelope, its
//! int64 wire form, and the fact that the runtime route manifest actually serves it.

use sdkwork_routes_account_backend_api::gateway_route_manifest;
use sdkwork_web_core::HttpMethod;
use serde_json::Value;

const OPENAPI: &str =
    include_str!("../../../apis/backend-api/account/account-backend-api.openapi.json");
const HOLDS_PATH: &str = "/backend/v3/api/wallet/holds";

fn document() -> Value {
    serde_json::from_str(OPENAPI).expect("valid account OpenAPI document")
}

#[test]
fn the_reservation_list_keeps_its_dual_token_contract() {
    let document = document();
    let operation = &document["paths"][HOLDS_PATH]["get"];

    assert_eq!("holds.list", operation["operationId"]);
    assert_eq!(
        Value::Array(vec![serde_json::json!({
            "AuthToken": [], "AccessToken": [],
        })]),
        operation["security"],
        "an operator surface reads with the same dual-token contract as the rest of the wallet read family"
    );
    assert_eq!(
        "#/components/schemas/WalletHoldListResult",
        operation["responses"]["200"]["content"]["application/json"]["schema"]["$ref"]
    );
    assert_eq!(
        "#/components/schemas/ProblemDetail",
        operation["responses"]["default"]["content"]["application/problem+json"]["schema"]["$ref"]
    );
}

#[test]
fn the_reservation_list_query_is_lower_snake_case() {
    let document = document();
    let parameters = document["paths"][HOLDS_PATH]["get"]["parameters"]
        .as_array()
        .expect("the listing declares query parameters");

    let names: Vec<&str> = parameters
        .iter()
        .map(|parameter| parameter["name"].as_str().expect("named parameter"))
        .collect();
    assert_eq!(
        vec![
            "organization_id",
            "owner_user_id",
            "account_id",
            "asset_type",
            "status",
            "page",
            "page_size",
        ],
        names,
        "API_SPEC §16.6: multi-word query parameters are lower_snake_case and pageSize is never a query name"
    );

    for parameter in parameters {
        assert_eq!(
            "query", parameter["in"],
            "{} must stay a query parameter",
            parameter["name"]
        );
        assert_eq!(
            false, parameter["required"],
            "every filter is optional; the owner defaults to the authenticated operator"
        );
    }

    let status = parameters
        .iter()
        .find(|parameter| parameter["name"] == "status")
        .expect("status filter");
    assert_eq!(
        serde_json::json!(["held", "settled", "released", "expired"]),
        status["schema"]["enum"],
        "a reservation is open, settled, released or expired and nothing else"
    );
}

#[test]
fn the_reservation_list_answers_a_paged_envelope_with_int64_strings() {
    let document = document();
    let schemas = &document["components"]["schemas"];

    let data = &schemas["WalletHoldListData"];
    assert_eq!(
        false, data["additionalProperties"],
        "API_SPEC §12: additionalProperties is explicit, and a closed payload rejects unknown fields"
    );
    assert_eq!(
        serde_json::json!(["items", "pageInfo"]),
        data["required"],
        "a list carries items and pageInfo, never a bare array"
    );
    assert_eq!(
        "#/components/schemas/PageInfo",
        data["properties"]["pageInfo"]["allOf"][0]["$ref"]
    );

    let item = &schemas["WalletHoldListItem"];
    for field in [
        "id",
        "uuid",
        "tenantId",
        "accountId",
        "ownerUserId",
        "assetType",
        "amount",
        "settledAmount",
        "releasedAmount",
        "status",
        "createdAt",
        "updatedAt",
    ] {
        assert!(
            item["properties"].get(field).is_some(),
            "the operator console renders {field}"
        );
    }
    assert_eq!(
        "string",
        item["properties"]["version"]["type"],
        "an int64 version must travel as a string"
    );
    assert_eq!(
        true,
        item["properties"]["version"]["x-sdkwork-int64-string"]
    );

    let result = &schemas["WalletHoldListResult"];
    assert_eq!("holds.list", result["x-operation-id"]);
    assert_eq!(
        "#/components/schemas/SdkWorkApiResponse",
        result["allOf"][0]["$ref"]
    );
}

#[test]
fn the_runtime_route_manifest_serves_the_reservation_list() {
    let manifest = gateway_route_manifest();
    let routes = manifest.routes();

    let entry = routes
        .iter()
        .find(|route| route.path == HOLDS_PATH && route.method == HttpMethod::Get)
        .expect("the reservation listing is registered on the gateway");
    assert_eq!(
        "wallet.holds.list",
        entry.operation_id,
        "the manifest id must match the authored operation family"
    );
    assert!(
        !entry.auth.is_anonymous(),
        "a reservation listing is never an anonymous surface"
    );

    let create = routes
        .iter()
        .find(|route| route.path == HOLDS_PATH && route.method == HttpMethod::Post)
        .expect("creating a reservation keeps its own route");
    assert_eq!("wallet.holds.create", create.operation_id);
    assert_ne!(
        entry.operation_id, create.operation_id,
        "reading and creating a reservation are different operations on one path"
    );
}
