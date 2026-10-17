use crate::{
    KubernetesClient, KubernetesError, KubernetesReason, NamespaceBinding, ObjectName, ObjectUid,
};
use k8s_openapi::api::core::v1::Namespace;
use kube::{
    Api,
    api::{ObjectMeta, Patch, PatchParams, PostParams},
};
use serde::{Deserialize, Serialize};
use spacesuit_core::host_control::Id;
use std::collections::BTreeMap;

use super::{COMPONENT_LABEL, RUNTIME_ANNOTATION};

const INSTALLATION_NAME: &str = "spacesuit.dev/installation-name";
const REMOVING: &str = "spacesuit.dev/removing";

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct InstallationNamespaces {
    pub system: NamespaceBinding,
    pub workload: NamespaceBinding,
    pub engine: NamespaceBinding,
}

#[derive(Clone, Copy, Debug)]
pub enum InstallationNamespaceRole {
    System,
    Workload,
    Engine,
}

impl InstallationNamespaceRole {
    fn as_str(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Workload => "workload",
            Self::Engine => "engine",
        }
    }
}

fn namespace_name(role: &str) -> ObjectName {
    // One installation per cluster. The API's atomic create of this shared
    // name is also the reservation; no separate lock object is needed.
    ObjectName::new(format!("spacesuit-{role}")).expect("fixed installation namespace name")
}

fn conflict() -> KubernetesError {
    KubernetesError::new(
        KubernetesReason::ResourceConflict,
        "installation Namespace is foreign, changed or terminating",
    )
}

impl KubernetesClient {
    /// Setup on another native machine must not restart services during removal.
    pub fn require_setup_available(
        &self,
        system: &NamespaceBinding,
    ) -> Result<(), KubernetesError> {
        self.check_namespace(system)?;
        let api: Api<Namespace> = Api::all(self.api.clone());
        let namespace = self.call(
            "read installation removal state",
            false,
            api.get(system.name.as_str()),
        )?;
        if namespace.metadata.uid.as_deref() != Some(system.uid.as_str()) {
            return Err(conflict());
        }
        if namespace
            .metadata
            .annotations
            .as_ref()
            .is_some_and(|annotations| annotations.contains_key(REMOVING))
        {
            return Err(KubernetesError::new(
                KubernetesReason::StateIncompatible,
                "runtime removal is incomplete; resume removal before setup",
            ));
        }
        Ok(())
    }

    /// The existing Namespace carries only the admission interlock. Exact
    /// selection and operation progress remain in the shared installation journal.
    pub fn set_installation_removing(
        &self,
        deployment: &crate::Deployment,
        removing: bool,
    ) -> Result<(), KubernetesError> {
        self.check_installation(deployment)?;
        let binding = &deployment.system_namespace;
        let api: Api<Namespace> = Api::all(self.api.clone());
        let current = self.call(
            "read installation removal interlock",
            false,
            api.get(binding.name.as_str()),
        )?;
        if current.metadata.uid.as_deref() != Some(binding.uid.as_str())
            || current.metadata.deletion_timestamp.is_some()
            || current
                .metadata
                .annotations
                .as_ref()
                .and_then(|values| values.get(RUNTIME_ANNOTATION))
                .map(String::as_str)
                != Some(deployment.runtime_id.as_str())
        {
            return Err(conflict());
        }
        let marker = current
            .metadata
            .annotations
            .as_ref()
            .and_then(|values| values.get(REMOVING));
        if marker.is_some_and(|value| value != "true") {
            return Err(conflict());
        }
        if marker.is_some() == removing {
            return Ok(());
        }
        let patch = serde_json::json!({"metadata":{
            "uid":binding.uid,
            "resourceVersion":current.metadata.resource_version.ok_or_else(conflict)?,
            "annotations":{REMOVING:removing.then_some("true")}
        }});
        let written = self.call(
            "set exact installation removal interlock",
            true,
            api.patch(
                binding.name.as_str(),
                &PatchParams::default(),
                &Patch::Merge(&patch),
            ),
        )?;
        if written.metadata.uid.as_deref() != Some(binding.uid.as_str())
            || written
                .metadata
                .annotations
                .as_ref()
                .and_then(|values| values.get(REMOVING))
                .map(String::as_str)
                != removing.then_some("true")
        {
            let mut error = conflict();
            error.may_have_mutated = true;
            return Err(error);
        }
        self.check_installation(deployment).map_err(|mut error| {
            error.may_have_mutated = true;
            error
        })
    }

    /// Commit each returned UID in the shared setup journal before preparing
    /// the next namespace, so a later failure cannot discard earlier bindings.
    pub fn prepare_installation_namespace(
        &self,
        name: &Id,
        role: InstallationNamespaceRole,
        bound: Option<&NamespaceBinding>,
    ) -> Result<NamespaceBinding, KubernetesError> {
        self.prepare_namespace(name, role.as_str(), bound, &mut false)
    }

    /// A further native machine finds the same installation without authoring
    /// identities. The caller then saves that identity in its existing registry.
    pub fn installed_runtime_id(&self, name: &Id) -> Result<Option<Id>, KubernetesError> {
        Ok(self
            .find_installation(name)?
            .map(|(runtime_id, _)| runtime_id))
    }

    pub fn find_installation(
        &self,
        name: &Id,
    ) -> Result<Option<(Id, NamespaceBinding)>, KubernetesError> {
        let api: Api<Namespace> = Api::all(self.api.clone());
        let Some(namespace) = self.call(
            "find installation Namespace",
            false,
            api.get_opt(namespace_name("system").as_str()),
        )?
        else {
            return Ok(None);
        };
        let annotations = namespace
            .metadata
            .annotations
            .as_ref()
            .ok_or_else(conflict)?;
        if namespace.metadata.deletion_timestamp.is_some()
            || namespace
                .metadata
                .labels
                .as_ref()
                .and_then(|labels| labels.get(COMPONENT_LABEL))
                .map(String::as_str)
                != Some("system")
        {
            return Err(conflict());
        }
        if annotations.get(INSTALLATION_NAME).map(String::as_str) != Some(name.as_str()) {
            return Err(KubernetesError::new(
                KubernetesReason::ResourceConflict,
                "this cluster already has a Spacesuit installation; use its runtime name",
            ));
        }
        let runtime_id = Id::new(
            annotations
                .get(RUNTIME_ANNOTATION)
                .ok_or_else(conflict)?
                .clone(),
        )
        .map_err(|_| conflict())?;
        Ok(Some((
            runtime_id,
            NamespaceBinding {
                name: namespace_name("system"),
                uid: ObjectUid::new(namespace.metadata.uid.ok_or_else(conflict)?)?,
            },
        )))
    }

    /// The shared journal has already recorded the intended RuntimeId. A saved
    /// binding is never replaced, even by a Namespace bearing copied annotations.
    pub fn prepare_namespaces(
        &self,
        name: &Id,
        bound: Option<&InstallationNamespaces>,
    ) -> Result<InstallationNamespaces, KubernetesError> {
        let mut changed = false;
        let mut prepare = |role, expected| {
            self.prepare_namespace(name, role, expected, &mut changed)
                .map_err(|mut error| {
                    error.may_have_mutated |= changed;
                    error
                })
        };
        Ok(InstallationNamespaces {
            system: prepare("system", bound.map(|bound| &bound.system))?,
            workload: prepare("workload", bound.map(|bound| &bound.workload))?,
            engine: prepare("engine", bound.map(|bound| &bound.engine))?,
        })
    }

    fn prepare_namespace(
        &self,
        name: &Id,
        role: &str,
        bound: Option<&NamespaceBinding>,
        changed: &mut bool,
    ) -> Result<NamespaceBinding, KubernetesError> {
        let physical = namespace_name(role);
        if bound.is_some_and(|bound| bound.name != physical) {
            return Err(conflict());
        }
        let api: Api<Namespace> = Api::all(self.api.clone());
        let existing = self.call(
            "read installation Namespace",
            false,
            api.get_opt(physical.as_str()),
        )?;
        let namespace = match existing {
            Some(namespace) => namespace,
            None if bound.is_some() => return Err(conflict()),
            None => {
                let desired = Namespace {
                    metadata: ObjectMeta {
                        name: Some(physical.as_str().into()),
                        annotations: Some(BTreeMap::from([
                            (RUNTIME_ANNOTATION.into(), self.runtime_id.to_string()),
                            (INSTALLATION_NAME.into(), name.to_string()),
                        ])),
                        labels: Some(BTreeMap::from([
                            ("app.kubernetes.io/part-of".into(), "spacesuit".into()),
                            (COMPONENT_LABEL.into(), role.into()),
                        ])),
                        ..Default::default()
                    },
                    ..Default::default()
                };
                let created = self.call(
                    "create installation Namespace",
                    true,
                    api.create(&PostParams::default(), &desired),
                )?;
                *changed = true;
                created
            }
        };
        let annotations = namespace
            .metadata
            .annotations
            .as_ref()
            .ok_or_else(conflict)?;
        if namespace.metadata.deletion_timestamp.is_some()
            || annotations.get(RUNTIME_ANNOTATION).map(String::as_str)
                != Some(self.runtime_id.as_str())
            || annotations.get(INSTALLATION_NAME).map(String::as_str) != Some(name.as_str())
            || namespace
                .metadata
                .labels
                .as_ref()
                .and_then(|labels| labels.get(COMPONENT_LABEL))
                .map(String::as_str)
                != Some(role)
        {
            return Err(conflict());
        }
        let uid = ObjectUid::new(namespace.metadata.uid.ok_or_else(conflict)?)?;
        if bound.is_some_and(|bound| bound.uid != uid) {
            return Err(conflict());
        }
        Ok(NamespaceBinding {
            name: physical,
            uid,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kube::{Client, client::Body};
    use serde_json::{Value, json};
    use std::{
        convert::Infallible,
        sync::{Arc, Mutex},
    };

    #[test]
    fn saved_namespace_identity_is_not_recreated_or_adopted() {
        // TC-CON-BACKEND-KUBERNETES-001 / K02: an exact GET is required;
        // an absent or copied replacement never becomes a fresh installation.
        let name = Id::new("installation").unwrap();
        let expected = NamespaceBinding {
            name: namespace_name("system"),
            uid: ObjectUid::new("00000000-0000-0000-0000-000000000001").unwrap(),
        };
        for (status, body) in [
            (
                404,
                json!({"kind":"Status","apiVersion":"v1","status":"Failure","reason":"NotFound","code":404}),
            ),
            (
                200,
                json!({"kind":"Namespace","apiVersion":"v1","metadata": {
                    "name":expected.name, "uid":"00000000-0000-0000-0000-000000000002",
                    "annotations":{RUNTIME_ANNOTATION:"runtime",INSTALLATION_NAME:name},
                    "labels":{COMPONENT_LABEL:"system"}
                }}),
            ),
        ] {
            let requests = Arc::new(Mutex::new(Vec::new()));
            let recorded = requests.clone();
            let service = tower::service_fn(move |request: http::Request<Body>| {
                recorded.lock().unwrap().push(request.method().clone());
                let body: Value = body.clone();
                async move {
                    Ok::<_, Infallible>(
                        http::Response::builder()
                            .status(status)
                            .body(Body::from(serde_json::to_vec(&body).unwrap()))
                            .unwrap(),
                    )
                }
            });
            let _entered = crate::client::executor().unwrap().enter();
            let client = KubernetesClient::with_test_api(
                Id::new("runtime").unwrap(),
                Client::new(service, "unused"),
            );
            let mut changed = false;
            assert!(
                client
                    .prepare_namespace(&name, "system", Some(&expected), &mut changed)
                    .is_err()
            );
            assert!(!changed);
            assert_eq!(*requests.lock().unwrap(), [http::Method::GET]);
        }
    }
}
