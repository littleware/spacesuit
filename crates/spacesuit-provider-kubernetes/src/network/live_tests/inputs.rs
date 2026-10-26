//! FR-BACKEND-KUBERNETES-003-INPUTS / K16: actual selected live objects, access,
//! cross-environment sharing and explicit one-way refresh on the qualified disk.
use super::*;
use crate::{KubernetesRuntimeProvider, ResourceKind, ResourceScope};
use spacesuit_core::{
    backend::{
        ContainerImage, DevContainerAttachIdentity, RuntimeEffect, RuntimeResources,
        RuntimeWorkspaceRequest,
    },
    configuration::ConfigurationDocument,
    environment::EnvironmentInstanceId,
    projections::{compile_projection_manifest, prepare_live_mounts, prepare_projection_set},
};
use std::{fs, path::PathBuf};
use zeroize::Zeroizing;

// K13: lose the publication reply before transfer or after real durable success.
// Setup, inspection and UID-preconditioned cleanup reach the installed API.
fn interrupt_source_refresh(
    client: &KubernetesClient,
    deployment: &Deployment,
    mount: &spacesuit_core::projections::ProjectionMount,
    after_publication: bool,
    verify: impl FnOnce(&KubernetesClient, &crate::PreparedSourceBindings),
) -> Result<(), crate::KubernetesError> {
    use futures_util::{SinkExt, StreamExt};
    use kube::client::Body;
    use std::sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    };

    let archive = after_publication.then(|| {
        let bytes = spacesuit_core::projections::materialize::live::capture(mount).unwrap();
        assert!(bytes.len() <= 16 * 1024, "upload exceeds 16 KiB");
        Arc::new(bytes)
    });
    let publications = Arc::new(AtomicUsize::new(0));
    let selected = Arc::new(Mutex::new(None::<(String, String)>));
    let removed = Arc::new(Mutex::new(None::<String>));
    let calls = publications.clone();
    let helper = selected.clone();
    let cleanup = removed.clone();
    let api = client.api.clone();
    let token_owner = client.clone();
    let token_deployment = deployment.clone();
    let namespace = deployment.workload_namespace.name.as_str().to_owned();
    let prefix = format!("/api/v1/namespaces/{namespace}/pods/source-");
    let service = tower::service_fn(move |request: http::Request<Body>| {
        let archive = archive.clone();
        let token_owner = token_owner.clone();
        let token_deployment = token_deployment.clone();
        let (api, namespace, prefix, calls, helper, cleanup) = (
            api.clone(),
            namespace.clone(),
            prefix.clone(),
            calls.clone(),
            helper.clone(),
            cleanup.clone(),
        );
        async move {
            let path = request.uri().path().to_owned();
            if path.starts_with(&prefix)
                && path.ends_with("/exec")
                && request.uri().query().is_some_and(|query| {
                    query
                        .split('&')
                        .any(|parameter| matches!(parameter, "command=refresh" | "command=seed"))
                })
            {
                assert_eq!(calls.fetch_add(1, Ordering::SeqCst), 0, "upload replayed");
                let pods: Api<Pod> = Api::namespaced(api.clone(), &namespace);
                let name = path.rsplit('/').nth(1).unwrap();
                let pod = pods.get(name).await?;
                let token_selected = crate::transport::select(
                    &token_deployment,
                    &token_deployment.workload_namespace,
                    pod.clone(),
                    &ObjectName::new("source").unwrap(),
                )
                .unwrap();
                // The transient helper is ready at this exact publication seam.
                // Run the bounded synchronous capture outside the async driver.
                tokio::task::spawn_blocking(move || {
                    super::authority::no_token(&token_owner, &token_deployment, &token_selected)
                })
                .await
                .expect("source credential inspection worker failed")
                .expect("source helper credential inspection failed");
                *helper.lock().unwrap() = Some((
                    path.trim_end_matches("/exec").into(),
                    pod.metadata.uid.unwrap(),
                ));
                if let Some(archive) = archive {
                    // Keep the original URI; inspect its URL-encoded SHA-256.
                    let digest = Digest::of_bytes(&archive);
                    let digest = format!("command=sha256%3A{}", &digest.as_str()[7..]);
                    let mut query = request.uri().query().unwrap().split('&');
                    assert!(query.any(|part| part == "command=--digest"));
                    assert_eq!(
                        query.next(),
                        Some(digest.as_str()),
                        "upload digest mismatch"
                    );
                    let (parts, body) = request.into_parts();
                    let bytes = body.collect_bytes().await?;
                    tokio::time::timeout(Duration::from_secs(20), async {
                        // Forward the original request once; consume its actual
                        // completion before making the publication caller lose it.
                        let connection = api
                            .connect(http::Request::from_parts(parts, bytes.to_vec()))
                            .await
                            .unwrap();
                        assert!(
                            connection.supports_stream_close(),
                            "upload requires v5 stdin EOF"
                        );
                        let mut stream = connection.into_stream();
                        let mut input = Vec::with_capacity(archive.len() + 1);
                        input.push(0);
                        input.extend_from_slice(&archive);
                        stream.send(input.into()).await.unwrap();
                        stream.send(vec![255, 0].into()).await.unwrap();
                        let (mut received, mut stdout, mut success) = (0, Vec::new(), false);
                        while !success || stdout != b"complete\n" {
                            let frame = stream.next().await.expect("upload ended early").unwrap();
                            received += frame.len();
                            assert!(received <= 4096, "upload acknowledgment exceeded its bound");
                            assert!(!frame.is_close(), "upload closed without success");
                            if !frame.is_binary() {
                                continue;
                            }
                            let data = frame.into_data();
                            match data.split_first() {
                                Some((&1, bytes)) => {
                                    stdout.extend_from_slice(bytes);
                                    assert!(b"complete\n".starts_with(&stdout));
                                }
                                Some((&2, bytes)) => {
                                    assert!(bytes.is_empty(), "upload reported an error")
                                }
                                Some((&3, bytes)) => {
                                    assert!(!success, "duplicate upload terminal status");
                                    let status: serde_json::Value =
                                        serde_json::from_slice(bytes).unwrap();
                                    assert_eq!(
                                        status["status"], "Success",
                                        "upload did not succeed"
                                    );
                                    success = true;
                                }
                                Some((&255, _)) => (),
                                _ => panic!("unexpected upload channel"),
                            }
                        }
                    })
                    .await
                    .expect("upload did not complete within 20 seconds");
                } else {
                    let response = api.send(request).await?;
                    assert_eq!(response.status(), http::StatusCode::SWITCHING_PROTOCOLS);
                    drop(response);
                }
                return Err(kube::Error::Service(
                    std::io::Error::new(
                        std::io::ErrorKind::ConnectionAborted,
                        "selected source transfer interrupted",
                    )
                    .into(),
                ));
            }
            if request.method() == http::Method::DELETE {
                let expected = helper.lock().unwrap().clone();
                if let Some((helper_path, uid)) = expected
                    && path == helper_path
                {
                    let (parts, body) = request.into_parts();
                    let bytes = body.collect_bytes().await?;
                    let params: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
                    assert_eq!(params["preconditions"]["uid"].as_str(), Some(uid.as_str()));
                    let response = api
                        .send(http::Request::from_parts(parts, Body::from(bytes.to_vec())))
                        .await?;
                    assert!(response.status().is_success());
                    *cleanup.lock().unwrap() = Some(uid);
                    return Ok(response);
                }
            }
            api.send(request).await
        }
    });
    let interrupted = {
        let _entered = crate::client::executor()?.enter();
        KubernetesClient {
            api: kube::Client::new(service, deployment.workload_namespace.name.as_str()),
            runtime_id: client.runtime_id.clone(),
        }
    };
    let mounts = std::slice::from_ref(mount);
    let bindings = client.prepare_source_bindings(deployment, mounts)?;
    let error = interrupted
        .materialize_sources(deployment, mounts, &bindings, true)
        .unwrap_err();
    assert!(
        error.may_have_mutated,
        "a lost exec reply must retain uncertainty"
    );
    let (path, uid) = selected
        .lock()
        .unwrap()
        .clone()
        .expect("real helper selected");
    assert_eq!(removed.lock().unwrap().as_deref(), Some(uid.as_str()));
    let pods: Api<Pod> = Api::namespaced(
        client.api.clone(),
        deployment.workload_namespace.name.as_str(),
    );
    assert!(
        client
            .call(
                "confirm interrupted helper removal",
                false,
                pods.get_opt(path.rsplit('/').next().unwrap())
            )?
            .is_none()
    );
    verify(&interrupted, &bindings);
    assert_eq!(
        publications.load(Ordering::SeqCst),
        1,
        "ordinary seed replayed publication"
    );
    Ok(())
}

struct Inputs(PathBuf);
impl Inputs {
    fn create() -> Self {
        let path = std::env::temp_dir().join(format!(
            "spacesuit-input-test-{}",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&path).unwrap();
        let inputs = Self(path);
        fs::create_dir(inputs.0.join("tree")).unwrap();
        fs::write(inputs.0.join("shared"), b"host-file\n").unwrap();
        fs::write(inputs.0.join("tree/child"), b"host-child\n").unwrap();
        fs::write(inputs.0.join("sibling"), b"unselected\n").unwrap();
        inputs
    }
}
impl Drop for Inputs {
    fn drop(&mut self) {
        for name in ["shared", "tree/child", "tree/z-refusal", "sibling"] {
            let _ = fs::remove_file(self.0.join(name));
        }
        let _ = fs::remove_dir(self.0.join("tree"));
        let _ = fs::remove_dir(&self.0);
    }
}

#[test]
#[ignore = "requires explicit local k3d and current Controller, engine and environment image pins"]
fn live_inputs_share_only_selected_objects_and_refresh_files_in_place() {
    let inputs = Inputs::create();
    let (client, facts, mut deployment, mut cleanup) = installed_engine_fixture("input-check");
    let image = ImagePin::new(std::env::var("SPACESUIT_K8S_NETWORK_TEST_IMAGE").unwrap()).unwrap();
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(
        || -> Result<(), crate::KubernetesError> {
            client.prepare_storage(&deployment)?;
            deployment.default_runtime.qualification_digest = client.qualify_installation(
                &deployment,
                &facts,
                &image,
                &Id::new("qualify-input-installation").unwrap(),
            )?;
            let configuration = ConfigurationDocument::from_yaml_bytes(&serde_json::to_vec(&json!({
            "schema_version":"1", "project":{"name":"provider-input-check"}, "runtime":"qualification",
            "workspace":{"mode":"local-only"},
            "container":{"engine":{"host":"deny","private":{"enabled":false}}}, "network":{"mode":"default-allow"},
            "mounts":{
                "read_only":[{"source":inputs.0.join("shared"),"target":"/workspace/ro"},{"source":inputs.0.join("missing"),"target":"/workspace/optional","required":false}],
                "read_write":[{"source":inputs.0.join("shared"),"target":"/workspace/rw"},{"source":inputs.0.join("tree"),"target":"/workspace/directory"}]
            },
            "seed":{"files":[{"source":inputs.0.join("shared"),"target":"/workspace/copied","permissions":"0600"}]}
        })).unwrap()).unwrap().with_kubernetes_backend(&deployment.backend_configuration()?).unwrap();
            let mounts = prepare_live_mounts(&configuration, &inputs.0).unwrap();
            assert_eq!(mounts.len(), 3);
            let sources = client.prepare_source_bindings(&deployment, &mounts)?;
            let binding_for = |target: &str| {
                &sources
                    .bindings
                    .iter()
                    .find(|source| source.binding.target_path == target)
                    .unwrap()
                    .binding
            };
            assert_eq!(
                binding_for("/workspace/ro").relative_path,
                binding_for("/workspace/rw").relative_path
            );
            assert_ne!(
                binding_for("/workspace/rw").relative_path,
                binding_for("/workspace/directory").relative_path
            );
            let discovery = client.discover_runtime(&deployment)?;
            let binding = discovery.plan_binding(&deployment, &sources)?;
            let plan = compile_environment_plan(&configuration, &discovery, &binding);
            let projections = prepare_projection_set(
                compile_projection_manifest(&configuration, &plan).unwrap(),
                &inputs.0,
            )
            .unwrap();
            assert_eq!(projections.mounts, mounts);
            assert_eq!(
                client.materialize_sources(&deployment, &mounts, &sources, false)?,
                2
            );
            let pods: Api<Pod> = Api::namespaced(
                client.api.clone(),
                deployment.workload_namespace.name.as_str(),
            );
            assert!(
                client
                    .call(
                        "confirm source helper cleanup",
                        false,
                        pods.list(&Default::default())
                    )?
                    .items
                    .is_empty()
            );
            eprintln!("input check: selected file and directory seeded; source helpers removed");
            let provider = KubernetesRuntimeProvider::new(client.clone(), deployment.clone())?;
            let mut request = RuntimeWorkspaceRequest {
                image_root_layout: (!configuration.network_control_enabled())
                    .then(|| fixture_image_layout(image.as_str())),
                codex_egress: None,
                workspace: spacesuit_core::workspace::prepare_workspace(&configuration, &plan)
                    .unwrap(),
                configuration,
                environment_instance: Default::default(),
                image: ContainerImage::new(image.as_str()).unwrap(),
                dev_container_attach: DevContainerAttachIdentity::for_project_root(&inputs.0)
                    .unwrap(),
                projections,
                prior: None,
                rebuild: false,
                cleanup: None,
            };
            let failure =
                |error: spacesuit_core::backend::ProviderFailure| crate::KubernetesError {
                    reason: crate::KubernetesReason::StateIncompatible,
                    detail: error
                        .diagnostic
                        .map_or("input environment failed", |diagnostic| diagnostic.detail),
                    may_have_mutated: error.may_have_mutated,
                };
            let mut environments = Vec::new();
            for name in ["first", "second"] {
                request.environment_instance = EnvironmentInstanceId::new(name).unwrap();
                let effect = RuntimeEffect::new(
                    &Id::new(format!("input-{name}")).unwrap(),
                    "realize",
                    &plan,
                )
                .unwrap();
                let resources = provider
                    .realize_environment(&effect, &request)
                    .map_err(failure)?
                    .payload
                    .unwrap();
                provider
                    .reconcile_projection_files(&resources, &[], request.projections.files.clone())
                    .map_err(failure)?;
                environments.push(resources);
            }
            let first = &environments[0];
            let second = &environments[1];
            let disk = |resources: &crate::KubernetesResourceSet| {
                resources
                    .handles()
                    .iter()
                    .find(|handle| {
                        handle.kind == ResourceKind::PersistentVolumeClaim
                            && handle.scope == ResourceScope::Environment
                    })
                    .unwrap()
                    .uid
                    .clone()
            };
            assert_ne!(disk(first), disk(second));
            let execute = |resources, script| {
                workspace::execute(
                    &client,
                    &deployment,
                    resources,
                    &["/bin/sh", "-c", script],
                    Zeroizing::default(),
                )
            };
            let inode = execute(first, "stat -c %i /workspace/rw")?;
            assert_eq!(inode, execute(second, "stat -c %i /workspace/rw")?);
            for environment in &environments {
                execute(
                    environment,
                    "set -eu; test -f /workspace/ro; test -f /workspace/rw; test -d /workspace/directory; test ! -e /workspace/optional; test ! -e /workspace/sibling; test \"$(cat /workspace/copied)\" = host-file; if ( : >> /workspace/ro ) 2>/dev/null; then exit 1; fi; if sudo /bin/sh -c ': >> /workspace/ro' 2>/dev/null; then exit 1; fi",
                )?;
            }
            execute(
                first,
                "set -eu; printf 'cluster-file\n' > /workspace/rw; printf 'cluster-child\n' > /workspace/directory/next; mv /workspace/directory/next /workspace/directory/child; printf 'private-copy\n' > /workspace/copied; printf 'private-work\n' > /workspace/private; sync",
            )?;
            execute(
                second,
                "set -eu; test \"$(cat /workspace/ro)\" = cluster-file; test \"$(cat /workspace/directory/child)\" = cluster-child; test \"$(cat /workspace/copied)\" = host-file; test ! -e /workspace/private",
            )?;
            assert_eq!(fs::read(inputs.0.join("shared")).unwrap(), b"host-file\n");
            assert_eq!(
                fs::read(inputs.0.join("tree/child")).unwrap(),
                b"host-child\n"
            );
            fs::write(inputs.0.join("shared"), b"explicit-refresh\n").unwrap();
            assert_eq!(
                client.materialize_sources(&deployment, &mounts, &sources, false)?,
                0
            );
            execute(first, "test \"$(cat /workspace/rw)\" = cluster-file")?;
            assert_eq!(
                client.materialize_sources(&deployment, &mounts, &sources, true)?,
                2
            );
            for environment in &environments {
                assert_eq!(inode, execute(environment, "stat -c %i /workspace/rw")?);
                execute(
                    environment,
                    "test \"$(cat /workspace/ro)\" = explicit-refresh && test \"$(cat /workspace/rw)\" = explicit-refresh && test \"$(cat /workspace/directory/child)\" = host-child",
                )?;
            }
            execute(first, "test \"$(cat /workspace/copied)\" = private-copy")?;
            eprintln!(
                "input check: RO/RW, shared file identity, directory replacement, private copies and explicit in-place refresh passed"
            );
            let effect = RuntimeEffect::new(
                &Id::new("retained-input-restart").unwrap(),
                "realize",
                &plan,
            )
            .unwrap();
            request.environment_instance = EnvironmentInstanceId::new("first").unwrap();
            request.prior = Some(provider.stop_environment(&effect, first)?);
            fs::write(inputs.0.join("shared"), b"stale-host\n").unwrap();
            let retained = provider
                .realize_environment(&effect, &request)
                .map_err(failure)?
                .payload
                .unwrap();
            assert_ne!(retained.compute_instance_id(), first.compute_instance_id());
            assert_eq!(disk(&retained), disk(first));
            assert_eq!(inode, execute(&retained, "stat -c %i /workspace/rw")?);
            execute(
                &retained,
                "test \"$(cat /workspace/rw)\" = explicit-refresh && test \"$(cat /workspace/private)\" = private-work && test \"$(cat /workspace/copied)\" = private-copy",
            )?;
            for (index, environment) in [&retained, second].into_iter().enumerate() {
                let stopped = provider.stop_environment(&effect, environment)?;
                let preview = spacesuit_core::backend::removal_preview(
                    spacesuit_core::operations::DestructiveOperation::Remove,
                    &stopped,
                    plan.fingerprint(),
                    vec![
                        spacesuit_core::operations::DurabilityScope::Compute,
                        spacesuit_core::operations::DurabilityScope::Workspace,
                        spacesuit_core::operations::DurabilityScope::CodexSession,
                        spacesuit_core::operations::DurabilityScope::Engine,
                    ],
                )
                .unwrap();
                let removal = Id::new(format!("remove-input-{index}")).unwrap();
                provider.remove_environment_resources(
                    &RuntimeEffect::new(&removal, "remove", &plan).unwrap(),
                    &stopped,
                    &preview,
                    removal.clone(),
                )?;
                assert!(provider.remaining_resources(&stopped)?.is_empty());
            }
            assert_eq!(fs::read(inputs.0.join("sibling")).unwrap(), b"unselected\n");
            assert!(
                client
                    .call(
                        "confirm no source helpers remain",
                        false,
                        pods.list(&Default::default())
                    )?
                    .items
                    .is_empty()
            );
            eprintln!(
                "input check: retained restart kept cluster data and private work with stale host bytes present"
            );
            Ok(())
        },
    ));
    let removed = (|| -> Result<(), crate::KubernetesError> {
        let targets = client.installation_removal_targets(&deployment)?;
        let nodes = client.node_removal_targets(&deployment)?;
        client.set_installation_removing(&deployment, true)?;
        client.remove_installation_claims(&deployment, &targets)?;
        client.remove_node_files(&deployment, &nodes)?;
        client.stop_node_engine(&deployment, &nodes.engine_uid)?;
        client.remove_installation_namespaces(&deployment, &targets)?;
        client.retire_storage_configuration(&deployment)?;
        Ok(())
    })();
    cleanup.namespaces.clear();
    removed.expect("live-input installation cleanup incomplete; preserve exact resources");
    result
        .expect("live input fixture assertion failed")
        .expect("real shared inputs did not pass");
}

#[test]
#[ignore = "requires explicit local k3d and current Controller, engine and environment image pins"]
fn live_source_failures_preserve_uncertainty_and_clean_exact_helpers() {
    use k8s_openapi::api::core::v1::{PersistentVolume, PersistentVolumeClaim};
    let inputs = Inputs::create();
    fs::write(inputs.0.join("tree/z-refusal"), b"host-refusal\n").unwrap();
    let (client, facts, mut deployment, mut cleanup) = installed_engine_fixture("source-fault");
    let image = ImagePin::new(std::env::var("SPACESUIT_K8S_NETWORK_TEST_IMAGE").unwrap()).unwrap();
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(
        || -> Result<(), crate::KubernetesError> {
            client.prepare_storage(&deployment)?;
            deployment.default_runtime.qualification_digest = client.qualify_installation(
                &deployment,
                &facts,
                &image,
                &Id::new("qualify-source-fault").unwrap(),
            )?;
            let configuration = ConfigurationDocument::from_yaml_bytes(&serde_json::to_vec(&json!({
                "schema_version":"1", "project":{"name":"source-fault"}, "runtime":"qualification",
                "workspace":{"mode":"local-only"},
                "container":{"engine":{"host":"deny","private":{"enabled":false}}},
                "mounts":{"read_write":[
                    {"source":inputs.0.join("shared"),"target":"/workspace/shared"},
                    {"source":inputs.0.join("tree"),"target":"/workspace/tree"}
                ]}
            })).unwrap()).unwrap().with_kubernetes_backend(&deployment.backend_configuration()?).unwrap();
            let mounts = prepare_live_mounts(&configuration, &inputs.0).unwrap();
            let sources = client.prepare_source_bindings(&deployment, &mounts)?;
            assert_eq!(
                client.materialize_sources(&deployment, &mounts, &sources, false)?,
                2
            );

            // Observe only the synthetic source on its exact bound fixture volume.
            let source = &sources.bindings[0].binding;
            let claims: Api<PersistentVolumeClaim> = Api::namespaced(
                client.api.clone(),
                deployment.workload_namespace.name.as_str(),
            );
            let claim = client.call(
                "bind source witness",
                false,
                claims.get(source.claim_name.as_str()),
            )?;
            assert_eq!(
                claim.metadata.uid.as_deref(),
                Some(source.claim_uid.as_str())
            );
            let volumes: Api<PersistentVolume> = Api::all(client.api.clone());
            let volume = client.call(
                "bind source volume witness",
                false,
                volumes.get(claim.spec.as_ref().unwrap().volume_name.as_deref().unwrap()),
            )?;
            let volume = volume.spec.unwrap();
            assert_eq!(
                volume.claim_ref.unwrap().uid.as_deref(),
                Some(source.claim_uid.as_str())
            );
            let root = volume.host_path.unwrap().path;
            assert!(root.starts_with(&format!(
                "/var/lib/spacesuit-shared/{}/",
                &Digest::of_text(deployment.runtime_id.as_str()).as_str()[7..39]
            )));
            let path = format!("{root}/{}", source.relative_path);
            let nodes = client.node_removal_targets(&deployment)?;
            let node = nodes.nodes.keys().next().unwrap().as_str();
            assert!(node.starts_with(&format!(
                "k3d-{}-",
                std::env::var("SPACESUIT_K8S_TEST_CLUSTER").unwrap()
            )));
            let context = std::env::var("SPACESUIT_K8S_DOCKER_CONTEXT").unwrap();
            let observe = || {
                private_command(
                    "selected source witness",
                    &[
                        "--context",
                        &context,
                        "exec",
                        node,
                        "sh",
                        "-c",
                        "stat -c %i \"$1\"; cat \"$1\"",
                        "source-witness",
                        &path,
                    ],
                    Zeroizing::default(),
                )
            };
            let before = observe();
            assert!(before.ends_with("\nhost-file\n"));
            fs::write(inputs.0.join("shared"), b"interrupted-refresh\n").unwrap();
            interrupt_source_refresh(&client, &deployment, &mounts[0], false, |_, _| {})?;
            assert_eq!(*observe(), *before);
            assert_eq!(
                client.materialize_sources(&deployment, &mounts, &sources, false)?,
                0
            );
            assert_eq!(*observe(), *before);
            assert_eq!(fs::read(inputs.0.join("sibling")).unwrap(), b"unselected\n");
            eprintln!(
                "source fault: one interrupted publication, visible uncertainty, exact helper UID cleanup, unchanged source inode and bytes, no stale-host replay"
            );
            fs::write(inputs.0.join("shared"), b"accepted-refresh\n").unwrap();
            interrupt_source_refresh(
                &client,
                &deployment,
                &mounts[0],
                true,
                |faulty, bindings| {
                    let accepted = observe();
                    assert_eq!(accepted.lines().next(), before.lines().next());
                    assert!(accepted.ends_with("\naccepted-refresh\n"));
                    fs::write(inputs.0.join("shared"), b"unrequested-upload-replay\n").unwrap();
                    assert_eq!(
                        faulty
                            .materialize_sources(&deployment, &mounts[..1], bindings, false)
                            .unwrap(),
                        0
                    );
                    assert_eq!(*observe(), *accepted);
                },
            )?;
            let before = observe();
            eprintln!(
                "source fault: successful upload acknowledgment and exit preceded reply loss; accepted bytes and inode retained, one publication, no ordinary seed replay, exact helper cleanup"
            );
            // A current cluster type conflict aborts publication after the first
            // child write. The archive itself was captured from valid host files.
            let tree_mount = mounts
                .iter()
                .find(|mount| mount.target_path() == "/workspace/tree")
                .unwrap();
            let tree_source = sources
                .bindings
                .iter()
                .find(|source| source.binding.target_path == tree_mount.target_path())
                .unwrap();
            let tree = format!("{root}/{}", tree_source.binding.relative_path);
            let read_tree = || {
                private_command(
                    "partial source witness",
                    &[
                        "--context",
                        &context,
                        "exec",
                        node,
                        "sh",
                        "-c",
                        "set -eu; stat -c %i \"$1\"; cat \"$1/child\"; test -d \"$1/z-refusal\"",
                        "source-witness",
                        &tree,
                    ],
                    Zeroizing::default(),
                )
            };
            private_command(
                "selected source conflict",
                &[
                    "--context",
                    &context,
                    "exec",
                    node,
                    "sh",
                    "-c",
                    "set -eu; test \"$(cat \"$1/z-refusal\")\" = host-refusal; rm -- \"$1/z-refusal\"; mkdir -- \"$1/z-refusal\"",
                    "source-conflict",
                    &tree,
                ],
                Zeroizing::default(),
            );
            let tree_before = read_tree();
            assert!(tree_before.ends_with("\nhost-child\n"));
            fs::write(inputs.0.join("tree/child"), b"partial-refresh\n").unwrap();
            let tree_mounts = std::slice::from_ref(tree_mount);
            let tree_sources = client.prepare_source_bindings(&deployment, tree_mounts)?;
            let error = client
                .materialize_sources(&deployment, tree_mounts, &tree_sources, true)
                .unwrap_err();
            assert!(error.may_have_mutated);
            let partial = read_tree();
            assert_eq!(partial.lines().next(), tree_before.lines().next());
            assert!(partial.ends_with("\npartial-refresh\n"));
            fs::write(inputs.0.join("tree/child"), b"unrequested-replay\n").unwrap();
            assert_eq!(
                client.materialize_sources(&deployment, tree_mounts, &tree_sources, false)?,
                0
            );
            assert_eq!(*read_tree(), *partial);
            assert_eq!(*observe(), *before);
            let pods: Api<Pod> = Api::namespaced(
                client.api.clone(),
                deployment.workload_namespace.name.as_str(),
            );
            assert!(
                client
                    .call(
                        "confirm failed publication helper cleanup",
                        false,
                        pods.list(&Default::default())
                    )?
                    .items
                    .is_empty()
            );
            eprintln!(
                "source fault: partial directory refresh remained visible and uncertain; ordinary seed did not replay it, other source preserved and all helpers removed"
            );
            Ok(())
        },
    ));
    let removed = (|| -> Result<(), crate::KubernetesError> {
        let targets = client.installation_removal_targets(&deployment)?;
        let nodes = client.node_removal_targets(&deployment)?;
        client.set_installation_removing(&deployment, true)?;
        client.remove_installation_claims(&deployment, &targets)?;
        client.remove_node_files(&deployment, &nodes)?;
        client.stop_node_engine(&deployment, &nodes.engine_uid)?;
        client.remove_installation_namespaces(&deployment, &targets)?;
        client.retire_storage_configuration(&deployment)?;
        cleanup.namespaces.clear();
        Ok(())
    })();
    removed.expect("source-fault installation cleanup incomplete");
    result
        .expect("source-fault assertion failed")
        .expect("source-fault qualification failed");
}
