use crate::{Deployment, KubernetesError, KubernetesReason, NamespaceBinding, RuntimeConnection};
use futures_util::{StreamExt, pin_mut};
use k8s_openapi::api::core::v1::Namespace;
use kube::{
    Api, Client, Config, Resource,
    api::{ListParams, WatchParams},
    config::{KubeConfigOptions, Kubeconfig},
};
use serde::de::DeserializeOwned;
use spacesuit_core::host_control::Id;
use std::{fmt::Debug, future::Future, io::Write as _, sync::OnceLock, time::Duration};
use tokio::runtime::{Builder, Runtime};

pub(crate) const API_DEADLINE: Duration = Duration::from_secs(30);

fn api_failure(
    error: &kube::Error,
    action: &'static str,
    mutation: bool,
    elapsed: Duration,
) -> KubernetesError {
    let (category, status) = match error {
        kube::Error::Api(response) => ("api", Some(response.code)),
        kube::Error::UpgradeConnection(kube::client::UpgradeConnectionError::ProtocolSwitch(
            status,
        )) => ("upgrade", Some(status.as_u16())),
        kube::Error::UpgradeConnection(_) => ("upgrade", None),
        _ => ("transport-other", None),
    };
    let _ = writeln!(
        std::io::stderr().lock(),
        "spacesuit-diagnostic scope=kubernetes-api action={action:?} category={category} http_status={status:?} elapsed_ms={}",
        elapsed.as_millis()
    );
    KubernetesError::api(error, action, mutation)
}

fn validate_namespace(
    expected: &NamespaceBinding,
    namespace: Option<Namespace>,
) -> Result<(), KubernetesError> {
    let namespace = namespace.ok_or_else(|| {
        KubernetesError::new(
            KubernetesReason::TargetMismatch,
            "bound Namespace is absent",
        )
    })?;
    if namespace.metadata.uid.as_deref() != Some(expected.uid.as_str())
        || namespace.metadata.deletion_timestamp.is_some()
    {
        return Err(KubernetesError::new(
            KubernetesReason::TargetMismatch,
            "bound Namespace has changed or is terminating",
        ));
    }
    Ok(())
}

/// Created only when a Kubernetes adapter is selected. SDK background I/O and
/// streams keep progressing between synchronous calls on this one executor.
pub(crate) fn executor() -> Result<&'static Runtime, KubernetesError> {
    static EXECUTOR: OnceLock<Result<Runtime, KubernetesError>> = OnceLock::new();
    EXECUTOR
        .get_or_init(|| {
            Builder::new_multi_thread()
                .worker_threads(2)
                .max_blocking_threads(4)
                .thread_name("spacesuit-kubernetes")
                .enable_all()
                .build()
                .map_err(|_| {
                    KubernetesError::new(
                        KubernetesReason::ApiUnavailable,
                        "Kubernetes executor could not start",
                    )
                })
        })
        .as_ref()
        .map_err(Clone::clone)
}

/// A finite watch from the collection's current resource version. Every event,
/// disconnect, expiry or watch timeout returns to an authenticated exact GET.
/// The deadline bounds relists; no mutation is retried by this observer.
pub(crate) fn wait_change<K>(
    client: &KubernetesClient,
    api: &Api<K>,
    name: &str,
    version: Option<&str>,
    deadline: std::time::Instant,
) -> Result<(), KubernetesError>
where
    K: Resource<DynamicType = ()> + Clone + Debug + DeserializeOwned + Send + 'static,
{
    let selector = format!("metadata.name={name}");
    let version = match version {
        Some(version) => version.to_owned(),
        None => {
            let listed = client.call(
                "bind resource watch",
                false,
                api.list(&ListParams::default().fields(&selector)),
            )?;
            // A creation between GET and LIST must be re-read immediately.
            if !listed.items.is_empty() {
                return Ok(());
            }
            listed.metadata.resource_version.ok_or_else(|| {
                KubernetesError::new(
                    KubernetesReason::ResourceConflict,
                    "resource watch has no collection version",
                )
            })?
        }
    };
    let remaining = deadline
        .saturating_duration_since(std::time::Instant::now())
        .min(Duration::from_secs(20));
    if remaining.is_zero() {
        return Ok(());
    }
    executor()?.block_on(async {
        let observed = tokio::time::timeout(remaining, async {
            let stream = api
                .watch(
                    &WatchParams::default().fields(&selector).timeout(20),
                    &version,
                )
                .await?;
            pin_mut!(stream);
            match stream.next().await {
                Some(Err(error)) => Err(error),
                _ => Ok(()),
            }
        })
        .await;
        match observed {
            Ok(Err(kube::Error::Api(error))) if error.code == 410 => Ok(()),
            Ok(Err(error)) => Err(KubernetesError::api(
                &error,
                "observe resource watch",
                false,
            )),
            Ok(Ok(())) | Err(_) => Ok(()),
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ObjectName, ObjectUid};
    use kube::client::Body;
    use serde_json::{Value, json};
    use std::{
        convert::Infallible,
        sync::{Arc, Mutex},
    };

    fn expected() -> NamespaceBinding {
        NamespaceBinding {
            name: ObjectName::new("bound-workloads").unwrap(),
            uid: ObjectUid::new("00000000-0000-0000-0000-000000000001").unwrap(),
        }
    }

    fn scripted_client(status: u16, body: Value) -> (KubernetesClient, Arc<Mutex<Vec<String>>>) {
        let requests = Arc::new(Mutex::new(Vec::new()));
        let recorded = requests.clone();
        let service = tower::service_fn(move |request: http::Request<Body>| {
            recorded
                .lock()
                .unwrap()
                .push(format!("{} {}", request.method(), request.uri()));
            let response = http::Response::builder()
                .status(status)
                .body(Body::from(serde_json::to_vec(&body).unwrap()))
                .unwrap();
            async move { Ok::<_, Infallible>(response) }
        });
        let _entered = executor().unwrap().enter();
        (
            KubernetesClient {
                api: Client::new(service, "unused"),
                runtime_id: Id::new("runtime-1").unwrap(),
            },
            requests,
        )
    }

    #[test]
    fn exact_namespace_read_rejects_replacement_and_distinguishes_failed_reads() {
        // TC-CON-BACKEND-KUBERNETES-001 / TC-SEC-BACKEND-KUBERNETES-001.
        let expected = expected();
        let namespace = json!({"apiVersion":"v1", "kind":"Namespace", "metadata": {"name":expected.name, "uid":expected.uid}});
        let (client, requests) = scripted_client(200, namespace.clone());
        client.check_namespace(&expected).unwrap();
        assert_eq!(
            *requests.lock().unwrap(),
            ["GET /api/v1/namespaces/bound-workloads"]
        );
        let mut changed = namespace;
        changed["metadata"]["uid"] = json!("00000000-0000-0000-0000-000000000002");
        let (client, _) = scripted_client(200, changed);
        assert_eq!(
            client.check_namespace(&expected).unwrap_err().reason,
            KubernetesReason::TargetMismatch
        );
        for (status, api_reason, reason) in [
            (404, "NotFound", KubernetesReason::TargetMismatch),
            (403, "Forbidden", KubernetesReason::PermissionDenied),
            (503, "ServiceUnavailable", KubernetesReason::ApiUnavailable),
        ] {
            let (client, requests) = scripted_client(
                status,
                json!({"apiVersion":"v1", "kind":"Status", "status":"Failure", "reason":api_reason, "message":"private fixture credential", "code":status}),
            );
            let error = client.check_namespace(&expected).unwrap_err();
            assert_eq!(error.reason, reason);
            assert!(!error.may_have_mutated);
            assert!(!error.to_string().contains("credential"));
            assert_eq!(requests.lock().unwrap().len(), 1);
        }
    }

    #[test]
    fn mutation_reply_loss_remains_uncertain_and_does_not_retry() {
        let (client, requests) = scripted_client(
            503,
            json!({"apiVersion":"v1", "kind":"Status", "status":"Failure", "reason":"Unavailable", "message":"private API detail", "code":503}),
        );
        let api: Api<Namespace> = Api::all(client.api.clone());
        let namespace = Namespace {
            metadata: kube::core::ObjectMeta {
                name: Some("bound-workloads".into()),
                ..Default::default()
            },
            ..Default::default()
        };
        let error = client
            .call(
                "create installation Namespace",
                true,
                api.create(&Default::default(), &namespace),
            )
            .unwrap_err();
        assert!(error.may_have_mutated);
        assert_eq!(requests.lock().unwrap().len(), 1);
        let failure: spacesuit_core::backend::ProviderFailure = error.into();
        assert!(failure.may_have_mutated);
        assert!(!failure.retryable);
    }

    #[test]
    fn selected_connection_requires_verified_tls() {
        for (url, insecure) in [("http://127.0.0.1:1", false), ("https://127.0.0.1:1", true)] {
            let mut config = Config::new(url.parse().unwrap());
            config.accept_invalid_certs = insecure;
            let error = KubernetesClient::from_config(Id::new("runtime-1").unwrap(), config)
                .err()
                .unwrap();
            assert_eq!(error.reason, KubernetesReason::TargetMismatch);
        }
        assert!(std::ptr::eq(executor().unwrap(), executor().unwrap()));
    }
}

#[derive(Clone)]
pub struct KubernetesClient {
    pub(crate) api: Client,
    pub(crate) runtime_id: Id,
}

impl KubernetesClient {
    #[cfg(test)]
    pub(crate) fn with_test_api(runtime_id: Id, api: Client) -> Self {
        Self { api, runtime_id }
    }

    /// Read exactly the saved trusted owner connection. No active-context or
    /// in-cluster fallback is used; kube-rs owns native credential refresh.
    pub fn connect(connection: &RuntimeConnection) -> Result<Self, KubernetesError> {
        connection.validate()?;
        let kubeconfig = Kubeconfig::read_from(&connection.kubeconfig_file).map_err(|_| {
            KubernetesError::new(
                KubernetesReason::TargetMismatch,
                "saved kubeconfig could not be read",
            )
        })?;
        let options = KubeConfigOptions {
            context: Some(connection.context.clone()),
            ..Default::default()
        };
        executor()?.block_on(async {
            let config = tokio::time::timeout(
                API_DEADLINE,
                Config::from_custom_kubeconfig(kubeconfig, &options),
            )
            .await
            .map_err(|_| {
                KubernetesError::new(
                    KubernetesReason::ApiUnavailable,
                    "loading the saved connection timed out",
                )
            })?
            .map_err(|_| {
                KubernetesError::new(
                    KubernetesReason::TargetMismatch,
                    "saved kubeconfig context could not be loaded",
                )
            })?;
            Self::from_config(connection.runtime_id.clone(), config)
        })
    }

    /// Resolve the owner's selection once during setup. Later calls consume
    /// the exact generated connection rather than following current-context.
    pub fn select_connection(
        runtime_id: Id,
        path: &std::path::Path,
        context: Option<&str>,
    ) -> Result<RuntimeConnection, KubernetesError> {
        let kubeconfig = Kubeconfig::read_from(path).map_err(|_| {
            KubernetesError::new(
                KubernetesReason::TargetMismatch,
                "setup kubeconfig could not be read",
            )
        })?;
        let context = context
            .map(str::to_owned)
            .or(kubeconfig.current_context)
            .filter(|context| {
                kubeconfig
                    .contexts
                    .iter()
                    .any(|entry| &entry.name == context)
            })
            .ok_or_else(|| {
                KubernetesError::new(
                    KubernetesReason::TargetMismatch,
                    "setup requires an existing kubeconfig context",
                )
            })?;
        RuntimeConnection::new(runtime_id, path, context)
    }

    /// The Controller consumes only its projected service credential; it never
    /// loads an owner's kubeconfig or executes a kubeconfig credential plugin.
    pub fn in_cluster(runtime_id: Id) -> Result<Self, KubernetesError> {
        let config = Config::incluster().map_err(|_| {
            KubernetesError::new(
                KubernetesReason::PermissionDenied,
                "projected Controller credential is unavailable",
            )
        })?;
        let _entered = executor()?.enter();
        Self::from_config(runtime_id, config)
    }

    fn from_config(runtime_id: Id, mut config: Config) -> Result<Self, KubernetesError> {
        if config.accept_invalid_certs || config.cluster_url.scheme_str() != Some("https") {
            return Err(KubernetesError::new(
                KubernetesReason::TargetMismatch,
                "Kubernetes API requires authenticated TLS",
            ));
        }
        config.connect_timeout = Some(API_DEADLINE);
        config.write_timeout = Some(API_DEADLINE);
        // A handshake has a deadline, but a live watch/exec stream has no total
        // lifetime. Each finite API operation is separately bounded below.
        config.read_timeout = None;
        // The shared journal owns mutation retry and uncertain-result recovery.
        config.default_retry = false;
        let api = Client::try_from(config).map_err(|_| {
            KubernetesError::new(
                KubernetesReason::TargetMismatch,
                "Kubernetes API transport could not be configured",
            )
        })?;
        Ok(Self { api, runtime_id })
    }

    pub(crate) fn call<T>(
        &self,
        action: &'static str,
        mutation: bool,
        request: impl Future<Output = Result<T, kube::Error>>,
    ) -> Result<T, KubernetesError> {
        executor()?.block_on(async {
            let started = std::time::Instant::now();
            tokio::time::timeout(API_DEADLINE, request)
                .await
                .map_err(|_| {
                    let _ = writeln!(std::io::stderr().lock(),
                        "spacesuit-diagnostic scope=kubernetes-api action={action:?} category=timeout http_status=none elapsed_ms={}",
                        started.elapsed().as_millis());
                    KubernetesError {
                        reason: KubernetesReason::ApiUnavailable,
                        detail: action,
                        may_have_mutated: mutation,
                    }
                })?
                .map_err(|error| api_failure(&error, action, mutation, started.elapsed()))
        })
    }

    pub fn check_installation(&self, deployment: &Deployment) -> Result<(), KubernetesError> {
        deployment.validate()?;
        if self.runtime_id != deployment.runtime_id {
            return Err(KubernetesError::new(
                KubernetesReason::TargetMismatch,
                "runtime identity differs from the bound installation",
            ));
        }
        let bindings = [
            &deployment.system_namespace,
            &deployment.workload_namespace,
            &deployment.network_engine.namespace,
        ];
        let namespaces: Api<Namespace> = Api::all(self.api.clone());
        let started = std::time::Instant::now();
        let (system, workload, engine) = self.call("read bound Namespaces", false, async {
            Ok(futures_util::future::join3(
                namespaces.get_opt(bindings[0].name.as_str()),
                namespaces.get_opt(bindings[1].name.as_str()),
                namespaces.get_opt(bindings[2].name.as_str()),
            )
            .await)
        })?;
        for (expected, result) in bindings.into_iter().zip([system, workload, engine]) {
            let observed = result.map_err(|error| {
                api_failure(&error, "read bound Namespace", false, started.elapsed())
            })?;
            validate_namespace(expected, observed)?;
        }
        Ok(())
    }

    pub fn check_namespace(&self, expected: &NamespaceBinding) -> Result<(), KubernetesError> {
        let namespaces: Api<Namespace> = Api::all(self.api.clone());
        let namespace = self.call(
            "read bound Namespace",
            false,
            namespaces.get_opt(expected.name.as_str()),
        )?;
        validate_namespace(expected, namespace)
    }
}
