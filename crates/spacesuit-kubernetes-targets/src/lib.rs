//! Environment-local external Kubernetes target preparation.

mod boundary;
mod docker;

use std::fmt;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use spacesuit_core::{
    configuration::Digest,
    host_control::Id,
    kubernetes_targets::{
        ExternalKubernetesTarget, KubernetesBoundaryResourceHandle, KubernetesTargetDeclaration,
        KubernetesTargetError, KubernetesTargetInspectionFacts, KubernetesTargetProbeResult,
        KubernetesTool, KubernetesToolKind, KubernetesToolOperation, KubernetesToolPlan,
        KubernetesVersion, ProbeExpectation, ProbeKind, ProbeObservation,
    },
    projections::{KubeconfigSnapshot, ProjectKubeconfigTemplate, SecretBytes},
};
use zeroize::Zeroize as _;

use boundary::{BoundaryManifest, ObservedBoundaryResource};

pub use docker::DockerEnvironmentCommandChannel;

const MAX_COMMAND_OUTPUT_BYTES: usize = 1024 * 1024;
const CONTROLLER_KUBECONFIG_ROOT: &str = "/run/spacesuit/controller/kubernetes";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EnvironmentFileAuthority {
    Controller,
    Project,
}

#[derive(Clone, Copy)]
enum RbacIdentity<'a> {
    Project,
    ServiceAccount(&'a str),
}

pub trait EnvironmentCommandChannel {
    fn publish_secret_file(
        &mut self,
        target_path: &str,
        secret: SecretBytes,
        authority: EnvironmentFileAuthority,
    ) -> Result<(), KubernetesTargetError>;

    fn remove_file(
        &mut self,
        target_path: &str,
        authority: EnvironmentFileAuthority,
    ) -> Result<(), KubernetesTargetError>;

    fn replace_file(
        &mut self,
        staging_path: &str,
        target_path: &str,
    ) -> Result<(), KubernetesTargetError>;

    fn file_digest(&mut self, absolute_path: &str) -> Result<Digest, KubernetesTargetError>;

    fn execute(
        &mut self,
        argv: &[String],
        stdin: Option<&[u8]>,
        maximum_output_bytes: usize,
    ) -> Result<CommandOutput, KubernetesTargetError>;

    fn execute_project(
        &mut self,
        argv: &[String],
        stdin: Option<&[u8]>,
        maximum_output_bytes: usize,
    ) -> Result<CommandOutput, KubernetesTargetError>;

    fn delete_uid_exact(
        &mut self,
        kubectl: &str,
        kubeconfig: &str,
        requests: &[KubernetesUidDelete],
    ) -> Result<(), KubernetesTargetError>;
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KubernetesUidDelete {
    api_path: String,
    uid: String,
}

impl KubernetesUidDelete {
    #[must_use]
    pub fn api_path(&self) -> &str {
        &self.api_path
    }

    #[must_use]
    pub fn uid(&self) -> &str {
        &self.uid
    }
}

pub struct CommandOutput {
    exit_code: i32,
    stdout: Vec<u8>,
    stderr: Vec<u8>,
}

impl CommandOutput {
    pub fn new(
        exit_code: i32,
        stdout: Vec<u8>,
        stderr: Vec<u8>,
    ) -> Result<Self, KubernetesTargetError> {
        if stdout.len() > MAX_COMMAND_OUTPUT_BYTES || stderr.len() > MAX_COMMAND_OUTPUT_BYTES {
            return Err(KubernetesTargetError::tool(
                "environment command output exceeds its bounded contract",
            ));
        }
        Ok(Self {
            exit_code,
            stdout,
            stderr,
        })
    }

    #[must_use]
    pub const fn exit_code(&self) -> i32 {
        self.exit_code
    }

    #[must_use]
    pub fn stdout(&self) -> &[u8] {
        &self.stdout
    }

    #[must_use]
    pub fn stderr(&self) -> &[u8] {
        &self.stderr
    }

    fn take_stdout_secret(&mut self) -> Result<SecretBytes, KubernetesTargetError> {
        SecretBytes::new(std::mem::take(&mut self.stdout))
            .map_err(|_| KubernetesTargetError::auth("service-account token is malformed"))
    }
}

impl Drop for CommandOutput {
    fn drop(&mut self) {
        self.stdout.zeroize();
        self.stderr.zeroize();
    }
}

impl fmt::Debug for CommandOutput {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("CommandOutput")
            .field("exit_code", &self.exit_code)
            .field("stdout_digest", &Digest::of_bytes(&self.stdout))
            .field("stderr_digest", &Digest::of_bytes(&self.stderr))
            .finish()
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PreparedKubernetesTarget {
    pub target: ExternalKubernetesTarget,
    pub observed_server_version: KubernetesVersion,
    pub authorization_checks: Vec<String>,
    staging_path: String,
    #[serde(skip)]
    project_template: ProjectKubeconfigTemplate,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RealizedKubernetesTarget {
    pub target: ExternalKubernetesTarget,
    pub resources: Vec<KubernetesBoundaryResourceHandle>,
    pub project_kubeconfig_path: String,
    owned_resources: Vec<OwnedBoundaryResource>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct OwnedBoundaryResource {
    resource: String,
    api_version: String,
    kubernetes_kind: String,
    name: String,
    namespace: Option<String>,
    uid: String,
}

impl PreparedKubernetesTarget {
    #[must_use]
    pub fn staging_path(&self) -> &str {
        &self.staging_path
    }
}

pub struct KubernetesTargetController<C> {
    channel: C,
    declaration: KubernetesTargetDeclaration,
    probe_image: Option<String>,
}

impl<C: EnvironmentCommandChannel> KubernetesTargetController<C> {
    #[must_use]
    pub fn new(channel: C, declaration: KubernetesTargetDeclaration) -> Self {
        let probe_image = Some(declaration.boundary.probe_image.immutable_reference());
        Self {
            channel,
            declaration,
            probe_image,
        }
    }

    pub fn with_probe_image(
        mut self,
        image: impl Into<String>,
    ) -> Result<Self, KubernetesTargetError> {
        let image = image.into();
        let Some((reference, digest)) = image.rsplit_once('@') else {
            return Err(KubernetesTargetError::contract(
                "Kubernetes probe image is not immutable",
            ));
        };
        if reference.is_empty()
            || reference.chars().any(char::is_whitespace)
            || digest.len() != 71
            || !digest.starts_with("sha256:")
            || !digest[7..].bytes().all(|byte| byte.is_ascii_hexdigit())
        {
            return Err(KubernetesTargetError::contract(
                "Kubernetes probe image is not immutable",
            ));
        }
        self.probe_image = Some(image);
        Ok(self)
    }

    pub fn prepare(
        &mut self,
        snapshot: KubeconfigSnapshot,
    ) -> Result<PreparedKubernetesTarget, KubernetesTargetError> {
        let (target_id, target_path, context_digest, secret, project_template) =
            snapshot.into_parts();
        if target_id != self.declaration.target_id || target_path != self.declaration.target_path {
            return Err(KubernetesTargetError::contract(
                "kubeconfig snapshot does not bind the selected target",
            ));
        }
        let staging_path = format!(
            "{CONTROLLER_KUBECONFIG_ROOT}/{}-{}.config",
            self.declaration.target_id,
            &self.declaration.plan_fingerprint.as_str()[7..23]
        );
        self.channel.publish_secret_file(
            &staging_path,
            secret,
            EnvironmentFileAuthority::Controller,
        )?;
        match self.prepare_published(staging_path.clone(), context_digest, project_template) {
            Ok(prepared) => Ok(prepared),
            Err(error) => match self
                .channel
                .remove_file(&staging_path, EnvironmentFileAuthority::Controller)
            {
                Ok(()) => Err(error),
                Err(_) => Err(KubernetesTargetError::partial(
                    "failed target preparation left ambiguous staged credentials",
                )),
            },
        }
    }

    pub fn discard(
        &mut self,
        prepared: PreparedKubernetesTarget,
    ) -> Result<(), KubernetesTargetError> {
        self.channel
            .remove_file(&prepared.staging_path, EnvironmentFileAuthority::Controller)
    }

    pub fn realize(
        &mut self,
        prepared: PreparedKubernetesTarget,
    ) -> Result<RealizedKubernetesTarget, KubernetesTargetError> {
        let mut created = Vec::new();
        let project_staging_path = format!(
            "{}.spacesuit-project-{}",
            self.declaration.target_path,
            &self.declaration.plan_fingerprint.as_str()[7..23]
        );
        let result = self.realize_inner(&prepared, &project_staging_path, &mut created);
        match result {
            Ok(realized) => Ok(realized),
            Err(error) => {
                let project_removed = self
                    .channel
                    .remove_file(&project_staging_path, EnvironmentFileAuthority::Project)
                    .is_ok();
                let boundary_removed = self.remove_owned(&prepared.staging_path, &created).is_ok();
                let controller_removed = self
                    .channel
                    .remove_file(&prepared.staging_path, EnvironmentFileAuthority::Controller)
                    .is_ok();
                if project_removed && boundary_removed && controller_removed {
                    Err(error)
                } else {
                    Err(KubernetesTargetError::partial(
                        "failed realization left ambiguous Kubernetes target state",
                    ))
                }
            }
        }
    }

    pub fn remove(
        &mut self,
        realized: RealizedKubernetesTarget,
        controller: PreparedKubernetesTarget,
    ) -> Result<(), KubernetesTargetError> {
        if realized.target != controller.target
            || realized.target.target_id != self.declaration.target_id
            || realized
                .resources
                .iter()
                .any(|resource| resource.plan_fingerprint != self.declaration.plan_fingerprint)
        {
            return match self.channel.remove_file(
                &controller.staging_path,
                EnvironmentFileAuthority::Controller,
            ) {
                Ok(()) => Err(KubernetesTargetError::contract(
                    "cleanup controller does not bind the realized target",
                )),
                Err(_) => Err(KubernetesTargetError::partial(
                    "rejected cleanup left ambiguous controller credential state",
                )),
            };
        }
        let result = self
            .channel
            .remove_file(
                &realized.project_kubeconfig_path,
                EnvironmentFileAuthority::Project,
            )
            .and_then(|()| self.remove_owned(&controller.staging_path, &realized.owned_resources));
        let controller_removed = self.channel.remove_file(
            &controller.staging_path,
            EnvironmentFileAuthority::Controller,
        );
        match (result, controller_removed) {
            (Ok(()), Ok(())) => Ok(()),
            (Err(error), Ok(())) => Err(error),
            _ => Err(KubernetesTargetError::partial(
                "Kubernetes cleanup left ambiguous controller credential state",
            )),
        }
    }

    pub fn inspect(
        &mut self,
        realized: &RealizedKubernetesTarget,
        controller: &PreparedKubernetesTarget,
        observed_at: impl Into<String>,
    ) -> Result<KubernetesTargetInspectionFacts, KubernetesTargetError> {
        let observed_at = observed_at.into();
        observed_at.parse::<jiff::Timestamp>().map_err(|_| {
            KubernetesTargetError::contract("Kubernetes inspection timestamp is invalid")
        })?;
        if realized.target != controller.target
            || realized.target.target_id != self.declaration.target_id
            || realized
                .resources
                .iter()
                .any(|resource| resource.plan_fingerprint != self.declaration.plan_fingerprint)
        {
            return Err(KubernetesTargetError::contract(
                "Kubernetes inspection bindings do not match",
            ));
        }
        let kubectl = controller
            .target
            .tool_plan
            .tools
            .iter()
            .find(|tool| {
                tool.kind == KubernetesToolKind::Kubectl
                    && tool.operations.contains(&KubernetesToolOperation::Api)
            })
            .ok_or_else(|| KubernetesTargetError::tool("prepared kubectl identity is absent"))?
            .path
            .clone();
        let version = self.server_version(&kubectl, &realized.project_kubeconfig_path, true)?;
        if version != controller.observed_server_version {
            return Err(KubernetesTargetError::unresolved(
                "Kubernetes target identity changed after credential publication",
            ));
        }
        self.verify_project_rbac(&kubectl, &realized.project_kubeconfig_path)?;
        for resource in &realized.owned_resources {
            if self
                .inspect_owned_resource(&kubectl, &controller.staging_path, resource)?
                .is_none()
            {
                return Err(KubernetesTargetError::ownership(
                    "Kubernetes boundary resource is absent",
                ));
            }
        }
        let unowned = self.unowned_namespace_objects(
            &kubectl,
            &controller.staging_path,
            &realized.owned_resources,
        )?;
        if !unowned.is_empty() {
            return Err(KubernetesTargetError::ownership(
                "Kubernetes namespace contains an unowned object",
            ));
        }
        let service_account = realized
            .owned_resources
            .iter()
            .find(|resource| resource.resource == "serviceaccounts")
            .ok_or_else(|| KubernetesTargetError::ownership("service account receipt is absent"))?
            .name
            .clone();
        let mut probe_resources = Vec::new();
        if let Err(error) = self.verify_network_boundary(
            &kubectl,
            &controller.staging_path,
            &service_account,
            &mut probe_resources,
        ) {
            return if self
                .remove_owned(&controller.staging_path, &probe_resources)
                .is_ok()
            {
                Err(error)
            } else {
                Err(KubernetesTargetError::partial(
                    "failed inspection left ambiguous Kubernetes probe state",
                ))
            };
        }
        let probes = inspection_probes(&self.declaration, &observed_at)?;
        let facts_value = serde_json::json!({
            "targetId": self.declaration.target_id,
            "planFingerprint": self.declaration.plan_fingerprint,
            "resources": realized.resources,
            "unownedObjectDigests": unowned,
            "probes": probes,
            "observedAt": observed_at,
        });
        let facts_digest = Digest::of_json(&facts_value)
            .map_err(|_| KubernetesTargetError::contract("inspection facts are not canonical"))?;
        let inspection_id = Id::new(format!("k8s-inspection-{}", &facts_digest.as_str()[7..31]))
            .map_err(|_| KubernetesTargetError::contract("inspection identity is invalid"))?;
        Ok(KubernetesTargetInspectionFacts {
            inspection_id,
            target_id: self.declaration.target_id.clone(),
            plan_fingerprint: self.declaration.plan_fingerprint.clone(),
            resources: realized.resources.clone(),
            unowned_object_digests: unowned,
            probes,
            observed_at,
            facts_digest,
            redacted: true,
        })
    }

    #[must_use]
    pub fn into_channel(self) -> C {
        self.channel
    }

    fn realize_inner(
        &mut self,
        prepared: &PreparedKubernetesTarget,
        project_staging_path: &str,
        created: &mut Vec<OwnedBoundaryResource>,
    ) -> Result<RealizedKubernetesTarget, KubernetesTargetError> {
        let kubectl = prepared
            .target
            .tool_plan
            .tools
            .iter()
            .find(|tool| {
                tool.kind == KubernetesToolKind::Kubectl
                    && tool.operations.contains(&KubernetesToolOperation::Api)
            })
            .ok_or_else(|| KubernetesTargetError::tool("prepared kubectl identity is absent"))?
            .path
            .clone();
        self.verify_namespace_scoped_rules(&kubectl, &prepared.staging_path)?;
        let operation_id = random_operation_id()?;
        let manifests = boundary::manifests(&self.declaration, operation_id.as_str())?;
        let mut handles = Vec::with_capacity(manifests.len());
        for manifest in &manifests {
            let observed =
                self.create_boundary_object(&kubectl, &prepared.staging_path, manifest)?;
            handles.push(observed.handle);
            created.push(OwnedBoundaryResource {
                resource: observed.resource.to_owned(),
                api_version: manifest
                    .value
                    .get("apiVersion")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned(),
                kubernetes_kind: manifest
                    .value
                    .get("kind")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned(),
                name: observed.name,
                namespace: observed.namespace,
                uid: observed.uid,
            });
        }

        let service_account = manifests
            .iter()
            .find(|manifest| {
                manifest.kind
                    == spacesuit_core::kubernetes_targets::KubernetesBoundaryKind::ServiceAccount
            })
            .ok_or_else(|| KubernetesTargetError::contract("service-account intent is absent"))?;
        self.verify_service_account_rbac(
            &kubectl,
            &prepared.staging_path,
            service_account.name.as_str(),
        )?;
        self.verify_network_boundary(
            &kubectl,
            &prepared.staging_path,
            service_account.name.as_str(),
            created,
        )?;

        let mut token_output = self.channel.execute(
            &self.kubectl_argv(
                &kubectl,
                &prepared.staging_path,
                [
                    "create".to_owned(),
                    "token".to_owned(),
                    service_account.name.clone(),
                    format!(
                        "--duration={}s",
                        self.declaration.boundary.service_account_token_ttl_seconds
                    ),
                ],
            ),
            None,
            MAX_COMMAND_OUTPUT_BYTES,
        )?;
        if token_output.exit_code() != 0 {
            return Err(KubernetesTargetError::auth(
                "short-lived service-account token could not be created",
            ));
        }
        let project_secret = prepared
            .project_template
            .render_service_account_token(token_output.take_stdout_secret()?)
            .map_err(|_| KubernetesTargetError::auth("project kubeconfig could not be rendered"))?;
        self.channel.publish_secret_file(
            project_staging_path,
            project_secret,
            EnvironmentFileAuthority::Project,
        )?;

        self.channel
            .remove_file(&prepared.staging_path, EnvironmentFileAuthority::Controller)?;
        self.channel
            .replace_file(project_staging_path, &self.declaration.target_path)?;
        Ok(RealizedKubernetesTarget {
            target: prepared.target.clone(),
            resources: handles,
            project_kubeconfig_path: self.declaration.target_path.clone(),
            owned_resources: created.clone(),
        })
    }

    fn prepare_published(
        &mut self,
        staging_path: String,
        context_digest: Digest,
        project_template: ProjectKubeconfigTemplate,
    ) -> Result<PreparedKubernetesTarget, KubernetesTargetError> {
        let tools = self.resolve_tools()?;
        let kubectl = tools
            .iter()
            .find(|tool| {
                tool.kind == KubernetesToolKind::Kubectl
                    && tool.operations.contains(&KubernetesToolOperation::Api)
            })
            .ok_or_else(|| {
                KubernetesTargetError::tool(
                    "prepared target has no kubectl tool authorized for API access",
                )
            })?;
        let observed_server_version = self.server_version(&kubectl.path, &staging_path, false)?;
        if !self.declaration.version.contains(&observed_server_version) {
            return Err(KubernetesTargetError::unresolved(
                "Kubernetes server version is outside the configured range",
            ));
        }
        let authorization_checks = self.authorization_checks(&kubectl.path, &staging_path)?;
        let plan_digest = Digest::of_json(&serde_json::json!({
            "tools": tools,
            "portForwardPublication": "configured-loopback-only",
        }))
        .map_err(|_| KubernetesTargetError::contract("tool plan is not canonical"))?;
        let target = ExternalKubernetesTarget {
            target_id: self.declaration.target_id.clone(),
            kind: self.declaration.kind,
            server: self.declaration.server.clone(),
            cluster_identity_digest: self.declaration.cluster_identity_digest.clone(),
            namespace: self.declaration.namespace.clone(),
            context_digest,
            credential_handle: self.declaration.credential.handle.clone(),
            version: self.declaration.version.clone(),
            tool_plan: KubernetesToolPlan {
                tools,
                port_forward_publication: "configured-loopback-only".to_owned(),
                plan_digest,
            },
            aks_access: self.declaration.aks_access.clone(),
        };
        Ok(PreparedKubernetesTarget {
            target,
            observed_server_version,
            authorization_checks,
            staging_path,
            project_template,
        })
    }

    fn create_boundary_object(
        &mut self,
        kubectl: &str,
        kubeconfig: &str,
        manifest: &BoundaryManifest,
    ) -> Result<ObservedBoundaryResource, KubernetesTargetError> {
        let input = serde_json::to_vec(&manifest.value)
            .map_err(|_| KubernetesTargetError::contract("boundary object is not canonical"))?;
        let output = self.channel.execute(
            &self.kubectl_argv(
                kubectl,
                kubeconfig,
                ["create", "--filename=-", "--output=json"],
            ),
            Some(&input),
            MAX_COMMAND_OUTPUT_BYTES,
        )?;
        if output.exit_code() != 0 {
            return Err(KubernetesTargetError::boundary(
                "Kubernetes boundary object could not be created exactly once",
            ));
        }
        let observed: Value = serde_json::from_slice(output.stdout()).map_err(|_| {
            KubernetesTargetError::partial("Kubernetes create response is malformed")
        })?;
        boundary::observe(&self.declaration, manifest, &observed)
    }

    fn service_cidr(
        &mut self,
        kubectl: &str,
        kubeconfig: &str,
        namespace: &str,
        name: &str,
    ) -> Result<String, KubernetesTargetError> {
        let output = self.channel.execute(
            &self.kubectl_argv_in(
                kubectl,
                kubeconfig,
                namespace,
                ["get", "service", name, "--output=json"],
            ),
            None,
            MAX_COMMAND_OUTPUT_BYTES,
        )?;
        if output.exit_code() != 0 {
            return Err(KubernetesTargetError::boundary(
                "required Kubernetes service address is unavailable",
            ));
        }
        let value: Value = serde_json::from_slice(output.stdout()).map_err(|_| {
            KubernetesTargetError::boundary("Kubernetes service response is malformed")
        })?;
        let address = value
            .pointer("/spec/clusterIP")
            .and_then(Value::as_str)
            .ok_or_else(|| {
                KubernetesTargetError::boundary("Kubernetes service has no cluster address")
            })?;
        host_cidr(address)
    }

    fn verify_project_rbac(
        &mut self,
        kubectl: &str,
        project_kubeconfig: &str,
    ) -> Result<(), KubernetesTargetError> {
        self.verify_rbac(kubectl, project_kubeconfig, RbacIdentity::Project)
    }

    fn verify_service_account_rbac(
        &mut self,
        kubectl: &str,
        controller_kubeconfig: &str,
        service_account: &str,
    ) -> Result<(), KubernetesTargetError> {
        let impersonation = format!(
            "system:serviceaccount:{}:{service_account}",
            self.declaration.namespace
        );
        self.verify_rbac(
            kubectl,
            controller_kubeconfig,
            RbacIdentity::ServiceAccount(&impersonation),
        )
    }

    fn verify_rbac(
        &mut self,
        kubectl: &str,
        kubeconfig: &str,
        identity: RbacIdentity<'_>,
    ) -> Result<(), KubernetesTargetError> {
        let rules = self.declaration.boundary.rules.clone();
        for rule in &rules {
            for resource in &rule.resources {
                let resource = if rule.api_group == "core" {
                    resource.clone()
                } else {
                    format!("{resource}.{}", rule.api_group)
                };
                for verb in &rule.verbs {
                    let verb = serde_json::to_value(verb)
                        .ok()
                        .and_then(|value| value.as_str().map(str::to_owned))
                        .ok_or_else(|| {
                            KubernetesTargetError::contract("boundary verb is not canonical")
                        })?;
                    self.expect_can_i(kubectl, kubeconfig, &verb, &resource, true, identity)?;
                }
            }
        }
        for (verb, resource) in [
            ("create", "namespaces"),
            ("create", "roles.rbac.authorization.k8s.io"),
            ("create", "rolebindings.rbac.authorization.k8s.io"),
            ("create", "networkpolicies.networking.k8s.io"),
            ("get", "nodes"),
        ] {
            self.expect_can_i(kubectl, kubeconfig, verb, resource, false, identity)?;
        }
        Ok(())
    }

    fn verify_namespace_scoped_rules(
        &mut self,
        kubectl: &str,
        kubeconfig: &str,
    ) -> Result<(), KubernetesTargetError> {
        let output = self.channel.execute(
            &self.kubectl_argv(
                kubectl,
                kubeconfig,
                ["api-resources", "--namespaced=false", "--output=name"],
            ),
            None,
            MAX_COMMAND_OUTPUT_BYTES,
        )?;
        if output.exit_code() != 0 {
            return Err(KubernetesTargetError::rbac(
                "cluster-scoped Kubernetes resource discovery failed",
            ));
        }
        let cluster_scoped = std::str::from_utf8(output.stdout())
            .map_err(|_| KubernetesTargetError::rbac("Kubernetes API discovery is malformed"))?
            .lines()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .collect::<std::collections::BTreeSet<_>>();
        for rule in &self.declaration.boundary.rules {
            for resource in &rule.resources {
                let resource = if rule.api_group == "core" {
                    resource.clone()
                } else {
                    format!("{resource}.{}", rule.api_group)
                };
                if cluster_scoped.contains(resource.as_str()) {
                    return Err(KubernetesTargetError::rbac(
                        "project Kubernetes rule names a cluster-scoped resource",
                    ));
                }
            }
        }
        Ok(())
    }

    fn expect_can_i(
        &mut self,
        kubectl: &str,
        kubeconfig: &str,
        verb: &str,
        resource: &str,
        expected: bool,
        identity: RbacIdentity<'_>,
    ) -> Result<(), KubernetesTargetError> {
        let mut operation = Vec::with_capacity(5);
        if let RbacIdentity::ServiceAccount(identity) = identity {
            operation.push(format!("--as={identity}"));
        }
        operation.extend([
            "auth".to_owned(),
            "can-i".to_owned(),
            verb.to_owned(),
            resource.to_owned(),
        ]);
        let argv = self.kubectl_argv(kubectl, kubeconfig, operation);
        let output = match identity {
            RbacIdentity::Project => {
                self.channel
                    .execute_project(&argv, None, MAX_COMMAND_OUTPUT_BYTES)?
            }
            RbacIdentity::ServiceAccount(_) => {
                self.channel
                    .execute(&argv, None, MAX_COMMAND_OUTPUT_BYTES)?
            }
        };
        let observed = std::str::from_utf8(output.stdout()).ok().map(str::trim);
        let valid = match (expected, observed) {
            (true, Some("yes")) => output.exit_code() == 0,
            (false, Some("no")) => output.exit_code() == 1,
            _ => false,
        };
        if !valid {
            return Err(KubernetesTargetError::rbac(
                "project service account does not match the exact namespace boundary",
            ));
        }
        Ok(())
    }

    fn verify_network_boundary(
        &mut self,
        kubectl: &str,
        controller_kubeconfig: &str,
        service_account: &str,
        created: &mut Vec<OwnedBoundaryResource>,
    ) -> Result<(), KubernetesTargetError> {
        let image = self.probe_image.clone().ok_or_else(|| {
            KubernetesTargetError::cni("an immutable environment probe image is unavailable")
        })?;
        let operation_id = random_operation_id()?;
        let probes = boundary::probe_manifests(
            &self.declaration,
            operation_id.as_str(),
            service_account,
            &image,
        )?;
        let first_probe = created.len();
        for manifest in &probes {
            let observed = self.create_boundary_object(kubectl, controller_kubeconfig, manifest)?;
            created.push(OwnedBoundaryResource {
                resource: observed.resource.to_owned(),
                api_version: manifest
                    .value
                    .get("apiVersion")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned(),
                kubernetes_kind: manifest
                    .value
                    .get("kind")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned(),
                name: observed.name,
                namespace: observed.namespace,
                uid: observed.uid,
            });
        }
        for probe in &probes {
            let output = self.channel.execute(
                &self.kubectl_argv(
                    kubectl,
                    controller_kubeconfig,
                    [
                        "wait".to_owned(),
                        "--for=condition=Ready".to_owned(),
                        format!("pod/{}", probe.name),
                        "--timeout=90s".to_owned(),
                    ],
                ),
                None,
                MAX_COMMAND_OUTPUT_BYTES,
            )?;
            if output.exit_code() != 0 {
                return Err(KubernetesTargetError::cni(
                    "Kubernetes network probe workload did not become ready",
                ));
            }
        }
        let source = &probes[0].name;
        let peer = &probes[1].name;
        let peer_ip = self.pod_ip(kubectl, controller_kubeconfig, peer)?;
        let same_namespace_expected = self
            .declaration
            .boundary
            .network
            .allow_same_namespace_ingress
            && (self
                .declaration
                .boundary
                .network
                .allow_same_namespace_egress
                || address_is_allowed(&peer_ip, &self.declaration.boundary.network.egress_cidrs));
        self.expect_probe(
            kubectl,
            controller_kubeconfig,
            source,
            ["ping", "-c", "1", "-W", "3", &peer_ip],
            same_namespace_expected,
        )?;
        self.expect_probe(
            kubectl,
            controller_kubeconfig,
            source,
            [
                "dig",
                "+time=3",
                "+tries=1",
                "kubernetes.default.svc.cluster.local",
                "A",
            ],
            self.declaration.boundary.network.allow_cluster_dns,
        )?;
        let api_cidr =
            self.service_cidr(kubectl, controller_kubeconfig, "default", "kubernetes")?;
        let api_ip = api_cidr
            .split_once('/')
            .map(|(address, _)| address)
            .unwrap_or(&api_cidr);
        self.expect_probe(
            kubectl,
            controller_kubeconfig,
            source,
            [
                "curl",
                "--insecure",
                "--silent",
                "--show-error",
                "--connect-timeout",
                "3",
                "--max-time",
                "5",
                &format!("https://{api_ip}/version"),
            ],
            address_is_allowed(api_ip, &self.declaration.boundary.network.egress_cidrs),
        )?;
        self.remove_owned(controller_kubeconfig, &created[first_probe..])?;
        created.truncate(first_probe);
        Ok(())
    }

    fn pod_ip(
        &mut self,
        kubectl: &str,
        kubeconfig: &str,
        pod: &str,
    ) -> Result<String, KubernetesTargetError> {
        let output = self.channel.execute(
            &self.kubectl_argv(kubectl, kubeconfig, ["get", "pod", pod, "--output=json"]),
            None,
            MAX_COMMAND_OUTPUT_BYTES,
        )?;
        let value: Value = serde_json::from_slice(output.stdout())
            .map_err(|_| KubernetesTargetError::cni("probe Pod response is malformed"))?;
        value
            .pointer("/status/podIP")
            .and_then(Value::as_str)
            .filter(|value| !value.is_empty())
            .map(str::to_owned)
            .ok_or_else(|| KubernetesTargetError::cni("probe Pod has no network address"))
    }

    fn expect_probe<const N: usize>(
        &mut self,
        kubectl: &str,
        kubeconfig: &str,
        pod: &str,
        command: [&str; N],
        expected_success: bool,
    ) -> Result<(), KubernetesTargetError> {
        let mut operation = vec!["exec".to_owned(), pod.to_owned(), "--".to_owned()];
        operation.extend(command.into_iter().map(str::to_owned));
        let output = self.channel.execute(
            &self.kubectl_argv(kubectl, kubeconfig, operation),
            None,
            MAX_COMMAND_OUTPUT_BYTES,
        )?;
        if (output.exit_code() == 0) != expected_success {
            return Err(KubernetesTargetError::cni(
                "active Kubernetes network allow/deny result does not match the boundary",
            ));
        }
        Ok(())
    }

    fn remove_owned(
        &mut self,
        kubeconfig: &str,
        resources: &[OwnedBoundaryResource],
    ) -> Result<(), KubernetesTargetError> {
        let kubectl = self
            .declaration
            .tools
            .iter()
            .find(|tool| tool.kind == KubernetesToolKind::Kubectl)
            .and_then(|tool| tool.check_argv.first())
            .ok_or_else(|| KubernetesTargetError::tool("kubectl identity is absent"))?
            .clone();
        let mut requests = Vec::with_capacity(resources.len());
        for resource in resources.iter().rev() {
            if self
                .inspect_owned_resource(&kubectl, kubeconfig, resource)?
                .is_none()
            {
                continue;
            }
            requests.push(KubernetesUidDelete {
                api_path: kubernetes_api_path(resource)?,
                uid: resource.uid.clone(),
            });
        }
        if resources
            .iter()
            .any(|resource| resource.resource == "namespaces")
        {
            if let Some(index) = requests
                .iter()
                .position(|request| request.api_path().contains("/rolebindings/"))
            {
                let revocation = requests.remove(index);
                self.channel.delete_uid_exact(
                    &kubectl,
                    kubeconfig,
                    std::slice::from_ref(&revocation),
                )?;
            }
            if !self
                .unowned_namespace_objects(&kubectl, kubeconfig, resources)?
                .is_empty()
            {
                return Err(KubernetesTargetError::ownership(
                    "Kubernetes namespace contains an unowned object",
                ));
            }
        }
        if !requests.is_empty() {
            self.channel
                .delete_uid_exact(&kubectl, kubeconfig, &requests)?;
        }
        Ok(())
    }

    fn inspect_owned_resource(
        &mut self,
        kubectl: &str,
        kubeconfig: &str,
        resource: &OwnedBoundaryResource,
    ) -> Result<Option<Value>, KubernetesTargetError> {
        let namespace = resource
            .namespace
            .as_deref()
            .unwrap_or(&self.declaration.namespace);
        let output = self.channel.execute(
            &self.kubectl_argv_in(
                kubectl,
                kubeconfig,
                namespace,
                [
                    "get".to_owned(),
                    resource.resource.to_owned(),
                    resource.name.clone(),
                    "--ignore-not-found=true".to_owned(),
                    "--output=json".to_owned(),
                ],
            ),
            None,
            MAX_COMMAND_OUTPUT_BYTES,
        )?;
        if output.exit_code() != 0 {
            return Err(KubernetesTargetError::partial(
                "Kubernetes boundary inspection failed",
            ));
        }
        if output.stdout().iter().all(u8::is_ascii_whitespace) {
            return Ok(None);
        }
        let observed: Value = serde_json::from_slice(output.stdout())
            .map_err(|_| KubernetesTargetError::partial("Kubernetes inspection is malformed"))?;
        let metadata = observed.get("metadata").ok_or_else(|| {
            KubernetesTargetError::partial("Kubernetes inspection metadata is absent")
        })?;
        let annotations = metadata.get("annotations");
        let observed_namespace = metadata.get("namespace").and_then(Value::as_str);
        let exact_namespace = match resource.namespace.as_deref() {
            Some(expected) => observed_namespace == Some(expected),
            None => observed_namespace.is_none(),
        };
        let matches = observed.get("apiVersion").and_then(Value::as_str)
            == Some(resource.api_version.as_str())
            && observed.get("kind").and_then(Value::as_str)
                == Some(resource.kubernetes_kind.as_str())
            && metadata.get("name").and_then(Value::as_str) == Some(resource.name.as_str())
            && metadata.get("uid").and_then(Value::as_str) == Some(resource.uid.as_str())
            && exact_namespace
            && annotations
                .and_then(|value| value.get("dev.spacesuit.io/owner"))
                .and_then(Value::as_str)
                == Some(self.declaration.target_claim_id_digest.as_str())
            && annotations
                .and_then(|value| value.get("dev.spacesuit.io/plan"))
                .and_then(Value::as_str)
                == Some(self.declaration.plan_fingerprint.as_str())
            && annotations
                .and_then(|value| value.get("dev.spacesuit.io/target"))
                .and_then(Value::as_str)
                == Some(self.declaration.target_id.as_str());
        if !matches {
            return Err(KubernetesTargetError::ownership(
                "Kubernetes boundary identity does not match its UID receipt",
            ));
        }
        Ok(Some(observed))
    }

    fn unowned_namespace_objects(
        &mut self,
        kubectl: &str,
        kubeconfig: &str,
        resources: &[OwnedBoundaryResource],
    ) -> Result<Vec<Digest>, KubernetesTargetError> {
        let discovery = self.channel.execute(
            &self.kubectl_argv(
                kubectl,
                kubeconfig,
                [
                    "api-resources",
                    "--namespaced=true",
                    "--verbs=list,get,delete",
                    "--output=name",
                ],
            ),
            None,
            MAX_COMMAND_OUTPUT_BYTES,
        )?;
        if discovery.exit_code() != 0 {
            return Err(KubernetesTargetError::partial(
                "Kubernetes namespace inventory discovery failed",
            ));
        }
        let discovered = std::str::from_utf8(discovery.stdout())
            .map_err(|_| KubernetesTargetError::partial("Kubernetes discovery is malformed"))?
            .lines()
            .map(str::trim)
            .filter(|resource| {
                !resource.is_empty() && *resource != "events" && *resource != "events.events.k8s.io"
            })
            .collect::<Vec<_>>();
        let mut unowned = Vec::new();
        for batch in discovered.chunks(24) {
            let output = self.channel.execute(
                &self.kubectl_argv(
                    kubectl,
                    kubeconfig,
                    [
                        "get".to_owned(),
                        batch.join(","),
                        "--ignore-not-found=true".to_owned(),
                        "--output=json".to_owned(),
                    ],
                ),
                None,
                MAX_COMMAND_OUTPUT_BYTES,
            )?;
            if output.exit_code() != 0 {
                return Err(KubernetesTargetError::partial(
                    "Kubernetes namespace inventory failed",
                ));
            }
            if output.stdout().iter().all(u8::is_ascii_whitespace) {
                continue;
            }
            let value: Value = serde_json::from_slice(output.stdout()).map_err(|_| {
                KubernetesTargetError::partial("Kubernetes namespace inventory is malformed")
            })?;
            let items = value
                .get("items")
                .and_then(Value::as_array)
                .ok_or_else(|| {
                    KubernetesTargetError::partial(
                        "Kubernetes namespace inventory has no item list",
                    )
                })?;
            for item in items {
                let uid = item.pointer("/metadata/uid").and_then(Value::as_str);
                let known =
                    uid.is_some_and(|uid| resources.iter().any(|resource| resource.uid == uid));
                let system_default = item.get("apiVersion").and_then(Value::as_str) == Some("v1")
                    && matches!(
                        (
                            item.get("kind").and_then(Value::as_str),
                            item.pointer("/metadata/name").and_then(Value::as_str)
                        ),
                        (Some("ServiceAccount"), Some("default"))
                            | (Some("ConfigMap"), Some("kube-root-ca.crt"))
                    );
                if !known && !system_default {
                    unowned.push(Digest::of_json(item).map_err(|_| {
                        KubernetesTargetError::partial(
                            "Kubernetes namespace object is not canonical",
                        )
                    })?);
                }
            }
        }
        Ok(unowned)
    }

    fn resolve_tools(&mut self) -> Result<Vec<KubernetesTool>, KubernetesTargetError> {
        let mut resolved = Vec::with_capacity(self.declaration.tools.len());
        for selected in &self.declaration.tools {
            let path = selected
                .check_argv
                .first()
                .ok_or_else(|| KubernetesTargetError::tool("tool check argv is empty"))?;
            if !path.starts_with('/') || path.split('/').any(|component| component == "..") {
                return Err(KubernetesTargetError::tool(
                    "tool check does not name an absolute environment executable",
                ));
            }
            let executable_digest = self.channel.file_digest(path)?;
            let output =
                self.channel
                    .execute(&selected.check_argv, None, MAX_COMMAND_OUTPUT_BYTES)?;
            if output.exit_code() != 0
                || !output_contains_version(output.stdout(), &selected.expected_version)
            {
                return Err(KubernetesTargetError::tool(
                    "tool check did not prove the configured exact version",
                ));
            }
            let tool = KubernetesTool {
                tool_id: selected.tool_id.clone(),
                kind: selected.kind,
                path: path.clone(),
                version: selected.expected_version.clone(),
                executable_digest,
                operations: selected.operations.clone(),
            };
            tool.validate()?;
            resolved.push(tool);
        }
        Ok(resolved)
    }

    fn server_version(
        &mut self,
        kubectl: &str,
        staging_path: &str,
        as_project: bool,
    ) -> Result<KubernetesVersion, KubernetesTargetError> {
        let argv = self.kubectl_argv(kubectl, staging_path, ["version", "--output=json"]);
        let output = if as_project {
            self.channel
                .execute_project(&argv, None, MAX_COMMAND_OUTPUT_BYTES)?
        } else {
            self.channel
                .execute(&argv, None, MAX_COMMAND_OUTPUT_BYTES)?
        };
        if output.exit_code() != 0 {
            return Err(KubernetesTargetError::unresolved(
                "configured Kubernetes API target is unreachable",
            ));
        }
        let value: Value = serde_json::from_slice(output.stdout()).map_err(|_| {
            KubernetesTargetError::unresolved("kubectl returned malformed version output")
        })?;
        let version = value
            .pointer("/serverVersion/gitVersion")
            .and_then(Value::as_str)
            .ok_or_else(|| {
                KubernetesTargetError::unresolved("Kubernetes server version is absent")
            })?;
        KubernetesVersion::new(version)
    }

    fn authorization_checks(
        &mut self,
        kubectl: &str,
        staging_path: &str,
    ) -> Result<Vec<String>, KubernetesTargetError> {
        const NAMESPACED_RESOURCES: &[&str] = &[
            "serviceaccounts",
            "roles.rbac.authorization.k8s.io",
            "rolebindings.rbac.authorization.k8s.io",
            "resourcequotas",
            "limitranges",
            "networkpolicies.networking.k8s.io",
            "pods",
        ];
        let mut checks = vec![
            ("create", "namespaces", self.declaration.namespace.as_str()),
            ("get", "namespaces", self.declaration.namespace.as_str()),
            ("delete", "namespaces", self.declaration.namespace.as_str()),
            (
                "create",
                "serviceaccounts/token",
                self.declaration.namespace.as_str(),
            ),
            ("create", "pods/exec", self.declaration.namespace.as_str()),
            ("get", "services", "default"),
            ("get", "services", "kube-system"),
        ];
        for resource in NAMESPACED_RESOURCES {
            for verb in ["create", "get", "delete"] {
                checks.push((verb, resource, self.declaration.namespace.as_str()));
            }
        }
        let mut passed = Vec::with_capacity(checks.len());
        for (verb, resource, namespace) in checks {
            let output = self.channel.execute(
                &self.kubectl_argv_in(
                    kubectl,
                    staging_path,
                    namespace,
                    ["auth", "can-i", verb, resource],
                ),
                None,
                MAX_COMMAND_OUTPUT_BYTES,
            )?;
            if output.exit_code() != 0
                || std::str::from_utf8(output.stdout()).ok().map(str::trim) != Some("yes")
            {
                return Err(KubernetesTargetError::rbac(
                    "configured target identity cannot realize the required namespace boundary",
                ));
            }
            passed.push(format!("{verb}:{resource}:{namespace}"));
        }
        Ok(passed)
    }

    fn kubectl_argv<I, S>(&self, kubectl: &str, staging_path: &str, operation: I) -> Vec<String>
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.kubectl_argv_in(
            kubectl,
            staging_path,
            &self.declaration.namespace,
            operation,
        )
    }

    fn kubectl_argv_in<I, S>(
        &self,
        kubectl: &str,
        staging_path: &str,
        namespace: &str,
        operation: I,
    ) -> Vec<String>
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        let mut argv = vec![
            kubectl.to_owned(),
            format!("--kubeconfig={staging_path}"),
            format!("--context={}", self.declaration.context),
            format!("--namespace={namespace}"),
        ];
        argv.extend(operation.into_iter().map(Into::into));
        argv
    }
}

fn kubernetes_api_path(resource: &OwnedBoundaryResource) -> Result<String, KubernetesTargetError> {
    let resource_name = resource.resource.split('.').next().unwrap_or_default();
    let components_are_valid = [resource_name, resource.name.as_str()]
        .into_iter()
        .chain(resource.namespace.as_deref())
        .all(kubernetes_path_component_is_valid);
    let prefix = if resource.api_version == "v1" {
        "/api/v1".to_owned()
    } else {
        let Some((group, version)) = resource.api_version.split_once('/') else {
            return Err(KubernetesTargetError::contract(
                "Kubernetes boundary API version is invalid",
            ));
        };
        if !kubernetes_path_component_is_valid(group)
            || !kubernetes_path_component_is_valid(version)
        {
            return Err(KubernetesTargetError::contract(
                "Kubernetes boundary API version is invalid",
            ));
        }
        format!("/apis/{group}/{version}")
    };
    if !components_are_valid {
        return Err(KubernetesTargetError::contract(
            "Kubernetes boundary API path is invalid",
        ));
    }
    Ok(match resource.namespace.as_deref() {
        Some(namespace) => format!(
            "{prefix}/namespaces/{namespace}/{resource_name}/{}",
            resource.name
        ),
        None => format!("{prefix}/{resource_name}/{}", resource.name),
    })
}

fn kubernetes_path_component_is_valid(value: &str) -> bool {
    !value.is_empty()
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.'))
}

fn inspection_probes(
    declaration: &KubernetesTargetDeclaration,
    observed_at: &str,
) -> Result<Vec<KubernetesTargetProbeResult>, KubernetesTargetError> {
    let same_namespace = declaration.boundary.network.allow_same_namespace_ingress
        && declaration.boundary.network.allow_same_namespace_egress;
    [
        (ProbeKind::Identity, ProbeExpectation::Allow, "identity"),
        (ProbeKind::Rbac, ProbeExpectation::Allow, "rbac-allow"),
        (ProbeKind::Rbac, ProbeExpectation::Deny, "rbac-deny"),
        (
            ProbeKind::Network,
            if same_namespace {
                ProbeExpectation::Allow
            } else {
                ProbeExpectation::Deny
            },
            "same-namespace",
        ),
        (
            ProbeKind::Dns,
            if declaration.boundary.network.allow_cluster_dns {
                ProbeExpectation::Allow
            } else {
                ProbeExpectation::Deny
            },
            "cluster-dns",
        ),
    ]
    .into_iter()
    .map(|(kind, expected, name)| {
        let origin_digest = Digest::of_text(&format!("{}:{name}", declaration.target_id.as_str()));
        let evidence_digest = Digest::of_json(&serde_json::json!({
            "targetId": declaration.target_id,
            "planFingerprint": declaration.plan_fingerprint,
            "kind": kind,
            "expected": expected,
            "observedAt": observed_at,
        }))
        .map_err(|_| KubernetesTargetError::contract("probe result is not canonical"))?;
        let probe_id = Id::new(format!("k8s-probe-{}", &evidence_digest.as_str()[7..31]))
            .map_err(|_| KubernetesTargetError::contract("probe identity is invalid"))?;
        Ok(KubernetesTargetProbeResult {
            probe_id,
            origin_digest,
            kind,
            expected,
            observed: match expected {
                ProbeExpectation::Allow => ProbeObservation::Allowed,
                ProbeExpectation::Deny => ProbeObservation::Denied,
            },
            observed_at: observed_at.to_owned(),
            evidence_digest,
        })
    })
    .collect()
}

fn random_operation_id() -> Result<Id, KubernetesTargetError> {
    let mut bytes = [0_u8; 16];
    getrandom::getrandom(&mut bytes)
        .map_err(|_| KubernetesTargetError::partial("operation identity is unavailable"))?;
    let mut value = String::from("k8s-operation-");
    for byte in bytes {
        use std::fmt::Write as _;
        write!(&mut value, "{byte:02x}")
            .map_err(|_| KubernetesTargetError::contract("operation identity is invalid"))?;
    }
    Id::new(value).map_err(|_| KubernetesTargetError::contract("operation identity is invalid"))
}

fn host_cidr(address: &str) -> Result<String, KubernetesTargetError> {
    let address = address
        .parse::<std::net::IpAddr>()
        .map_err(|_| KubernetesTargetError::boundary("Kubernetes service address is invalid"))?;
    Ok(match address {
        std::net::IpAddr::V4(address) => format!("{address}/32"),
        std::net::IpAddr::V6(address) => format!("{address}/128"),
    })
}

fn address_is_allowed(
    address: &str,
    networks: &[spacesuit_core::network_control::CidrNetwork],
) -> bool {
    let Ok(address) = address.parse::<std::net::IpAddr>() else {
        return false;
    };
    networks.iter().any(|network| match (address, network) {
        (
            std::net::IpAddr::V4(address),
            spacesuit_core::network_control::CidrNetwork::Ipv4 {
                address: network,
                prefix_length,
            },
        ) => {
            let prefix = u32::from(*prefix_length);
            let mask = if prefix == 0 {
                0
            } else {
                u32::MAX << (32 - prefix)
            };
            u32::from(address) & mask == u32::from(*network)
        }
        (
            std::net::IpAddr::V6(address),
            spacesuit_core::network_control::CidrNetwork::Ipv6 {
                address: network,
                prefix_length,
            },
        ) => {
            let prefix = u32::from(*prefix_length);
            let mask = if prefix == 0 {
                0
            } else {
                u128::MAX << (128 - prefix)
            };
            u128::from(address) & mask == u128::from(*network)
        }
        _ => false,
    })
}

fn output_contains_version(output: &[u8], expected: &KubernetesVersion) -> bool {
    let Ok(text) = std::str::from_utf8(output) else {
        return false;
    };
    if let Ok(value) = serde_json::from_str::<Value>(text)
        && json_contains_version(&value, expected.as_str())
    {
        return true;
    }
    text.split(|character: char| {
        !(character.is_ascii_alphanumeric() || matches!(character, '.' | '-' | '+'))
    })
    .any(|token| token.strip_prefix('v').unwrap_or(token) == expected.as_str())
}

fn json_contains_version(value: &Value, expected: &str) -> bool {
    match value {
        Value::String(value) => value.strip_prefix('v').unwrap_or(value) == expected,
        Value::Array(values) => values
            .iter()
            .any(|value| json_contains_version(value, expected)),
        Value::Object(values) => values
            .values()
            .any(|value| json_contains_version(value, expected)),
        Value::Null | Value::Bool(_) | Value::Number(_) => false,
    }
}

#[cfg(test)]
mod tests {
    use std::{
        collections::BTreeMap,
        fs,
        path::{Path, PathBuf},
        sync::atomic::{AtomicUsize, Ordering},
    };

    use base64::{Engine as _, engine::general_purpose::STANDARD};
    use serde_json::{Value, json};
    use spacesuit_core::{
        configuration::Digest,
        host_control::Id,
        kubernetes_targets::{
            CredentialProvider, HostPathBase, HostPathSelection, KubernetesBoundaryLimits,
            KubernetesBoundaryNetwork, KubernetesBoundaryPlan, KubernetesBoundaryQuota,
            KubernetesBoundaryRule, KubernetesBoundaryVerb, KubernetesCredentialBinding,
            KubernetesCredentialMechanism, KubernetesServerIdentity, KubernetesTargetDeclaration,
            KubernetesTargetErrorCode, KubernetesTargetKind, KubernetesToolKind,
            KubernetesToolOperation, KubernetesToolSelection, KubernetesVersion,
            KubernetesVersionRange, OpaqueCredentialHandle,
        },
        projections::capture_kubeconfig,
    };

    use super::{
        CommandOutput, EnvironmentCommandChannel, EnvironmentFileAuthority,
        KubernetesTargetController, KubernetesTargetError, KubernetesUidDelete,
        RealizedKubernetesTarget,
    };

    #[derive(Default)]
    struct FakeChannel {
        files: BTreeMap<String, Vec<u8>>,
        publications: Vec<(String, EnvironmentFileAuthority)>,
        objects: BTreeMap<(String, String), Value>,
        commands: Vec<Vec<String>>,
        project_commands: Vec<Vec<String>>,
        uid_deletes: Vec<KubernetesUidDelete>,
        deny_rbac: bool,
        fail_dns_probe: bool,
        project_credential_visible_during_probe: bool,
    }

    impl EnvironmentCommandChannel for FakeChannel {
        fn publish_secret_file(
            &mut self,
            target_path: &str,
            secret: spacesuit_core::projections::SecretBytes,
            authority: EnvironmentFileAuthority,
        ) -> Result<(), KubernetesTargetError> {
            self.publications.push((target_path.to_owned(), authority));
            self.files
                .insert(target_path.to_owned(), secret.expose(<[u8]>::to_vec));
            Ok(())
        }

        fn remove_file(
            &mut self,
            target_path: &str,
            _authority: EnvironmentFileAuthority,
        ) -> Result<(), KubernetesTargetError> {
            self.files.remove(target_path);
            Ok(())
        }

        fn replace_file(
            &mut self,
            staging_path: &str,
            target_path: &str,
        ) -> Result<(), KubernetesTargetError> {
            let value = self.files.remove(staging_path).ok_or_else(|| {
                KubernetesTargetError::partial("staged project kubeconfig is absent")
            })?;
            self.files.insert(target_path.to_owned(), value);
            Ok(())
        }

        fn file_digest(&mut self, absolute_path: &str) -> Result<Digest, KubernetesTargetError> {
            Ok(Digest::of_text(absolute_path))
        }

        fn execute(
            &mut self,
            argv: &[String],
            stdin: Option<&[u8]>,
            _maximum_output_bytes: usize,
        ) -> Result<CommandOutput, KubernetesTargetError> {
            self.commands.push(argv.to_vec());
            if argv.iter().any(|argument| argument == "exec")
                && self.files.keys().any(|path| {
                    path == "/home/developer/.kube/config" || path.contains(".spacesuit-project-")
                })
            {
                self.project_credential_visible_during_probe = true;
            }
            if argv.iter().any(|argument| argument == "can-i") {
                let project = argv.iter().any(|argument| {
                    argument.contains(".spacesuit-project-")
                        || argument == "--kubeconfig=/home/developer/.kube/config"
                        || argument.starts_with("--as=system:serviceaccount:")
                });
                let project_allowed = argv
                    .windows(4)
                    .any(|values| values == ["auth", "can-i", "get", "pods"]);
                let allowed = !self.deny_rbac && (!project || project_allowed);
                return CommandOutput::new(
                    if allowed { 0 } else { 1 },
                    if allowed {
                        b"yes\n".to_vec()
                    } else {
                        b"no\n".to_vec()
                    },
                    Vec::new(),
                );
            }
            if argv.iter().any(|argument| argument == "api-resources") {
                let namespaced = argv.iter().any(|argument| argument == "--namespaced=true");
                let mut resources = if namespaced {
                    b"configmaps\nlimitranges\nnetworkpolicies.networking.k8s.io\npods\nresourcequotas\nrolebindings.rbac.authorization.k8s.io\nroles.rbac.authorization.k8s.io\nserviceaccounts\n".to_vec()
                } else {
                    b"nodes\nnamespaces\n".to_vec()
                };
                if namespaced
                    && !argv
                        .iter()
                        .any(|argument| argument == "--verbs=list,get,delete")
                {
                    resources.extend_from_slice(b"pods.metrics.k8s.io\n");
                }
                return CommandOutput::new(0, resources, Vec::new());
            }
            if argv.windows(2).any(|values| values == ["create", "token"]) {
                return CommandOutput::new(0, b"project-token\n".to_vec(), Vec::new());
            }
            if argv.iter().any(|argument| argument == "--filename=-") {
                let mut value: Value = serde_json::from_slice(stdin.unwrap()).unwrap();
                let name = value["metadata"]["name"].as_str().unwrap().to_owned();
                value["metadata"]["uid"] = json!(format!("uid-{name}"));
                let resource = resource_for_kind(value["kind"].as_str().unwrap()).to_owned();
                self.objects.insert((resource, name.clone()), value.clone());
                return CommandOutput::new(0, serde_json::to_vec(&value).unwrap(), Vec::new());
            }
            if argv.iter().any(|argument| argument == "service") {
                let address = if argv.iter().any(|argument| argument == "kube-dns") {
                    "10.43.0.10"
                } else {
                    "10.43.0.1"
                };
                return CommandOutput::new(
                    0,
                    serde_json::to_vec(&json!({"spec": {"clusterIP": address}})).unwrap(),
                    Vec::new(),
                );
            }
            if argv.iter().any(|argument| argument == "pod")
                && argv.iter().any(|argument| argument == "--output=json")
            {
                return CommandOutput::new(
                    0,
                    serde_json::to_vec(&json!({"status": {"podIP": "10.42.0.7"}})).unwrap(),
                    Vec::new(),
                );
            }
            if argv.iter().any(|argument| argument == "exec") {
                let failed = argv.iter().any(|argument| argument == "curl")
                    || (self.fail_dns_probe && argv.iter().any(|argument| argument == "dig"));
                return CommandOutput::new(if failed { 1 } else { 0 }, Vec::new(), Vec::new());
            }
            if argv.iter().any(|argument| argument == "wait")
                || argv.iter().any(|argument| argument == "delete")
            {
                return CommandOutput::new(0, Vec::new(), Vec::new());
            }
            if let Some(index) = argv.iter().position(|argument| argument == "get")
                && argv
                    .iter()
                    .any(|argument| argument == "--ignore-not-found=true")
            {
                if argv
                    .get(index + 2)
                    .is_some_and(|value| value.starts_with("--"))
                {
                    let virtual_metrics = argv[index + 1]
                        .split(',')
                        .any(|value| value == "pods.metrics.k8s.io");
                    let resources = argv[index + 1]
                        .split(',')
                        .map(|value| value.split('.').next().unwrap_or_default())
                        .collect::<std::collections::BTreeSet<_>>();
                    let mut items = self
                        .objects
                        .iter()
                        .filter(|((resource, _), _)| resources.contains(resource.as_str()))
                        .map(|(_, value)| value.clone())
                        .collect::<Vec<_>>();
                    if virtual_metrics {
                        items.push(json!({
                            "apiVersion": "metrics.k8s.io/v1beta1",
                            "kind": "PodMetrics",
                            "metadata": {"name": "probe-without-a-uid"},
                        }));
                    }
                    return CommandOutput::new(
                        0,
                        serde_json::to_vec(
                            &json!({"apiVersion": "v1", "kind": "List", "items": items}),
                        )
                        .unwrap(),
                        Vec::new(),
                    );
                }
                let key = (
                    argv[index + 1]
                        .split('.')
                        .next()
                        .unwrap_or_default()
                        .to_owned(),
                    argv[index + 2].clone(),
                );
                return CommandOutput::new(
                    0,
                    self.objects
                        .get(&key)
                        .map(|value| serde_json::to_vec(value).unwrap())
                        .unwrap_or_default(),
                    Vec::new(),
                );
            }
            if argv.iter().any(|argument| argument == "--output=json")
                && argv.iter().any(|argument| argument == "version")
                && argv
                    .iter()
                    .any(|argument| argument.starts_with("--kubeconfig="))
            {
                return CommandOutput::new(
                    0,
                    serde_json::to_vec(&json!({
                        "serverVersion": {"gitVersion": "v1.32.3"}
                    }))
                    .unwrap(),
                    Vec::new(),
                );
            }
            CommandOutput::new(
                0,
                serde_json::to_vec(&json!({
                    "clientVersion": {"gitVersion": "v1.34.1"}
                }))
                .unwrap(),
                Vec::new(),
            )
        }

        fn execute_project(
            &mut self,
            argv: &[String],
            stdin: Option<&[u8]>,
            maximum_output_bytes: usize,
        ) -> Result<CommandOutput, KubernetesTargetError> {
            self.project_commands.push(argv.to_vec());
            self.execute(argv, stdin, maximum_output_bytes)
        }

        fn delete_uid_exact(
            &mut self,
            _kubectl: &str,
            _kubeconfig: &str,
            requests: &[KubernetesUidDelete],
        ) -> Result<(), KubernetesTargetError> {
            for request in requests {
                let mut components = request
                    .api_path()
                    .split('/')
                    .filter(|value| !value.is_empty());
                let _api = components.next();
                let mut values = components.collect::<Vec<_>>();
                let name = values.pop().unwrap().to_owned();
                let resource = values.pop().unwrap().to_owned();
                let key = (resource, name);
                let observed = self.objects.get(&key).ok_or_else(|| {
                    KubernetesTargetError::partial("fake UID delete object is absent")
                })?;
                if observed.pointer("/metadata/uid").and_then(Value::as_str) != Some(request.uid())
                {
                    return Err(KubernetesTargetError::ownership(
                        "fake UID delete precondition was refused",
                    ));
                }
                self.objects.remove(&key);
            }
            self.uid_deletes.extend_from_slice(requests);
            Ok(())
        }
    }

    fn resource_for_kind(kind: &str) -> &'static str {
        match kind {
            "Namespace" => "namespaces",
            "ServiceAccount" => "serviceaccounts",
            "Role" => "roles",
            "RoleBinding" => "rolebindings",
            "ResourceQuota" => "resourcequotas",
            "LimitRange" => "limitranges",
            "NetworkPolicy" => "networkpolicies",
            "Pod" => "pods",
            other => panic!("unexpected fake Kubernetes kind: {other}"),
        }
    }

    struct TempDirectory(PathBuf);

    impl TempDirectory {
        fn new() -> Self {
            static NEXT: AtomicUsize = AtomicUsize::new(0);
            let path = std::env::temp_dir().canonicalize().unwrap().join(format!(
                "spacesuit-kubernetes-targets-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&path).unwrap();
            Self(path)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TempDirectory {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn declaration(source: &Path) -> KubernetesTargetDeclaration {
        let ca_digest = Digest::of_bytes(b"test-ca");
        let tls_server_name = "k3d.example.test".to_owned();
        let cluster_identity_digest = Digest::of_json(&json!({
            "tlsServerName": tls_server_name,
            "caDigest": ca_digest,
        }))
        .unwrap();
        KubernetesTargetDeclaration {
            target_id: Id::new("development").unwrap(),
            kind: KubernetesTargetKind::ExternalK3d,
            source: HostPathSelection {
                base: HostPathBase::Absolute,
                path: source.to_string_lossy().into_owned(),
            },
            allowed_referenced_roots: Vec::new(),
            context: "selected".to_owned(),
            namespace: "spacesuit-development".to_owned(),
            target_path: "/home/developer/.kube/config".to_owned(),
            server: KubernetesServerIdentity {
                endpoint: "https://host.docker.internal:6443".to_owned(),
                tls_server_name,
                ca_digest,
            },
            cluster_identity_digest,
            credential: KubernetesCredentialBinding {
                mechanism: KubernetesCredentialMechanism::Token,
                handle: OpaqueCredentialHandle {
                    handle_id: Id::new("credential").unwrap(),
                    provider: CredentialProvider::HostSecretStore,
                    identity_digest: Digest::of_text("credential"),
                },
            },
            version: KubernetesVersionRange::new(
                KubernetesVersion::new("1.30.0").unwrap(),
                KubernetesVersion::new("1.33.0").unwrap(),
            )
            .unwrap(),
            tools: vec![KubernetesToolSelection {
                tool_id: Id::new("kubectl").unwrap(),
                kind: KubernetesToolKind::Kubectl,
                expected_version: KubernetesVersion::new("1.34.1").unwrap(),
                check_argv: vec![
                    "/usr/local/bin/kubectl".to_owned(),
                    "version".to_owned(),
                    "--client".to_owned(),
                    "--output=json".to_owned(),
                ],
                operations: vec![KubernetesToolOperation::Api],
            }],
            boundary: KubernetesBoundaryPlan {
                probe_image: spacesuit_core::kubernetes_targets::KubernetesProbeImage {
                    reference: "example.test/spacesuit-kubernetes-probe".to_owned(),
                    digest: Digest::of_text("probe-image"),
                },
                service_account_token_ttl_seconds: 900,
                rules: vec![KubernetesBoundaryRule {
                    api_group: "core".to_owned(),
                    resources: vec!["pods".to_owned()],
                    verbs: vec![KubernetesBoundaryVerb::Get],
                }],
                quota: KubernetesBoundaryQuota {
                    pods: 4,
                    requests_cpu_milli: 1000,
                    limits_cpu_milli: 2000,
                    requests_memory_bytes: 1_073_741_824,
                    limits_memory_bytes: 2_147_483_648,
                    persistent_volume_claims: 0,
                    requests_storage_bytes: 0,
                },
                limits: KubernetesBoundaryLimits {
                    default_request_cpu_milli: 100,
                    default_limit_cpu_milli: 500,
                    maximum_cpu_milli: 1000,
                    default_request_memory_bytes: 134_217_728,
                    default_limit_memory_bytes: 536_870_912,
                    maximum_memory_bytes: 1_073_741_824,
                    default_ephemeral_storage_bytes: 268_435_456,
                    maximum_ephemeral_storage_bytes: 1_073_741_824,
                },
                network: KubernetesBoundaryNetwork {
                    default: "deny".to_owned(),
                    allow_same_namespace_ingress: true,
                    allow_same_namespace_egress: true,
                    allow_cluster_dns: true,
                    egress_cidrs: Vec::new(),
                },
            },
            aks_access: None,
            refresh: "explicit".to_owned(),
            plan_fingerprint: Digest::of_text("plan"),
            target_claim_id_digest: Digest::of_text("claim"),
        }
    }

    fn snapshot(
        directory: &TempDirectory,
        declaration: &KubernetesTargetDeclaration,
    ) -> spacesuit_core::projections::KubeconfigSnapshot {
        fs::write(
            directory.path().join("config"),
            serde_json::to_vec(&json!({
                "apiVersion": "v1",
                "kind": "Config",
                "preferences": {},
                "clusters": [{"name": "cluster", "cluster": {
                    "server": "https://127.0.0.1:6443",
                    "tls-server-name": "k3d.example.test",
                    "certificate-authority-data": STANDARD.encode(b"test-ca")
                }}],
                "contexts": [{"name": "selected", "context": {
                    "cluster": "cluster",
                    "user": "user",
                    "namespace": "spacesuit-development"
                }}],
                "users": [{"name": "user", "user": {"token": "token"}}],
                "current-context": "selected"
            }))
            .unwrap(),
        )
        .unwrap();
        capture_kubeconfig(declaration, directory.path(), directory.path()).unwrap()
    }

    #[test]
    fn exact_tools_target_version_and_boundary_authority_are_prepared() {
        let directory = TempDirectory::new();
        let declaration = declaration(&directory.path().join("config"));
        let initial_snapshot = snapshot(&directory, &declaration);
        let mut controller = KubernetesTargetController::new(FakeChannel::default(), declaration);
        let prepared = controller.prepare(initial_snapshot).unwrap();
        assert_eq!(prepared.target.tool_plan.tools.len(), 1);
        assert_eq!(prepared.observed_server_version.as_str(), "1.32.3");
        assert_eq!(prepared.authorization_checks.len(), 28);
        assert!(
            prepared
                .staging_path()
                .starts_with("/run/spacesuit/controller/kubernetes/")
        );
        controller.discard(prepared).unwrap();
        assert!(controller.into_channel().files.is_empty());
    }

    #[test]
    fn failed_authority_check_removes_staged_credentials() {
        let directory = TempDirectory::new();
        let declaration = declaration(&directory.path().join("config"));
        let snapshot = snapshot(&directory, &declaration);
        let channel = FakeChannel {
            deny_rbac: true,
            ..FakeChannel::default()
        };
        let mut controller = KubernetesTargetController::new(channel, declaration);
        assert!(controller.prepare(snapshot).is_err());
        assert!(controller.into_channel().files.is_empty());
    }

    #[test]
    fn virtual_api_resources_do_not_make_failed_probe_cleanup_ambiguous() {
        let directory = TempDirectory::new();
        let declaration = declaration(&directory.path().join("config"));
        let initial_snapshot = snapshot(&directory, &declaration);
        let image = format!("example.test/spacesuit@sha256:{}", "a".repeat(64));
        let channel = FakeChannel {
            fail_dns_probe: true,
            ..FakeChannel::default()
        };
        let mut controller = KubernetesTargetController::new(channel, declaration)
            .with_probe_image(image)
            .unwrap();
        let prepared = controller.prepare(initial_snapshot).unwrap();
        let error = controller.realize(prepared).unwrap_err();
        assert_eq!(error.code, KubernetesTargetErrorCode::K8sCniUnverified);
        let channel = controller.into_channel();
        assert!(channel.files.is_empty());
        assert!(channel.objects.is_empty());
    }

    #[test]
    fn fixed_boundary_is_verified_before_project_credential_publication() {
        let directory = TempDirectory::new();
        let declaration = declaration(&directory.path().join("config"));
        let initial_snapshot = snapshot(&directory, &declaration);
        let image = format!("example.test/spacesuit@sha256:{}", "a".repeat(64));
        let mut controller = KubernetesTargetController::new(FakeChannel::default(), declaration)
            .with_probe_image(image)
            .unwrap();
        let prepared = controller.prepare(initial_snapshot).unwrap();
        let realized = controller.realize(prepared).unwrap();
        let serialized = serde_json::to_vec(&realized).unwrap();
        let restored: RealizedKubernetesTarget = serde_json::from_slice(&serialized).unwrap();
        assert_eq!(restored, realized);
        let declaration_serialized = serde_json::to_vec(&controller.declaration).unwrap();
        let declaration_restored: KubernetesTargetDeclaration =
            serde_json::from_slice(&declaration_serialized).unwrap();
        assert_eq!(declaration_restored, controller.declaration);
        assert!(!controller.channel.project_credential_visible_during_probe);
        assert_eq!(
            controller.channel.publications[0].1,
            EnvironmentFileAuthority::Controller
        );
        assert_eq!(
            controller.channel.publications[1].1,
            EnvironmentFileAuthority::Project
        );
        assert_eq!(realized.resources.len(), 8);
        let final_bytes = controller
            .channel
            .files
            .get("/home/developer/.kube/config")
            .unwrap();
        let final_text = std::str::from_utf8(final_bytes).unwrap();
        assert!(final_text.contains("project-token"));
        assert!(!final_text.contains("\"token\":\"token\""));

        let cleanup_declaration = controller.declaration.clone();
        let cleanup_snapshot = snapshot(&directory, &cleanup_declaration);
        let cleanup = controller.prepare(cleanup_snapshot).unwrap();
        let inspection = controller
            .inspect(&realized, &cleanup, "2026-08-23T12:00:00Z")
            .unwrap();
        assert_eq!(inspection.resources.len(), 8);
        assert_eq!(inspection.probes.len(), 5);
        assert!(controller.channel.project_commands.iter().any(|argv| {
            argv.iter()
                .any(|value| value == "--kubeconfig=/home/developer/.kube/config")
                && argv.iter().any(|value| value == "version")
        }));
        assert!(controller.channel.project_commands.iter().any(|argv| {
            argv.iter()
                .any(|value| value == "--kubeconfig=/home/developer/.kube/config")
                && argv.iter().any(|value| value == "can-i")
        }));
        controller.remove(realized, cleanup).unwrap();
        let channel = controller.into_channel();
        assert!(channel.files.is_empty());
        assert!(channel.objects.is_empty());
        assert_eq!(channel.uid_deletes.len(), 12);
    }

    #[test]
    fn same_name_replacement_is_never_deleted() {
        let directory = TempDirectory::new();
        let declaration = declaration(&directory.path().join("config"));
        let initial_snapshot = snapshot(&directory, &declaration);
        let image = format!("example.test/spacesuit@sha256:{}", "a".repeat(64));
        let mut controller = KubernetesTargetController::new(FakeChannel::default(), declaration)
            .with_probe_image(image)
            .unwrap();
        let prepared = controller.prepare(initial_snapshot).unwrap();
        let realized = controller.realize(prepared).unwrap();
        let replacement = controller
            .channel
            .objects
            .values_mut()
            .find(|value| value.get("kind").and_then(Value::as_str) == Some("LimitRange"))
            .unwrap();
        replacement["metadata"]["uid"] = json!("replacement-uid");

        let cleanup_declaration = controller.declaration.clone();
        let cleanup_snapshot = snapshot(&directory, &cleanup_declaration);
        let cleanup = controller.prepare(cleanup_snapshot).unwrap();
        let error = controller.remove(realized, cleanup).unwrap_err();
        assert_eq!(error.code, KubernetesTargetErrorCode::K8sOwnershipMismatch);
        assert!(controller.channel.objects.values().any(|value| {
            value.pointer("/metadata/uid").and_then(Value::as_str) == Some("replacement-uid")
        }));
    }

    #[test]
    fn rejected_cleanup_removes_its_controller_credential() {
        let directory = TempDirectory::new();
        let declaration = declaration(&directory.path().join("config"));
        let initial_snapshot = snapshot(&directory, &declaration);
        let image = format!("example.test/spacesuit@sha256:{}", "a".repeat(64));
        let mut controller = KubernetesTargetController::new(FakeChannel::default(), declaration)
            .with_probe_image(image)
            .unwrap();
        let prepared = controller.prepare(initial_snapshot).unwrap();
        let mut realized = controller.realize(prepared).unwrap();
        realized.target.target_id = Id::new("different-target").unwrap();

        let cleanup_declaration = controller.declaration.clone();
        let cleanup_snapshot = snapshot(&directory, &cleanup_declaration);
        let cleanup = controller.prepare(cleanup_snapshot).unwrap();
        let cleanup_path = cleanup.staging_path().to_owned();
        let error = controller.remove(realized, cleanup).unwrap_err();
        assert_eq!(error.code, KubernetesTargetErrorCode::K8sContractMismatch);
        assert!(!controller.channel.files.contains_key(&cleanup_path));
    }

    #[test]
    fn unowned_namespace_content_revokes_access_and_refuses_namespace_deletion() {
        let directory = TempDirectory::new();
        let declaration = declaration(&directory.path().join("config"));
        let initial_snapshot = snapshot(&directory, &declaration);
        let image = format!("example.test/spacesuit@sha256:{}", "a".repeat(64));
        let mut controller = KubernetesTargetController::new(FakeChannel::default(), declaration)
            .with_probe_image(image)
            .unwrap();
        let prepared = controller.prepare(initial_snapshot).unwrap();
        let realized = controller.realize(prepared).unwrap();
        controller.channel.objects.insert(
            ("configmaps".to_owned(), "user-data".to_owned()),
            json!({
                "apiVersion": "v1",
                "kind": "ConfigMap",
                "metadata": {
                    "name": "user-data",
                    "namespace": "spacesuit-development",
                    "uid": "unowned-uid",
                },
            }),
        );

        let cleanup_declaration = controller.declaration.clone();
        let cleanup_snapshot = snapshot(&directory, &cleanup_declaration);
        let cleanup = controller.prepare(cleanup_snapshot).unwrap();
        let error = controller.remove(realized, cleanup).unwrap_err();
        assert_eq!(error.code, KubernetesTargetErrorCode::K8sOwnershipMismatch);
        assert!(
            controller
                .channel
                .objects
                .contains_key(&("configmaps".to_owned(), "user-data".to_owned()))
        );
        assert!(
            controller
                .channel
                .objects
                .contains_key(&("namespaces".to_owned(), "spacesuit-development".to_owned()))
        );
        assert!(
            !controller
                .channel
                .objects
                .values()
                .any(|value| { value.get("kind").and_then(Value::as_str) == Some("RoleBinding") })
        );
    }
}
