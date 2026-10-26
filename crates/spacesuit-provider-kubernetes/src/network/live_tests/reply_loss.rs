//! TC-CON-BACKEND-KUBERNETES-001 / K13: installed provider reply-loss boundaries.
//! Native commands, Controller journal recovery, upload and turns remain separate.
use super::*;
use crate::{KubernetesResourceSet, KubernetesRuntimeProvider, ResourceKind};
use futures_util::StreamExt;
use k8s_openapi::{api::apps::v1::StatefulSet, apimachinery::pkg::apis::meta::v1::ObjectMeta};
use kube::{api::AttachParams, client::Body, core::Request};
use spacesuit_core::{
    backend::{
        ProviderFailure, RuntimeEffect, RuntimeEffectResponse, RuntimeResources,
        RuntimeWorkspaceRequest, removal_preview,
    },
    configuration::ResolvedPlan,
    operations::{DestructiveOperation, DurabilityScope},
};
use std::sync::{Arc, Mutex};

#[derive(Clone, Copy, Default)]
enum Phase {
    #[default]
    Before,
    After,
    Pass,
}
enum Boundary {
    Create,
    Delete(String),
    Exec,
}
#[derive(Default)]
struct Calls {
    phase: Phase,
    attempted: usize,
    forwarded: usize,
    deletes: usize,
    desired: Option<ObjectMeta>,
    created: Option<ObjectMeta>,
}
fn lost() -> kube::Error {
    kube::Error::Service(
        std::io::Error::new(
            std::io::ErrorKind::ConnectionAborted,
            "selected provider reply interrupted",
        )
        .into(),
    )
}
fn uncertain(error: ProviderFailure) {
    assert!(error.may_have_mutated, "reply loss must retain uncertainty");
    assert!(!error.retryable, "uncertain work must not be replayed");
}
fn counts(calls: &Arc<Mutex<Calls>>, attempted: usize, forwarded: usize) {
    let calls = calls.lock().unwrap();
    assert_eq!((calls.attempted, calls.forwarded), (attempted, forwarded));
}

// The original authenticated client forwards every request. Only the exact
// selected call loses its reply; counters remain enabled during reconciliation.
fn interrupted(
    client: &KubernetesClient,
    deployment: &Deployment,
    expected: http::Request<Vec<u8>>,
    boundary: Boundary,
) -> (KubernetesClient, Arc<Mutex<Calls>>) {
    let calls = Arc::new(Mutex::new(Calls::default()));
    let observed = calls.clone();
    let api = client.api.clone();
    let service = tower::service_fn(move |request: http::Request<Body>| {
        let (api, observed) = (api.clone(), observed.clone());
        let selected = request.method() == expected.method() && request.uri() == expected.uri();
        let create = matches!(boundary, Boundary::Create);
        let exec = matches!(boundary, Boundary::Exec);
        let uid = match &boundary {
            Boundary::Delete(uid) => Some(uid.clone()),
            _ => None,
        };
        async move {
            let phase = {
                let mut calls = observed.lock().unwrap();
                calls.deletes += usize::from(request.method() == http::Method::DELETE);
                if selected {
                    calls.attempted += 1;
                }
                calls.phase
            };
            if !selected {
                return api.send(request).await;
            }
            if matches!(phase, Phase::Pass) {
                observed.lock().unwrap().forwarded += 1;
                return api.send(request).await;
            }
            let (parts, body) = request.into_parts();
            let bytes = body.collect_bytes().await?;
            if create {
                let object: StatefulSet = serde_json::from_slice(&bytes).unwrap();
                let mut calls = observed.lock().unwrap();
                if let Some(desired) = &calls.desired {
                    assert_eq!(&object.metadata, desired);
                }
                calls.desired = Some(object.metadata);
            }
            if let Some(uid) = uid {
                let params: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
                assert_eq!(params["preconditions"]["uid"].as_str(), Some(uid.as_str()));
                assert!(
                    params["preconditions"]["resourceVersion"]
                        .as_str()
                        .is_some_and(|value| !value.is_empty())
                );
            }
            if matches!(phase, Phase::Before) {
                return Err(lost());
            }
            observed.lock().unwrap().forwarded += 1;
            if exec {
                // Consume this one real connection without returning its successful
                // terminal status to the caller. No proxy or replacement exec exists.
                tokio::time::timeout(Duration::from_secs(20), async {
                    let request = http::Request::from_parts(parts, bytes.to_vec());
                    let mut stream = api.connect(request).await.unwrap().into_stream();
                    let mut received = 0;
                    while let Some(frame) = stream.next().await {
                        let frame = frame.unwrap();
                        received += frame.len();
                        assert!(
                            received <= 4096,
                            "exec completion witness exceeded its bound"
                        );
                        if frame.is_binary() {
                            let data = frame.into_data();
                            if data.first() == Some(&3) {
                                let status: serde_json::Value =
                                    serde_json::from_slice(&data[1..]).unwrap();
                                assert_eq!(
                                    status["status"], "Success",
                                    "selected exec did not succeed"
                                );
                                return;
                            }
                        }
                    }
                    panic!("selected exec ended without a successful terminal status");
                })
                .await
                .expect("selected exec did not complete within 20 seconds");
            } else {
                let response = api
                    .send(http::Request::from_parts(parts, Body::from(bytes.to_vec())))
                    .await?;
                assert!(
                    response.status().is_success(),
                    "selected mutation was not accepted"
                );
                if create {
                    assert_eq!(response.status(), http::StatusCode::CREATED);
                    let object: StatefulSet =
                        serde_json::from_slice(&response.into_body().collect_bytes().await?)
                            .unwrap();
                    observed.lock().unwrap().created = Some(object.metadata);
                }
            }
            Err(lost())
        }
    });
    let _entered = crate::client::executor().unwrap().enter();
    (
        KubernetesClient::with_test_api(
            client.runtime_id.clone(),
            kube::Client::new(service, deployment.workload_namespace.name.as_str()),
        ),
        calls,
    )
}

pub(super) fn create(
    client: &KubernetesClient,
    deployment: &Deployment,
    effect: &RuntimeEffect<'_>,
    request: &RuntimeWorkspaceRequest<KubernetesResourceSet>,
) -> Result<RuntimeEffectResponse<KubernetesResourceSet, KubernetesResourceSet>, ProviderFailure> {
    let workloads: Api<StatefulSet> = Api::namespaced(
        client.api.clone(),
        deployment.workload_namespace.name.as_str(),
    );
    let expected = Request::new(workloads.resource_url())
        .create(&PostParams::default(), Vec::new())
        .unwrap();
    let (faulty, calls) = interrupted(client, deployment, expected, Boundary::Create);
    let provider = KubernetesRuntimeProvider::new(faulty, deployment.clone())?;
    let failure = provider.realize_environment(effect, request).err();
    uncertain(failure.expect("create reply must be lost"));
    counts(&calls, 1, 0);
    let desired = calls.lock().unwrap().desired.clone().unwrap();
    let name = desired.name.as_deref().unwrap();
    let owner: crate::ResourceOwner = serde_json::from_str(
        &desired.annotations.as_ref().unwrap()[crate::resources::OWNER_ANNOTATION],
    )
    .unwrap();
    assert_eq!(
        owner.creation_idempotency_key.as_ref(),
        Some(&effect.idempotency_key)
    );
    assert!(
        client
            .call("witness create absence", false, workloads.get_opt(name))?
            .is_none()
    );
    calls.lock().unwrap().phase = Phase::After;
    let failure = provider.realize_environment(effect, request).err();
    uncertain(failure.expect("create reply must be lost"));
    counts(&calls, 2, 1);
    let created = calls.lock().unwrap().created.clone().unwrap();
    let observed = client.call(
        "witness original created object",
        false,
        workloads.get(name),
    )?;
    assert_eq!(observed.metadata.uid, created.uid);
    for (key, value) in desired.annotations.as_ref().unwrap() {
        assert_eq!(
            observed.metadata.annotations.as_ref().unwrap().get(key),
            Some(value)
        );
    }
    calls.lock().unwrap().phase = Phase::Pass;
    let result = provider.realize_environment(effect, request)?;
    let workload = result
        .payload
        .as_ref()
        .unwrap()
        .handles()
        .iter()
        .find(|handle| handle.kind == ResourceKind::StatefulSet)
        .unwrap();
    assert_eq!(Some(workload.uid.as_str()), created.uid.as_deref());
    assert_eq!(workload.owner, owner);
    counts(&calls, 2, 1);
    eprintln!("provider reply loss: create before/after acceptance reconciled the original UID");
    Ok(result)
}

pub(super) fn exec_loss(
    client: &KubernetesClient,
    deployment: &Deployment,
    selected: &PodSelection,
) {
    const PATH: &str = "/workspace/.spacesuit-k13-exec";
    let inspection = format!("if test -e {PATH}; then cat {PATH}; else printf absent; fi");
    let read = || super::exec(client, deployment, selected, &["sh", "-c", &inspection]);
    assert_eq!(read(), ("absent".into(), 0));
    let argv = [
        "sh".into(),
        "-c".into(),
        format!("set -eu; printf x >> {PATH}; /usr/bin/sync -- {PATH} /workspace"),
        "spacesuit-k13-exec".into(),
    ];
    let pods: Api<Pod> = Api::namespaced(client.api.clone(), selected.namespace.name.as_str());
    let expected = Request::new(pods.resource_url())
        .exec(
            selected.name.as_str(),
            argv.clone(),
            &AttachParams {
                container: Some(selected.container_name.as_str().into()),
                stdin: false,
                stdout: true,
                stderr: true,
                tty: false,
                ..Default::default()
            },
        )
        .unwrap();
    let (faulty, calls) = interrupted(client, deployment, expected, Boundary::Exec);
    for (phase, attempted, forwarded, expected) in
        [(Phase::Before, 1, 0, "absent"), (Phase::After, 2, 1, "x")]
    {
        calls.lock().unwrap().phase = phase;
        let error = match faulty.exec_stream(deployment, selected, &argv, false, false) {
            Err(error) => error,
            Ok(_) => panic!("selected exec reply was not interrupted"),
        };
        uncertain(error.into());
        counts(&calls, attempted, forwarded);
        assert_eq!(read(), (expected.into(), 0));
    }
    calls.lock().unwrap().phase = Phase::Pass;
    assert_eq!(read(), ("x".into(), 0));
    counts(&calls, 2, 1);
    assert_eq!(
        super::exec(client, deployment, selected, &["rm", "--", PATH]).1,
        0
    );
    eprintln!("provider reply loss: successful exec stayed uncertain and ran once");
}

pub(super) fn remove(
    client: &KubernetesClient,
    deployment: &Deployment,
    plan: &ResolvedPlan,
    stopped: &KubernetesResourceSet,
) -> Result<(), crate::KubernetesError> {
    let preview = removal_preview(
        DestructiveOperation::Remove,
        stopped,
        plan.fingerprint(),
        vec![
            DurabilityScope::Compute,
            DurabilityScope::Workspace,
            DurabilityScope::CodexSession,
            DurabilityScope::Engine,
        ],
    )
    .unwrap();
    let mut target = None;
    for candidate in preview.selected_candidates() {
        let handle = stopped
            .owned_handles()
            .find(|handle| {
                handle.ownership_proof(stopped.creation_nonce()).as_ref()
                    == Ok(&candidate.ownership)
            })
            .unwrap();
        if client.inspect_resource(deployment, handle)?.is_some() {
            target = Some(handle.clone());
            break;
        }
    }
    let target = target.expect("removal must own a present resource");
    let (prefix, plural) = match target.kind {
        ResourceKind::StatefulSet => ("/apis/apps/v1", "statefulsets"),
        ResourceKind::Pod => ("/api/v1", "pods"),
        ResourceKind::PersistentVolumeClaim => ("/api/v1", "persistentvolumeclaims"),
        ResourceKind::Service => ("/api/v1", "services"),
        ResourceKind::ConfigMap => ("/api/v1", "configmaps"),
    };
    let collection = format!(
        "{prefix}/namespaces/{}/{plural}",
        deployment.workload_namespace.name.as_str()
    );
    let expected = Request::new(&collection)
        .delete(target.name.as_str(), &DeleteParams::default())
        .unwrap();
    let (faulty, calls) = interrupted(
        client,
        deployment,
        expected,
        Boundary::Delete(target.uid.as_str().into()),
    );
    let provider = KubernetesRuntimeProvider::new(faulty, deployment.clone())?;
    let operation = Id::new("remove-environment-reply-loss-check").unwrap();
    let effect = RuntimeEffect::new(&operation, "remove", plan).unwrap();
    let remove =
        || provider.remove_environment_resources(&effect, stopped, &preview, operation.clone());
    uncertain(remove().err().expect("delete reply must be lost").into());
    counts(&calls, 1, 0);
    assert!(client.inspect_resource(deployment, &target)?.is_some());
    calls.lock().unwrap().phase = Phase::After;
    uncertain(remove().err().expect("delete reply must be lost").into());
    counts(&calls, 2, 1);
    let deadline = Instant::now() + Duration::from_secs(120);
    while client.inspect_resource(deployment, &target)?.is_some() {
        assert!(
            Instant::now() < deadline,
            "accepted exact deletion remains pending"
        );
        thread::sleep(Duration::from_millis(200));
    }
    calls.lock().unwrap().phase = Phase::Pass;
    remove()?;
    counts(&calls, 2, 1);
    assert!(provider.remaining_resources(stopped)?.is_empty());
    let deletes = calls.lock().unwrap().deletes;
    remove()?;
    assert_eq!(
        calls.lock().unwrap().deletes,
        deletes,
        "completed removal was replayed"
    );
    counts(&calls, 2, 1);
    eprintln!("provider reply loss: deletion reconciled its original operation and UID");
    Ok(())
}
