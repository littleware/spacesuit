//! Native setup owns sequencing and durability; the Kubernetes adapter owns
//! physical cluster effects. Generated records live in the operations store.
mod image_layout;
mod images;
#[cfg(test)]
mod live_tests;
#[cfg(test)]
mod native_architecture_tests;
mod removal;

pub use removal::{
    EnvironmentRemoval, RemovalStage, RuntimeRemovalPreview, preview_removal, remove,
};

pub(crate) fn resolve_image(
    reference: &str,
    architecture: TargetArchitecture,
) -> Result<ImagePin, HostControlError> {
    images::Registry::open()?.resolve(reference, architecture)
}
pub(crate) use image_layout::inspect_image_root_layout;

use serde::{Deserialize, Serialize};
use spacesuit_core::{
    configuration::Digest,
    host_control::{HostControlError, Id, JournalEvent, ProviderDisposition, TerminalDisposition},
    operations::{NamedRuntime, OperationsStore, TargetArchitecture, current_timestamp},
    runtime_control::RuntimeControllerQuota,
};
use spacesuit_provider_kubernetes::{
    ClusterFacts, ControlTls, DefaultRuntimeQualification, Deployment, DeploymentResources,
    DeploymentStorage, DeploymentVersion, ImagePin, InstallationNamespaceRole, KubernetesClient,
    KubernetesTarget, NamespaceBinding, NetworkEngineDeployment, ObjectName, ReclaimPolicy,
    Resources, RuntimeConnection, SandboxProfile, SandboxProfileName, SandboxProfileType,
    SystemImages,
};
use std::path::PathBuf;

pub struct RuntimeAdd {
    pub name: Id,
    pub kubeconfig: PathBuf,
    pub context: Option<String>,
    pub radio: bool,
    pub controller_image: String,
    pub engine_image: String,
    pub hub_image: String,
    pub qualification_image: String,
}

#[derive(Clone, Copy, Debug)]
pub enum SetupProgress {
    Connecting,
    Discovering,
    Images,
    Namespaces,
    Storage,
    Authority,
    NodeEngine,
    Qualification,
    Controller,
    Hub,
    Readiness,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RuntimeInstallation {
    name: Id,
    connection: RuntimeConnection,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    system: Option<NamespaceBinding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    workload: Option<NamespaceBinding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    engine: Option<NamespaceBinding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    deployment: Option<Deployment>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    qualification_operation: Option<Id>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    removal: Option<removal::RemovalProgress>,
    ready: bool,
}

impl RuntimeInstallation {
    pub fn connection(&self) -> &RuntimeConnection {
        &self.connection
    }

    pub fn deployment(&self) -> Result<&Deployment, HostControlError> {
        self.deployment
            .as_ref()
            .filter(|_| self.ready)
            .ok_or_else(|| HostControlError::backend_rejected("runtime installation is incomplete"))
    }

    fn save(&self, store: &OperationsStore) -> Result<(), HostControlError> {
        store.write_runtime_installation(&self.name, self)
    }

    fn validate(&self, name: &Id) -> Result<(), HostControlError> {
        self.connection.validate()?;
        if &self.name != name || (self.ready && self.deployment.is_none()) {
            return Err(HostControlError::invalid(
                "saved installation identity is inconsistent",
            ));
        }
        if let Some(deployment) = &self.deployment {
            deployment.validate()?;
            if deployment.runtime_id != self.connection.runtime_id
                || self.system.as_ref() != Some(&deployment.system_namespace)
                || self.workload.as_ref() != Some(&deployment.workload_namespace)
                || self.engine.as_ref() != Some(&deployment.network_engine.namespace)
            {
                return Err(HostControlError::invalid(
                    "saved installation bindings are inconsistent",
                ));
            }
        }
        if let Some(removal) = &self.removal {
            removal.validate(self)?;
            if self.ready {
                return Err(HostControlError::provider_contract_mismatch());
            }
        }
        Ok(())
    }
}

pub fn load(
    store: &OperationsStore,
    name: &Id,
) -> Result<Option<RuntimeInstallation>, HostControlError> {
    let installation: Option<RuntimeInstallation> = store.read_runtime_installation(name)?;
    if let Some(installation) = &installation {
        installation.validate(name)?;
    }
    Ok(installation)
}

pub fn add(
    store: &OperationsStore,
    request: RuntimeAdd,
    progress: impl FnMut(SetupProgress),
) -> Result<RuntimeInstallation, HostControlError> {
    let registry = images::Registry::open()?;
    add_with_image_resolver(store, request, progress, |reference, architecture| {
        registry.resolve(reference, architecture)
    })
}

fn add_with_image_resolver(
    store: &OperationsStore,
    request: RuntimeAdd,
    mut progress: impl FnMut(SetupProgress),
    resolve_image: impl Fn(&str, TargetArchitecture) -> Result<ImagePin, HostControlError>,
) -> Result<RuntimeInstallation, HostControlError> {
    let _guard = store.wait_for_environment_set()?;
    progress(SetupProgress::Connecting);
    let existing = load(store, &request.name)?;
    // A name already bound to Docker fails strict typed decoding here, before
    // a cluster effect. An existing Kubernetes binding is checked below.
    let saved = store.read_runtime::<KubernetesTarget>(&request.name)?;
    let runtime_id = existing
        .as_ref()
        .map(|state| state.connection.runtime_id.clone())
        .map(Ok)
        .unwrap_or_else(|| unique_id("runtime"))?;
    let mut connection = KubernetesClient::select_connection(
        runtime_id,
        &request.kubeconfig,
        request.context.as_deref(),
    )?;
    let mut client = KubernetesClient::connect(&connection)?;
    let mut state = match existing {
        Some(mut state) => {
            if state.connection.kubeconfig_file != connection.kubeconfig_file
                || state.connection.context != connection.context
            {
                // Reconnecting may change local credentials or their location,
                // but must observe the saved installation's exact Namespace UID.
                if let Some(system) = &state.system {
                    client.check_namespace(system)?;
                }
            }
            state.connection = connection;
            state
        }
        None => {
            let discovered = client.find_installation(&request.name)?;
            let deployment = if let Some((runtime_id, system)) = discovered {
                connection.runtime_id = runtime_id;
                client = KubernetesClient::connect(&connection)?;
                Some(client.read_deployment(&system)?)
            } else {
                None
            };
            RuntimeInstallation {
                name: request.name.clone(),
                connection,
                system: deployment
                    .as_ref()
                    .map(|record| record.system_namespace.clone()),
                workload: deployment
                    .as_ref()
                    .map(|record| record.workload_namespace.clone()),
                engine: deployment
                    .as_ref()
                    .map(|record| record.network_engine.namespace.clone()),
                deployment,
                qualification_operation: None,
                removal: None,
                ready: false,
            }
        }
    };
    if state
        .removal
        .as_ref()
        .is_some_and(|removal| removal.stage != RemovalStage::Retained)
    {
        return Err(HostControlError::backend_rejected(
            "resume incomplete runtime removal before setup",
        ));
    }
    if let Some(saved) = &saved {
        let deployment = state
            .deployment
            .as_ref()
            .ok_or_else(HostControlError::provider_contract_mismatch)?;
        use spacesuit_core::backend::RuntimeTarget;
        if saved.runtime_id != deployment.runtime_id
            || saved.target.fingerprint() != KubernetesTarget::new(deployment, None)?.fingerprint()
        {
            return Err(HostControlError::provider_contract_mismatch());
        }
    }
    if let Some(system) = &state.system {
        client.require_setup_available(system)?;
    }
    progress(SetupProgress::Discovering);
    let facts = client.discover_cluster()?;
    if state
        .deployment
        .as_ref()
        .is_some_and(|deployment| deployment.architecture() != facts.architecture)
    {
        return Err(HostControlError::backend_rejected(
            "discovered native architecture differs from the saved installation",
        ));
    }
    progress(SetupProgress::Images);
    let radio = request.radio
        || state
            .deployment
            .as_ref()
            .is_some_and(|record| record.radio_enabled);
    let controller_image = resolve_image(&request.controller_image, facts.architecture)?;
    let engine_image = resolve_image(&request.engine_image, facts.architecture)?;
    let hub_image = radio
        .then(|| resolve_image(&request.hub_image, facts.architecture))
        .transpose()?;
    let qualification_image = resolve_image(&request.qualification_image, facts.architecture)?;
    let operation_id = unique_id("setup")?;
    let intent_digest = Digest::of_json(&serde_json::json!({
        "name": state.name, "runtimeId": state.connection.runtime_id,
        "controllerImage": controller_image, "engineImage": engine_image,
        "hubImage": hub_image, "qualificationImage": qualification_image,
        "network": facts.network, "profileDigest": facts.profile_digest,
        "architecture": facts.architecture,
    }))
    .map_err(|_| HostControlError::invalid("installation intent is not canonical"))?;
    // Persist the original creation identity before any remote mutation.
    state.ready = false;
    state.save(store)?;
    let mut journal = store.open_runtime_journal(&state.name)?;
    journal.append(
        current_timestamp(),
        JournalEvent::Intent {
            operation_id: operation_id.clone(),
            idempotency_key: operation_id.clone(),
            intent_digest,
        },
    )?;
    let result = (|| {
        progress(SetupProgress::Namespaces);
        for role in [
            InstallationNamespaceRole::System,
            InstallationNamespaceRole::Workload,
            InstallationNamespaceRole::Engine,
        ] {
            let binding = match role {
                InstallationNamespaceRole::System => &mut state.system,
                InstallationNamespaceRole::Workload => &mut state.workload,
                InstallationNamespaceRole::Engine => &mut state.engine,
            };
            *binding =
                Some(client.prepare_installation_namespace(&state.name, role, binding.as_ref())?);
            state.save(store)?;
        }
        let mut deployment = deployment(&state, &facts, controller_image, engine_image, hub_image)?;
        state.deployment = Some(deployment.clone());
        state.save(store)?;
        progress(SetupProgress::Storage);
        client.prepare_storage(&deployment)?;
        progress(SetupProgress::Authority);
        client.install_authority(&deployment)?;
        client.prepare_control_secrets(&deployment)?;
        progress(SetupProgress::NodeEngine);
        client.install_node_engine(&deployment, facts.profile.clone())?;
        progress(SetupProgress::Qualification);
        if state.qualification_operation.is_none() {
            state.qualification_operation = Some(operation_id.clone());
            state.save(store)?;
        }
        deployment.default_runtime.qualification_digest = client.qualify_installation(
            &deployment,
            &facts,
            &qualification_image,
            state.qualification_operation.as_ref().expect("saved above"),
        )?;
        state.qualification_operation = None;
        state.deployment = Some(deployment.clone());
        state.save(store)?;
        progress(SetupProgress::Controller);
        let address = client.install_controller_workload(&deployment)?;
        client.start_controller(&deployment)?;
        if let Some(address) = address {
            progress(SetupProgress::Hub);
            client.install_hub_workload(&deployment, address)?;
        }
        progress(SetupProgress::Readiness);
        wait_ready(&client, &deployment)?;
        state.ready = true;
        state.removal = None;
        state.save(store)?;
        store.write_runtime(&NamedRuntime {
            name: state.name.clone(),
            runtime_id: state.connection.runtime_id.clone(),
            target: KubernetesTarget::new(&deployment, Some(state.connection.clone()))?,
        })?;
        Ok::<_, HostControlError>(deployment.backend_configuration()?.deployment_digest)
    })();
    let (disposition, terminal, receipt_digest) = match &result {
        Ok(digest) => (
            ProviderDisposition::Succeeded,
            TerminalDisposition::Succeeded,
            Some(digest.clone()),
        ),
        Err(_) => (
            ProviderDisposition::Partial,
            TerminalDisposition::Partial,
            None,
        ),
    };
    journal.append(
        current_timestamp(),
        JournalEvent::ProviderObserved {
            operation_id: operation_id.clone(),
            disposition,
            receipt_digest,
        },
    )?;
    journal.append(
        current_timestamp(),
        JournalEvent::Terminal {
            operation_id,
            disposition: terminal,
        },
    )?;
    result?;
    Ok(state)
}

fn unique_id(prefix: &str) -> Result<Id, HostControlError> {
    let mut bytes = [0_u8; 16];
    getrandom::getrandom(&mut bytes)
        .map_err(|_| HostControlError::invalid("installation identity entropy is unavailable"))?;
    let suffix = bytes
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    Id::new(format!("{prefix}-{suffix}"))
}

fn deployment(
    state: &RuntimeInstallation,
    facts: &ClusterFacts,
    controller: ImagePin,
    engine: ImagePin,
    hub: Option<ImagePin>,
) -> Result<Deployment, HostControlError> {
    let name = |name: &str| ObjectName::new(name).map_err(HostControlError::from);
    let bound = |binding: &Option<NamespaceBinding>| {
        binding
            .clone()
            .ok_or_else(HostControlError::provider_contract_mismatch)
    };
    let radio = hub.is_some();
    let class = format!(
        "ss-{}",
        &Digest::of_text(state.connection.runtime_id.as_str()).as_str()[7..39]
    );
    let mut storage = state
        .deployment
        .as_ref()
        .map(|record| record.storage.clone())
        .unwrap_or(DeploymentStorage {
            class_name: name(&class)?,
            controller_gib: 4,
            environment_gib: 32,
            hub_gib: None,
            sources_gib: Some(8),
            reclaim_policy: ReclaimPolicy::Delete,
        });
    if radio {
        storage.hub_gib.get_or_insert(4);
    }
    let deployment = Deployment {
        schema_version: DeploymentVersion::V1,
        architecture: state
            .deployment
            .as_ref()
            .map_or(Some(facts.architecture), |record| record.architecture),
        runtime_id: state.connection.runtime_id.clone(),
        system_namespace: bound(&state.system)?,
        workload_namespace: bound(&state.workload)?,
        radio_enabled: radio,
        images: SystemImages {
            controller: controller.clone(),
            hub,
        },
        storage,
        network: facts.network.clone(),
        resources: DeploymentResources {
            controller: Resources {
                cpu_request_milli: 200,
                cpu_limit_milli: 1000,
                memory_request_mib: 256,
                memory_limit_mib: 1024,
                ephemeral_limit_mib: 512,
            },
            hub: radio.then_some(Resources {
                cpu_request_milli: 100,
                cpu_limit_milli: 500,
                memory_request_mib: 128,
                memory_limit_mib: 512,
                ephemeral_limit_mib: 256,
            }),
            environment: Resources {
                cpu_request_milli: 500,
                cpu_limit_milli: 2000,
                memory_request_mib: 1024,
                memory_limit_mib: 4096,
                ephemeral_limit_mib: 2048,
            },
        },
        quotas: RuntimeControllerQuota {
            max_environments: 32,
            max_running_environments: 16,
        },
        control_tls: radio
            .then(|| {
                Ok::<_, HostControlError>(ControlTls {
                    controller_secret_name: name("controller-control-tls")?,
                    hub_secret_name: name("hub-control-tls")?,
                })
            })
            .transpose()?,
        network_engine: NetworkEngineDeployment {
            namespace: bound(&state.engine)?,
            image: engine,
            policy_image: controller,
            namespace_directory: "/var/run/netns".into(),
            profile_directory: "/var/lib/kubelet/seccomp".into(),
            resources: Resources {
                cpu_request_milli: 100,
                cpu_limit_milli: 500,
                memory_request_mib: 128,
                memory_limit_mib: 256,
                ephemeral_limit_mib: 16,
            },
            policy_resources: Resources {
                cpu_request_milli: 50,
                cpu_limit_milli: 250,
                memory_request_mib: 64,
                memory_limit_mib: 128,
                ephemeral_limit_mib: 16,
            },
            service_account_name: name("network-engine")?,
        },
        default_runtime: DefaultRuntimeQualification {
            // This draft is used only by setup. No Controller or native runtime
            // receives it until the physical check replaces this digest.
            qualification_digest: Digest::of_text("installation qualification pending"),
            host_users: false,
            seccomp: SandboxProfile {
                kind: SandboxProfileType::Localhost,
                profile_name: SandboxProfileName::Codex,
                profile_digest: facts.profile_digest.clone(),
            },
        },
        workload_service_account_name: name("environment")?,
    };
    deployment.validate()?;
    Ok(deployment)
}

fn wait_ready(client: &KubernetesClient, deployment: &Deployment) -> Result<(), HostControlError> {
    use crate::{ControllerAdminRequest, ControllerAdminResponse};
    use spacesuit_provider_kubernetes::{KubernetesError, KubernetesReason};
    use std::time::{Duration, Instant};
    let deadline = Instant::now() + Duration::from_secs(180);
    loop {
        client.check_installation(deployment)?;
        let ready =
            client.exchange_controller_admin(
                deployment,
                zeroize::Zeroizing::new(
                    serde_json::to_vec(
                        &ControllerAdminRequest::<
                            spacesuit_provider_kubernetes::KubernetesResourceSet,
                        >::QueryInstallationQuota,
                    )
                    .map_err(|_| {
                        HostControlError::invalid("health request could not be encoded")
                    })?,
                ),
                false,
                spacesuit_core::process::CancellationToken::default(),
            );
        let failure = match ready {
            Ok(reply)
                if reply.exit_code == Some(0)
                    && matches!(serde_json::from_slice::<ControllerAdminResponse<spacesuit_provider_kubernetes::KubernetesResourceSet>>(&reply.stdout),
                    Ok(ControllerAdminResponse::InstallationQuota { quota }) if quota == deployment.quotas) =>
            {
                match client.check_hub_readiness(deployment) {
                    Ok(()) => return Ok(()),
                    Err(error) => error,
                }
            }
            Ok(_) => KubernetesError::new(
                KubernetesReason::StateIncompatible,
                "installed Controller readiness reply is unavailable or inconsistent",
            ),
            Err(error) => error,
        };
        if matches!(
            failure.reason,
            KubernetesReason::PermissionDenied | KubernetesReason::ResourceConflict
        ) || Instant::now() >= deadline
        {
            return Err(failure.into());
        }
        std::thread::sleep(Duration::from_millis(500));
    }
}
