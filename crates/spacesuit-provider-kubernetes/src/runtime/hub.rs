//! The Controller uses the installation's private, fixed Hub action subset.
use super::*;
use spacesuit_core::{
    host_control::HostControlError,
    runtime_control::{hub_control::HubControlAction, private_tls::ControlTlsMaterial},
};
use zeroize::Zeroizing;

impl KubernetesRuntimeProvider {
    pub(super) fn request_hub(
        &self,
        action: &str,
        body: serde_json::Value,
    ) -> Result<serde_json::Value, HostControlError> {
        self.client.check_installation(&self.deployment)?;
        let action = HubControlAction::parse(action)
            .ok_or_else(HostControlError::provider_contract_mismatch)?;
        let material =
            ControlTlsMaterial::load_projected(std::path::Path::new(crate::CONTROL_TLS_DIRECTORY))
                .map_err(|_| HostControlError::backend_failure(true))?;
        let bytes = Zeroizing::new(if body.is_null() {
            Vec::new()
        } else {
            serde_json::to_vec(&body).map_err(|_| HostControlError::provider_contract_mismatch())?
        });
        crate::HubControlClient::new(&self.deployment)?
            .request(&material, action, &bytes)
            .map_err(Into::into)
    }

    pub(super) fn collaboration_hub_request(
        &self,
        action: &str,
        body: serde_json::Value,
    ) -> Result<serde_json::Value, HostControlError> {
        if !matches!(
            action,
            "set-collaboration-payload"
                | "configure-collaboration"
                | "register-collaboration-environment"
                | "get-collaboration"
        ) {
            return Err(HostControlError::provider_contract_mismatch());
        }
        let response = self.request_hub(action, body)?;
        if response.get("ok").and_then(serde_json::Value::as_bool) != Some(true) {
            return Err(HostControlError::backend_rejected(
                "collaboration Hub registration is unavailable",
            ));
        }
        response
            .get("result")
            .cloned()
            .ok_or_else(HostControlError::provider_contract_mismatch)
    }
}
