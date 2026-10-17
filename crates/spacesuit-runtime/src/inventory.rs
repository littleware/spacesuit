//! One logical inventory and machine-output format for every runtime.
use serde::{Deserialize, Serialize};
use spacesuit_core::{
    configuration::Digest,
    host_control::{HostControlError, Id},
    projections::SourceVersion,
    runtime_control::{FreshReceipt, RuntimeControllerRequest, RuntimeProjectCapability},
};

/// Existing launch identity, without an invented ready profile or generation.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct UnfinishedEnvironmentSummary {
    pub launch: FreshReceipt,
    pub environment_instance: spacesuit_core::environment::EnvironmentInstanceId,
    pub removal: Option<RuntimeControllerRequest>,
}

/// Non-secret inventory facts for local command selection and display.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EnvironmentSummary<O = ()> {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub provider_observation: Option<O>,
    pub plan_fingerprint: Digest,
    pub authentication_source_version: Option<SourceVersion>,
    pub environment: spacesuit_core::runtime_control::RuntimeControllerEnvironmentCapability,
    pub environment_instance: spacesuit_core::environment::EnvironmentInstanceId,
}

impl<O> EnvironmentSummary<O> {
    pub fn map_observation<N>(self, map: impl FnOnce(O) -> N) -> EnvironmentSummary<N> {
        EnvironmentSummary {
            provider_observation: self.provider_observation.map(map),
            plan_fingerprint: self.plan_fingerprint,
            authentication_source_version: self.authentication_source_version,
            environment: self.environment,
            environment_instance: self.environment_instance,
        }
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ListedProject<O = ()> {
    pub project_id: Id,
    pub environments: Vec<EnvironmentSummary<O>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unfinished_environment: Option<UnfinishedEnvironmentSummary>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ListReport<O = ()> {
    schema: &'static str,
    scope: &'static str,
    pub projects: Vec<ListedProject<O>>,
}

impl<O: Clone> ListReport<O> {
    pub fn map_observations<N: Clone>(self, mut map: impl FnMut(O) -> N) -> ListReport<N> {
        ListReport {
            schema: self.schema,
            scope: self.scope,
            projects: self
                .projects
                .into_iter()
                .map(|project| ListedProject {
                    project_id: project.project_id,
                    environments: project
                        .environments
                        .into_iter()
                        .map(|entry| entry.map_observation(&mut map))
                        .collect(),
                    unfinished_environment: project.unfinished_environment,
                })
                .collect(),
        }
    }

    pub fn merge(reports: impl IntoIterator<Item = Self>) -> Self {
        let mut projects: Vec<_> = reports
            .into_iter()
            .flat_map(|report| report.projects)
            .collect();
        projects.sort_by(|left, right| left.project_id.cmp(&right.project_id));
        Self {
            schema: "spacesuit.list/v3",
            scope: "global",
            projects,
        }
    }

    pub fn from_inventory(
        projects: Vec<RuntimeProjectCapability>,
        environments: Vec<EnvironmentSummary<O>>,
        unfinished_environment: Option<UnfinishedEnvironmentSummary>,
        selected: Option<Id>,
    ) -> Result<Self, HostControlError> {
        // Retained work and unfinished creation remain visible after unregistering.
        let project_ids = projects
            .into_iter()
            .map(|project| project.project_id)
            .chain(
                environments
                    .iter()
                    .map(|entry| entry.environment.project_id.clone()),
            )
            .chain(
                unfinished_environment
                    .iter()
                    .map(|entry| entry.launch.project_id.clone()),
            )
            .collect::<std::collections::BTreeSet<_>>();
        if selected
            .as_ref()
            .is_some_and(|id| !project_ids.contains(id))
        {
            return Err(HostControlError::invalid(
                "the selected project is not in the Controller inventory",
            ));
        }
        Ok(Self {
            schema: "spacesuit.list/v3",
            scope: if selected.is_some() {
                "project"
            } else {
                "global"
            },
            projects: project_ids
                .into_iter()
                .filter(|id| selected.as_ref().is_none_or(|selected| selected == id))
                .map(|project_id| ListedProject {
                    unfinished_environment: unfinished_environment
                        .as_ref()
                        .filter(|entry| entry.launch.project_id == project_id)
                        .cloned(),
                    environments: environments
                        .iter()
                        .filter(|entry| entry.environment.project_id == project_id)
                        .cloned()
                        .collect(),
                    project_id,
                })
                .collect(),
        })
    }
}
