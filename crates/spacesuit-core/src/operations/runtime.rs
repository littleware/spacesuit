//! Machine-local runtime connections and a project's saved selection.
use serde::{Deserialize, Serialize};

use crate::{
    backend::{ProviderKind, RuntimeTarget},
    configuration::Digest,
    host_control::Id,
};

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields, bound = "")]
pub struct NamedRuntime<T: RuntimeTarget> {
    pub name: Id,
    pub runtime_id: Id,
    pub target: T,
}

impl<T: RuntimeTarget> NamedRuntime<T> {
    #[must_use]
    pub fn bind_project(&self, project_id: Id) -> ProjectRuntimeBinding {
        ProjectRuntimeBinding {
            project_id,
            runtime_name: self.name.clone(),
            runtime_id: self.runtime_id.clone(),
            provider: self.target.provider(),
            target_fingerprint: self.target.fingerprint().clone(),
        }
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProjectRuntimeBinding {
    pub project_id: Id,
    pub runtime_name: Id,
    pub runtime_id: Id,
    pub provider: ProviderKind,
    pub target_fingerprint: Digest,
}

impl ProjectRuntimeBinding {
    #[must_use]
    pub fn matches<T: RuntimeTarget>(&self, runtime: &NamedRuntime<T>) -> bool {
        self.runtime_name == runtime.name
            && self.runtime_id == runtime.runtime_id
            && self.provider == runtime.target.provider()
            && self.target_fingerprint == *runtime.target.fingerprint()
    }
}
