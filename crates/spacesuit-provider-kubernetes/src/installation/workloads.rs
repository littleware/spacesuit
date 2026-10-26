//! The existing Controller and optional Hub, each with one independent claim.
use super::{CONTROLLER, labels, metadata, objects, resources, security, storage::claim};
use crate::{Deployment, ImagePin, KubernetesClient, KubernetesError, KubernetesReason, Resources};
use k8s_openapi::{
    api::{
        apps::v1::{StatefulSet, StatefulSetSpec, StatefulSetUpdateStrategy},
        core::v1::{
            ConfigMap, ConfigMapVolumeSource, Container, ContainerPort, EmptyDirVolumeSource,
            ExecAction, PersistentVolumeClaimVolumeSource, PodSecurityContext, PodSpec,
            PodTemplateSpec, Probe, SecretVolumeSource, Service, ServiceAccount, ServicePort,
            ServiceSpec, Toleration, Volume, VolumeMount,
        },
    },
    apimachinery::pkg::{
        api::resource::Quantity,
        apis::meta::v1::{LabelSelector, ObjectMeta},
        util::intstr::IntOrString,
    },
};
use kube::Api;
use spacesuit_core::configuration::Digest;
use std::{
    collections::BTreeMap,
    net::{Ipv4Addr, SocketAddr},
};

pub const CONTROL_PORT: u16 = 9443;
pub const DEPLOYMENT_FILE: &str = "/etc/spacesuit/deployment/deployment.json";
pub const CONTROL_TLS_DIRECTORY: &str = "/etc/spacesuit/control-tls";
pub(super) const CONTROL_SERVICE: &str = "runtime-control";
pub(super) const HUB: &str = "hub";
pub(super) const CONTROLLER_BINARY: &str = "/usr/local/bin/spacesuit-runtime-controller";
pub(super) const HUB_BINARY: &str = "/usr/local/bin/spacesuit-radio-hub";
pub(super) const ADMIN_SOCKET: &str = "/run/spacesuit-runtime-controller-admin/admin.sock";
pub(super) const CONTROLLER_COMMAND: [&str; 4] =
    [CONTROLLER_BINARY, "serve", "--deployment", DEPLOYMENT_FILE];
pub(super) const MAINTENANCE_COMMAND: [&str; 2] = [CONTROLLER_BINARY, "maintenance"];

fn invalid() -> KubernetesError {
    KubernetesError::new(
        KubernetesReason::StateIncompatible,
        "system workload configuration is invalid",
    )
}

fn mount(name: &str, path: &str, read_only: bool) -> VolumeMount {
    VolumeMount {
        name: name.into(),
        mount_path: path.into(),
        read_only: Some(read_only),
        ..Default::default()
    }
}

pub(super) fn configuration(deployment: &Deployment) -> Result<ConfigMap, KubernetesError> {
    let value = serde_json::to_value(deployment).map_err(|_| invalid())?;
    let digest = Digest::of_json(&value).map_err(|_| invalid())?;
    Ok(ConfigMap {
        metadata: metadata(
            deployment,
            &deployment.system_namespace,
            &format!("deployment-{}", &digest.as_str()[7..39]),
            CONTROLLER,
        ),
        immutable: Some(true),
        data: Some(BTreeMap::from([(
            "deployment.json".into(),
            serde_json::to_string(&value).map_err(|_| invalid())?,
        )])),
        ..Default::default()
    })
}

fn governing_service(deployment: &Deployment, component: &str) -> Service {
    Service {
        metadata: metadata(
            deployment,
            &deployment.system_namespace,
            component,
            component,
        ),
        spec: Some(ServiceSpec {
            cluster_ip: Some("None".into()),
            selector: Some(labels(deployment, component)),
            ports: (component == HUB).then(|| {
                vec![ServicePort {
                    name: Some("control".into()),
                    port: i32::from(CONTROL_PORT),
                    target_port: Some(IntOrString::Int(i32::from(CONTROL_PORT))),
                    protocol: Some("TCP".into()),
                    ..Default::default()
                }]
            }),
            ..Default::default()
        }),
        ..Default::default()
    }
}

fn control_service(deployment: &Deployment) -> Service {
    Service {
        metadata: metadata(
            deployment,
            &deployment.system_namespace,
            CONTROL_SERVICE,
            CONTROLLER,
        ),
        spec: Some(ServiceSpec {
            type_: Some("ClusterIP".into()),
            ip_families: Some(vec!["IPv4".into()]),
            ip_family_policy: Some("SingleStack".into()),
            selector: Some(labels(deployment, CONTROLLER)),
            ports: Some(vec![ServicePort {
                name: Some("control".into()),
                port: i32::from(CONTROL_PORT),
                target_port: Some(IntOrString::Int(i32::from(CONTROL_PORT))),
                protocol: Some("TCP".into()),
                ..Default::default()
            }]),
            ..Default::default()
        }),
        ..Default::default()
    }
}

fn workload(
    deployment: &Deployment,
    component: &str,
    image: &ImagePin,
    bounds: Resources,
    command: Vec<String>,
    health: Vec<String>,
) -> StatefulSet {
    let controller = component == CONTROLLER;
    let user = if controller { 1000 } else { 10001 };
    let probe = Probe {
        exec: Some(ExecAction {
            command: Some(health),
        }),
        period_seconds: Some(5),
        timeout_seconds: Some(2),
        failure_threshold: Some(3),
        ..Default::default()
    };
    let selector = labels(deployment, component);
    let container = Container {
        name: component.into(),
        image: Some(image.as_str().into()),
        image_pull_policy: Some("IfNotPresent".into()),
        command: Some(command),
        resources: Some(resources(bounds)),
        readiness_probe: Some(probe),
        security_context: Some(security(user, &[])),
        volume_mounts: Some(vec![
            mount("state", "/var/lib/spacesuit", false),
            mount("run", "/run", false),
            mount("tmp", "/tmp", false),
        ]),
        ..Default::default()
    };
    StatefulSet {
        metadata: metadata(
            deployment,
            &deployment.system_namespace,
            component,
            component,
        ),
        spec: Some(StatefulSetSpec {
            replicas: Some(1),
            service_name: Some(component.into()),
            selector: LabelSelector {
                match_labels: Some(selector.clone()),
                ..Default::default()
            },
            revision_history_limit: Some(1),
            update_strategy: Some(StatefulSetUpdateStrategy {
                type_: Some("RollingUpdate".into()),
                ..Default::default()
            }),
            template: PodTemplateSpec {
                metadata: Some(ObjectMeta {
                    labels: Some(selector),
                    annotations: metadata(
                        deployment,
                        &deployment.system_namespace,
                        component,
                        component,
                    )
                    .annotations,
                    ..Default::default()
                }),
                spec: Some(PodSpec {
                    containers: vec![container],
                    service_account_name: Some(component.into()),
                    automount_service_account_token: Some(controller),
                    enable_service_links: Some(false),
                    security_context: Some(PodSecurityContext {
                        fs_group: Some(user),
                        ..Default::default()
                    }),
                    // The first qualified k3d cell keeps system components on its server.
                    node_selector: Some({
                        let mut selector = deployment.node_selector();
                        selector.insert(
                            "node-role.kubernetes.io/control-plane".into(),
                            "true".into(),
                        );
                        selector
                    }),
                    tolerations: Some(vec![Toleration {
                        key: Some("node-role.kubernetes.io/control-plane".into()),
                        operator: Some("Exists".into()),
                        effect: Some("NoSchedule".into()),
                        ..Default::default()
                    }]),
                    volumes: Some(vec![
                        Volume {
                            name: "state".into(),
                            persistent_volume_claim: Some(PersistentVolumeClaimVolumeSource {
                                claim_name: format!("{component}-state"),
                                read_only: Some(false),
                            }),
                            ..Default::default()
                        },
                        Volume {
                            name: "run".into(),
                            empty_dir: Some(EmptyDirVolumeSource {
                                medium: Some("Memory".into()),
                                size_limit: Some(Quantity("16Mi".into())),
                            }),
                            ..Default::default()
                        },
                        Volume {
                            name: "tmp".into(),
                            empty_dir: Some(EmptyDirVolumeSource {
                                size_limit: Some(Quantity(format!(
                                    "{}Mi",
                                    bounds.ephemeral_limit_mib
                                ))),
                                ..Default::default()
                            }),
                            ..Default::default()
                        },
                    ]),
                    ..Default::default()
                }),
            },
            ..Default::default()
        }),
        ..Default::default()
    }
}

pub(super) fn controller_workload(deployment: &Deployment, config: &ConfigMap) -> StatefulSet {
    let mut stateful = workload(
        deployment,
        CONTROLLER,
        &deployment.images.controller,
        deployment.resources.controller,
        CONTROLLER_COMMAND.map(String::from).to_vec(),
        [CONTROLLER_BINARY, "health", "--admin-socket", ADMIN_SOCKET]
            .map(String::from)
            .to_vec(),
    );
    let pod = stateful
        .spec
        .as_mut()
        .unwrap()
        .template
        .spec
        .as_mut()
        .unwrap();
    pod.volumes.as_mut().unwrap().push(Volume {
        name: "deployment".into(),
        config_map: Some(ConfigMapVolumeSource {
            name: config.metadata.name.clone().unwrap(),
            default_mode: Some(0o444),
            ..Default::default()
        }),
        ..Default::default()
    });
    pod.containers[0]
        .volume_mounts
        .as_mut()
        .unwrap()
        .push(mount("deployment", "/etc/spacesuit/deployment", true));
    if deployment.radio_enabled {
        let tls = deployment
            .control_tls
            .as_ref()
            .expect("validated Radio deployment");
        configure_control_endpoint(pod, tls.controller_secret_name.as_str());
    }
    stateful
}

pub(super) fn hub_workload(
    deployment: &Deployment,
    address: SocketAddr,
) -> Result<StatefulSet, KubernetesError> {
    let tls = deployment.control_tls.as_ref().ok_or_else(invalid)?;
    let mut stateful = workload(
        deployment,
        HUB,
        deployment.images.hub.as_ref().ok_or_else(invalid)?,
        deployment.resources.hub.ok_or_else(invalid)?,
        vec![
            HUB_BINARY.into(),
            "run".into(),
            "--controller-address".into(),
            address.to_string(),
            "--controller-installation".into(),
            deployment.target_fingerprint()?.to_string(),
            "--controller-tls-directory".into(),
            CONTROL_TLS_DIRECTORY.into(),
            "--control-address".into(),
            format!("0.0.0.0:{CONTROL_PORT}"),
        ],
        [HUB_BINARY, "health"].map(String::from).to_vec(),
    );
    let pod = stateful
        .spec
        .as_mut()
        .unwrap()
        .template
        .spec
        .as_mut()
        .unwrap();
    configure_control_endpoint(pod, tls.hub_secret_name.as_str());
    Ok(stateful)
}

fn configure_control_endpoint(pod: &mut PodSpec, secret_name: &str) {
    pod.volumes.as_mut().unwrap().push(Volume {
        name: "control-tls".into(),
        secret: Some(SecretVolumeSource {
            secret_name: Some(secret_name.into()),
            default_mode: Some(0o440),
            ..Default::default()
        }),
        ..Default::default()
    });
    pod.containers[0]
        .volume_mounts
        .as_mut()
        .unwrap()
        .push(mount("control-tls", CONTROL_TLS_DIRECTORY, true));
    pod.containers[0].ports = Some(vec![ContainerPort {
        name: Some("control".into()),
        container_port: i32::from(CONTROL_PORT),
        protocol: Some("TCP".into()),
        ..Default::default()
    }]);
}

impl KubernetesClient {
    /// A further owner machine reads the generated record from the exact
    /// Controller workload. It never reconstructs an installation from labels.
    pub fn read_deployment(
        &self,
        system: &crate::NamespaceBinding,
    ) -> Result<Deployment, KubernetesError> {
        self.check_namespace(system)?;
        let workloads: Api<StatefulSet> = Api::namespaced(self.api.clone(), system.name.as_str());
        let workload = self.call(
            "read installed Controller",
            false,
            workloads.get(CONTROLLER),
        )?;
        let pod = workload
            .spec
            .as_ref()
            .and_then(|spec| spec.template.spec.as_ref())
            .ok_or_else(invalid)?;
        let maps = pod.volumes.as_ref().ok_or_else(invalid)?;
        let mut selected = maps.iter().filter(|volume| volume.name == "deployment");
        let map_name = selected
            .next()
            .and_then(|volume| volume.config_map.as_ref())
            .map(|source| source.name.as_str())
            .ok_or_else(invalid)?;
        if selected.next().is_some() {
            return Err(invalid());
        }
        let maps: Api<ConfigMap> = Api::namespaced(self.api.clone(), system.name.as_str());
        let map = self.call("read generated deployment", false, maps.get(map_name))?;
        let bytes = map
            .data
            .as_ref()
            .and_then(|data| data.get("deployment.json"))
            .filter(|bytes| bytes.len() <= 1024 * 1024)
            .ok_or_else(invalid)?;
        let deployment: Deployment = serde_json::from_str(bytes).map_err(|_| invalid())?;
        deployment.validate()?;
        if &deployment.system_namespace != system || map.immutable != Some(true) {
            return Err(invalid());
        }
        self.check_installation(&deployment)?;
        objects::require_owned(&workload.metadata, &deployment, system)?;
        objects::require_owned(&map.metadata, &deployment, system)?;
        let expected = configuration(&deployment)?;
        if map.metadata.name != expected.metadata.name {
            return Err(invalid());
        }
        Ok(deployment)
    }

    pub fn install_controller_workload(
        &self,
        deployment: &Deployment,
    ) -> Result<Option<SocketAddr>, KubernetesError> {
        self.check_installation(deployment)?;
        self.require_setup_available(&deployment.system_namespace)?;
        let namespace = &deployment.system_namespace;
        let config = configuration(deployment)?;
        let mut changed = false;
        let result = (|| {
            objects::reconcile(
                self,
                deployment,
                namespace,
                &Api::namespaced(self.api.clone(), namespace.name.as_str()),
                &config,
            )?;
            changed = true;
            objects::reconcile(
                self,
                deployment,
                namespace,
                &Api::namespaced(self.api.clone(), namespace.name.as_str()),
                &governing_service(deployment, CONTROLLER),
            )?;
            objects::reconcile(
                self,
                deployment,
                namespace,
                &Api::namespaced(self.api.clone(), namespace.name.as_str()),
                &claim(
                    deployment,
                    namespace,
                    "controller-state",
                    deployment.storage.controller_gib,
                    false,
                ),
            )?;
            let address = if deployment.radio_enabled {
                let service = objects::reconcile(
                    self,
                    deployment,
                    namespace,
                    &Api::namespaced(self.api.clone(), namespace.name.as_str()),
                    &control_service(deployment),
                )?;
                let address: Ipv4Addr = service
                    .spec
                    .and_then(|spec| spec.cluster_ip)
                    .ok_or_else(invalid)?
                    .parse()
                    .map_err(|_| invalid())?;
                Some(SocketAddr::from((address, CONTROL_PORT)))
            } else {
                None
            };
            self.reconcile_system_workload(deployment, controller_workload(deployment, &config))?;
            Ok(address)
        })();
        result.map_err(|mut error: KubernetesError| {
            error.may_have_mutated |= changed;
            error
        })
    }

    pub fn install_hub_workload(
        &self,
        deployment: &Deployment,
        address: SocketAddr,
    ) -> Result<(), KubernetesError> {
        self.check_installation(deployment)?;
        self.require_setup_available(&deployment.system_namespace)?;
        let stateful = hub_workload(deployment, address)?;
        let namespace = &deployment.system_namespace;
        let account = ServiceAccount {
            metadata: metadata(deployment, namespace, HUB, HUB),
            automount_service_account_token: Some(false),
            ..Default::default()
        };
        objects::reconcile(
            self,
            deployment,
            namespace,
            &Api::namespaced(self.api.clone(), namespace.name.as_str()),
            &account,
        )?;
        let result = (|| {
            objects::reconcile(
                self,
                deployment,
                namespace,
                &Api::namespaced(self.api.clone(), namespace.name.as_str()),
                &governing_service(deployment, HUB),
            )?;
            objects::reconcile(
                self,
                deployment,
                namespace,
                &Api::namespaced(self.api.clone(), namespace.name.as_str()),
                &claim(
                    deployment,
                    namespace,
                    "hub-state",
                    deployment.storage.hub_gib.ok_or_else(invalid)?,
                    false,
                ),
            )?;
            self.reconcile_system_workload(deployment, stateful)
        })();
        result.map_err(|mut error: KubernetesError| {
            error.may_have_mutated = true;
            error
        })
    }

    fn reconcile_system_workload(
        &self,
        deployment: &Deployment,
        mut desired: StatefulSet,
    ) -> Result<(), KubernetesError> {
        let namespace = &deployment.system_namespace;
        let api: Api<StatefulSet> = Api::namespaced(self.api.clone(), namespace.name.as_str());
        let name = desired.metadata.name.as_deref().ok_or_else(invalid)?;
        self.check_installation(deployment)?;
        let current = self.call("read system workload", false, api.get_opt(name))?;
        self.require_setup_available(namespace)?;
        if let Some(current) = current {
            objects::require_owned(&current.metadata, deployment, namespace)?;
            let replicas = current
                .spec
                .as_ref()
                .and_then(|spec| spec.replicas)
                .unwrap_or(1);
            if !(0..=1).contains(&replicas) {
                return Err(invalid());
            }
            // Repeating setup must not start an independently stopped Hub.
            desired.spec.as_mut().unwrap().replicas = Some(replicas);
            objects::patch_owned(self, deployment, namespace, &api, &desired, &current)?;
        } else {
            objects::reconcile(self, deployment, namespace, &api, &desired)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn system_workloads_keep_storage_and_authority_separate() {
        for architecture in [
            spacesuit_core::operations::TargetArchitecture::Arm64,
            spacesuit_core::operations::TargetArchitecture::Amd64,
        ] {
            assert_native_system_workloads(architecture);
        }
    }

    fn assert_native_system_workloads(
        architecture: spacesuit_core::operations::TargetArchitecture,
    ) {
        // TC-SEC-BACKEND-KUBERNETES-001 / K03 / K14.
        let mut value = crate::test_support::deployment();
        value["radioEnabled"] = true.into();
        value["architecture"] = serde_json::json!(architecture);
        value["images"]["hub"] = value["images"]["controller"].clone();
        value["storage"]["hubGiB"] = 1.into();
        value["resources"]["hub"] = value["resources"]["controller"].clone();
        value["controlTls"] =
            serde_json::json!({"controllerSecretName":"controller-tls", "hubSecretName":"hub-tls"});
        let deployment: Deployment = serde_json::from_value(value).unwrap();
        deployment.validate().unwrap();
        let config = configuration(&deployment).unwrap();
        let stored: Deployment =
            serde_json::from_str(&config.data.as_ref().unwrap()["deployment.json"]).unwrap();
        assert_eq!(stored, deployment);
        assert_eq!(config.immutable, Some(true));
        let controller = controller_workload(&deployment, &config)
            .spec
            .unwrap()
            .template
            .spec
            .unwrap();
        let hub = hub_workload(&deployment, "10.43.0.42:9443".parse().unwrap())
            .unwrap()
            .spec
            .unwrap()
            .template
            .spec
            .unwrap();
        for (pod, component) in [(&controller, CONTROLLER), (&hub, HUB)] {
            let mut selector = deployment.node_selector();
            selector.insert(
                "node-role.kubernetes.io/control-plane".into(),
                "true".into(),
            );
            assert_eq!(pod.node_selector, Some(selector));
            assert_eq!(pod.containers.len(), 1);
            assert_eq!(
                pod.automount_service_account_token,
                Some(component == CONTROLLER)
            );
            let authority = pod.containers[0].security_context.as_ref().unwrap();
            assert_eq!(authority.run_as_non_root, Some(true));
            assert_eq!(authority.allow_privilege_escalation, Some(false));
            assert_eq!(
                authority
                    .capabilities
                    .as_ref()
                    .unwrap()
                    .drop
                    .as_ref()
                    .unwrap(),
                &["ALL"]
            );
            let claims = pod
                .volumes
                .as_ref()
                .unwrap()
                .iter()
                .filter_map(|volume| volume.persistent_volume_claim.as_ref())
                .collect::<Vec<_>>();
            assert_eq!(claims.len(), 1);
            assert_eq!(claims[0].claim_name, format!("{component}-state"));
            let secrets = pod
                .volumes
                .as_ref()
                .unwrap()
                .iter()
                .filter_map(|volume| volume.secret.as_ref())
                .collect::<Vec<_>>();
            assert_eq!(secrets.len(), 1);
            assert_eq!(
                secrets[0].secret_name.as_deref(),
                Some(format!("{component}-tls").as_str())
            );
            let tls_mount = pod.containers[0]
                .volume_mounts
                .as_ref()
                .unwrap()
                .iter()
                .find(|mount| mount.name == "control-tls")
                .unwrap();
            assert_eq!(tls_mount.read_only, Some(true));
            assert_eq!(tls_mount.mount_path, CONTROL_TLS_DIRECTORY);
            assert_eq!(
                pod.containers[0].ports.as_ref().unwrap()[0].container_port,
                i32::from(CONTROL_PORT)
            );
        }
        assert_eq!(
            governing_service(&deployment, HUB)
                .spec
                .unwrap()
                .ports
                .unwrap()[0]
                .port,
            i32::from(CONTROL_PORT)
        );
        let command = hub.containers[0].command.as_ref().unwrap();
        assert!(
            command
                .windows(2)
                .any(|args| args == ["--control-address", "0.0.0.0:9443"])
        );
        assert_eq!(
            control_service(&deployment).spec.unwrap().type_.as_deref(),
            Some("ClusterIP")
        );
    }
}
