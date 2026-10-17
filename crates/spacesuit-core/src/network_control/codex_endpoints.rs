use serde_json::{Map, Value};
use url::{Host, Url};

use crate::{
    configuration::{ConfigurationDocument, Digest},
    projections::CodexAuthenticationMode,
};

use super::{
    CodexEgressRequirement, DnsName, ManagedCodexRoute, ManagedRoutePurpose, NetworkError,
    NetworkId,
};

const OPENAI_PROVIDER: &str = "openai";
const OPENAI_BASE_URL: &str = "https://api.openai.com/v1";
const CHATGPT_CODEX_BASE_URL: &str = "https://chatgpt.com/backend-api/codex";
const CHATGPT_AUTH_URL: &str = "https://auth.openai.com/oauth/token";

/// Resolve the exact network origins used by the selected official Codex
/// configuration and authentication mode. No credential value is inspected.
pub fn resolve_active_codex_egress(
    configuration: &ConfigurationDocument,
    authentication_mode: CodexAuthenticationMode,
) -> Result<CodexEgressRequirement, NetworkError> {
    let codex = configuration
        .resolved_value()
        .pointer("/codex/configuration")
        .and_then(Value::as_object);
    let provider_id = codex
        .and_then(|value| value.get("model_provider"))
        .and_then(Value::as_str)
        .unwrap_or(OPENAI_PROVIDER);
    let model_url = selected_model_base_url(codex, provider_id, authentication_mode)?;
    let mut routes = vec![route_for_url(
        "model",
        ManagedRoutePurpose::CodexModel,
        model_url,
    )?];
    if authentication_mode == CodexAuthenticationMode::Chatgpt {
        routes.push(route_for_url(
            "authentication",
            ManagedRoutePurpose::CodexAuthentication,
            CHATGPT_AUTH_URL,
        )?);
    }
    CodexEgressRequirement::active(routes)
}

fn selected_model_base_url<'a>(
    codex: Option<&'a Map<String, Value>>,
    provider_id: &str,
    authentication_mode: CodexAuthenticationMode,
) -> Result<&'a str, NetworkError> {
    if provider_id == OPENAI_PROVIDER {
        if let Some(configured) = codex
            .and_then(|value| value.get("openai_base_url"))
            .and_then(Value::as_str)
        {
            return Ok(configured);
        }
        return default_openai_base_url(authentication_mode).ok_or_else(|| {
            NetworkError::active_endpoint(
                "/codex/configuration/openai_base_url",
                "strong network control requires an exact HTTPS base URL for this authentication mode",
            )
        });
    }
    codex
        .and_then(|value| value.get("model_providers"))
        .and_then(Value::as_object)
        .and_then(|providers| providers.get(provider_id))
        .and_then(Value::as_object)
        .and_then(|provider| provider.get("base_url"))
        .and_then(Value::as_str)
        .ok_or_else(|| {
            NetworkError::active_endpoint(
                "/codex/configuration/model_providers",
                "strong network control requires an exact HTTPS base_url for the selected custom model provider",
            )
        })
}

const fn default_openai_base_url(
    authentication_mode: CodexAuthenticationMode,
) -> Option<&'static str> {
    match authentication_mode {
        CodexAuthenticationMode::Chatgpt
        | CodexAuthenticationMode::ChatgptAuthTokens
        | CodexAuthenticationMode::Headers
        | CodexAuthenticationMode::AgentIdentity
        | CodexAuthenticationMode::PersonalAccessToken => Some(CHATGPT_CODEX_BASE_URL),
        CodexAuthenticationMode::ApiKey => Some(OPENAI_BASE_URL),
        CodexAuthenticationMode::BedrockApiKey => None,
    }
}

fn route_for_url(
    id_kind: &str,
    purpose: ManagedRoutePurpose,
    value: &str,
) -> Result<ManagedCodexRoute, NetworkError> {
    let url = Url::parse(value).map_err(|_| invalid_endpoint())?;
    let host = match url.host() {
        Some(Host::Domain(host)) if url.scheme() == "https" => host.to_ascii_lowercase(),
        _ => return Err(invalid_endpoint()),
    };
    if !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err(invalid_endpoint());
    }
    let port = url.port_or_known_default().ok_or_else(invalid_endpoint)?;
    let digest = Digest::of_text(&format!("{host}:{port}"));
    let route_id = NetworkId::new(format!("codex-{id_kind}-{}", &digest.as_str()[7..31]))?;
    Ok(ManagedCodexRoute::tls(
        route_id,
        purpose,
        DnsName::new(host)?,
        port,
    ))
}

const fn invalid_endpoint() -> NetworkError {
    NetworkError::active_endpoint(
        "/codex/configuration",
        "strong network control requires an exact HTTPS DNS model endpoint without embedded credentials",
    )
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::{resolve_active_codex_egress, *};

    const MINIMAL: &str =
        include_str!("../../../../tests/fixtures/configuration/valid/minimal.yaml");

    fn document(codex_configuration: Value) -> ConfigurationDocument {
        let mut value: Value = serde_yaml_ng::from_str(MINIMAL).unwrap();
        value["codex"]["configuration"] = codex_configuration;
        ConfigurationDocument::from_yaml_bytes(serde_yaml_ng::to_string(&value).unwrap().as_bytes())
            .unwrap()
    }

    #[test]
    fn api_key_uses_the_default_openai_model_origin() {
        let routes =
            resolve_active_codex_egress(&document(json!({})), CodexAuthenticationMode::ApiKey)
                .unwrap();
        assert_eq!(routes.routes().len(), 1);
        assert_eq!(
            routes.routes()[0].destination_dns_name.as_str(),
            "api.openai.com"
        );
    }

    #[test]
    fn refreshable_chatgpt_uses_model_and_authentication_origins() {
        let routes =
            resolve_active_codex_egress(&document(json!({})), CodexAuthenticationMode::Chatgpt)
                .unwrap();
        assert_eq!(routes.routes().len(), 2);
        assert!(routes.routes().iter().any(|route| {
            route.purpose == ManagedRoutePurpose::CodexModel
                && route.destination_dns_name.as_str() == "chatgpt.com"
        }));
        assert!(routes.routes().iter().any(|route| {
            route.purpose == ManagedRoutePurpose::CodexAuthentication
                && route.destination_dns_name.as_str() == "auth.openai.com"
        }));
    }

    #[test]
    fn custom_provider_preserves_its_https_port() {
        let routes = resolve_active_codex_egress(
            &document(json!({
                "model_provider": "internal",
                "model_providers": {
                    "internal": {"base_url": "https://model.example.test:8443/v1"}
                }
            })),
            CodexAuthenticationMode::ApiKey,
        )
        .unwrap();
        assert_eq!(
            routes.routes()[0].destination_dns_name.as_str(),
            "model.example.test"
        );
        assert_eq!(routes.routes()[0].port, 8443);
    }

    #[test]
    fn strong_mode_rejects_non_https_or_implicit_custom_endpoints() {
        let invalid_endpoint = "strong network control requires an exact HTTPS DNS model endpoint without embedded credentials";
        let missing_base_url = "strong network control requires an exact HTTPS base_url for the selected custom model provider";
        for (configuration, field, message) in [
            (
                json!({
                    "model_provider": "internal",
                    "model_providers": {"internal": {"base_url": "http://model.example.test/v1"}}
                }),
                "/codex/configuration",
                invalid_endpoint,
            ),
            (
                json!({"model_provider": "internal", "model_providers": {"internal": {}}}),
                "/codex/configuration/model_providers",
                missing_base_url,
            ),
            (
                json!({
                    "model_provider": "internal",
                    "model_providers": {
                        "internal": {"base_url": "https://model.example.test/v1?api_key=secret"}
                    }
                }),
                "/codex/configuration",
                invalid_endpoint,
            ),
        ] {
            let error = resolve_active_codex_egress(
                &document(configuration),
                CodexAuthenticationMode::ApiKey,
            )
            .unwrap_err();
            assert_eq!(
                (error.code.as_str(), error.field, error.message),
                ("NET_ACTIVE_ENDPOINT_INVALID", field, message),
            );
        }
    }

    #[test]
    fn dynamic_bedrock_endpoint_requires_an_explicit_base_url() {
        assert!(
            resolve_active_codex_egress(
                &document(json!({})),
                CodexAuthenticationMode::BedrockApiKey,
            )
            .is_err()
        );
        assert!(
            resolve_active_codex_egress(
                &document(json!({"openai_base_url": "https://bedrock.example.test/v1"})),
                CodexAuthenticationMode::BedrockApiKey,
            )
            .is_ok()
        );
    }
}
