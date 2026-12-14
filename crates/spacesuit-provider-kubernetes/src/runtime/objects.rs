//! Owned environment objects. Ordinary retained stop never changes the template
//! or claim; initial seeding finishes before the first admitted boot.
use super::*;
use crate::client::wait_change;
use k8s_openapi::{
    api::{
        apps::v1::StatefulSet,
        core::v1::{ConfigMap, PersistentVolumeClaim, Pod, Service},
    },
    apimachinery::pkg::apis::meta::v1::ObjectMeta,
};
use kube::{
    Api, Resource,
    api::{Patch, PatchParams},
};
use serde::{Serialize, de::DeserializeOwned};
use serde_json::{Value, json};
use spacesuit_core::{
    backend::{ProviderFailure, RuntimeEffect, RuntimePhaseTiming, RuntimeWorkspaceRequest},
    configuration::{StorageConfiguration, StorageMode},
    environment::PreparedEnvironment,
};
use std::{collections::BTreeMap, fmt::Debug};

const LAYOUT: &str = "spacesuit.dev/root-layout";
pub(super) const KEYS: &str = "spacesuit.dev/ssh-authorized-keys";
const SEED: &str = "image-seed";
#[path = "seed.rs"]
mod seed;
#[cfg(test)]
#[path = "seed_tests.rs"]
mod seed_tests;
#[cfg(test)]
#[path = "storage_tests.rs"]
mod storage_tests;
use seed::SCRIPT as SEED_SCRIPT;

fn conflict() -> KubernetesError {
    failure(
        KubernetesReason::ResourceConflict,
        "environment object differs from its recorded owner or intent",
    )
}

pub(super) use crate::resources::compute_stopped;

pub(super) fn metadata(
    deployment: &Deployment,
    owner: &ResourceOwner,
    scope: ResourceScope,
    intent: &Digest,
) -> ObjectMeta {
    ObjectMeta {
        name: Some(
            resource_name(&deployment.runtime_id, owner, scope)
                .as_str()
                .into(),
        ),
        namespace: Some(deployment.workload_namespace.name.as_str().into()),
        labels: Some(BTreeMap::from([
            (
                crate::installation::RUNTIME_LABEL.into(),
                resource_label(&deployment.runtime_id),
            ),
            (
                "spacesuit.dev/project".into(),
                resource_label(&owner.project_id),
            ),
            (
                "spacesuit.dev/environment".into(),
                resource_label(&owner.environment_id),
            ),
            ("spacesuit.dev/scope".into(), scope.as_str().into()),
        ])),
        annotations: Some(BTreeMap::from([
            (
                crate::installation::RUNTIME_ANNOTATION.into(),
                deployment.runtime_id.to_string(),
            ),
            (
                crate::installation::NAMESPACE_ANNOTATION.into(),
                deployment.workload_namespace.uid.as_str().into(),
            ),
            (
                crate::resources::OWNER_ANNOTATION.into(),
                serde_json::to_string(owner).expect("typed owner serializes"),
            ),
            (
                crate::resources::SCOPE_ANNOTATION.into(),
                scope.as_str().into(),
            ),
            (
                crate::resources::INTENT_ANNOTATION.into(),
                intent.to_string(),
            ),
        ])),
        ..Default::default()
    }
}

pub(crate) fn receipt(
    deployment: &Deployment,
    kind: ResourceKind,
    meta: &ObjectMeta,
) -> Result<ResourceHandle, KubernetesError> {
    let annotations = meta.annotations.as_ref().ok_or_else(conflict)?;
    let text = |name: &str| annotations.get(name).ok_or_else(conflict);
    let handle = ResourceHandle {
        runtime_id: Id::new(text(crate::installation::RUNTIME_ANNOTATION)?)
            .map_err(|_| conflict())?,
        namespace_uid: ObjectUid::new(text(crate::installation::NAMESPACE_ANNOTATION)?)?,
        api_group: kind.api_group(),
        kind,
        name: ObjectName::new(meta.name.clone().ok_or_else(conflict)?)?,
        uid: ObjectUid::new(meta.uid.clone().ok_or_else(conflict)?)?,
        resource_version: meta.resource_version.clone().ok_or_else(conflict)?,
        scope: serde_json::from_value(json!(text(crate::resources::SCOPE_ANNOTATION)?))
            .map_err(|_| conflict())?,
        intent_digest: Digest::try_from(text(crate::resources::INTENT_ANNOTATION)?.clone())
            .map_err(|_| conflict())?,
        owner: serde_json::from_str(text(crate::resources::OWNER_ANNOTATION)?)
            .map_err(|_| conflict())?,
    };
    handle.observe(deployment, meta)
}

/// Compare declared fields; Kubernetes supplies additional defaulted fields.
/// Lists are exact, so an injected container, mount or capability is rejected.
pub(super) fn contains(observed: &Value, desired: &Value) -> bool {
    match desired {
        Value::Object(fields) => observed.as_object().is_some_and(|actual| {
            fields.iter().all(|(key, expected)| match actual.get(key) {
                Some(value) => contains(value, expected),
                // Kubernetes omits these non-pointer flags when false. Other
                // fields, including hostUsers, must remain explicitly present.
                None => {
                    expected == &Value::Bool(false)
                        && matches!(
                            key.as_str(),
                            "readOnly" | "hostNetwork" | "hostPID" | "hostIPC"
                        )
                }
            })
        }),
        Value::Array(items) => observed.as_array().is_some_and(|actual| {
            actual.len() == items.len()
                && actual
                    .iter()
                    .zip(items)
                    .all(|(value, expected)| contains(value, expected))
        }),
        _ => observed == desired,
    }
}

pub(super) fn ensure<K>(
    provider: &KubernetesRuntimeProvider,
    kind: ResourceKind,
    desired: &K,
) -> Result<K, KubernetesError>
where
    K: Resource<DynamicType = (), Scope = kube::core::NamespaceResourceScope>
        + Clone
        + Debug
        + DeserializeOwned
        + Serialize,
{
    provider.client.check_installation(&provider.deployment)?;
    let api: Api<K> = Api::namespaced(
        provider.client.api.clone(),
        provider.deployment.workload_namespace.name.as_str(),
    );
    let name = desired.meta().name.as_deref().ok_or_else(conflict)?;
    let mut created = false;
    let current =
        match provider
            .client
            .call("read exact environment object", false, api.get_opt(name))?
        {
            Some(current) => current,
            None if desired.meta().uid.is_some() => {
                return Err(failure(
                    if kind == ResourceKind::PersistentVolumeClaim {
                        KubernetesReason::StorageUnavailable
                    } else {
                        KubernetesReason::ResourceConflict
                    },
                    "retained environment resource is absent",
                ));
            }
            None => {
                let current = provider.client.call(
                    "create exact environment object",
                    true,
                    api.create(&Default::default(), desired),
                )?;
                created = true;
                current
            }
        };
    (|| {
        let expected = serde_json::to_value(desired).map_err(|_| conflict())?;
        let actual = serde_json::to_value(&current).map_err(|_| conflict())?;
        if current.meta().deletion_timestamp.is_some() || !contains(&actual, &expected) {
            return Err(conflict());
        }
        receipt(&provider.deployment, kind, current.meta())?;
        provider.client.check_installation(&provider.deployment)?;
        Ok(current)
    })()
    .map_err(|error| {
        if created {
            after_mutation(error)
        } else {
            error
        }
    })
}

struct Objects {
    owner: ResourceOwner,
    workspace_id: Id,
    nonce: Id,
    intent: Digest,
    workload: StatefulSet,
    claims: Vec<PersistentVolumeClaim>,
    service: Service,
    bootstrap: ConfigMap,
    user: Id,
    sources: PreparedSourceBindings,
    policy: Option<super::policy::PolicyObjects>,
    seed_needed: bool,
    retired_claims: Vec<ResourceHandle>,
    workspace_retained: bool,
}

fn decode<T: DeserializeOwned>(value: Value) -> Result<T, KubernetesError> {
    serde_json::from_value(value).map_err(|_| {
        failure(
            KubernetesReason::StateIncompatible,
            "generated environment object is invalid",
        )
    })
}

fn retained_scopes(storage: StorageConfiguration) -> impl Iterator<Item = ResourceScope> {
    [
        (ResourceScope::Workspace, storage.workspace),
        (ResourceScope::CodexHome, storage.codex_home),
    ]
    .into_iter()
    .filter_map(|(scope, mode)| (mode == StorageMode::Volume).then_some(scope))
}

fn storage_claim(
    deployment: &Deployment,
    owner: &ResourceOwner,
    intent: &Digest,
    scope: ResourceScope,
    prior: Option<&KubernetesResourceSet>,
    cleanup: Option<&spacesuit_core::operations::DestructivePreview>,
) -> Result<PersistentVolumeClaim, KubernetesError> {
    let meta = retained_metadata(deployment, owner, intent, scope, prior, cleanup);
    decode(
        json!({"apiVersion":"v1","kind":"PersistentVolumeClaim","metadata":meta,
        "spec":{"accessModes":["ReadWriteOnce"],"storageClassName":deployment.storage.class_name,
            "volumeMode":"Filesystem","resources":{"requests":{"storage":format!("{}Gi",deployment.storage.environment_gib)}}}}),
    )
}

fn retained_metadata(
    deployment: &Deployment,
    owner: &ResourceOwner,
    intent: &Digest,
    scope: ResourceScope,
    prior: Option<&KubernetesResourceSet>,
    cleanup: Option<&spacesuit_core::operations::DestructivePreview>,
) -> ObjectMeta {
    // Retained objects keep their original receipt across configuration changes.
    // Pin the UID so a missing recorded object cannot become an empty successor.
    if let Some(prior) = prior
        && let Some(retained) = prior
            .handles()
            .iter()
            .find(|handle| handle.scope == scope && handle.kind != ResourceKind::Pod)
        && !cleanup.is_some_and(|preview| {
            preview.selected_candidates().any(|candidate| {
                retained.ownership_proof(prior.creation_nonce()).as_ref()
                    == Ok(&candidate.ownership)
            })
        })
    {
        let mut meta = metadata(deployment, &retained.owner, scope, &retained.intent_digest);
        meta.name = Some(retained.name.as_str().into());
        meta.uid = Some(retained.uid.as_str().into());
        meta
    } else {
        metadata(deployment, owner, scope, intent)
    }
}

fn build(
    provider: &KubernetesRuntimeProvider,
    effect: &RuntimeEffect<'_>,
    request: &RuntimeWorkspaceRequest<KubernetesResourceSet>,
) -> Result<Objects, KubernetesError> {
    let deployment = &provider.deployment;
    if !effect.plan.binds_configuration(&request.configuration) {
        return Err(failure(
            KubernetesReason::TargetMismatch,
            "resolved plan does not bind this qualified installation",
        ));
    }
    if let Some(prior) = &request.prior {
        provider.check_retained_binding(effect, prior)?;
    } else {
        let backend = deployment.backend_configuration()?;
        if effect.plan.provider_binding().is_none_or(|binding| {
            binding.backend != backend
                || binding.qualification_digest != deployment.default_runtime.qualification_digest
        }) {
            return Err(failure(
                KubernetesReason::TargetMismatch,
                "resolved plan does not bind this qualified installation",
            ));
        }
    }
    let strong = request.configuration.network_control_enabled();
    let requirements = if strong {
        request
            .projections
            .managed_codex_requirements
            .as_ref()
            .map(super::materialization::requirements_content)
            .transpose()?
    } else {
        None
    };
    if request
        .projections
        .mounts
        .iter()
        .map(|mount| mount.target_path())
        .chain(
            request
                .projections
                .files
                .iter()
                .map(|file| file.target_path()),
        )
        .any(|target| target == "/" || target == "/spacesuit" || target.starts_with("/spacesuit/"))
    {
        return Err(failure(
            KubernetesReason::ResourceConflict,
            "input target overlaps protected provider control files",
        ));
    }
    let sources = provider
        .client
        .prepare_source_bindings(deployment, &request.projections.mounts)?;
    if effect.plan.provider_binding().is_none_or(|binding| {
        sources.digest().as_ref().ok() != Some(&binding.source_bindings_digest)
    }) {
        return Err(failure(
            KubernetesReason::TargetMismatch,
            "live-source claim or selection differs from the accepted plan",
        ));
    }
    ImagePin::new(request.image.as_str())?;
    let environment = PreparedEnvironment::from_configuration(
        &request.configuration,
        &request.environment_instance,
    )
    .map_err(|_| {
        failure(
            KubernetesReason::StateIncompatible,
            "environment inputs are invalid",
        )
    })?;
    let user = Id::new(environment.runtime_user()).map_err(|_| conflict())?;
    if user.as_str().contains(['.', ':']) {
        return Err(conflict());
    }
    let project = Id::new(request.configuration.project_id()).map_err(|_| conflict())?;
    let environment_id = Id::new(environment.environment_id()).map_err(|_| conflict())?;
    let mut owner = match &request.prior {
        Some(prior) => {
            provider.check(prior)?;
            if prior.project_id() != &project
                || prior.environment_id() != &environment_id
                || prior.runtime_user() != &user
            {
                return Err(conflict());
            }
            if let Some(cleanup) = &request.cleanup {
                prior.validate_removal(cleanup).map_err(|_| conflict())?;
            }
            handle(prior, ResourceKind::StatefulSet, ResourceScope::Compute)?
                .owner
                .clone()
        }
        None => ResourceOwner {
            project_id: project.clone(),
            environment_id: environment_id.clone(),
            generation: None,
            creation_idempotency_key: Some(effect.idempotency_key.clone()),
        },
    };
    // Acquisition settings describe the next checkout, while retained resource
    // ownership continues to use the environment's recorded workspace identity.
    let (workspace_id, nonce) = if let Some(prior) = &request.prior {
        (prior.workspace_id().clone(), prior.creation_nonce().clone())
    } else {
        let workspace_id = Id::new(request.workspace.workspace_id()).map_err(|_| conflict())?;
        let digest = Digest::of_json(&json!({"runtime": deployment.runtime_id, "project":project, "environment":environment_id, "workspace":workspace_id})).map_err(|_| conflict())?;
        let nonce =
            Id::new(format!("creation-{}", &digest.as_str()[7..39])).map_err(|_| conflict())?;
        (workspace_id, nonce)
    };
    let environment_bindings = request
        .projections
        .environment
        .iter()
        .map(|binding| json!({"name":binding.name(),"valueDigest":binding.value_digest()}))
        .collect::<Vec<_>>();
    let intent_for = |owner: &ResourceOwner| {
        Digest::of_json(&json!({"configuration":request.configuration.configuration_digest(), "plan":effect.plan.fingerprint(), "image":request.image, "session":request.environment_instance, "owner":owner,"environment":environment_bindings})).map_err(|_| conflict())
    };
    let mut intent = intent_for(&owner)?;
    if let Some(prior) = &request.prior
        && (request.rebuild
            || handle(prior, ResourceKind::StatefulSet, ResourceScope::Compute)?.intent_digest
                != intent)
    {
        owner.generation = None;
        owner.creation_idempotency_key = Some(effect.idempotency_key.clone());
        intent = intent_for(&owner)?;
    }
    if let Some(prior) = &request.prior
        && prior.has_pending_storage_transfer()
        && handle(prior, ResourceKind::StatefulSet, ResourceScope::Compute)?.intent_digest != intent
    {
        return Err(failure(
            KubernetesReason::StateIncompatible,
            "previous storage transfer cleanup is incomplete",
        ));
    }
    let policy = provider.prepare_policy_objects(effect, request, &owner, &intent)?;
    let meta = |scope| metadata(deployment, &owner, scope, &intent);
    let retained_meta = |scope| {
        retained_metadata(
            deployment,
            &owner,
            &intent,
            scope,
            request.prior.as_ref(),
            request.cleanup.as_ref(),
        )
    };
    let reconfigured = if let Some(prior) = &request.prior {
        handle(prior, ResourceKind::StatefulSet, ResourceScope::Compute)?.intent_digest != intent
    } else {
        false
    };
    let mut workload_meta = meta(ResourceScope::Compute);
    workload_meta.uid = retained_meta(ResourceScope::Compute).uid;
    let refresh_filesystem = retained_meta(ResourceScope::Environment).uid.is_some()
        && request.prior.as_ref().is_some_and(|prior| {
            request.rebuild
                || prior.image() != &request.image
                || (prior.mode() == PrivilegeMode::Strong) != strong
        });
    let labels = workload_meta.labels.clone().ok_or_else(conflict)?;
    let claim_name = resource_name(&deployment.runtime_id, &owner, ResourceScope::Environment);
    let bootstrap_name = resource_name(&deployment.runtime_id, &owner, ResourceScope::Bootstrap);
    let service_name = resource_name(
        &deployment.runtime_id,
        &owner,
        ResourceScope::SessionService,
    );
    let mut primary_meta = workload_meta.clone();
    primary_meta.name = None;
    primary_meta.uid = None;
    primary_meta
        .annotations
        .as_mut()
        .ok_or_else(conflict)?
        .insert(KEYS.into(), String::new());
    let seccomp = json!({"type":"Localhost", "localhostProfile":deployment.default_runtime.seccomp.profile_name.as_str()});
    let mut env = vec![
        json!({"name":"HOME", "value":format!("/home/{user}")}),
        json!({"name":"CODEX_HOME", "value":format!("/home/{user}/.codex")}),
    ];
    env.extend(
        request
            .projections
            .environment
            .iter()
            .map(|binding| binding.expose(|value| json!({"name":binding.name(),"value":value}))),
    );
    let mut volumes = vec![
        json!({"name":"environment", "persistentVolumeClaim":{"claimName":claim_name}}),
        json!({"name":"run", "emptyDir":{"medium":"Memory", "sizeLimit":"64Mi"}}),
        json!({"name":"tmp", "emptyDir":{"medium":"Memory", "sizeLimit":"256Mi"}}),
        json!({"name":"ssh", "configMap":{"name":bootstrap_name, "defaultMode":292}}),
        json!({"name":"keys", "downwardAPI":{"defaultMode":292,"items":[{"path":"authorized_keys","fieldRef":{"apiVersion":"v1","fieldPath":format!("metadata.annotations['{KEYS}']")}}]}}),
    ];
    let mut mounts = vec![
        json!({"name":"run","mountPath":"/run"}),
        json!({"name":"tmp","mountPath":"/tmp"}),
        json!({"name":"ssh","mountPath":"/spacesuit/ssh","readOnly":true}),
        json!({"name":"keys","mountPath":"/spacesuit/keys","readOnly":true}),
    ];
    if requirements.is_some() {
        mounts.push(
            json!({"name":"ssh","mountPath":super::materialization::REQUIREMENTS_PATH,
            "subPath":super::materialization::REQUIREMENTS_KEY,"readOnly":true}),
        );
    }
    let mut seed_mounts = vec![json!({"name":"environment","mountPath":"/seed"})];
    let mut seed_needed = refresh_filesystem;
    let mut previous_storage = ["image", "image"];
    let mut retired_claims = Vec::new();
    let selected_scopes = retained_scopes(request.configuration.storage()).collect::<Vec<_>>();
    for (index, scope) in [ResourceScope::Workspace, ResourceScope::CodexHome]
        .into_iter()
        .enumerate()
    {
        let prior_claim = request
            .prior
            .as_ref()
            .and_then(|prior| prior.handles().iter().find(|handle| handle.scope == scope));
        let source = if retained_meta(scope).uid.is_some() {
            "volume"
        } else if prior_claim.is_none() && retained_meta(ResourceScope::Environment).uid.is_some() {
            "environment"
        } else {
            "image"
        };
        let selected = selected_scopes.contains(&scope);
        seed_needed |= source == "environment" && selected
            || source == "volume" && !selected
            || source == "image" && request.prior.is_some();
        previous_storage[index] = source;
        if source == "volume" && !selected {
            let claim = prior_claim.ok_or_else(conflict)?;
            let name = format!("previous-{}", scope.as_str());
            volumes.push(json!({"name":name,"persistentVolumeClaim":{"claimName":claim.name,"readOnly":true}}));
            seed_mounts.push(
                json!({"name":name,"mountPath":format!("/spacesuit/seed/{name}"),"readOnly":true}),
            );
            retired_claims.push(claim.clone());
        }
    }
    let mut claims = Vec::new();
    for scope in std::iter::once(ResourceScope::Environment)
        .chain(retained_scopes(request.configuration.storage()))
    {
        let claim = storage_claim(
            deployment,
            &owner,
            &intent,
            scope,
            request.prior.as_ref(),
            request.cleanup.as_ref(),
        )?;
        if scope != ResourceScope::Environment {
            let name = scope.as_str();
            volumes.push(
                json!({"name":name,"persistentVolumeClaim":{"claimName":claim.metadata.name}}),
            );
            let path = if scope == ResourceScope::Workspace {
                "/workspace".to_owned()
            } else {
                format!("/home/{user}/.codex")
            };
            mounts.push(json!({"name":name,"mountPath":path,"subPath":"data"}));
            seed_mounts.push(json!({"name":name,"mountPath":format!("/spacesuit/seed/{name}")}));
        }
        claims.push(claim);
    }
    mounts.push(if selected_scopes.contains(&ResourceScope::Workspace) {
        json!({"name":"workspace","mountPath":super::workspace::WORKSPACE_STORE,"subPath":"data"})
    } else {
        json!({"name":"environment","mountPath":super::workspace::WORKSPACE_STORE,"subPath":"data/workspace"})
    });
    if !sources.bindings.is_empty() {
        volumes.push(json!({"name":"live-sources", "persistentVolumeClaim":{"claimName":crate::installation::SOURCES}}));
        for source in &sources.bindings {
            let binding = &source.binding;
            let (path, subpath) = match binding.auth_directory() {
                Some(directory) => {
                    primary_meta
                        .annotations
                        .as_mut()
                        .ok_or_else(conflict)?
                        .insert(
                            crate::inputs::AUTH_SOURCE_CLAIM_UID.into(),
                            binding.claim_uid.as_str().into(),
                        );
                    (
                        spacesuit_core::projections::materialize::auth_view::DIRECTORY,
                        directory,
                    )
                }
                None => (binding.target_path.as_str(), binding.relative_path.as_str()),
            };
            mounts.push(json!({"name":"live-sources", "mountPath":path,
                "subPath":subpath, "readOnly":binding.access == InputAccess::ReadOnly}));
        }
    }
    let mut capabilities = json!({"drop":["ALL"]});
    if !strong {
        capabilities["add"] = json!(crate::installation::DEFAULT_CAPABILITIES);
    }
    let primary = json!({"name":"environment", "image":request.image.as_str(), "imagePullPolicy":"IfNotPresent",
        "command":[spacesuit_admission_supervisor::EXECUTABLE,"serve"], "workingDir":"/", "env":env,
        "securityContext":{"runAsUser":1000,"runAsGroup":1000,"runAsNonRoot":true,"privileged":false,"readOnlyRootFilesystem":true,"allowPrivilegeEscalation":!strong,"capabilities":capabilities,"seccompProfile":seccomp},
        "resources":crate::installation::resources(deployment.resources.environment), "volumeMounts":mounts});
    let normal_layout = if strong {
        None
    } else {
        let layout = request.image_root_layout.as_ref().ok_or_else(|| {
            failure(
                KubernetesReason::StateIncompatible,
                "normal image layout is missing; register the project again",
            )
        })?;
        layout
            .validate_for(&request.image)
            .map_err(|_| conflict())?;
        Some(layout)
    };
    let mut seed_command = vec![
        "/bin/sh".to_owned(),
        "-c".into(),
        SEED_SCRIPT.into(),
        "spacesuit-image-seed".into(),
        request.image.as_str().into(),
        user.to_string(),
        if strong { "strong" } else { "default" }.into(),
        intent.to_string(),
        if refresh_filesystem { "yes" } else { "no" }.into(),
        previous_storage[0].into(),
        previous_storage[1].into(),
        if requirements.is_some() {
            "present"
        } else {
            "absent"
        }
        .into(),
    ];
    if let Some(layout) = normal_layout {
        seed_command.push(serde_json::to_string(layout.roots()).map_err(|_| conflict())?);
    }
    let seed = json!({"name":SEED,"image":request.image.as_str(),"imagePullPolicy":"IfNotPresent",
        "command":seed_command,
        "securityContext":{"runAsUser":0,"runAsGroup":0,"runAsNonRoot":false,"privileged":false,"readOnlyRootFilesystem":true,"allowPrivilegeEscalation":false,"capabilities":{"drop":["ALL"],"add":["CHOWN","DAC_OVERRIDE","FOWNER","FSETID","SETFCAP"]},"seccompProfile":seccomp},
        "volumeMounts":seed_mounts,
        "resources":crate::installation::resources(deployment.resources.environment), "terminationMessagePolicy":"File","terminationMessagePath":"/dev/termination-log"});
    let mut workload = decode(
        json!({"apiVersion":"apps/v1","kind":"StatefulSet","metadata":workload_meta,
        "spec":{"replicas":0,"serviceName":service_name,"selector":{"matchLabels":labels},"updateStrategy":{"type":"OnDelete"},
            "persistentVolumeClaimRetentionPolicy":{"whenDeleted":"Delete","whenScaled":"Retain"},
            "template":{"metadata":primary_meta,"spec":{"hostUsers":false,
                "nodeSelector":deployment.node_selector(),
                "serviceAccountName":deployment.workload_service_account_name,"automountServiceAccountToken":false,
                "securityContext":{"runAsUser":1000,"runAsGroup":1000,"fsGroup":1000,"fsGroupChangePolicy":"OnRootMismatch","seccompProfile":seccomp},
                "terminationGracePeriodSeconds":30,"enableServiceLinks":false,"restartPolicy":"Always",
                "containers":[primary],"initContainers":[seed],"volumes":volumes}}}}),
    )?;
    if let Some(layout) = normal_layout {
        mount_roots(&mut workload, layout.roots(), false)?;
    }
    let service = decode(
        json!({"apiVersion":"v1","kind":"Service","metadata":retained_meta(ResourceScope::SessionService),
        "spec":{"type":"ClusterIP","ipFamilies":["IPv4"],"ipFamilyPolicy":"SingleStack","selector":labels,"ports":[{"name":"ssh","port":2222,"targetPort":2222,"protocol":"TCP"}]}}),
    )?;
    // Kubelet's projected directory has writable mode bits even on a read-only
    // mount. That mount and its immutable image parent protect the selected
    // keys; OpenSSH's ordinary writable-directory check cannot describe it.
    let ssh = format!(
        "Port 2222\nListenAddress 0.0.0.0\nHostKey /home/{user}/.codex/spacesuit-ssh/host_key\nPidFile /run/sshd.pid\nAuthorizedKeysFile /spacesuit/keys/authorized_keys\nAllowUsers {user}\nAuthenticationMethods publickey\nPubkeyAuthentication yes\nPasswordAuthentication no\nKbdInteractiveAuthentication no\nPermitEmptyPasswords no\nPermitRootLogin no\nPermitUserEnvironment no\nUsePAM no\nStrictModes no\nAllowTcpForwarding local\nPermitOpen 127.0.0.1:*\nAllowStreamLocalForwarding no\nAllowAgentForwarding no\nX11Forwarding no\nPermitTunnel no\nPrintMotd no\nPrintLastLog no\nUseDNS no\nLogLevel ERROR\nSetEnv CODEX_SSH_SKIP_APP_SERVER_BOOT=true CODEX_HOME=/home/{user}/.codex\nSubsystem sftp internal-sftp\n"
    );
    let mut bootstrap_data = BTreeMap::from([("sshd_config".to_owned(), ssh)]);
    if let Some(content) = requirements {
        bootstrap_data.insert(super::materialization::REQUIREMENTS_KEY.into(), content);
    }
    // The operation's new intent identifies the successor even if its create
    // reply is lost after the StatefulSet has already advanced.
    let bootstrap_meta = if reconfigured {
        meta(ResourceScope::Bootstrap)
    } else {
        retained_meta(ResourceScope::Bootstrap)
    };
    let bootstrap = decode(
        json!({"apiVersion":"v1","kind":"ConfigMap","metadata":bootstrap_meta,"immutable":true,"data":bootstrap_data}),
    )?;
    Ok(Objects {
        owner,
        workspace_id,
        nonce,
        intent,
        workload,
        claims,
        service,
        bootstrap,
        user,
        sources,
        policy,
        seed_needed,
        retired_claims,
        workspace_retained: previous_storage[0] != "image",
    })
}

fn layout(text: &str) -> Result<Vec<String>, KubernetesError> {
    let roots: Vec<String> = serde_json::from_str(text).map_err(|_| conflict())?;
    if roots.is_empty()
        || roots.len() > 32
        || ["home", "workspace", "opt"]
            .iter()
            .any(|root| !roots.iter().any(|value| value == root))
        || roots.iter().enumerate().any(|(index, root)| {
            root.is_empty()
                || root.len() > 64
                || !root.as_bytes()[0].is_ascii_alphanumeric()
                || !root
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"_.-".contains(&b))
                || ["dev", "proc", "sys", "tmp", "run", "spacesuit", "seed"]
                    .contains(&root.as_str())
                || roots[..index].contains(root)
        })
    {
        return Err(conflict());
    }
    Ok(roots)
}

fn mount_roots(
    workload: &mut StatefulSet,
    roots: &[String],
    strong: bool,
) -> Result<(), KubernetesError> {
    let template = &mut workload.spec.as_mut().ok_or_else(conflict)?.template;
    let spec = template.spec.as_mut().ok_or_else(conflict)?;
    let mounts = spec.containers[0]
        .volume_mounts
        .as_mut()
        .ok_or_else(conflict)?;
    for root in roots {
        let root = if strong {
            match root.as_str() {
                "home" | "workspace" => root.as_str(),
                "opt" => "opt/spacesuit",
                _ => return Err(conflict()),
            }
        } else {
            root.as_str()
        };
        if mounts
            .iter()
            .any(|mount| mount.mount_path == format!("/{root}"))
        {
            continue;
        }
        mounts.push(decode(json!({"name":"environment","mountPath":format!("/{root}"),"subPath":format!("data/{root}"),"readOnly":false}))?);
    }
    mounts.sort_by(|left, right| left.mount_path.cmp(&right.mount_path));
    Ok(())
}

fn seeded_template(
    workload: &mut StatefulSet,
    roots: &[String],
    strong: bool,
) -> Result<(), KubernetesError> {
    mount_roots(workload, roots, strong)?;
    let spec = workload
        .spec
        .as_mut()
        .ok_or_else(conflict)?
        .template
        .spec
        .as_mut()
        .ok_or_else(conflict)?;
    spec.init_containers = None;
    if let Some(volumes) = &mut spec.volumes {
        volumes.retain(|volume| {
            !matches!(
                volume.name.as_str(),
                "previous-workspace" | "previous-codex-home"
            )
        });
    }
    workload
        .metadata
        .annotations
        .as_mut()
        .ok_or_else(conflict)?
        .insert(
            LAYOUT.into(),
            serde_json::to_string(roots).map_err(|_| conflict())?,
        );
    Ok(())
}

impl KubernetesRuntimeProvider {
    fn ensure_workload(
        &self,
        effect: &RuntimeEffect<'_>,
        request: &RuntimeWorkspaceRequest<KubernetesResourceSet>,
        desired: &mut Objects,
    ) -> Result<StatefulSet, KubernetesError> {
        let workloads: Api<StatefulSet> = Api::namespaced(
            self.client.api.clone(),
            self.deployment.workload_namespace.name.as_str(),
        );
        let name = desired
            .workload
            .metadata
            .name
            .clone()
            .ok_or_else(conflict)?;
        let mut changed = false;
        let result = (|| {
            if let Some(mut current) = self.client.call(
                "read retained environment intent",
                false,
                workloads.get_opt(&name),
            )? {
                let current_receipt = receipt(
                    &self.deployment,
                    ResourceKind::StatefulSet,
                    &current.metadata,
                )?;
                if current_receipt.owner != desired.owner
                    || current_receipt.intent_digest != desired.intent
                {
                    let prior = request.prior.as_ref().ok_or_else(conflict)?;
                    current = self.reconfigure_workload(effect, prior, desired, &current)?;
                    changed = true;
                }
                desired
                    .workload
                    .spec
                    .as_mut()
                    .ok_or_else(conflict)?
                    .replicas = current.spec.as_ref().and_then(|spec| spec.replicas);
                if let Some(roots) = current
                    .metadata
                    .annotations
                    .as_ref()
                    .and_then(|annotations| annotations.get(LAYOUT))
                {
                    seeded_template(
                        &mut desired.workload,
                        &layout(roots)?,
                        desired.policy.is_some(),
                    )?;
                }
            }
            ensure(self, ResourceKind::StatefulSet, &desired.workload)
        })();
        result.map_err(|error| {
            if changed {
                after_mutation(error)
            } else {
                error
            }
        })
    }

    fn reconfigure_workload(
        &self,
        effect: &RuntimeEffect<'_>,
        prior: &KubernetesResourceSet,
        desired: &mut Objects,
        current: &StatefulSet,
    ) -> Result<StatefulSet, KubernetesError> {
        let workload = handle(prior, ResourceKind::StatefulSet, ResourceScope::Compute)?;
        workload.observe(&self.deployment, &current.metadata)?;
        if desired.policy.is_some()
            && desired
                .bootstrap
                .data
                .as_ref()
                .is_some_and(|data| data.contains_key(super::materialization::REQUIREMENTS_KEY))
        {
            let previously_managed = current
                .spec
                .as_ref()
                .and_then(|spec| spec.template.spec.as_ref())
                .into_iter()
                .flat_map(|spec| &spec.containers)
                .flat_map(|container| container.volume_mounts.iter().flatten())
                .any(|mount| {
                    mount.mount_path == super::materialization::REQUIREMENTS_PATH
                        && mount.name == "ssh"
                        && mount.read_only == Some(true)
                        && mount.sub_path.as_deref()
                            == Some(super::materialization::REQUIREMENTS_KEY)
                })
                && self
                    .read_bootstrap(handle(
                        prior,
                        ResourceKind::ConfigMap,
                        ResourceScope::Bootstrap,
                    )?)?
                    .is_some_and(|configuration| {
                        configuration.data.as_ref().is_some_and(|data| {
                            data.contains_key(super::materialization::REQUIREMENTS_KEY)
                        })
                    });
            // A prior user projection at this path is not proof that the
            // original image passed the managed-file collision check.
            desired.seed_needed |= !previously_managed;
        }
        if !desired.seed_needed {
            let roots = current
                .metadata
                .annotations
                .as_ref()
                .and_then(|annotations| annotations.get(LAYOUT))
                .ok_or_else(conflict)?;
            seeded_template(
                &mut desired.workload,
                &layout(roots)?,
                desired.policy.is_some(),
            )?;
        }
        self.stop_environment(effect, prior)?;
        (|| {
            // Policy grants are immutable while work runs. The old Pod has
            // stopped and its protection is retired before changing that grant.
            for resource in prior.handles().iter().filter(|resource| {
                matches!(resource.scope, ResourceScope::Bootstrap | ResourceScope::PolicyConfig | ResourceScope::PolicyService)
            }) {
                if resource.scope == ResourceScope::Bootstrap {
                    self.read_bootstrap(resource)?;
                }
                self.client.delete_resource(&self.deployment, resource)?;
                self.wait_resource_absent(resource)?;
            }
            let workloads: Api<StatefulSet> = Api::namespaced(self.client.api.clone(),
                self.deployment.workload_namespace.name.as_str());
            let stopped = self.client.call("read stopped configuration predecessor", false,
                workloads.get(workload.name.as_str()))?;
            workload.observe(&self.deployment, &stopped.metadata)?;
            if !compute_stopped(&stopped) { return Err(conflict()); }
            let mut patch = json!({"metadata":{
                "uid":stopped.metadata.uid,"resourceVersion":stopped.metadata.resource_version,
                "annotations":desired.workload.metadata.annotations},
                "spec":{"replicas":0,"template":desired.workload.spec.as_ref().ok_or_else(conflict)?.template}});
            if desired.seed_needed {
                patch["metadata"]["annotations"][LAYOUT] = Value::Null;
            } else {
                patch["spec"]["template"]["spec"]["initContainers"] = Value::Null;
            }
            self.client.check_installation(&self.deployment)?;
            let updated = self.client.call("update stopped environment configuration", true,
                workloads.patch(workload.name.as_str(), &PatchParams::default(), &Patch::Merge(&patch)))?;
            let observed = receipt(&self.deployment, ResourceKind::StatefulSet, &updated.metadata)?;
            if observed.uid != workload.uid || observed.owner != desired.owner
                || observed.intent_digest != desired.intent { return Err(conflict()); }
            self.client.check_installation(&self.deployment)?;
            Ok(updated)
        })().map_err(after_mutation)
    }

    fn complete_seed(
        &self,
        desired: &StatefulSet,
        normal_layout: Option<&spacesuit_core::backend::ImageRootLayout>,
        mut workload: StatefulSet,
        mut pod: Pod,
    ) -> Result<(StatefulSet, Pod), KubernetesError> {
        if !pod
            .spec
            .as_ref()
            .and_then(|spec| spec.init_containers.as_ref())
            .is_some_and(|containers| containers.iter().any(|container| container.name == SEED))
        {
            return Ok((workload, pod));
        }
        let message = pod
            .status
            .as_ref()
            .and_then(|status| status.init_container_statuses.as_ref())
            .and_then(|statuses| statuses.iter().find(|status| status.name == SEED))
            .and_then(|status| status.state.as_ref())
            .and_then(|state| state.terminated.as_ref())
            .filter(|exit| exit.exit_code == 0)
            .and_then(|exit| exit.message.as_deref())
            .ok_or_else(|| {
                failure(
                    KubernetesReason::StorageUnavailable,
                    "image seed did not complete",
                )
            })?;
        let roots = layout(message)?;
        if let Some(expected) = normal_layout
            && roots != expected.roots()
        {
            return Err(failure(
                KubernetesReason::StorageUnavailable,
                "seed layout differs from the registered image",
            ));
        }
        let owned = receipt(
            &self.deployment,
            ResourceKind::StatefulSet,
            &workload.metadata,
        )?;
        // Explicit transfers from separate claims retain their existing release
        // sequence. Ordinary normal seeds need no second Pod now that their
        // final mounts were captured at registration.
        let replace_pod = normal_layout.is_none()
            || pod
                .spec
                .as_ref()
                .and_then(|spec| spec.volumes.as_ref())
                .is_some_and(|volumes| {
                    volumes.iter().any(|volume| {
                        matches!(
                            volume.name.as_str(),
                            "previous-workspace" | "previous-codex-home"
                        )
                    })
                });
        if !replace_pod {
            let mounts = |spec: &k8s_openapi::api::core::v1::PodSpec| {
                spec.containers
                    .iter()
                    .find(|container| container.name == "environment")
                    .and_then(|container| container.volume_mounts.as_ref())
                    .map(|mounts| json!(mounts))
            };
            let observed = pod.spec.as_ref().and_then(mounts).ok_or_else(conflict)?;
            let expected = desired
                .spec
                .as_ref()
                .and_then(|spec| spec.template.spec.as_ref())
                .and_then(mounts)
                .ok_or_else(conflict)?;
            if !contains(&observed, &expected) {
                return Err(conflict());
            }
            if workload
                .spec
                .as_ref()
                .and_then(|spec| spec.template.spec.as_ref())
                .is_some_and(|spec| spec.init_containers.is_none())
                && workload
                    .metadata
                    .annotations
                    .as_ref()
                    .and_then(|annotations| annotations.get(LAYOUT))
                    .is_some_and(|value| layout(value).as_ref().ok() == Some(&roots))
            {
                return Ok((workload, pod));
            }
        } else {
            let first = receipt(&self.deployment, ResourceKind::Pod, &pod.metadata)?;
            // Hold replicas at zero until the exact unadmitted seed Pod is gone.
            self.client
                .set_compute_running(&self.deployment, &owned, false)?;
            self.wait_resource_absent(&first)?;
            let _ = self.wait_compute_stopped(&owned)?;
        }
        let workloads: Api<StatefulSet> = Api::namespaced(
            self.client.api.clone(),
            self.deployment.workload_namespace.name.as_str(),
        );
        workload = self.client.call(
            "read completed seed workload",
            false,
            workloads.get(owned.name.as_str()),
        )?;
        owned.observe(&self.deployment, &workload.metadata)?;
        let mut next = desired.clone();
        seeded_template(&mut next, &roots, normal_layout.is_none())?;
        let mut patch = json!({"metadata":{"uid":workload.metadata.uid,
            "resourceVersion":workload.metadata.resource_version,"annotations":next.metadata.annotations},
            "spec":{"replicas":1,"template":next.spec.as_ref().ok_or_else(conflict)?.template}});
        patch["spec"]["template"]["spec"]["initContainers"] = Value::Null;
        workload = self.client.patch_compute(
            &self.deployment,
            workload,
            patch,
            "retain seeded environment template",
        )?;
        owned.observe(&self.deployment, &workload.metadata)?;
        if replace_pod {
            pod = self.wait_environment_pod(&owned)?;
        }
        Ok((workload, pod))
    }

    pub fn start_environment(
        &self,
        effect: &RuntimeEffect<'_>,
        resources: &KubernetesResourceSet,
    ) -> Result<KubernetesResourceSet, KubernetesError> {
        let mut timing =
            RuntimePhaseTiming::new(&effect.operation_id, "kubernetes.start-observation");
        self.effect_request(effect, resources, ProviderOperation::Start, None)?;
        self.check(resources)?;
        if effect.preserve_compute_intent
            && let Ok(observed) = self.observe_protection(resources)
        {
            self.record_progress(effect, &observed)?;
            if observed.protection_requires_stop() {
                return self.stop_environment(effect, &observed);
            }
            if let Some(spacesuit_core::host_control::AdmissionObservation::Degraded(_)) = observed
                .admission_snapshot()
                .map(|snapshot| snapshot.observation)
            {
                return Err(failure(
                    KubernetesReason::ApiUnavailable,
                    "current admission observation is unavailable",
                ));
            }
        }
        let workload = handle(resources, ResourceKind::StatefulSet, ResourceScope::Compute)?;
        let retained_intent = if effect.preserve_compute_intent {
            let api: Api<StatefulSet> = Api::namespaced(
                self.client.api.clone(),
                self.deployment.workload_namespace.name.as_str(),
            );
            let current = self.client.call(
                "observe automatic recovery intent",
                false,
                api.get(workload.name.as_str()),
            )?;
            let observed = workload.observe(&self.deployment, &current.metadata)?;
            match current.spec.as_ref().and_then(|spec| spec.replicas) {
                Some(0) => return self.observe_environment(resources),
                Some(1) => Some(observed),
                _ => return Err(conflict()),
            }
        } else {
            None
        };
        self.client.require_engine_observation(&self.deployment)?;
        let policy_handles = if resources.mode() == PrivilegeMode::Strong {
            timing.next("kubernetes.policy-create");
            self.policy_objects(resources)?.ensure(self)?
        } else {
            Vec::new()
        };
        timing.next("kubernetes.primary-start");
        let workload = match retained_intent {
            Some(current) => current,
            None => self
                .client
                .set_compute_running(&self.deployment, workload, true)?,
        };
        (|| {
            timing.next("kubernetes.primary-pod-ready");
            let pod = self.wait_environment_pod(&workload)?;
            timing.next("kubernetes.resource-readback");
            let primary = receipt(&self.deployment, ResourceKind::Pod, &pod.metadata)?;
            let mut handles = resources.handles().to_vec();
            for value in &mut handles {
                if value.kind == ResourceKind::Pod && value.scope == ResourceScope::Compute {
                    *value = primary.clone();
                } else if value.kind == ResourceKind::StatefulSet
                    && value.scope == ResourceScope::Compute
                {
                    *value = workload.clone();
                } else if let Some(current) = policy_handles
                    .iter()
                    .find(|handle| handle.scope == value.scope)
                {
                    *value = current.clone();
                } else {
                    *value = self
                        .client
                        .inspect_resource(&self.deployment, value)?
                        .ok_or_else(conflict)?;
                }
            }
            let next = resources.observed(KubernetesProviderResponseExtension {
                kind: ProviderResponseKind::KubernetesResponse,
                runtime_id: self.deployment.runtime_id.clone(),
                namespace: self.deployment.workload_namespace.clone(),
                observation: ObservationState::Present,
                resources: handles,
                application_ready: false,
                reason: None,
                physical: None,
                deletions: Vec::new(),
            })?;
            timing.next("kubernetes.admission");
            self.admit(effect, next, Some(resources))
        })()
        .map_err(after_mutation)
    }

    pub fn stop_environment(
        &self,
        effect: &RuntimeEffect<'_>,
        resources: &KubernetesResourceSet,
    ) -> Result<KubernetesResourceSet, KubernetesError> {
        self.effect_request(effect, resources, ProviderOperation::Stop, None)?;
        let protection_stop = resources.protection_requires_stop();
        let mut observed = super::boot::record_quiescence(resources, None)?;
        self.record_progress(effect, &observed)?;
        let result = (|| {
            self.check(&observed)?;
            let workload =
                handle(&observed, ResourceKind::StatefulSet, ResourceScope::Compute)?.clone();
            let pod = handle(&observed, ResourceKind::Pod, ResourceScope::Compute)?.clone();
            let workload = self
                .client
                .set_compute_running(&self.deployment, &workload, false)?;
            (|| {
                self.wait_resource_absent(&pod)?;
                let stopped = self.wait_compute_stopped(&workload)?;
                if protection_stop && stopped.is_none() {
                    return Err(failure(
                        KubernetesReason::FencingRequired,
                        "compute halt requires exact zero-replica workload observation",
                    ));
                }
                let halt = Digest::of_json(&json!({
                    "absentPod": pod, "zeroReplicaWorkload": stopped,
                    "admittedBoot": observed.compute_instance_id(),
                }))
                .map_err(|_| conflict())?;
                observed = super::boot::record_quiescence(&observed, Some(halt))?;
                self.record_progress(effect, &observed)?;
                self.retire_network(&observed, &pod)?;
                if observed.mode() == PrivilegeMode::Strong {
                    let policy = handle(&observed, ResourceKind::Pod, ResourceScope::PolicyPod)?;
                    self.client.delete_resource(&self.deployment, policy)?;
                    self.wait_resource_absent(policy)?;
                    self.retire_network(&observed, policy)?;
                }
                observed.record_stopped();
                self.record_progress(effect, &observed)?;
                Ok(observed)
            })()
            .map_err(after_mutation)
        })();
        // Revocation and its attempted halt are already retained. Keep the
        // admitted stop retryable even when observation failed before scaling.
        result.map_err(|error| {
            if protection_stop {
                after_mutation(error)
            } else {
                error
            }
        })
    }

    pub fn realize_environment(
        &self,
        effect: &RuntimeEffect<'_>,
        request: &RuntimeWorkspaceRequest<KubernetesResourceSet>,
    ) -> Result<
        spacesuit_core::backend::RuntimeEffectResponse<
            KubernetesResourceSet,
            KubernetesResourceSet,
        >,
        ProviderFailure,
    > {
        let mut timing = RuntimePhaseTiming::new(&effect.operation_id, "kubernetes.resource-plan");
        let credential = super::workspace::credentials(request)?;
        let mut desired = build(self, effect, request)?;
        let extension = KubernetesProviderRequestExtension {
            kind: KubernetesRequestKind::KubernetesRequest,
            runtime_id: self.deployment.runtime_id.clone(),
            namespace: self.deployment.workload_namespace.clone(),
            environment: Some(EnvironmentSelection {
                session: request.environment_instance.clone(),
                generation: desired.owner.generation,
                creation_idempotency_key: desired.owner.creation_idempotency_key.clone(),
            }),
            image_digest: Some(ImagePin::new(request.image.as_str())?),
            source_bindings: Some(
                desired
                    .sources
                    .bindings
                    .iter()
                    .map(|source| source.binding.clone())
                    .collect(),
            ),
            resources: request
                .prior
                .as_ref()
                .map_or_else(Vec::new, |prior| prior.owned_handles().cloned().collect()),
        };
        let mut envelope = spacesuit_core::backend::ProviderRequestEnvelope::new(
            spacesuit_core::backend::ProviderKind::Kubernetes,
            if request.prior.is_some() {
                spacesuit_core::backend::ProviderOperation::Reconcile
            } else {
                spacesuit_core::backend::ProviderOperation::Create
            },
            effect.operation_id.clone(),
            effect.idempotency_key.clone(),
            desired.owner.project_id.clone(),
            desired.owner.environment_id.clone(),
            self.target.fingerprint().clone(),
            Some(effect.plan),
            None,
        )
        .map_err(|_| conflict())?;
        envelope.seal(&extension).map_err(|_| conflict())?;
        extension.validate_for(&envelope, &self.deployment)?;
        let name = desired
            .workload
            .metadata
            .name
            .clone()
            .ok_or_else(conflict)?;
        self.client.require_engine_observation(&self.deployment)?;
        timing.next("kubernetes.workload-create");
        let workload = self.ensure_workload(effect, request, &mut desired)?;
        let resources = (|| {
            timing.next("kubernetes.storage-and-bootstrap");
            let workload_receipt = receipt(
                &self.deployment,
                ResourceKind::StatefulSet,
                &workload.metadata,
            )?;
            if workload
                .spec
                .as_ref()
                .and_then(|spec| spec.template.spec.as_ref())
                .and_then(|spec| spec.init_containers.as_ref())
                .is_some()
            {
                // An old source is never recreated as an empty claim. It stays
                // mounted only in the offline seed until transfer completes.
                for claim in &desired.retired_claims {
                    if self
                        .client
                        .inspect_resource(&self.deployment, claim)?
                        .is_none()
                    {
                        return Err(failure(
                            KubernetesReason::StorageUnavailable,
                            "recorded transfer source claim is absent",
                        ));
                    }
                }
            }
            let mut claims = Vec::new();
            for mut claim in desired.claims {
                if claim
                    .metadata
                    .annotations
                    .as_ref()
                    .and_then(|annotations| annotations.get(crate::resources::SCOPE_ANNOTATION))
                    .map(String::as_str)
                    == Some(ResourceScope::Environment.as_str())
                {
                    claim.metadata.owner_references = Some(vec![
                        k8s_openapi::apimachinery::pkg::apis::meta::v1::OwnerReference {
                            api_version: "apps/v1".into(),
                            kind: "StatefulSet".into(),
                            name: name.clone(),
                            uid: workload_receipt.uid.as_str().into(),
                            controller: Some(false),
                            block_owner_deletion: Some(false),
                        },
                    ]);
                }
                claims.push(ensure(self, ResourceKind::PersistentVolumeClaim, &claim)?);
            }
            let service = ensure(self, ResourceKind::Service, &desired.service)?;
            let bootstrap = ensure(self, ResourceKind::ConfigMap, &desired.bootstrap)?;
            timing.next("kubernetes.policy-create");
            let policy_handles = desired
                .policy
                .as_ref()
                .map(|policy| policy.ensure(self))
                .transpose()?
                .unwrap_or_default();
            timing.next("kubernetes.primary-start");
            self.client
                .set_compute_running(&self.deployment, &workload_receipt, true)?;
            timing.next("kubernetes.primary-pod-ready");
            let pod = self.wait_environment_pod(&workload_receipt)?;
            timing.next("kubernetes.seed-template-completion");
            let (workload, pod) = self.complete_seed(
                &desired.workload,
                request
                    .image_root_layout
                    .as_ref()
                    .filter(|_| desired.policy.is_none()),
                workload,
                pod,
            )?;
            timing.next("kubernetes.resource-readback");
            let mut handles = vec![
                receipt(
                    &self.deployment,
                    ResourceKind::StatefulSet,
                    &workload.metadata,
                )?,
                receipt(&self.deployment, ResourceKind::Pod, &pod.metadata)?,
                receipt(&self.deployment, ResourceKind::Service, &service.metadata)?,
                receipt(
                    &self.deployment,
                    ResourceKind::ConfigMap,
                    &bootstrap.metadata,
                )?,
            ];
            for claim in claims {
                handles.push(receipt(
                    &self.deployment,
                    ResourceKind::PersistentVolumeClaim,
                    &claim.metadata,
                )?);
            }
            handles.extend(policy_handles);
            for value in &mut handles {
                *value = self
                    .client
                    .inspect_resource(&self.deployment, value)?
                    .ok_or_else(conflict)?;
            }
            let response = KubernetesProviderResponseExtension {
                kind: ProviderResponseKind::KubernetesResponse,
                runtime_id: self.deployment.runtime_id.clone(),
                namespace: self.deployment.workload_namespace.clone(),
                observation: ObservationState::Present,
                resources: handles,
                application_ready: false,
                reason: None,
                physical: None,
                deletions: Vec::new(),
            };
            let resources =
                if !request.rebuild
                    && let Some(prior) = &request.prior
                    && prior.image() == &request.image
                    && (prior.mode() == PrivilegeMode::Strong) == desired.policy.is_some()
                {
                    prior.observed(response)?
                } else {
                    KubernetesResourceSet::from_observation(
            self.target.clone(),
            request.environment_instance.clone(),
            desired.workspace_id,
            desired.nonce,
            request.image.clone(),
            desired.user,
            if desired.policy.is_some() { PrivilegeMode::Strong } else { PrivilegeMode::Default },
            response,
            request
                .configuration
                .radio_enabled()
                .then(spacesuit_core::network_control::PrivateControlIngress::radio_hub_ssh)
                .transpose()
                .map_err(|_| conflict())?,
        )?
                };
            let resources = resources.with_private_control_ingress(
                request
                    .configuration
                    .radio_enabled()
                    .then(spacesuit_core::network_control::PrivateControlIngress::radio_hub_ssh)
                    .transpose()
                    .map_err(|_| conflict())?,
            );
            let retired_claims = request
                .prior
                .as_ref()
                .into_iter()
                .flat_map(|prior| prior.retired_claims().iter().cloned())
                .chain(desired.retired_claims)
                .collect();
            let resources = resources.with_retired_claims(retired_claims)?;
            let workspace = request
                .prior
                .as_ref()
                .filter(|_| desired.workspace_retained)
                .and_then(KubernetesResourceSet::workspace_progress)
                .cloned();
            let resources = resources.with_workspace_progress(workspace)?;
            timing.next("kubernetes.admission");
            self.admit(effect, resources, request.prior.as_ref())
        })()
        .map_err(after_mutation)?;
        timing.next("kubernetes.workspace-acquisition");
        let resources = self
            .acquire_workspace(effect, request, resources, credential.as_ref())
            .map_err(|mut failure| {
                failure.may_have_mutated = true;
                failure.retryable = false;
                failure
            })?;
        self.effect_response(&envelope, &resources, resources.clone(), Vec::new())
            .map_err(Into::into)
    }

    pub(super) fn wait_environment_pod(
        &self,
        workload: &ResourceHandle,
    ) -> Result<Pod, KubernetesError> {
        let api: Api<Pod> = Api::namespaced(
            self.client.api.clone(),
            self.deployment.workload_namespace.name.as_str(),
        );
        let name = format!("{}-0", workload.name.as_str());
        let deadline = std::time::Instant::now() + Duration::from_secs(180);
        loop {
            self.client.check_installation(&self.deployment)?;
            let mut version = None;
            let mut startup_error = None;
            if let Some(pod) =
                self.client
                    .call("observe scheduled environment", false, api.get_opt(&name))?
            {
                version = pod.metadata.resource_version.clone();
                let receipt = receipt(&self.deployment, ResourceKind::Pod, &pod.metadata)?;
                if receipt.owner != workload.owner
                    || receipt.intent_digest != workload.intent_digest
                    || !pod
                        .metadata
                        .owner_references
                        .as_ref()
                        .is_some_and(|owners| {
                            owners.iter().any(|owner| {
                                owner.kind == "StatefulSet"
                                    && owner.uid == workload.uid.as_str()
                                    && owner.controller == Some(true)
                            })
                        })
                {
                    return Err(conflict());
                }
                if crate::transport::select(
                    &self.deployment,
                    &self.deployment.workload_namespace,
                    pod.clone(),
                    &ObjectName::new("environment")?,
                )
                .is_ok()
                {
                    return Ok(pod);
                }
                startup_error = pod_startup_error(&pod, "environment");
                if pod
                    .status
                    .as_ref()
                    .is_some_and(|status| status.phase.as_deref() == Some("Failed"))
                {
                    return Err(startup_error.unwrap_or_else(|| {
                        failure(
                            KubernetesReason::SchedulingBlocked,
                            "environment Pod failed before admission",
                        )
                    }));
                }
            }
            if std::time::Instant::now() >= deadline {
                if let Some(error) = startup_error {
                    return Err(error);
                }
                self.check_claim_provisioning(workload)?;
                return Err(failure(
                    KubernetesReason::SchedulingBlocked,
                    "environment Pod did not become available",
                ));
            }
            wait_change(&self.client, &api, &name, version.as_deref(), deadline)?;
        }
    }

    fn check_claim_provisioning(&self, workload: &ResourceHandle) -> Result<(), KubernetesError> {
        let namespace = self.deployment.workload_namespace.name.as_str();
        let workloads: Api<StatefulSet> = Api::namespaced(self.client.api.clone(), namespace);
        let current = self.client.call(
            "read pending environment storage",
            false,
            workloads.get(workload.name.as_str()),
        )?;
        workload.observe(&self.deployment, &current.metadata)?;
        let volumes = current
            .spec
            .as_ref()
            .and_then(|spec| spec.template.spec.as_ref())
            .and_then(|spec| spec.volumes.as_ref())
            .ok_or_else(conflict)?;
        let claims: Api<PersistentVolumeClaim> =
            Api::namespaced(self.client.api.clone(), namespace);
        for scope in [
            ResourceScope::Environment,
            ResourceScope::Workspace,
            ResourceScope::CodexHome,
        ] {
            let Some(volume) = volumes.iter().find(|volume| volume.name == scope.as_str()) else {
                if scope == ResourceScope::Environment {
                    return Err(conflict());
                }
                continue;
            };
            let selected = volume
                .persistent_volume_claim
                .as_ref()
                .ok_or_else(conflict)?;
            let claim = self
                .client
                .call(
                    "observe environment claim provisioning",
                    false,
                    claims.get_opt(&selected.claim_name),
                )?
                .ok_or_else(|| {
                    failure(
                        KubernetesReason::StorageUnavailable,
                        "environment claim is absent during startup",
                    )
                })?;
            let observed = receipt(
                &self.deployment,
                ResourceKind::PersistentVolumeClaim,
                &claim.metadata,
            )?;
            if observed.scope != scope
                || observed.owner.project_id != workload.owner.project_id
                || observed.owner.environment_id != workload.owner.environment_id
            {
                return Err(conflict());
            }
            if claim
                .status
                .as_ref()
                .and_then(|status| status.phase.as_deref())
                != Some("Bound")
            {
                return Err(failure(
                    KubernetesReason::StorageUnavailable,
                    "environment claim provisioning has not completed",
                ));
            }
        }
        Ok(())
    }

    pub(super) fn wait_compute_stopped(
        &self,
        workload: &ResourceHandle,
    ) -> Result<Option<ResourceHandle>, KubernetesError> {
        let api: Api<StatefulSet> = Api::namespaced(
            self.client.api.clone(),
            self.deployment.workload_namespace.name.as_str(),
        );
        let deadline = std::time::Instant::now() + Duration::from_secs(90);
        loop {
            self.client.check_installation(&self.deployment)?;
            let Some(current) = self.client.call(
                "observe compute stop reconciliation",
                false,
                api.get_opt(workload.name.as_str()),
            )?
            else {
                return Ok(None);
            };
            let observed = workload.observe(&self.deployment, &current.metadata)?;
            if current.spec.as_ref().and_then(|spec| spec.replicas) != Some(0) {
                return Err(conflict());
            }
            if compute_stopped(&current) {
                return Ok(Some(observed));
            }
            if std::time::Instant::now() >= deadline {
                return Err(failure(
                    KubernetesReason::FencingRequired,
                    "compute stop has not reconciled to zero replicas",
                ));
            }
            wait_change(
                &self.client,
                &api,
                workload.name.as_str(),
                Some(&observed.resource_version),
                deadline,
            )?;
        }
    }

    pub(super) fn wait_resource_absent(
        &self,
        resource: &ResourceHandle,
    ) -> Result<(), KubernetesError> {
        let deadline = std::time::Instant::now() + Duration::from_secs(90);
        loop {
            match self.client.inspect_resource(&self.deployment, resource)? {
                None => return Ok(()),
                Some(_) if std::time::Instant::now() >= deadline => {
                    return Err(failure(
                        KubernetesReason::FencingRequired,
                        "owned resource deletion is not confirmed",
                    ));
                }
                Some(observed) => {
                    macro_rules! wait {
                        ($kind:ty) => {{
                            let api: Api<$kind> = Api::namespaced(
                                self.client.api.clone(),
                                self.deployment.workload_namespace.name.as_str(),
                            );
                            wait_change(
                                &self.client,
                                &api,
                                resource.name.as_str(),
                                Some(&observed.resource_version),
                                deadline,
                            )?;
                        }};
                    }
                    match resource.kind {
                        ResourceKind::Pod => wait!(Pod),
                        ResourceKind::PersistentVolumeClaim => wait!(PersistentVolumeClaim),
                        ResourceKind::StatefulSet => wait!(StatefulSet),
                        ResourceKind::Service => wait!(Service),
                        ResourceKind::ConfigMap => wait!(ConfigMap),
                    }
                }
            }
        }
    }
}

/// Read only known status codes. Kubernetes messages may contain registry
/// credentials, private paths or project output and are never diagnostics.
pub(super) fn pod_startup_error(pod: &Pod, primary: &str) -> Option<KubernetesError> {
    let status = pod.status.as_ref()?;
    let containers = status
        .init_container_statuses
        .iter()
        .flatten()
        .chain(status.container_statuses.iter().flatten());
    for container in
        containers.filter(|container| container.name == primary || container.name == SEED)
    {
        let Some(state) = &container.state else {
            continue;
        };
        let waiting = state
            .waiting
            .as_ref()
            .and_then(|state| state.reason.as_deref());
        if matches!(
            waiting,
            Some("ErrImagePull" | "ImagePullBackOff" | "InvalidImageName")
        ) {
            return Some(failure(
                KubernetesReason::ImageUnavailable,
                "workload image pull failed",
            ));
        }
        let exited = state
            .terminated
            .as_ref()
            .is_some_and(|exit| container.name != SEED || exit.exit_code != 0);
        if exited
            || matches!(
                waiting,
                Some(
                    "CrashLoopBackOff"
                        | "CreateContainerError"
                        | "CreateContainerConfigError"
                        | "RunContainerError"
                )
            )
        {
            return Some(if container.name == SEED {
                failure(
                    KubernetesReason::StorageUnavailable,
                    "environment filesystem preparation failed",
                )
            } else if container.name == "policy" {
                failure(
                    KubernetesReason::AdmissionFailed,
                    "policy services could not start",
                )
            } else {
                failure(
                    KubernetesReason::AdmissionFailed,
                    "workload supervisor could not start",
                )
            });
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use k8s_openapi::api::core::v1::{ContainerStatus, PodStatus};

    #[test]
    fn writable_mount_readback_accepts_the_api_default_but_not_changed_access() {
        // K11: a completed seed template must reconcile after the API omits
        // readOnly=false, without overlooking an actual access-mode change.
        let writable = json!({"name":"environment", "mountPath":"/workspace", "readOnly":false});
        let defaulted = json!({"name":"environment", "mountPath":"/workspace"});
        let readonly = json!({"name":"environment", "mountPath":"/workspace", "readOnly":true});
        assert!(contains(&defaulted, &writable));
        assert!(contains(&writable, &writable));
        assert!(!contains(&readonly, &writable));
        assert!(!contains(&defaulted, &readonly));
    }

    #[test]
    fn pod_namespace_readback_accepts_api_defaults_without_host_authority() {
        // TC-SEC-BACKEND-KUBERNETES-001 / K33: the API omits these three
        // false Pod flags, while hostUsers=false remains an explicit requirement.
        let desired = json!({"spec":{"hostNetwork":false,"hostPID":false,"hostIPC":false,
            "hostUsers":false,"automountServiceAccountToken":false}});
        let defaulted = json!({"spec":{"hostUsers":false,"automountServiceAccountToken":false}});
        assert!(contains(&defaulted, &desired));
        assert!(contains(&desired, &desired));
        for field in [
            "hostNetwork",
            "hostPID",
            "hostIPC",
            "hostUsers",
            "automountServiceAccountToken",
        ] {
            let mut changed = defaulted.clone();
            changed["spec"][field] = json!(true);
            assert!(
                !contains(&changed, &desired),
                "host authority changed: {field}"
            );
        }
        for field in ["hostUsers", "automountServiceAccountToken"] {
            let mut changed = defaulted.clone();
            changed["spec"].as_object_mut().unwrap().remove(field);
            assert!(
                !contains(&changed, &desired),
                "required protection missing: {field}"
            );
        }
    }

    fn pod(container: &str, state: Value) -> Pod {
        let status = ContainerStatus {
            name: container.into(),
            state: Some(serde_json::from_value(state).unwrap()),
            ..Default::default()
        };
        Pod {
            status: Some(PodStatus {
                init_container_statuses: (container == SEED).then(|| vec![status.clone()]),
                container_statuses: (container != SEED).then(|| vec![status]),
                ..Default::default()
            }),
            ..Default::default()
        }
    }

    #[test]
    fn startup_failures_report_the_observed_phase_without_raw_messages() {
        // TC-ACC-BACKEND-KUBERNETES-002 / K18: partial startup failures name
        // their phase, including a failed policy container in strong mode.
        for (container, state, reason, detail) in [
            (
                SEED,
                json!({"waiting":{"reason":"ImagePullBackOff","message":"private registry response"}}),
                KubernetesReason::ImageUnavailable,
                "workload image pull failed",
            ),
            (
                SEED,
                json!({"terminated":{"exitCode":1,"message":"private filesystem path"}}),
                KubernetesReason::StorageUnavailable,
                "environment filesystem preparation failed",
            ),
            (
                "environment",
                json!({"waiting":{"reason":"CrashLoopBackOff","message":"private process output"}}),
                KubernetesReason::AdmissionFailed,
                "workload supervisor could not start",
            ),
            (
                "policy",
                json!({"waiting":{"reason":"ErrImagePull"}}),
                KubernetesReason::ImageUnavailable,
                "workload image pull failed",
            ),
            (
                "policy",
                json!({"terminated":{"exitCode":1}}),
                KubernetesReason::AdmissionFailed,
                "policy services could not start",
            ),
        ] {
            let primary = if container == "policy" {
                "policy"
            } else {
                "environment"
            };
            assert_eq!(
                pod_startup_error(&pod(container, state), primary),
                Some(failure(reason, detail))
            );
        }
    }

    #[test]
    fn startup_diagnostics_do_not_invent_failures_for_pending_or_completed_seed() {
        // TC-ACC-BACKEND-KUBERNETES-002 / K18: an unrecognized or incomplete
        // observation must not be classified from arbitrary message text.
        for state in [
            json!({"terminated":{"exitCode":0}}),
            json!({"waiting":{"reason":"PodInitializing"}}),
            json!({"waiting":{"reason":"Unknown","message":"ImagePullBackOff"}}),
        ] {
            assert_eq!(pod_startup_error(&pod(SEED, state), "environment"), None);
        }
    }
}
