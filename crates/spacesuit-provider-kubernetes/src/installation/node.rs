use super::{labels, metadata, resources, security};
use crate::{Deployment, KubernetesError, KubernetesReason};
use k8s_openapi::{
    api::{
        apps::v1::{DaemonSet, DaemonSetSpec},
        core::v1::{
            ConfigMap, ConfigMapVolumeSource, Container, EmptyDirVolumeSource, EnvVar,
            EnvVarSource, ExecAction, HostPathVolumeSource, ObjectFieldSelector,
            PodSecurityContext, PodSpec, PodTemplateSpec, Probe, ServiceAccount, Toleration,
            Volume, VolumeMount,
        },
    },
    apimachinery::pkg::{
        api::resource::Quantity,
        apis::meta::v1::{LabelSelector, ObjectMeta},
    },
};
use spacesuit_core::{
    configuration::{Digest, canonical_json_bytes},
    environment::render_development_seccomp,
    operations::TargetArchitecture,
};
use std::collections::BTreeMap;

pub(crate) const DEFAULT_CAPABILITIES: [&str; 8] = [
    "CHOWN",
    "DAC_OVERRIDE",
    "FOWNER",
    "FSETID",
    "SETUID",
    "SETGID",
    "SETFCAP",
    "SYS_CHROOT",
];
pub(crate) const ENGINE: &str = "network-engine";
pub(super) const CONTROLLER_BINARY: &str = "/usr/local/bin/spacesuit-runtime-controller";

pub(crate) struct NodeInstallation {
    pub account: ServiceAccount,
    pub profile: ConfigMap,
    pub engine: DaemonSet,
}

pub(crate) fn node_profile(
    architecture: TargetArchitecture,
    kernel_release: &str,
) -> Result<(String, Digest), KubernetesError> {
    let profile = render_development_seccomp(architecture, kernel_release, &DEFAULT_CAPABILITIES)
        .map_err(|_| {
        KubernetesError::new(
            KubernetesReason::UnsupportedCapability,
            "node kernel cannot realize the shared sandbox profile",
        )
    })?;
    let digest = Digest::of_json(&profile).map_err(|_| {
        KubernetesError::new(
            KubernetesReason::StateIncompatible,
            "sandbox profile could not be canonicalized",
        )
    })?;
    let bytes = canonical_json_bytes(&profile).map_err(|_| {
        KubernetesError::new(
            KubernetesReason::StateIncompatible,
            "sandbox profile could not be canonicalized",
        )
    })?;
    Ok((
        String::from_utf8(bytes).expect("canonical JSON is UTF-8"),
        digest,
    ))
}

fn field(name: &str, path: &str) -> EnvVar {
    EnvVar {
        name: name.into(),
        value_from: Some(EnvVarSource {
            field_ref: Some(ObjectFieldSelector {
                api_version: Some("v1".into()),
                field_path: path.into(),
            }),
            ..Default::default()
        }),
        ..Default::default()
    }
}

pub(super) fn mount(name: &str, path: &str, read_only: bool) -> VolumeMount {
    VolumeMount {
        name: name.into(),
        mount_path: path.into(),
        read_only: Some(read_only),
        ..Default::default()
    }
}

impl NodeInstallation {
    pub fn new(deployment: &Deployment, profile: String) -> Result<Self, KubernetesError> {
        let parsed: serde_json::Value = serde_json::from_str(&profile).map_err(|_| {
            KubernetesError::new(
                KubernetesReason::StateIncompatible,
                "node profile is malformed",
            )
        })?;
        let digest = Digest::of_json(&parsed).map_err(|_| {
            KubernetesError::new(
                KubernetesReason::StateIncompatible,
                "node profile could not be canonicalized",
            )
        })?;
        if digest != deployment.default_runtime.seccomp.profile_digest {
            return Err(KubernetesError::new(
                KubernetesReason::TargetMismatch,
                "node profile differs from installation qualification",
            ));
        }
        let selected = &deployment.network_engine;
        let profile_name = format!("codex-profile-{}", &digest.as_str()[7..31]);
        let profile_map = ConfigMap {
            metadata: metadata(deployment, &selected.namespace, &profile_name, ENGINE),
            immutable: Some(true),
            data: Some(BTreeMap::from([("codex.json".into(), profile)])),
            ..Default::default()
        };
        let mut profile_mount = mount("node-profile", "/etc/spacesuit/node-profile.json", true);
        profile_mount.sub_path = Some("spacesuit/codex.json".into());
        let mut namespaces = mount("namespaces", "/run/netns", true);
        namespaces.mount_propagation = Some("HostToContainer".into());
        let health = ExecAction {
            command: Some(
                [CONTROLLER_BINARY, "network-engine", "health"]
                    .map(String::from)
                    .to_vec(),
            ),
        };
        let engine = Container {
            name: ENGINE.into(),
            image: Some(selected.image.as_str().into()),
            image_pull_policy: Some("IfNotPresent".into()),
            command: Some(
                [CONTROLLER_BINARY, "network-engine", "serve"]
                    .map(String::from)
                    .to_vec(),
            ),
            security_context: Some(security(1000, &["NET_ADMIN", "SYS_ADMIN"])),
            resources: Some(resources(selected.resources)),
            env: Some(vec![
                field("SPACESUIT_POD_UID", "metadata.uid"),
                field("SPACESUIT_NODE_NAME", "spec.nodeName"),
                EnvVar {
                    name: "SPACESUIT_RUNTIME_ID".into(),
                    value: Some(deployment.runtime_id.to_string()),
                    ..Default::default()
                },
                EnvVar {
                    name: "SPACESUIT_ENGINE_NAMESPACE_UID".into(),
                    value: Some(selected.namespace.uid.as_str().into()),
                    ..Default::default()
                },
                EnvVar {
                    name: "SPACESUIT_WORKLOAD_NAMESPACE_UID".into(),
                    value: Some(deployment.workload_namespace.uid.as_str().into()),
                    ..Default::default()
                },
                EnvVar {
                    name: "SPACESUIT_MAX_NETWORK_TARGETS".into(),
                    value: Some((2 * deployment.quotas.max_running_environments).to_string()),
                    ..Default::default()
                },
                EnvVar {
                    name: "SPACESUIT_PROFILE_DIGEST".into(),
                    value: Some(digest.to_string()),
                    ..Default::default()
                },
                EnvVar {
                    name: "SPACESUIT_CLUSTER_NETWORK".into(),
                    value: Some(serde_json::to_string(&deployment.network).map_err(|_| {
                        KubernetesError::new(
                            KubernetesReason::StateIncompatible,
                            "cluster network inventory cannot be encoded",
                        )
                    })?),
                    ..Default::default()
                },
            ]),
            volume_mounts: Some(vec![
                namespaces,
                profile_mount,
                mount("scratch", "/run/spacesuit", false),
            ]),
            readiness_probe: Some(Probe {
                exec: Some(health.clone()),
                period_seconds: Some(1),
                timeout_seconds: Some(2),
                failure_threshold: Some(3),
                ..Default::default()
            }),
            liveness_probe: Some(Probe {
                exec: Some(health),
                period_seconds: Some(10),
                timeout_seconds: Some(2),
                failure_threshold: Some(3),
                ..Default::default()
            }),
            ..Default::default()
        };
        let install = Container {
            name: "install-sandbox-profile".into(),
            // The ordinary Controller image contains the same executable with
            // no file capabilities. The installer has only DAC_OVERRIDE and
            // must not execute the engine's NET_ADMIN/SYS_ADMIN-marked file.
            image: Some(deployment.images.controller.as_str().into()),
            image_pull_policy: Some("IfNotPresent".into()),
            command: Some(
                [CONTROLLER_BINARY, "network-engine", "install-profile"]
                    .map(String::from)
                    .to_vec(),
            ),
            security_context: Some(security(0, &["DAC_OVERRIDE"])),
            resources: Some(resources(selected.resources)),
            env: Some(vec![EnvVar {
                name: "SPACESUIT_PROFILE_DIGEST".into(),
                value: Some(digest.to_string()),
                ..Default::default()
            }]),
            volume_mounts: Some(vec![
                mount("node-profile", "/node-profile", false),
                mount("profile-input", "/profile-input", true),
            ]),
            ..Default::default()
        };
        let pod = PodSpec {
            service_account_name: Some(selected.service_account_name.as_str().into()),
            automount_service_account_token: Some(false),
            enable_service_links: Some(false),
            host_pid: Some(false),
            host_network: Some(false),
            host_ipc: Some(false),
            containers: vec![engine],
            init_containers: Some(vec![install]),
            security_context: Some(PodSecurityContext {
                fs_group: Some(1000),
                ..Default::default()
            }),
            node_selector: Some(deployment.node_selector()),
            // Preparation includes control-plane and newly added eligible nodes.
            tolerations: Some(vec![Toleration {
                operator: Some("Exists".into()),
                ..Default::default()
            }]),
            volumes: Some(vec![
                Volume {
                    name: "namespaces".into(),
                    host_path: Some(HostPathVolumeSource {
                        path: selected.namespace_directory.clone(),
                        type_: Some("DirectoryOrCreate".into()),
                    }),
                    ..Default::default()
                },
                Volume {
                    name: "node-profile".into(),
                    host_path: Some(HostPathVolumeSource {
                        path: selected.profile_directory.clone(),
                        type_: Some("DirectoryOrCreate".into()),
                    }),
                    ..Default::default()
                },
                Volume {
                    name: "profile-input".into(),
                    config_map: Some(ConfigMapVolumeSource {
                        name: profile_name,
                        default_mode: Some(0o444),
                        ..Default::default()
                    }),
                    ..Default::default()
                },
                Volume {
                    name: "scratch".into(),
                    empty_dir: Some(EmptyDirVolumeSource {
                        medium: Some("Memory".into()),
                        size_limit: Some(Quantity("16Mi".into())),
                    }),
                    ..Default::default()
                },
            ]),
            ..Default::default()
        };
        let selector = labels(deployment, ENGINE);
        Ok(Self {
            account: ServiceAccount {
                metadata: metadata(
                    deployment,
                    &selected.namespace,
                    selected.service_account_name.as_str(),
                    ENGINE,
                ),
                automount_service_account_token: Some(false),
                ..Default::default()
            },
            profile: profile_map,
            engine: DaemonSet {
                metadata: metadata(deployment, &selected.namespace, ENGINE, ENGINE),
                spec: Some(DaemonSetSpec {
                    selector: LabelSelector {
                        match_labels: Some(selector.clone()),
                        ..Default::default()
                    },
                    template: PodTemplateSpec {
                        metadata: Some(ObjectMeta {
                            labels: Some(selector),
                            annotations: metadata(deployment, &selected.namespace, ENGINE, ENGINE)
                                .annotations,
                            ..Default::default()
                        }),
                        spec: Some(pod),
                    },
                    revision_history_limit: Some(1),
                    ..Default::default()
                }),
                ..Default::default()
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn node_preparation_separates_the_profile_writer_from_the_normal_engine() {
        for architecture in [TargetArchitecture::Arm64, TargetArchitecture::Amd64] {
            assert_native_node_preparation(architecture);
        }
    }

    fn assert_native_node_preparation(architecture: TargetArchitecture) {
        // TC-SEC-BACKEND-KUBERNETES-001: the declared authority is also checked
        // against actual process capability sets by live installation acceptance.
        let mut deployment: Deployment =
            serde_json::from_value(crate::test_support::deployment()).unwrap();
        deployment.architecture = Some(architecture);
        let (profile, digest) = node_profile(deployment.architecture(), "6.18").unwrap();
        deployment.default_runtime.seccomp.profile_digest = digest;
        let objects = NodeInstallation::new(&deployment, profile).unwrap();
        assert_eq!(objects.account.automount_service_account_token, Some(false));
        assert_eq!(objects.profile.immutable, Some(true));
        let pod = objects.engine.spec.unwrap().template.spec.unwrap();
        assert_eq!(pod.node_selector, Some(deployment.node_selector()));
        assert_eq!(pod.containers.len(), 1);
        assert_eq!(
            (pod.host_network, pod.host_pid, pod.host_ipc),
            (Some(false), Some(false), Some(false))
        );
        assert_eq!(pod.automount_service_account_token, Some(false));
        let engine = &pod.containers[0];
        let authority = engine.security_context.as_ref().unwrap();
        assert_eq!(authority.run_as_user, Some(1000));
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
        assert_eq!(
            authority
                .capabilities
                .as_ref()
                .unwrap()
                .add
                .as_ref()
                .unwrap(),
            &["NET_ADMIN", "SYS_ADMIN"]
        );
        assert!(engine.ports.is_none());
        assert!(
            engine
                .volume_mounts
                .as_ref()
                .unwrap()
                .iter()
                .filter(|mount| mount.name != "scratch")
                .all(|mount| mount.read_only == Some(true))
        );
        let writer = &pod.init_containers.as_ref().unwrap()[0];
        let writable = writer
            .volume_mounts
            .as_ref()
            .unwrap()
            .iter()
            .filter(|mount| mount.read_only == Some(false))
            .map(|mount| mount.name.as_str())
            .collect::<Vec<_>>();
        assert_eq!(writable, ["node-profile"]);
        assert_eq!(
            writer
                .security_context
                .as_ref()
                .unwrap()
                .capabilities
                .as_ref()
                .unwrap()
                .add
                .as_ref()
                .unwrap(),
            &["DAC_OVERRIDE"]
        );
        assert_eq!(
            pod.volumes
                .unwrap()
                .iter()
                .filter(|volume| volume.host_path.is_some())
                .count(),
            2
        );
    }
}
