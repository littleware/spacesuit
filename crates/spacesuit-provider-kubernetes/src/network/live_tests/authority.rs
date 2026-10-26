//! K14: exercise the installed Controller identity with authenticated API calls.
//! Credentials stay in private memory and never enter diagnostics.
use super::*;
use k8s_openapi::api::{
    authentication::v1::{BoundObjectReference, TokenRequest, TokenRequestSpec},
    core::v1::{ConfigMap, Secret, ServiceAccount},
    discovery::v1::EndpointSlice,
};
use kube::config::{AuthInfo, KubeConfigOptions, Kubeconfig};
use zeroize::Zeroizing;

fn unavailable(detail: &'static str) -> crate::KubernetesError {
    crate::KubernetesError::new(crate::KubernetesReason::PermissionDenied, detail)
}

fn controller_client(
    owner: &KubernetesClient,
    deployment: &Deployment,
    controller: &PodSelection,
) -> Result<KubernetesClient, crate::KubernetesError> {
    owner.check_pod(deployment, controller)?;
    let pods: Api<Pod> = Api::namespaced(owner.api.clone(), controller.namespace.name.as_str());
    let pod = owner.call(
        "read Controller credential projection",
        false,
        pods.get(controller.name.as_str()),
    )?;
    let spec = pod
        .spec
        .ok_or_else(|| unavailable("Controller Pod spec was absent"))?;
    assert_eq!(spec.service_account_name.as_deref(), Some("controller"));
    assert_eq!(spec.automount_service_account_token, Some(true));
    let projected = spec
        .volumes
        .as_ref()
        .unwrap()
        .iter()
        .filter(|volume| {
            volume.projected.as_ref().is_some_and(|projection| {
                projection.sources.as_ref().is_some_and(|sources| {
                    sources.iter().any(|source| {
                        source
                            .service_account_token
                            .as_ref()
                            .is_some_and(|token| token.path == "token")
                    })
                })
            })
        })
        .collect::<Vec<_>>();
    assert_eq!(projected.len(), 1);
    assert!(
        spec.containers[0]
            .volume_mounts
            .as_ref()
            .unwrap()
            .iter()
            .any(|mount| {
                mount.name == projected[0].name
                    && mount.read_only == Some(true)
                    && mount.mount_path == "/var/run/secrets/kubernetes.io/serviceaccount"
            })
    );
    // A short-lived, Pod-bound token has the exact installed service identity.
    // The running Controller separately proves it consumes its real projection
    // by publishing both TLS Secrets before the endpoint checks in this test.
    let accounts: Api<ServiceAccount> =
        Api::namespaced(owner.api.clone(), controller.namespace.name.as_str());
    let issued = owner.call(
        "issue bounded authority fixture credential",
        true,
        accounts.create_token_request(
            "controller",
            &PostParams::default(),
            &TokenRequest {
                spec: Some(TokenRequestSpec {
                    expiration_seconds: Some(600),
                    bound_object_ref: Some(BoundObjectReference {
                        api_version: Some("v1".into()),
                        kind: Some("Pod".into()),
                        name: Some(controller.name.as_str().into()),
                        uid: Some(controller.uid.as_str().into()),
                    }),
                    ..Default::default()
                }),
                ..Default::default()
            },
        ),
    )?;
    let token = Zeroizing::new(
        issued
            .status
            .ok_or_else(|| unavailable("authority fixture token was not issued"))?
            .token
            .ok_or_else(|| unavailable("authority fixture token was empty"))?,
    );
    owner.check_pod(deployment, controller)?;
    let kubeconfig = Kubeconfig::read_from(
        std::env::var("SPACESUIT_K8S_TEST_KUBECONFIG")
            .map_err(|_| unavailable("authority fixture connection was not selected"))?,
    )
    .map_err(|_| unavailable("authority fixture connection could not be read"))?;
    let options = KubeConfigOptions {
        context: Some(
            std::env::var("SPACESUIT_K8S_TEST_CONTEXT")
                .map_err(|_| unavailable("authority fixture context was not selected"))?,
        ),
        ..Default::default()
    };
    crate::client::executor()?.block_on(async {
        let mut config = kube::Config::from_custom_kubeconfig(kubeconfig, &options)
            .await
            .map_err(|_| unavailable("authority fixture context could not be loaded"))?;
        // Keep only cluster transport/CA facts, replacing every owner auth field.
        config.auth_info = AuthInfo {
            token: Some(token.trim().to_owned().into()),
            ..Default::default()
        };
        config.read_timeout = Some(Duration::from_secs(10));
        let api = kube::Client::try_from(config)
            .map_err(|_| unavailable("Controller token client could not be constructed"))?;
        Ok(KubernetesClient::with_test_api(
            deployment.runtime_id.clone(),
            api,
        ))
    })
}

fn request(method: &str, path: &str, body: serde_json::Value) -> http::Request<Vec<u8>> {
    http::Request::builder()
        .method(method)
        .uri(path)
        .header(
            "content-type",
            if method == "PATCH" {
                "application/merge-patch+json"
            } else {
                "application/json"
            },
        )
        .body(serde_json::to_vec(&body).unwrap())
        .unwrap()
}

fn forbidden(client: &KubernetesClient, case: &str, request: http::Request<Vec<u8>>) {
    let result = crate::client::executor()
        .unwrap()
        .block_on(client.api.request::<serde_json::Value>(request));
    assert!(
        matches!(result, Err(kube::Error::Api(error)) if error.code == 403),
        "Controller authority was not denied: {case}"
    );
}

pub(super) fn no_token(
    owner: &KubernetesClient,
    deployment: &Deployment,
    selected: &PodSelection,
) -> Result<(), crate::KubernetesError> {
    owner.check_pod(deployment, selected)?;
    let pods: Api<Pod> = Api::namespaced(owner.api.clone(), selected.namespace.name.as_str());
    let pod = owner.call(
        "inspect credential mounts",
        false,
        pods.get(selected.name.as_str()),
    )?;
    assert_eq!(pod.metadata.uid.as_deref(), Some(selected.uid.as_str()));
    let spec = pod
        .spec
        .ok_or_else(|| unavailable("credential-mount observation omitted Pod spec"))?;
    assert_eq!(spec.automount_service_account_token, Some(false));
    assert!(!spec.volumes.unwrap_or_default().iter().any(|volume| {
        volume.projected.as_ref().is_some_and(|projection| {
            projection.sources.as_ref().is_some_and(|sources| {
                sources
                    .iter()
                    .any(|source| source.service_account_token.is_some())
            })
        })
    }));
    // Source/policy images are distroless. Read their actual mounted root from
    // the selected node, holding it while the immutable task remains current.
    let context = std::env::var("SPACESUIT_K8S_DOCKER_CONTEXT").unwrap();
    assert!(selected.node_name.starts_with(&format!(
        "k3d-{}-",
        std::env::var("SPACESUIT_K8S_TEST_CLUSTER").unwrap()
    )));
    let bounded = |arguments: &[&str]| {
        fixture_command(
            "docker",
            "mounted token inspection",
            arguments,
            Zeroizing::default(),
            Duration::from_secs(10),
        )
    };
    let node = bounded(&[
        "--context",
        &context,
        "inspect",
        "--format",
        "{{.Id}}",
        &selected.node_name,
    ]);
    let node = node.trim();
    assert!(node.len() == 64 && node.bytes().all(|byte| byte.is_ascii_hexdigit()));
    let output = bounded(&[
        "--context",
        &context,
        "exec",
        node,
        "sh",
        "-c",
        r#"set -eu
task() { ctr --address /run/k3s/containerd/containerd.sock --namespace k8s.io tasks list | awk -v id="$1" '$1 == id && $3 == "RUNNING" { print $2; found++ } END { if (found != 1) exit 1 }'; }
pid=$(task "$1")
start=$(sed 's/.*) //' "/proc/$pid/stat" | awk '{print $20}')
exec 9<"/proc/$pid/root"
root=$(stat -Lc '%d:%i' /proc/self/fd/9)
mountns=$(stat -Lc '%d:%i' "/proc/$pid/ns/mnt")
test "$(task "$1")" = "$pid"
test "$(sed 's/.*) //' "/proc/$pid/stat" | awk '{print $20}')" = "$start"
test "$(stat -Lc '%d:%i' "/proc/$pid/root")" = "$root"
awk '$5 == "/run/secrets/kubernetes.io/serviceaccount" || $5 == "/var/run/secrets/kubernetes.io/serviceaccount" { found=1 } END { exit found }' "/proc/$pid/mountinfo"
absent() { path=$1; shift; for part in "$@"; do path="$path/$part"; test ! -L "$path" || return 1; if test ! -e "$path"; then return 0; fi; done; return 1; }
base=/proc/self/fd/9
test ! -L "$base/var"
if test -L "$base/var/run"; then
    case "$(readlink "$base/var/run")" in /run|../run) absent "$base" run secrets kubernetes.io serviceaccount token;; *) exit 1;; esac
else
    absent "$base" var run secrets kubernetes.io serviceaccount token
fi
test "$(task "$1")" = "$pid"
test "$(sed 's/.*) //' "/proc/$pid/stat" | awk '{print $20}')" = "$start"
test "$(stat -Lc '%d:%i' "/proc/$pid/root")" = "$root"
test "$(stat -Lc '%d:%i' "/proc/$pid/ns/mnt")" = "$mountns"
"#,
        "token-check",
        selected.container_id.strip_prefix("containerd://").unwrap(),
    ]);
    assert!(
        output.is_empty(),
        "token inspection produced unexpected output"
    );
    owner.check_pod(deployment, selected)?;
    Ok(())
}

pub(super) fn check(
    owner: &KubernetesClient,
    deployment: &Deployment,
    controller: &PodSelection,
    hub: &PodSelection,
) -> Result<(), crate::KubernetesError> {
    let client = controller_client(owner, deployment, controller)?;
    client.check_installation(deployment)?;
    let workload = deployment.workload_namespace.name.as_str();
    let system = deployment.system_namespace.name.as_str();
    let engine = deployment.network_engine.namespace.name.as_str();
    let slices: Api<EndpointSlice> = Api::namespaced(client.api.clone(), workload);
    client.call(
        "list authorized workload EndpointSlices",
        false,
        slices.list(&Default::default()),
    )?;
    let ingress = client.hub_ingress(deployment)?;
    assert!(!ingress.is_empty());
    assert!(
        ingress
            .iter()
            .all(|route| route.provider_handle.as_str() == hub.uid.as_str())
    );
    let hub_pods: Api<Pod> = Api::namespaced(owner.api.clone(), system);
    let expected = owner
        .call(
            "observe Hub source address witness",
            false,
            hub_pods.get("hub-0"),
        )?
        .status
        .unwrap()
        .pod_ips
        .unwrap();
    assert_eq!(ingress.len(), expected.len());
    for address in expected {
        let expected = IpAddress::parse(
            if address.ip.contains(':') {
                "ipv6"
            } else {
                "ipv4"
            },
            &address.ip,
        )
        .unwrap();
        assert!(ingress.iter().any(|route| route.source_address == expected));
    }
    let maps: Api<ConfigMap> = Api::namespaced(client.api.clone(), workload);
    let created = client.call(
        "create authorized workload configuration",
        true,
        maps.create(
            &PostParams::default(),
            &serde_json::from_value(
                json!({"metadata":{"name":"authority-check"},"data":{"marker":"owned"}}),
            )
            .unwrap(),
        ),
    )?;
    let observed = client.call(
        "read authorized workload configuration",
        false,
        maps.get("authority-check"),
    )?;
    assert_eq!(observed.metadata.uid, created.metadata.uid);
    client.call(
        "delete exact authorized configuration",
        true,
        maps.delete(
            "authority-check",
            &DeleteParams {
                preconditions: Some(Preconditions {
                    uid: created.metadata.uid,
                    resource_version: observed.metadata.resource_version,
                }),
                ..Default::default()
            },
        ),
    )?;
    assert!(
        client
            .call(
                "confirm authorized removal",
                false,
                maps.get_opt("authority-check")
            )?
            .is_none()
    );

    let secrets: Api<Secret> = Api::namespaced(owner.api.clone(), system);
    let canary = owner.call("create foreign authority canary", true, secrets.create(
        &PostParams::default(),
        &serde_json::from_value(json!({"metadata":{"name":"authority-canary"},"stringData":{"marker":"synthetic-canary"}})).unwrap(),
    ))?;
    for (case, method, path) in [
        (
            "workload EndpointSlice named read",
            "GET",
            format!(
                "/apis/discovery.k8s.io/v1/namespaces/{workload}/endpointslices/authority-check"
            ),
        ),
        (
            "workload EndpointSlice mutation",
            "PATCH",
            format!(
                "/apis/discovery.k8s.io/v1/namespaces/{workload}/endpointslices/authority-check?dryRun=All"
            ),
        ),
        (
            "system EndpointSlice enumeration",
            "GET",
            format!("/apis/discovery.k8s.io/v1/namespaces/{system}/endpointslices"),
        ),
        (
            "engine EndpointSlice enumeration",
            "GET",
            format!("/apis/discovery.k8s.io/v1/namespaces/{engine}/endpointslices"),
        ),
        ("namespace enumeration", "GET", "/api/v1/namespaces".into()),
        (
            "foreign namespace read",
            "GET",
            "/api/v1/namespaces/kube-system".into(),
        ),
        (
            "namespace mutation",
            "PATCH",
            format!("/api/v1/namespaces/{workload}?dryRun=All"),
        ),
        ("node read", "GET", "/api/v1/nodes".into()),
        (
            "node proxy",
            "GET",
            format!("/api/v1/nodes/{}/proxy", controller.node_name),
        ),
        ("volume read", "GET", "/api/v1/persistentvolumes".into()),
        (
            "foreign workload read",
            "GET",
            "/api/v1/namespaces/kube-system/pods".into(),
        ),
        (
            "unrelated Secret read",
            "GET",
            format!("/api/v1/namespaces/{system}/secrets/authority-canary"),
        ),
        (
            "unrelated Secret mutation",
            "PATCH",
            format!("/api/v1/namespaces/{system}/secrets/authority-canary?dryRun=All"),
        ),
        (
            "Secret enumeration",
            "GET",
            format!("/api/v1/namespaces/{system}/secrets"),
        ),
        (
            "Secret creation",
            "POST",
            format!("/api/v1/namespaces/{system}/secrets?dryRun=All"),
        ),
        (
            "other system Pod read",
            "GET",
            format!("/api/v1/namespaces/{system}/pods/controller-0"),
        ),
        (
            "other system StatefulSet read",
            "GET",
            format!("/apis/apps/v1/namespaces/{system}/statefulsets/controller"),
        ),
        (
            "system Pod enumeration",
            "GET",
            format!("/api/v1/namespaces/{system}/pods"),
        ),
        (
            "system StatefulSet enumeration",
            "GET",
            format!("/apis/apps/v1/namespaces/{system}/statefulsets"),
        ),
        (
            "named Hub watch",
            "GET",
            format!(
                "/api/v1/namespaces/{system}/pods?watch=true&fieldSelector=metadata.name%3Dhub-0"
            ),
        ),
        (
            "Hub Pod mutation",
            "PATCH",
            format!("/api/v1/namespaces/{system}/pods/hub-0?dryRun=All"),
        ),
        (
            "Hub StatefulSet mutation",
            "PATCH",
            format!("/apis/apps/v1/namespaces/{system}/statefulsets/hub?dryRun=All"),
        ),
        (
            "system Pod creation",
            "POST",
            format!("/api/v1/namespaces/{system}/pods?dryRun=All"),
        ),
        (
            "system exec",
            "GET",
            format!(
                "/api/v1/namespaces/{system}/pods/controller-0/exec?container=controller&command=true"
            ),
        ),
        (
            "system forwarding",
            "GET",
            format!("/api/v1/namespaces/{system}/pods/hub-0/portforward"),
        ),
        (
            "Hub storage read",
            "GET",
            format!("/api/v1/namespaces/{system}/persistentvolumeclaims/hub-state"),
        ),
        (
            "token creation",
            "POST",
            format!("/api/v1/namespaces/{workload}/serviceaccounts/environment/token"),
        ),
        (
            "role creation",
            "POST",
            format!("/apis/rbac.authorization.k8s.io/v1/namespaces/{workload}/roles?dryRun=All"),
        ),
        (
            "cluster role creation",
            "POST",
            "/apis/rbac.authorization.k8s.io/v1/clusterroles?dryRun=All".into(),
        ),
    ] {
        forbidden(&client, case, request(method, &path, json!({})));
    }
    let mut impersonation = request("GET", &format!("/api/v1/namespaces/{workload}"), json!({}));
    impersonation.headers_mut().insert(
        "impersonate-user",
        "authority-check-other-user".parse().unwrap(),
    );
    forbidden(&client, "impersonation", impersonation);
    let current = owner.call(
        "confirm foreign canary preserved",
        false,
        secrets.get("authority-canary"),
    )?;
    assert_eq!(current.metadata.uid, canary.metadata.uid);
    assert_eq!(current.data, canary.data);
    owner.call(
        "remove exact authority fixture canary",
        true,
        secrets.delete(
            "authority-canary",
            &DeleteParams {
                preconditions: Some(Preconditions {
                    uid: current.metadata.uid.clone(),
                    resource_version: current.metadata.resource_version.clone(),
                }),
                ..Default::default()
            },
        ),
    )?;
    assert!(
        owner
            .call(
                "confirm authority canary absence",
                false,
                secrets.get_opt("authority-canary")
            )?
            .is_none()
    );

    let tls = deployment
        .control_tls
        .as_ref()
        .ok_or_else(|| unavailable("authority fixture omitted TLS Secret names"))?;
    for name in [&tls.controller_secret_name, &tls.hub_secret_name] {
        // Exercise exact-name renewal permission without changing live credentials.
        let path = format!(
            "/api/v1/namespaces/{system}/secrets/{}?dryRun=All",
            name.as_str()
        );
        let mut renewal = request(
            "PATCH",
            &path,
            json!({"metadata":{"annotations":{"spacesuit.dev/authority-check":"true"}}}),
        );
        renewal.headers_mut().insert(
            "accept",
            "application/json;as=PartialObjectMetadata;g=meta.k8s.io;v=v1"
                .parse()
                .unwrap(),
        );
        let metadata: serde_json::Value = client.call(
            "check named TLS renewal authority",
            false,
            client.api.request(renewal),
        )?;
        assert_eq!(metadata["metadata"]["name"].as_str(), Some(name.as_str()));
        assert!(metadata.get("data").is_none());
    }
    no_token(owner, deployment, hub)?;
    let engines: Api<Pod> = Api::namespaced(
        owner.api.clone(),
        deployment.network_engine.namespace.name.as_str(),
    );
    let engines = owner.call(
        "inspect installed engine credentials",
        false,
        engines.list(&Default::default()),
    )?;
    assert_eq!(engines.items.len(), 3);
    for pod in engines.items {
        let selected = crate::transport::select(
            deployment,
            &deployment.network_engine.namespace,
            pod,
            &ObjectName::new("network-engine")?,
        )?;
        no_token(owner, deployment, &selected)?;
        let reply = client.exec_captured(
            deployment,
            &selected,
            &[
                "/usr/local/bin/spacesuit-runtime-controller",
                "network-engine",
                "health",
            ]
            .map(String::from),
            Zeroizing::new(Vec::new()),
            1024,
            Duration::from_secs(10),
            CancellationToken::default(),
        )?;
        assert_eq!(
            reply.exit_code,
            Some(0),
            "Controller could not reach its owned engine"
        );
        assert!(reply.stdout.is_empty() && reply.stderr.is_empty());
    }
    eprintln!(
        "control check: authenticated Controller identity obeyed scoped API authority; Hub and engines have no token"
    );
    Ok(())
}
