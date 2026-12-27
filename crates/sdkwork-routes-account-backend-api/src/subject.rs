use axum::Extension;
use sdkwork_iam_context_service::{
    normalize_resolved_organization_scope, IamAppContext, LoginScope,
};

#[derive(Debug, Clone)]
pub(crate) struct BackendRuntimeSubject {
    pub tenant_id: String,
}

pub(crate) fn backend_runtime_subject_from_extension(
    context: Option<Extension<IamAppContext>>,
) -> Result<BackendRuntimeSubject, String> {
    let Some(Extension(context)) = context else {
        return Err("authenticated runtime context is required".to_owned());
    };
    backend_runtime_subject_from_iam(&context)
}

pub(crate) fn backend_runtime_subject_from_iam(
    context: &IamAppContext,
) -> Result<BackendRuntimeSubject, String> {
    let tenant_id = required_context_text(&context.tenant_id, "tenant_id")?;
    let _user_id = required_context_text(&context.user_id, "user_id")?;

    Ok(BackendRuntimeSubject { tenant_id })
}

/// Resolves the organization scope from the verified IAM context.
///
/// Organization logins must carry a resolved organization id; a missing scope
/// fails closed instead of collapsing to the tenant-global sentinel `0`.
pub(crate) fn resolved_backend_organization_scope(
    context: &IamAppContext,
) -> Result<String, String> {
    if context.login_scope == LoginScope::Organization {
        let organization = context
            .organization_id
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty() && *value != "0")
            .ok_or_else(|| {
                "organization login requires a resolved organization scope".to_owned()
            })?;
        return Ok(normalize_resolved_organization_scope(Some(organization)));
    }
    Ok("0".to_owned())
}

/// Ensures organization-scoped ledger writes stay inside the authenticated organization.
pub(crate) fn ensure_backend_organization_allowed(
    context: &IamAppContext,
    organization_id: &str,
) -> Result<(), String> {
    let expected = resolved_backend_organization_scope(context)?;
    if organization_id.trim() != expected {
        return Err("organization_id must match authenticated runtime organization".to_owned());
    }
    Ok(())
}

/// Ensures backend write commands target an owner the caller may act on.
///
/// Organization-scoped integrators (payment/order callbacks) may write for any user
/// within the authenticated tenant. Tenant-scoped tokens must match `owner_user_id`.
pub(crate) fn ensure_backend_owner_user_allowed(
    context: &IamAppContext,
    owner_user_id: &str,
) -> Result<(), String> {
    let owner_user_id = owner_user_id.trim();
    if owner_user_id.is_empty() {
        return Err("owner_user_id is required".to_owned());
    }

    if context.login_scope == LoginScope::Tenant && context.user_id.trim() != owner_user_id {
        return Err(
            "owner_user_id must match authenticated user for tenant-scoped backend calls"
                .to_owned(),
        );
    }

    Ok(())
}

fn required_context_text(value: &str, field_name: &'static str) -> Result<String, String> {
    let value = value.trim();
    if value.is_empty() {
        return Err(format!(
            "authenticated runtime context {field_name} is required"
        ));
    }
    Ok(value.to_owned())
}

#[cfg(test)]
mod tests {
    use sdkwork_iam_context_service::{
        AuthLevel, DeploymentMode, Environment, IamAppContext, LoginScope,
    };

    use super::{ensure_backend_organization_allowed, ensure_backend_owner_user_allowed};

    fn context_with_scope(login_scope: LoginScope, user_id: &str) -> IamAppContext {
        let mut context = IamAppContext::new(
            "tenant-1",
            None,
            user_id,
            "session-1",
            "app-1",
            Environment::Dev,
            DeploymentMode::Private,
            AuthLevel::Password,
            Vec::new(),
            Vec::new(),
        );
        context.login_scope = login_scope;
        context
    }

    #[test]
    fn organization_scope_allows_any_owner_in_tenant() {
        let context = context_with_scope(LoginScope::Organization, "service-bot");
        ensure_backend_owner_user_allowed(&context, "user-42").expect("org scope allows");
    }

    #[test]
    fn organization_scope_rejects_a_different_organization() {
        let mut context = context_with_scope(LoginScope::Organization, "service-bot");
        context.organization_id = Some("org-7".to_owned());
        ensure_backend_organization_allowed(&context, "org-7").expect("same organization");
        assert!(ensure_backend_organization_allowed(&context, "org-8").is_err());
        let tenant_context = context_with_scope(LoginScope::Tenant, "user-42");
        ensure_backend_organization_allowed(&tenant_context, "0").expect("tenant sentinel");
        assert!(ensure_backend_organization_allowed(&tenant_context, "org-7").is_err());
    }

    #[test]
    fn tenant_scope_requires_matching_owner() {
        let context = context_with_scope(LoginScope::Tenant, "user-42");
        ensure_backend_owner_user_allowed(&context, "user-42").expect("same user ok");
        let error =
            ensure_backend_owner_user_allowed(&context, "user-99").expect_err("cross-user blocked");
        assert!(error.contains("owner_user_id"));
    }

    #[test]
    fn organization_scope_without_organization_fails_closed() {
        let context = context_with_scope(LoginScope::Organization, "service-bot");
        let error = super::resolved_backend_organization_scope(&context)
            .expect_err("organization login requires resolved organization scope");
        assert!(error.contains("organization scope"));
        assert!(ensure_backend_organization_allowed(&context, "0").is_err());
        let tenant_context = context_with_scope(LoginScope::Tenant, "user-42");
        assert_eq!(
            super::resolved_backend_organization_scope(&tenant_context).expect("tenant scope"),
            "0"
        );
    }
}
