//! Automatic finite-lived control identities. The serialized generation belongs
//! only in the Controller's existing private state, never a manifest or journal.
use std::{
    collections::BTreeMap,
    fmt,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use k8s_openapi::{ByteString, api::core::v1::Secret};
use rcgen::{
    BasicConstraints, CertificateParams, DnType, ExtendedKeyUsagePurpose, IsCa, Issuer, KeyPair,
    KeyUsagePurpose,
};
use serde::{Deserialize, Serialize};
use spacesuit_core::{
    configuration::Digest,
    runtime_control::private_tls::{ControlTlsIdentity, ControlTlsMaterial, ControlTlsRole},
};
use zeroize::{Zeroize, Zeroizing};

use super::{CONTROLLER, metadata};
use crate::{Deployment, KubernetesError, KubernetesReason};

pub(crate) const LIFETIME: Duration = Duration::from_secs(30 * 24 * 60 * 60);
pub(crate) const RENEW_BEFORE: Duration = Duration::from_secs(7 * 24 * 60 * 60);
const CLOCK_SKEW: Duration = Duration::from_secs(5 * 60);

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ControlCertificates {
    installation: Digest,
    not_after: u64,
    authority: Vec<u8>,
    signing_key: Vec<u8>,
    controller: IssuedCertificate,
    hub: IssuedCertificate,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct IssuedCertificate {
    certificate: Vec<u8>,
    key: Vec<u8>,
}

impl Drop for IssuedCertificate {
    fn drop(&mut self) {
        self.key.zeroize();
    }
}

impl Drop for ControlCertificates {
    fn drop(&mut self) {
        self.signing_key.zeroize();
    }
}

impl fmt::Debug for ControlCertificates {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("ControlCertificates([private])")
    }
}

impl ControlCertificates {
    pub fn issue(deployment: &Deployment, now: SystemTime) -> Result<Self, KubernetesError> {
        let installation = deployment.target_fingerprint()?;
        let identities = ControlTlsIdentity::new(&installation);
        let from = now.checked_sub(CLOCK_SKEW).ok_or_else(invalid)?;
        let until = now.checked_add(LIFETIME).ok_or_else(invalid)?;
        let mut params = CertificateParams::default();
        params.not_before = from.into();
        params.not_after = until.into();
        params.is_ca = IsCa::Ca(BasicConstraints::Constrained(0));
        params.key_usages = vec![KeyUsagePurpose::KeyCertSign];
        params
            .distinguished_name
            .push(DnType::CommonName, "Spacesuit private control");
        let signer = Zeroizing::new(KeyPair::generate().map_err(|_| invalid())?);
        let authority = params.self_signed(&*signer).map_err(|_| invalid())?;
        let issuer = Issuer::new(params, &*signer);
        let controller = issue_leaf(&issuer, &identities.controller, from, until)?;
        let hub = issue_leaf(&issuer, &identities.hub, from, until)?;
        Ok(Self {
            installation,
            not_after: until
                .duration_since(UNIX_EPOCH)
                .map_err(|_| invalid())?
                .as_secs(),
            authority: authority.der().to_vec(),
            signing_key: signer.serialize_der(),
            controller,
            hub,
        })
    }

    pub fn renewal_due(&self, now: SystemTime) -> bool {
        now.duration_since(UNIX_EPOCH).map_or(true, |now| {
            now.as_secs().saturating_add(RENEW_BEFORE.as_secs()) >= self.not_after
        })
    }

    pub fn generation(&self) -> Digest {
        Digest::of_bytes(&self.authority)
    }

    pub fn installation(&self) -> &Digest {
        &self.installation
    }

    pub fn identity(&self) -> ControlTlsIdentity {
        ControlTlsIdentity::new(&self.installation)
    }

    pub fn controller_material(&self) -> Result<ControlTlsMaterial, KubernetesError> {
        self.material(&self.controller)
    }

    pub fn hub_material(&self) -> Result<ControlTlsMaterial, KubernetesError> {
        self.material(&self.hub)
    }

    fn material(&self, leaf: &IssuedCertificate) -> Result<ControlTlsMaterial, KubernetesError> {
        ControlTlsMaterial::from_der(
            self.authority.clone(),
            leaf.certificate.clone(),
            leaf.key.clone(),
        )
        .map_err(|_| invalid())
    }

    pub fn secrets(&self, deployment: &Deployment) -> Result<[Secret; 2], KubernetesError> {
        if self.installation != deployment.target_fingerprint()? {
            return Err(invalid());
        }
        let tls = deployment.control_tls.as_ref().ok_or_else(invalid)?;
        // Validate the complete coherent pair, including local key/certificate
        // agreement, before any API mutation can publish it.
        for (material, role) in [
            (self.controller_material()?, ControlTlsRole::Controller),
            (self.hub_material()?, ControlTlsRole::Hub),
        ] {
            material
                .server_config(&self.identity(), role)
                .map_err(|_| invalid())?;
            material
                .client_config(&self.identity(), role)
                .map_err(|_| invalid())?;
        }
        Ok([
            self.secret(
                deployment,
                tls.controller_secret_name.as_str(),
                &self.controller,
                CONTROLLER,
            ),
            self.secret(deployment, tls.hub_secret_name.as_str(), &self.hub, "hub"),
        ])
    }

    fn secret(
        &self,
        deployment: &Deployment,
        name: &str,
        leaf: &IssuedCertificate,
        component: &str,
    ) -> Secret {
        Secret {
            metadata: metadata(deployment, &deployment.system_namespace, name, component),
            type_: Some("Opaque".into()),
            data: Some(BTreeMap::from([
                ("ca.der".into(), ByteString(self.authority.clone())),
                ("cert.der".into(), ByteString(leaf.certificate.clone())),
                ("key.der".into(), ByteString(leaf.key.clone())),
            ])),
            ..Default::default()
        }
    }
}

impl crate::KubernetesClient {
    /// Setup creates the two exact empty Secret identities with owner authority.
    /// Only the Controller later supplies their credentials from private state.
    pub fn prepare_control_secrets(&self, deployment: &Deployment) -> Result<(), KubernetesError> {
        let Some(tls) = &deployment.control_tls else {
            return Ok(());
        };
        self.check_installation(deployment)?;
        let namespace = &deployment.system_namespace;
        let api = kube::Api::namespaced(self.api.clone(), namespace.name.as_str());
        for (index, (name, role)) in [
            (&tls.controller_secret_name, CONTROLLER),
            (&tls.hub_secret_name, "hub"),
        ]
        .into_iter()
        .enumerate()
        {
            let desired = Secret {
                metadata: metadata(deployment, namespace, name.as_str(), role),
                type_: Some("Opaque".into()),
                ..Default::default()
            };
            super::objects::reconcile(self, deployment, namespace, &api, &desired).map_err(
                |mut error| {
                    error.may_have_mutated |= index > 0;
                    error
                },
            )?;
        }
        Ok(())
    }

    /// Renewal has no create authority. A missing identity remains a visible
    /// failure requiring ordinary setup reconciliation with owner credentials.
    pub fn publish_control_certificates(
        &self,
        deployment: &Deployment,
        certificates: &ControlCertificates,
    ) -> Result<(), KubernetesError> {
        for (index, secret) in certificates.secrets(deployment)?.iter().enumerate() {
            super::objects::publish_secret(self, deployment, secret).map_err(|mut error| {
                error.may_have_mutated |= index > 0;
                error
            })?;
        }
        Ok(())
    }
}

fn issue_leaf(
    issuer: &Issuer<'_, &KeyPair>,
    name: &str,
    from: SystemTime,
    until: SystemTime,
) -> Result<IssuedCertificate, KubernetesError> {
    let mut params = CertificateParams::new(vec![name.into()]).map_err(|_| invalid())?;
    params.not_before = from.into();
    params.not_after = until.into();
    params.distinguished_name = rcgen::DistinguishedName::new();
    params.extended_key_usages = vec![
        ExtendedKeyUsagePurpose::ServerAuth,
        ExtendedKeyUsagePurpose::ClientAuth,
    ];
    params.key_usages = vec![KeyUsagePurpose::DigitalSignature];
    let key = Zeroizing::new(KeyPair::generate().map_err(|_| invalid())?);
    let certificate = params.signed_by(&*key, issuer).map_err(|_| invalid())?;
    Ok(IssuedCertificate {
        certificate: certificate.der().to_vec(),
        key: key.serialize_der(),
    })
}

fn invalid() -> KubernetesError {
    KubernetesError::new(
        KubernetesReason::AdmissionFailed,
        "private control credentials are unavailable or invalid",
    )
}

#[cfg(test)]
#[path = "tls_tests.rs"]
pub(crate) mod tests;
