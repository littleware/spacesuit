//! Registration selection is shared; connection discovery belongs to the adapter.
use spacesuit_core::{
    backend::RuntimeTarget,
    host_control::{HostControlError, Id},
    operations::{NamedRuntime, OperationsStore},
};

/// Decode the two existing saved target shapes at the native dispatch boundary.
/// Each provider keeps its own validated target and on-disk representation.
#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(untagged)]
pub enum NativeTarget {
    Docker(spacesuit_provider_docker::DockerTarget),
    Kubernetes(spacesuit_provider_kubernetes::KubernetesTarget),
}

impl RuntimeTarget for NativeTarget {
    fn provider(&self) -> spacesuit_core::backend::ProviderKind {
        match self {
            Self::Docker(target) => target.provider(),
            Self::Kubernetes(target) => target.provider(),
        }
    }

    fn fingerprint(&self) -> &spacesuit_core::configuration::Digest {
        match self {
            Self::Docker(target) => target.fingerprint(),
            Self::Kubernetes(target) => target.fingerprint(),
        }
    }
}

pub fn resolve_runtime<T: RuntimeTarget>(
    store: &OperationsStore,
    name: &str,
    discover: impl FnOnce(&Id) -> Result<NamedRuntime<T>, HostControlError>,
) -> Result<NamedRuntime<T>, HostControlError> {
    let name = Id::new(name)?;
    if let Some(runtime) = store.read_runtime(&name)? {
        return Ok(runtime);
    }
    discover(&name)
}

/// A saved project never consults its current checkout or discovers a target.
pub fn registered_runtime<T: RuntimeTarget>(
    store: &OperationsStore,
    project_id: &Id,
) -> Result<Option<NamedRuntime<T>>, HostControlError> {
    let Some(binding) = store.read_project_runtime(project_id)? else {
        return Ok(None);
    };
    let runtime = store.read_runtime(&binding.runtime_name)?.ok_or_else(|| {
        HostControlError::invalid(format!(
            "saved runtime {} is unavailable",
            binding.runtime_name
        ))
    })?;
    if !binding.matches(&runtime) {
        return Err(HostControlError::invalid(
            "saved runtime connection identity has changed",
        ));
    }
    Ok(Some(runtime))
}

/// Record the selected connection after the Controller accepts registration.
pub fn save_registration<T: RuntimeTarget>(
    store: &OperationsStore,
    runtime: &NamedRuntime<T>,
    project_id: Id,
) -> Result<(), HostControlError> {
    if let Some(saved) = store.read_runtime::<T>(&runtime.name)?
        && saved != *runtime
    {
        return Err(HostControlError::invalid(
            "runtime connection changed during registration",
        ));
    }
    store.write_runtime(runtime)?;
    store.write_project_runtime(&runtime.bind_project(project_id))
}

#[cfg(test)]
mod tests {
    use super::*;
    use spacesuit_provider_docker::{DockerProduct, DockerTarget};
    use std::fs;

    #[test]
    fn registration_preserves_selection_across_reopen_and_context_change() {
        // TC-CON-HOST-CONTROL-001 / TC-CON-CONFIGURATION-POLICY-001.
        let root = std::env::temp_dir().join(format!(
            "spacesuit-runtime-binding-{}-{}",
            std::process::id(),
            jiff::Timestamp::now().as_nanosecond(),
        ));
        let store = OperationsStore::open(&root).unwrap();
        let runtime = NamedRuntime {
            name: Id::new("docker").unwrap(),
            runtime_id: Id::new("local-runtime").unwrap(),
            target: DockerTarget::new(DockerProduct::DockerDesktop, "registered-context").unwrap(),
        };
        let project = Id::new("saved-project").unwrap();
        assert!(
            registered_runtime::<DockerTarget>(&store, &project)
                .unwrap()
                .is_none()
        );
        save_registration(&store, &runtime, project.clone()).unwrap();
        drop(store);
        let store = OperationsStore::open(&root).unwrap();
        let selected = resolve_runtime(&store, "docker", |_| {
            panic!("a saved connection must not discover the active context")
        })
        .unwrap();
        assert_eq!(runtime, selected);
        assert_eq!(
            registered_runtime(&store, &project).unwrap(),
            Some(runtime.clone())
        );
        let changed = NamedRuntime {
            target: DockerTarget::new(DockerProduct::DockerDesktop, "other-context").unwrap(),
            ..runtime
        };
        assert!(save_registration(&store, &changed, project.clone()).is_err());
        // Replacing an installation connection cannot move a saved project.
        store.write_runtime(&changed).unwrap();
        assert!(registered_runtime::<DockerTarget>(&store, &project).is_err());
        fs::remove_dir_all(root).unwrap();
    }
}
