//! Native owner's private administration and independent Hub scale effects,
//! plus the Controller's two exact-name reads for current Hub ingress.
use super::{
    CONTROLLER,
    maintenance::{maintenance, require_controller_workload},
    objects,
    workloads::{
        ADMIN_SOCKET, CONTROL_SERVICE, CONTROLLER_BINARY, CONTROLLER_COMMAND, DEPLOYMENT_FILE, HUB,
        HUB_BINARY, MAINTENANCE_COMMAND,
    },
};
use crate::{
    Deployment, KubernetesClient, KubernetesError, KubernetesReason, KubernetesStream, ObjectName,
    PodSelection,
};
use k8s_openapi::api::{
    apps::v1::StatefulSet,
    core::v1::{Pod, Service},
};
use kube::Api;
use spacesuit_core::{
    backend::{CapturedExecResult, RuntimeConnection, RuntimeServiceStatus},
    network_control::{IpAddress, NetworkId, PrivateControlIngress, RealizedPrivateControlIngress},
    process::CancellationToken,
    runtime_control::MAX_PREPARED_PROJECT_BYTES,
};
use std::time::{Duration, Instant};
use zeroize::Zeroizing;

const CONTROLLER_ADMIN_ARGUMENTS: [&str; 6] = [
    CONTROLLER_BINARY,
    "admin",
    "--socket",
    ADMIN_SOCKET,
    "--deployment",
    DEPLOYMENT_FILE,
];

pub(super) fn unavailable() -> KubernetesError {
    KubernetesError::new(
        KubernetesReason::StateIncompatible,
        "selected system workload is absent, changed or unavailable",
    )
}

fn selected_pod(
    deployment: &Deployment,
    component: &str,
    workload: &StatefulSet,
    pod: Pod,
) -> Result<PodSelection, KubernetesError> {
    objects::require_owned(&workload.metadata, deployment, &deployment.system_namespace)?;
    let image = match component {
        CONTROLLER => &deployment.images.controller,
        HUB if deployment.radio_enabled => {
            deployment.images.hub.as_ref().ok_or_else(unavailable)?
        }
        _ => return Err(unavailable()),
    };
    let spec = workload.spec.as_ref().ok_or_else(unavailable)?;
    let pod_spec = pod.spec.as_ref().ok_or_else(unavailable)?;
    if workload.metadata.name.as_deref() != Some(component)
        || workload.metadata.namespace.as_deref() != Some(deployment.system_namespace.name.as_str())
        || spec.replicas.unwrap_or(1) != 1
        || pod.metadata.name.as_deref() != Some(format!("{component}-0").as_str())
        || pod_spec.containers.len() != 1
        || pod_spec.containers[0].name != component
        || pod_spec.containers[0].image.as_deref() != Some(image.as_str())
        || !pod
            .metadata
            .owner_references
            .as_ref()
            .is_some_and(|owners| {
                owners.iter().any(|owner| {
                    owner.api_version == "apps/v1"
                        && owner.kind == "StatefulSet"
                        && owner.name == component
                        && Some(&owner.uid) == workload.metadata.uid.as_ref()
                        && owner.controller == Some(true)
                })
            })
    {
        return Err(unavailable());
    }
    crate::transport::select(
        deployment,
        &deployment.system_namespace,
        pod,
        &ObjectName::new(component)?,
    )
}

fn system_pod_status(
    deployment: &Deployment,
    component: &str,
    workload: &StatefulSet,
    pod: Option<&Pod>,
) -> Result<RuntimeServiceStatus, KubernetesError> {
    let namespace = &deployment.system_namespace;
    let replicas = workload
        .spec
        .as_ref()
        .ok_or_else(unavailable)?
        .replicas
        .unwrap_or(1);
    let Some(pod) = pod else {
        return Ok(if replicas == 0 {
            RuntimeServiceStatus::Stopped
        } else {
            RuntimeServiceStatus::Starting
        });
    };
    if !pod
        .metadata
        .annotations
        .as_ref()
        .is_some_and(|annotations| {
            annotations
                .get(super::RUNTIME_ANNOTATION)
                .map(String::as_str)
                == Some(deployment.runtime_id.as_str())
                && annotations
                    .get(super::NAMESPACE_ANNOTATION)
                    .map(String::as_str)
                    == Some(namespace.uid.as_str())
        })
        || !pod
            .metadata
            .owner_references
            .as_ref()
            .is_some_and(|owners| {
                owners.len() == 1
                    && owners[0].controller == Some(true)
                    && owners[0].kind == "StatefulSet"
                    && owners[0].name == component
                    && Some(&owners[0].uid) == workload.metadata.uid.as_ref()
            })
    {
        return Err(unavailable());
    }
    if replicas == 0 || pod.metadata.deletion_timestamp.is_some() {
        return Ok(RuntimeServiceStatus::Stopping);
    }
    let container = pod
        .status
        .as_ref()
        .and_then(|status| status.container_statuses.as_ref())
        .and_then(|containers| {
            containers
                .iter()
                .find(|container| container.name == component)
        });
    let Some(container) = container else {
        return Ok(RuntimeServiceStatus::Starting);
    };
    if container
        .state
        .as_ref()
        .is_some_and(|state| state.terminated.is_some())
    {
        return Ok(RuntimeServiceStatus::Unhealthy);
    }
    if !container.ready {
        return Ok(RuntimeServiceStatus::Starting);
    }
    if component == CONTROLLER
        && pod
            .spec
            .as_ref()
            .and_then(|spec| spec.containers.first())
            .and_then(|container| container.command.as_deref())
            .is_none_or(|command| command != CONTROLLER_COMMAND)
    {
        return Ok(RuntimeServiceStatus::Unhealthy);
    }
    selected_pod(deployment, component, workload, pod.clone())?;
    Ok(RuntimeServiceStatus::Healthy)
}

fn selected_controller(
    deployment: &Deployment,
    workload: &StatefulSet,
    pod: Pod,
    maintenance: bool,
) -> Result<PodSelection, KubernetesError> {
    require_controller_workload(deployment, workload)?;
    let expected = if maintenance {
        &MAINTENANCE_COMMAND[..]
    } else {
        &CONTROLLER_COMMAND[..]
    };
    let template = workload
        .spec
        .as_ref()
        .and_then(|spec| spec.template.spec.as_ref())
        .ok_or_else(unavailable)?;
    let actual = pod.spec.as_ref().ok_or_else(unavailable)?;
    if [template, actual].iter().any(|spec| {
        spec.containers.len() != 1
            || spec.containers[0]
                .command
                .as_deref()
                .is_none_or(|command| command != expected)
    }) {
        return Err(unavailable());
    }
    selected_pod(deployment, CONTROLLER, workload, pod)
}

fn hub_ingress_binding(
    deployment: &Deployment,
    workload: &StatefulSet,
    pod: Pod,
) -> Result<Vec<RealizedPrivateControlIngress>, KubernetesError> {
    let status = pod.status.as_ref().ok_or_else(unavailable)?;
    if !status.conditions.as_ref().is_some_and(|conditions| {
        conditions
            .iter()
            .any(|condition| condition.type_ == "Ready" && condition.status == "True")
    }) || !status
        .container_statuses
        .as_ref()
        .is_some_and(|containers| {
            containers
                .iter()
                .any(|container| container.name == HUB && container.ready)
        })
    {
        return Err(unavailable());
    }
    let addresses = status
        .pod_ips
        .as_ref()
        .ok_or_else(unavailable)?
        .iter()
        .map(|ip| {
            IpAddress::parse(if ip.ip.contains(':') { "ipv6" } else { "ipv4" }, &ip.ip)
                .map_err(|_| unavailable())
        })
        .collect::<Result<std::collections::BTreeSet<_>, _>>()?;
    if addresses.is_empty() {
        return Err(unavailable());
    }
    let selected = selected_pod(deployment, HUB, workload, pod)?;
    let provider_handle = NetworkId::new(selected.uid.as_str()).map_err(|_| unavailable())?;
    let route = PrivateControlIngress::radio_hub_ssh().map_err(|_| unavailable())?;
    addresses
        .into_iter()
        .map(|source_address| {
            let binding = RealizedPrivateControlIngress {
                route_id: route.route_id.clone(),
                peer: route.peer,
                protocol: route.protocol,
                environment_port: route.environment_port,
                identity_binding: route.identity_binding,
                source_address,
                provider_handle: provider_handle.clone(),
            };
            binding
                .validate_against(&route)
                .map_err(|_| unavailable())?;
            Ok(binding)
        })
        .collect()
}

impl KubernetesClient {
    pub fn hub_status(
        &self,
        deployment: &Deployment,
    ) -> Result<RuntimeServiceStatus, KubernetesError> {
        if !deployment.radio_enabled {
            return Ok(RuntimeServiceStatus::Absent);
        }
        self.system_status(deployment, HUB)
    }

    pub fn controller_status(
        &self,
        deployment: &Deployment,
    ) -> Result<RuntimeServiceStatus, KubernetesError> {
        self.system_status(deployment, CONTROLLER)
    }

    fn system_status(
        &self,
        deployment: &Deployment,
        component: &str,
    ) -> Result<RuntimeServiceStatus, KubernetesError> {
        self.check_installation(deployment)?;
        let namespace = &deployment.system_namespace;
        let workloads: Api<StatefulSet> =
            Api::namespaced(self.api.clone(), namespace.name.as_str());
        let pods: Api<Pod> = Api::namespaced(self.api.clone(), namespace.name.as_str());
        let workload = self.call(
            "read system service state",
            false,
            workloads.get_opt(component),
        )?;
        let Some(workload) = workload else {
            return Ok(RuntimeServiceStatus::Absent);
        };
        objects::require_owned(&workload.metadata, deployment, namespace)?;
        let replicas = workload
            .spec
            .as_ref()
            .ok_or_else(unavailable)?
            .replicas
            .unwrap_or(1);
        if !(0..=1).contains(&replicas) {
            return Err(unavailable());
        }
        let pod = self.call(
            "read system service Pod",
            false,
            pods.get_opt(&format!("{component}-0")),
        )?;
        let status = system_pod_status(deployment, component, &workload, pod.as_ref())?;
        if status == RuntimeServiceStatus::Healthy {
            self.check_installation(deployment)?;
        }
        Ok(status)
    }

    /// Bind the declared private route to the current owned, ready Hub Pod.
    /// This path uses only the Controller's exact-name system reads.
    pub fn hub_ingress(
        &self,
        deployment: &Deployment,
    ) -> Result<Vec<RealizedPrivateControlIngress>, KubernetesError> {
        if !deployment.radio_enabled {
            return Err(unavailable());
        }
        let (workload, pod) = self.read_system_pod(deployment, HUB)?;
        hub_ingress_binding(deployment, &workload, pod)
    }

    /// Setup checks the actual private Hub protocol without exporting service
    /// credentials. Repeated setup also accepts a confirmed independently stopped
    /// Hub; it never changes that replica intent merely to obtain readiness.
    pub fn check_hub_readiness(&self, deployment: &Deployment) -> Result<(), KubernetesError> {
        self.check_installation(deployment)?;
        if !deployment.radio_enabled {
            return Ok(());
        }
        let namespace = &deployment.system_namespace;
        let workloads: Api<StatefulSet> =
            Api::namespaced(self.api.clone(), namespace.name.as_str());
        let workload = self.call("read Hub readiness intent", false, workloads.get(HUB))?;
        objects::require_owned(&workload.metadata, deployment, namespace)?;
        let pods: Api<Pod> = Api::namespaced(self.api.clone(), namespace.name.as_str());
        if crate::resources::compute_stopped(&workload) {
            if self
                .call("confirm stopped Hub absence", false, pods.get_opt("hub-0"))?
                .is_none()
            {
                return self.check_installation(deployment);
            }
            return Err(unavailable());
        }
        let hub = self.select_system_pod(deployment, HUB)?;
        let controller = self.select_system_pod(deployment, CONTROLLER)?;
        let services: Api<Service> = Api::namespaced(self.api.clone(), namespace.name.as_str());
        let service = self.call(
            "read private Controller Service",
            false,
            services.get(CONTROL_SERVICE),
        )?;
        objects::require_owned(&service.metadata, deployment, namespace)?;
        let address: std::net::Ipv4Addr = service
            .spec
            .as_ref()
            .and_then(|spec| spec.cluster_ip.as_deref())
            .ok_or_else(unavailable)?
            .parse()
            .map_err(|_| unavailable())?;
        let address = std::net::SocketAddr::from((address, crate::CONTROL_PORT));
        let result = self.exec_captured(
            deployment,
            &controller,
            &[
                CONTROLLER_BINARY,
                "health",
                "--admin-socket",
                ADMIN_SOCKET,
                "--deployment",
                DEPLOYMENT_FILE,
            ]
            .map(String::from),
            Zeroizing::new(Vec::new()),
            4096,
            Duration::from_secs(10),
            CancellationToken::default(),
        )?;
        if result.exit_code != Some(0) {
            return Err(KubernetesError::new(
                KubernetesReason::StateIncompatible,
                "Controller-to-Hub authenticated readiness failed",
            ));
        }
        let reverse = self.exec_captured(
            deployment,
            &hub,
            &[
                HUB_BINARY,
                "health",
                "--controller-address",
                &address.to_string(),
                "--controller-installation",
                deployment.target_fingerprint()?.as_str(),
                "--controller-tls-directory",
                crate::CONTROL_TLS_DIRECTORY,
            ]
            .map(String::from),
            Zeroizing::new(Vec::new()),
            4096,
            Duration::from_secs(10),
            CancellationToken::default(),
        )?;
        if reverse.exit_code != Some(0) {
            return Err(KubernetesError::new(
                KubernetesReason::StateIncompatible,
                "Hub-to-Controller authenticated readiness failed",
            ));
        }
        if self.select_system_pod(deployment, HUB)? != hub
            || self.select_system_pod(deployment, CONTROLLER)? != controller
            || self
                .call(
                    "confirm private Controller Service",
                    false,
                    services.get(CONTROL_SERVICE),
                )?
                .metadata
                .uid
                != service.metadata.uid
        {
            return Err(unavailable());
        }
        Ok(())
    }

    /// Changes only the Hub replica intent. Shared setup observes Pod termination
    /// or readiness before reporting completion; its independent claim survives.
    pub fn set_hub_running(
        &self,
        deployment: &Deployment,
        running: bool,
    ) -> Result<(), KubernetesError> {
        self.check_installation(deployment)?;
        if running {
            self.require_setup_available(&deployment.system_namespace)?;
        }
        if !deployment.radio_enabled {
            return Err(KubernetesError::new(
                KubernetesReason::UnsupportedCapability,
                "Radio is not provisioned in this installation",
            ));
        }
        let namespace = &deployment.system_namespace;
        let api: Api<StatefulSet> = Api::namespaced(self.api.clone(), namespace.name.as_str());
        let current = self
            .call("read Hub workload", false, api.get_opt(HUB))?
            .ok_or_else(unavailable)?;
        objects::require_owned(&current.metadata, deployment, namespace)?;
        if running {
            self.require_setup_available(namespace)?;
        }
        let replicas = current
            .spec
            .as_ref()
            .ok_or_else(unavailable)?
            .replicas
            .unwrap_or(1);
        if !(0..=1).contains(&replicas) {
            return Err(unavailable());
        }
        if replicas == i32::from(running) {
            self.check_installation(deployment)?;
            return Ok(());
        }
        let mut desired = current.clone();
        desired.spec.as_mut().unwrap().replicas = Some(i32::from(running));
        desired.status = None;
        desired.metadata.managed_fields = None;
        objects::patch_owned(self, deployment, namespace, &api, &desired, &current)?;
        Ok(())
    }

    fn select_system_pod(
        &self,
        deployment: &Deployment,
        component: &str,
    ) -> Result<PodSelection, KubernetesError> {
        let (workload, pod) = self.read_system_pod(deployment, component)?;
        selected_pod(deployment, component, &workload, pod)
    }

    pub(super) fn read_system_pod(
        &self,
        deployment: &Deployment,
        component: &str,
    ) -> Result<(StatefulSet, Pod), KubernetesError> {
        self.check_installation(deployment)?;
        let (workload, pod) = self.read_system_objects(deployment, component)?;
        let pod = pod.ok_or_else(unavailable)?;
        self.check_installation(deployment)?;
        Ok((workload, pod))
    }

    fn read_system_objects(
        &self,
        deployment: &Deployment,
        component: &str,
    ) -> Result<(StatefulSet, Option<Pod>), KubernetesError> {
        let mut timing = spacesuit_core::backend::RuntimePhaseTiming::new(
            &deployment.runtime_id,
            "kubernetes.system-workload-read",
        );
        let namespace = &deployment.system_namespace;
        let workloads: Api<StatefulSet> =
            Api::namespaced(self.api.clone(), namespace.name.as_str());
        let workload = self
            .call(
                "read selected system workload",
                false,
                workloads.get_opt(component),
            )?
            .ok_or_else(unavailable)?;
        timing.next("kubernetes.system-pod-read");
        let pods: Api<Pod> = Api::namespaced(self.api.clone(), namespace.name.as_str());
        let pod = self.call(
            "read selected system Pod",
            false,
            pods.get_opt(&format!("{component}-0")),
        )?;
        Ok((workload, pod))
    }

    fn system_admin_stream(
        &self,
        deployment: &Deployment,
        component: &str,
        argv: &[String],
    ) -> Result<KubernetesStream, KubernetesError> {
        let selected = self.select_system_pod(deployment, component)?;
        let mut stream = self.exec_stream(deployment, &selected, argv, true, false)?;
        let confirmed = self
            .select_system_pod(deployment, component)
            .and_then(|current| {
                if current == selected {
                    Ok(())
                } else {
                    Err(unavailable())
                }
            });
        if let Err(mut error) = confirmed {
            stream.terminate();
            error.may_have_mutated = true;
            return Err(error);
        }
        Ok(stream)
    }

    /// Finite native administration through the existing private socket client.
    /// Input, diagnostics and reply share the existing administration bounds;
    /// no request contents enter argv, and a lost reply is never retried here.
    pub fn exchange_controller_admin(
        &self,
        deployment: &Deployment,
        body: Zeroizing<Vec<u8>>,
        allow_start: bool,
        cancellation: CancellationToken,
    ) -> Result<CapturedExecResult, KubernetesError> {
        self.exchange_controller(
            deployment,
            body,
            &CONTROLLER_ADMIN_ARGUMENTS,
            false,
            allow_start,
            cancellation,
        )
    }

    /// Owner-only execution against retained state while the serving process is
    /// absent. The same state lock serializes these requests across native owners.
    pub fn exchange_controller_admin_once(
        &self,
        deployment: &Deployment,
        body: Zeroizing<Vec<u8>>,
        cancellation: CancellationToken,
    ) -> Result<CapturedExecResult, KubernetesError> {
        self.exchange_controller(
            deployment,
            body,
            &[
                CONTROLLER_BINARY,
                "admin-once",
                "--deployment",
                DEPLOYMENT_FILE,
            ],
            true,
            false,
            cancellation,
        )
    }

    pub fn exchange_controller_request_once(
        &self,
        deployment: &Deployment,
        body: Zeroizing<Vec<u8>>,
        cancellation: CancellationToken,
    ) -> Result<CapturedExecResult, KubernetesError> {
        self.exchange_controller(
            deployment,
            body,
            &[
                CONTROLLER_BINARY,
                "request-once",
                "--deployment",
                DEPLOYMENT_FILE,
            ],
            true,
            false,
            cancellation,
        )
    }

    pub fn exchange_controller_request(
        &self,
        deployment: &Deployment,
        body: Zeroizing<Vec<u8>>,
        allow_start: bool,
        cancellation: CancellationToken,
    ) -> Result<CapturedExecResult, KubernetesError> {
        self.exchange_controller(
            deployment,
            body,
            &[CONTROLLER_BINARY, "request"],
            false,
            allow_start,
            cancellation,
        )
    }

    pub(super) fn select_controller(
        &self,
        deployment: &Deployment,
        maintenance: bool,
    ) -> Result<PodSelection, KubernetesError> {
        let (workload, pod) = self.read_system_pod(deployment, CONTROLLER)?;
        selected_controller(deployment, &workload, pod, maintenance)
    }

    fn select_controller_for_exchange(
        &self,
        deployment: &Deployment,
        maintenance_mode: bool,
        allow_start: bool,
    ) -> Result<PodSelection, KubernetesError> {
        let mut timing = spacesuit_core::backend::RuntimePhaseTiming::new(
            &deployment.runtime_id,
            "native.controller-installation-check",
        );
        self.check_installation(deployment)?;
        timing.next("native.controller-setup-check");
        if allow_start {
            self.require_setup_available(&deployment.system_namespace)?;
        }
        timing.next("native.controller-object-read");
        let (workload, pod) = self.read_system_objects(deployment, CONTROLLER)?;
        timing.next("native.controller-running-selection");
        require_controller_workload(deployment, &workload)?;
        if !allow_start {
            return selected_controller(
                deployment,
                &workload,
                pod.ok_or_else(unavailable)?,
                maintenance_mode,
            );
        }
        let start = maintenance(&workload)
            || workload.spec.as_ref().ok_or_else(unavailable)?.replicas == Some(0);
        if start {
            self.start_controller(deployment)?;
        } else {
            match system_pod_status(deployment, CONTROLLER, &workload, pod.as_ref())? {
                RuntimeServiceStatus::Healthy => {
                    return selected_controller(
                        deployment,
                        &workload,
                        pod.ok_or_else(unavailable)?,
                        false,
                    );
                }
                RuntimeServiceStatus::Starting => {}
                _ => return Err(unavailable()),
            }
        }
        // Only a permitted start or an already Starting workload reaches this
        // wait. The request has not entered stdin, and selection is fresh after it.
        let deadline = Instant::now() + Duration::from_secs(180);
        let selected = (|| loop {
            match self.controller_status(deployment)? {
                RuntimeServiceStatus::Healthy => return self.select_controller(deployment, false),
                RuntimeServiceStatus::Starting if Instant::now() < deadline => {
                    std::thread::sleep(Duration::from_millis(250));
                }
                _ => return Err(unavailable()),
            }
        })();
        selected.map_err(|mut error| {
            error.may_have_mutated |= start;
            error
        })
    }

    fn exchange_controller(
        &self,
        deployment: &Deployment,
        body: Zeroizing<Vec<u8>>,
        argv: &[&str],
        maintenance: bool,
        allow_start: bool,
        cancellation: CancellationToken,
    ) -> Result<CapturedExecResult, KubernetesError> {
        let mut timing = spacesuit_core::backend::RuntimePhaseTiming::new(
            &deployment.runtime_id,
            "native.controller-selection",
        );
        if body.is_empty() || body.len() > MAX_PREPARED_PROJECT_BYTES {
            return Err(KubernetesError::new(
                KubernetesReason::StateIncompatible,
                "Controller administration exceeds its input bound",
            ));
        }
        let selected = self.select_controller_for_exchange(deployment, maintenance, allow_start)?;
        timing.next("native.controller-exchange");
        let result = self.exec_captured_owner_exchange(
            deployment,
            &selected,
            &argv
                .iter()
                .map(|argument| (*argument).to_owned())
                .collect::<Vec<_>>(),
            body,
            4 * 1024 * 1024,
            Duration::from_secs(120),
            cancellation,
        )?;
        if result.exit_code.is_none() {
            return Err(KubernetesError {
                reason: KubernetesReason::ApiUnavailable,
                detail: "Controller administration reply has no confirmed process status",
                may_have_mutated: true,
            });
        }
        timing.next("native.controller-acceptance");
        // A successful exec exit is insufficient if the selected workload or
        // Pod changed during the exchange. Shared reconciliation owns recovery.
        self.read_system_objects(deployment, CONTROLLER)
            .and_then(|(workload, pod)| {
                let current = selected_controller(
                    deployment,
                    &workload,
                    pod.ok_or_else(unavailable)?,
                    maintenance,
                )?;
                if current == selected {
                    self.check_installation(deployment)?;
                    Ok(result)
                } else {
                    Err(unavailable())
                }
            })
            .map_err(|mut error| {
                error.may_have_mutated = true;
                error
            })
    }

    /// Owner access for the existing closed Hub actions. The in-cluster
    /// Controller's service account cannot use this owner administration path.
    pub fn exchange_hub_admin(
        &self,
        deployment: &Deployment,
        action: &str,
        body: Zeroizing<Vec<u8>>,
        cancellation: CancellationToken,
    ) -> Result<CapturedExecResult, KubernetesError> {
        use spacesuit_core::runtime_control::hub_control::{MAX_BODY_BYTES, MAX_RESPONSE_BYTES};
        validate_hub_action(action)?;
        if body.len() > MAX_BODY_BYTES {
            return Err(unavailable());
        }
        let selected = self.select_system_pod(deployment, HUB)?;
        let result = self.exec_captured(
            deployment,
            &selected,
            &[HUB_BINARY.into(), "admin".into(), action.into()],
            body,
            MAX_RESPONSE_BYTES + 8192,
            Duration::from_secs(120),
            cancellation,
        )?;
        if result.exit_code.is_none() {
            return Err(KubernetesError {
                reason: KubernetesReason::ApiUnavailable,
                detail: "Hub administration reply has no confirmed process status",
                may_have_mutated: true,
            });
        }
        self.select_system_pod(deployment, HUB)
            .and_then(|current| {
                if current == selected {
                    Ok(result)
                } else {
                    Err(unavailable())
                }
            })
            .map_err(|mut error| {
                error.may_have_mutated = true;
                error
            })
    }

    pub fn hub_admin_stream(
        &self,
        deployment: &Deployment,
        action: &str,
    ) -> Result<KubernetesStream, KubernetesError> {
        validate_hub_action(action)?;
        self.system_admin_stream(
            deployment,
            HUB,
            &[HUB_BINARY.into(), "admin".into(), action.into()],
        )
    }
}

fn validate_hub_action(action: &str) -> Result<(), KubernetesError> {
    if action.is_empty()
        || action.len() > 64
        || !action
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte == b'-')
    {
        return Err(unavailable());
    }
    Ok(())
}

#[cfg(test)]
#[path = "control_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "admin_exchange_tests.rs"]
mod admin_exchange_tests;
