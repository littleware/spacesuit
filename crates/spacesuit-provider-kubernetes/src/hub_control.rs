//! One authenticated request to the existing Hub; no mutation retry.
use crate::{CONTROL_PORT, Deployment, KubernetesError, KubernetesReason, client::executor};
use serde::de::DeserializeOwned;
use spacesuit_core::runtime_control::{
    hub_control::{self, HubControlAction, HubControlHeader, IO_TIMEOUT},
    private_tls::{ControlTlsIdentity, ControlTlsMaterial, ControlTlsRole},
};

pub struct HubControlClient {
    address: String,
    identity: ControlTlsIdentity,
}

impl HubControlClient {
    pub fn new(deployment: &Deployment) -> Result<Self, KubernetesError> {
        if deployment.control_tls.is_none() || !deployment.radio_enabled {
            return Err(KubernetesError::new(
                KubernetesReason::StateIncompatible,
                "private Hub control requires the selected Radio installation",
            ));
        }
        Ok(Self {
            address: format!(
                "hub.{}.svc:{CONTROL_PORT}",
                deployment.system_namespace.name.as_str()
            ),
            identity: ControlTlsIdentity::new(&deployment.target_fingerprint()?),
        })
    }

    pub fn health(&self, material: &ControlTlsMaterial) -> Result<(), KubernetesError> {
        let response: serde_json::Value = self.request(material, HubControlAction::Status, &[])?;
        if response.get("ok").and_then(serde_json::Value::as_bool) == Some(true)
            && response.get("error").is_none()
            && response
                .pointer("/result/kind")
                .and_then(serde_json::Value::as_str)
                == Some("status")
            && response
                .pointer("/result/status/ready")
                .and_then(serde_json::Value::as_bool)
                == Some(true)
        {
            Ok(())
        } else {
            Err(unavailable())
        }
    }

    /// The caller loads a coherent projected Controller generation for this
    /// request. Response decoding is part of delivery: malformed output cannot
    /// turn a possibly dispatched mutation into a safe retry.
    pub fn request<T: DeserializeOwned>(
        &self,
        material: &ControlTlsMaterial,
        action: HubControlAction,
        body: &[u8],
    ) -> Result<T, KubernetesError> {
        if body.len() > hub_control::MAX_BODY_BYTES || action.expects_body() == body.is_empty() {
            return Err(KubernetesError::new(
                KubernetesReason::StateIncompatible,
                "private Hub request body does not match its bounded action",
            ));
        }
        let header = serde_json::to_vec(&HubControlHeader { action }).map_err(|_| unavailable())?;
        let socket = executor()?.block_on(async {
            tokio::time::timeout(IO_TIMEOUT, tokio::net::TcpStream::connect(&self.address))
                .await
                .map_err(|_| unavailable())?
                .map_err(|_| unavailable())?
                .into_std()
                .map_err(|_| unavailable())
        })?;
        socket.set_nonblocking(false).map_err(|_| unavailable())?;
        let mut stream = material
            .connect(
                &self.identity,
                ControlTlsRole::Controller,
                socket,
                IO_TIMEOUT,
            )
            .map_err(|_| unavailable())?;
        stream
            .sock
            .set_read_timeout(Some(action.read_timeout()))
            .map_err(|_| unavailable())?;
        let delivered = || {
            let mut error = unavailable();
            error.may_have_mutated = !action.read_only();
            error
        };
        hub_control::write_frame(&mut stream, &header, hub_control::MAX_HEADER_BYTES)
            .and_then(|()| hub_control::write_frame(&mut stream, body, hub_control::MAX_BODY_BYTES))
            .map_err(|_| delivered())?;
        let response = hub_control::read_frame(&mut stream, hub_control::MAX_RESPONSE_BYTES)
            .map_err(|_| delivered())?;
        spacesuit_agent_session::decode_strict_json(&response).map_err(|_| delivered())
    }
}

fn unavailable() -> KubernetesError {
    KubernetesError::new(
        KubernetesReason::ApiUnavailable,
        "private Hub control is unavailable",
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ControlCertificates, ControlTls, ObjectName};
    use spacesuit_core::runtime_control::private_tls::ControlTlsAcceptor;
    use std::{
        io::{self, Write},
        net::TcpListener,
        thread,
        time::SystemTime,
    };

    #[derive(Debug, serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Response {
        ok: bool,
    }

    fn deployment() -> Deployment {
        let mut deployment: Deployment =
            serde_json::from_value(crate::test_support::deployment()).unwrap();
        deployment.radio_enabled = true;
        deployment.control_tls = Some(ControlTls {
            controller_secret_name: ObjectName::new("controller-tls").unwrap(),
            hub_secret_name: ObjectName::new("hub-tls").unwrap(),
        });
        deployment
    }

    #[test]
    fn authenticated_hub_exchange_keeps_failed_delivery_uncertain_without_retry() {
        // TC-CON-BACKEND-KUBERNETES-001 / TC-SEC-BACKEND-KUBERNETES-001, K22.
        let deployment = deployment();
        let certificates = ControlCertificates::issue(&deployment, SystemTime::now()).unwrap();
        for (action, response) in [
            (HubControlAction::Status, "valid"),
            (HubControlAction::Status, "lost"),
            (HubControlAction::SetDefaultEnvironment, "lost"),
            (HubControlAction::SetDefaultEnvironment, "invalid"),
            (HubControlAction::SetDefaultEnvironment, "duplicate"),
            (HubControlAction::SetDefaultEnvironment, "oversize"),
        ] {
            let acceptor = ControlTlsAcceptor::default();
            acceptor
                .install(
                    &certificates.hub_material().unwrap(),
                    &certificates.identity(),
                    ControlTlsRole::Hub,
                )
                .unwrap();
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let mut client = HubControlClient::new(&deployment).unwrap();
            client.address = listener.local_addr().unwrap().to_string();
            let body: &[u8] = if action.expects_body() {
                br#"{"projectId":"project-1","environmentId":"environment-1"}"#
            } else {
                &[]
            };
            let server = thread::spawn(move || {
                let mut stream = acceptor
                    .accept(listener.accept().unwrap().0, IO_TIMEOUT)
                    .unwrap();
                let header: HubControlHeader = serde_json::from_slice(
                    &hub_control::read_frame(&mut stream, hub_control::MAX_HEADER_BYTES).unwrap(),
                )
                .unwrap();
                assert_eq!(header.action, action);
                assert_eq!(
                    hub_control::read_frame(&mut stream, hub_control::MAX_BODY_BYTES).unwrap(),
                    body
                );
                match response {
                    "valid" => hub_control::write_frame(
                        &mut stream,
                        br#"{"ok":true}"#,
                        hub_control::MAX_RESPONSE_BYTES,
                    )
                    .unwrap(),
                    "invalid" => hub_control::write_frame(
                        &mut stream,
                        br#"{"ok":true,"unknown":true}"#,
                        hub_control::MAX_RESPONSE_BYTES,
                    )
                    .unwrap(),
                    "oversize" => {
                        stream
                            .write_all(
                                &((hub_control::MAX_RESPONSE_BYTES + 1) as u32).to_be_bytes(),
                            )
                            .unwrap();
                        stream.flush().unwrap();
                    }
                    "duplicate" => hub_control::write_frame(
                        &mut stream,
                        br#"{"ok":false,"ok":true}"#,
                        hub_control::MAX_RESPONSE_BYTES,
                    )
                    .unwrap(),
                    "lost" => {}
                    _ => unreachable!(),
                }
                listener
            });
            let result = client.request::<Response>(
                &certificates.controller_material().unwrap(),
                action,
                body,
            );
            let listener = server.join().unwrap();
            listener.set_nonblocking(true).unwrap();
            assert!(
                matches!(listener.accept(), Err(error) if error.kind() == io::ErrorKind::WouldBlock)
            );
            if response == "valid" {
                assert!(result.unwrap().ok);
            } else {
                let error = result.unwrap_err();
                assert_eq!(error.may_have_mutated, !action.read_only());
            }
        }
    }

    #[test]
    fn authentication_failure_precedes_mutation_delivery() {
        let deployment = deployment();
        let certificates = ControlCertificates::issue(&deployment, SystemTime::now()).unwrap();
        let foreign = ControlCertificates::issue(&deployment, SystemTime::now()).unwrap();
        let acceptor = ControlTlsAcceptor::default();
        acceptor
            .install(
                &certificates.hub_material().unwrap(),
                &certificates.identity(),
                ControlTlsRole::Hub,
            )
            .unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let mut client = HubControlClient::new(&deployment).unwrap();
        client.address = listener.local_addr().unwrap().to_string();
        let server = thread::spawn(move || {
            assert!(
                acceptor
                    .accept(listener.accept().unwrap().0, IO_TIMEOUT)
                    .is_err()
            );
        });
        let error = client
            .request::<Response>(
                &foreign.controller_material().unwrap(),
                HubControlAction::SetDefaultEnvironment,
                br#"{"projectId":"project-1","environmentId":"environment-1"}"#,
            )
            .unwrap_err();
        assert!(!error.may_have_mutated);
        server.join().unwrap();
    }
}
