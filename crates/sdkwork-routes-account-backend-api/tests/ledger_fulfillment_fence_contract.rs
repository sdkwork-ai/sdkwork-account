use sdkwork_routes_account_backend_api::gateway_route_manifest;
use serde_json::Value;

const OPENAPI: &str =
    include_str!("../../../apis/backend-api/account/account-backend-api.openapi.json");
const FENCE_PATH: &str = "/backend/v3/api/wallet/fulfillment_fences/compensate";

fn document() -> Value {
    serde_json::from_str(OPENAPI).expect("valid account OpenAPI document")
}

#[test]
fn compensation_operation_has_the_stable_dual_token_contract() {
    let document = document();
    let operation = &document["paths"][FENCE_PATH]["post"];
    assert_eq!("fulfillmentFences.compensate", operation["operationId"]);
    assert_eq!(
        Value::Array(vec![serde_json::json!({
            "AuthToken": [], "AccessToken": [],
        })]),
        operation["security"]
    );
    assert_eq!(
        "#/components/schemas/CompensateLedgerFenceRequest",
        operation["requestBody"]["content"]["application/json"]["schema"]["$ref"]
    );
    assert_eq!(
        "#/components/schemas/CompensateLedgerFenceResponse",
        operation["responses"]["200"]["content"]["application/json"]["schema"]["$ref"]
    );
    assert_eq!(
        "#/components/schemas/ProblemDetail",
        operation["responses"]["default"]["content"]["application/problem+json"]["schema"]["$ref"]
    );

    let request = &document["components"]["schemas"]["CompensateLedgerFenceRequest"];
    for field in [
        "tenantId",
        "organizationId",
        "ownerUserId",
        "resourceId",
        "fencingKey",
        "compensatesIdempotencyKey",
        "requestNo",
        "idempotencyKey",
    ] {
        assert!(
            request["required"]
                .as_array()
                .expect("required fields")
                .iter()
                .any(|value| value == field),
            "missing required {field}"
        );
    }
    assert!(request["properties"]
        .get("supersededByFencingKey")
        .is_some());
    assert!(request["properties"]
        .get("superseded_by_fencing_key")
        .is_none());

    let item = &document["components"]["schemas"]["CompensateLedgerFenceResult"];
    assert_eq!(
        serde_json::json!([
            "accepted",
            "replayed",
            "creditApplied",
            "compensationLedgerEntryId"
        ]),
        item["required"]
    );
    assert_eq!(
        "string",
        item["properties"]["compensationLedgerEntryId"]["type"]
    );
    assert_eq!(
        true,
        item["properties"]["compensationLedgerEntryId"]["nullable"]
    );
    assert_eq!(
        "#/components/schemas/CompensateLedgerFenceResult",
        document["components"]["schemas"]["CompensateLedgerFenceData"]["properties"]["item"]
            ["$ref"]
    );
}

#[test]
fn adjustment_fence_fields_are_optional_without_weakening_the_existing_response() {
    let document = document();
    let adjustment = &document["components"]["schemas"]["CreateWalletAdjustmentRequest"];
    assert_eq!("string", adjustment["properties"]["fencingKey"]["type"]);
    assert_eq!(
        "string",
        adjustment["properties"]["fenceResourceId"]["type"]
    );
    assert!(!adjustment["required"]
        .as_array()
        .expect("adjustment required")
        .iter()
        .any(|value| value == "fencingKey" || value == "fenceResourceId"));

    let response = &document["components"]["schemas"]["WalletAdjustmentResponse"];
    let data_ref = response["properties"]["data"]["$ref"]
        .as_str()
        .expect("adjustment data ref");
    let data_name = data_ref.rsplit('/').next().expect("data schema name");
    let item_ref = document["components"]["schemas"][data_name]["properties"]["item"]["$ref"]
        .as_str()
        .expect("adjustment item ref");
    let item_name = item_ref.rsplit('/').next().expect("item schema name");
    let item = &document["components"]["schemas"][item_name];
    assert!(item["required"]
        .as_array()
        .expect("adjustment item required")
        .iter()
        .any(|value| value == "ledgerEntry"));
    assert_ne!("null", item["properties"]["ledgerEntry"]["type"]);
}

#[test]
fn runtime_route_manifest_matches_the_authored_operation() {
    let document = document();
    let route = gateway_route_manifest()
        .match_route("POST", FENCE_PATH)
        .expect("compensation route")
        .clone();
    assert_eq!(FENCE_PATH, route.path);
    assert_eq!("fulfillmentFences.compensate", route.operation_id);
    assert_eq!(
        document["paths"][FENCE_PATH]["post"]["operationId"],
        route.operation_id
    );
    assert!(!route.auth.is_anonymous());
}
