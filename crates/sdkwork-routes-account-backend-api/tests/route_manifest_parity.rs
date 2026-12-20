//! Every operation in the authored account backend OpenAPI contract must be
//! registered in the gateway route manifest.
//!
//! The gateway's exact route registry is built from this manifest. An operation
//! missing here is not merely undocumented: the framework rejects it at
//! request-context resolution with `404 route-not-in-manifest`, before the
//! handler can run. The wallet read and billing-policy operations were added to
//! the contract and router without their manifest entries, which broke the
//! account-centre console in production. This test keeps the three sources
//! aligned.

use sdkwork_routes_account_backend_api::gateway_route_manifest;
use sdkwork_web_core::HttpMethod;
use serde_json::Value;

const OPENAPI: &str =
    include_str!("../../../apis/backend-api/account/account-backend-api.openapi.json");

fn openapi_document() -> Value {
    serde_json::from_str(OPENAPI).expect("valid account OpenAPI document")
}

fn method_for(name: &str) -> Option<HttpMethod> {
    match name {
        "get" => Some(HttpMethod::Get),
        "post" => Some(HttpMethod::Post),
        "put" => Some(HttpMethod::Put),
        "patch" => Some(HttpMethod::Patch),
        "delete" => Some(HttpMethod::Delete),
        _ => None,
    }
}

/// The manifest mostly uses surface-qualified ids (`wallet.*`, `tokenBank.*`)
/// while the authored OpenAPI operation ids omit that prefix. A few existing
/// routes, such as `fulfillmentFences.compensate`, keep the authored id as-is;
/// both forms are accepted while path and method must match exactly.
fn manifest_operation_matches(path: &str, openapi_operation_id: &str, actual: &str) -> bool {
    let surface_prefix = if path.starts_with("/backend/v3/api/wallet/") {
        Some("wallet.")
    } else if path.starts_with("/backend/v3/api/token_bank/") {
        Some("tokenBank.")
    } else {
        None
    };
    actual == openapi_operation_id
        || surface_prefix
            .map(|prefix| actual == format!("{prefix}{openapi_operation_id}"))
            .unwrap_or(false)
}

#[test]
fn every_authored_backend_operation_is_registered_in_the_gateway_manifest() {
    let document = openapi_document();
    let manifest = gateway_route_manifest();
    let routes = manifest.routes();

    let paths = document["paths"]
        .as_object()
        .expect("the OpenAPI document has paths");
    for (path, item) in paths {
        let methods = item.as_object().expect("a path item is an object");
        for (method_name, operation) in methods {
            let Some(method) = method_for(method_name) else {
                continue;
            };
            let openapi_operation_id = operation["operationId"]
                .as_str()
                .expect("a backend operation declares an operationId");
            let registered = routes
                .iter()
                .find(|route| route.path == path.as_str() && route.method == method);
            let Some(registered) = registered else {
                panic!(
                    "{method_name} {path} ({openapi_operation_id}) is declared by the \
                     account backend OpenAPI but missing from the gateway route manifest"
                );
            };
            assert!(
                manifest_operation_matches(path, openapi_operation_id, registered.operation_id),
                "{method_name} {path} manifest id {} must match the authored id {openapi_operation_id} \
                 or its surface-qualified form",
                registered.operation_id
            );
            assert!(
                !registered.auth.is_anonymous(),
                "{method_name} {path} is a backend wallet operation and requires dual tokens"
            );
        }
    }
}

#[test]
fn the_gateway_manifest_does_not_register_operations_outside_the_authored_contract() {
    let document = openapi_document();
    let manifest = gateway_route_manifest();
    let paths = document["paths"]
        .as_object()
        .expect("the OpenAPI document has paths");

    for route in manifest.routes() {
        let declared = paths
            .get(route.path)
            .and_then(|item| item.as_object())
            .and_then(|item| {
                item.iter().find_map(|(method_name, operation)| {
                    (method_for(method_name) == Some(route.method)).then_some(operation)
                })
            });
        let operation = declared.unwrap_or_else(|| {
            panic!(
                "{} {} ({}) is registered in the gateway manifest without an authored contract",
                http_method_name(route.method),
                route.path,
                route.operation_id
            )
        });
        let openapi_operation_id = operation["operationId"]
            .as_str()
            .expect("a backend operation declares an operationId");
        assert!(
            manifest_operation_matches(&route.path, openapi_operation_id, route.operation_id),
            "manifest and authored operation ids drifted for {}: manifest {} vs authored {}",
            route.path,
            route.operation_id,
            openapi_operation_id
        );
    }
}

fn http_method_name(method: HttpMethod) -> &'static str {
    match method {
        HttpMethod::Get => "GET",
        HttpMethod::Post => "POST",
        HttpMethod::Put => "PUT",
        HttpMethod::Patch => "PATCH",
        HttpMethod::Delete => "DELETE",
    }
}
