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
        for name in ["shared", "tree/child", "sibling"] {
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
    let (client, facts, mut deployment, cleanup) = installed_engine_fixture("input-check");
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
            provider.stop_environment(&effect, &retained)?;
            provider.stop_environment(&effect, second)?;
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
    cleanup.finish_with_storage(&deployment);
    result
        .expect("live input fixture assertion failed")
        .expect("real shared inputs did not pass");
}
