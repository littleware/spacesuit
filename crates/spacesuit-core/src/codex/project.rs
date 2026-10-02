//! Bounded discovery of the official app-server's workspace project.
use crate::host_control::{HostControlError, Id};
use serde_json::json;
use std::collections::BTreeSet;

#[derive(serde::Deserialize)]
struct RemoteProject {
    id: Id,
    roots: Vec<RemoteProjectRoot>,
}

impl RemoteProject {
    fn validate(&self) -> Result<(), HostControlError> {
        Id::new(self.id.as_str()).map_err(|_| invalid_project_response())?;
        if self
            .roots
            .iter()
            .any(|root| !root.path.starts_with('/') || root.path.chars().any(char::is_control))
        {
            return Err(invalid_project_response());
        }
        Ok(())
    }
}

#[derive(serde::Deserialize)]
struct RemoteProjectRoot {
    path: String,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct RemoteProjectPage {
    data: Vec<RemoteProject>,
    next_cursor: Option<String>,
}

#[derive(serde::Deserialize)]
struct CreatedProject {
    project: RemoteProject,
}

/// Ensure the app-server owns exactly one project rooted at /workspace.
pub fn ensure_workspace_project(
    environment: &Id,
    label: &str,
    mut request: impl FnMut(
        &'static str,
        serde_json::Value,
    ) -> Result<serde_json::Value, HostControlError>,
) -> Result<(), HostControlError> {
    if find_workspace_project(&mut request)?.is_none() {
        let created: CreatedProject = serde_json::from_value(request(
            "project/create",
            json!({
                "idempotencyKey":format!("spacesuit-project:{environment}"),
                "name":label,
                "roots":[{"path":"/workspace"}]
            }),
        )?)
        .map_err(|_| invalid_project_response())?;
        created.project.validate()?;
        if created.project.roots.len() != 1 || created.project.roots[0].path != "/workspace" {
            return Err(invalid_project_response());
        }
    }
    Ok(())
}

/// Resolve the sole workspace project without creating or changing one.
pub fn find_workspace_project(
    mut request: impl FnMut(
        &'static str,
        serde_json::Value,
    ) -> Result<serde_json::Value, HostControlError>,
) -> Result<Option<Id>, HostControlError> {
    let mut cursor = None;
    let mut cursors = BTreeSet::new();
    let mut ids = BTreeSet::new();
    let mut found = None;
    let mut complete = false;
    for _ in 0..10 {
        let page: RemoteProjectPage = serde_json::from_value(request(
            "project/list",
            json!({"limit":100,"cursor":cursor}),
        )?)
        .map_err(|_| invalid_project_response())?;
        if page.data.len() > 100 {
            return Err(invalid_project_response());
        }
        for project in page.data {
            project.validate()?;
            if !ids.insert(project.id.clone()) {
                return Err(invalid_project_response());
            }
            if project.roots.iter().any(|root| root.path == "/workspace") {
                if found.is_some() || project.roots.len() != 1 {
                    return Err(HostControlError::invalid(
                        "Codex has ambiguous projects for /workspace; select one project before launching",
                    ));
                }
                found = Some(project.id);
            }
        }
        let Some(next) = page.next_cursor else {
            complete = true;
            break;
        };
        if next.is_empty() || next.len() > 4096 || !cursors.insert(next.clone()) {
            return Err(invalid_project_response());
        }
        cursor = Some(next);
    }
    if !complete {
        return Err(HostControlError::invalid(
            "Codex project discovery exceeded its bounded catalog; workspace registration is incomplete",
        ));
    }
    Ok(found)
}

fn invalid_project_response() -> HostControlError {
    HostControlError::invalid("Codex returned an invalid workspace project response")
}

#[cfg(test)]
mod tests {
    use super::*;

    // TC-CON-CODEX-001 / TC-ACC-HOST-CONTROL-001: bounded workspace registration.
    #[test]
    fn workspace_registration_reuses_a_project_after_complete_paginated_discovery() {
        let mut pages = 0;
        ensure_workspace_project(&Id::new("environment").unwrap(), "new label", |method, params| {
            assert_eq!(method, "project/list");
            pages += 1;
            if pages == 1 {
                assert_eq!(params, json!({"limit":100,"cursor":null}));
                Ok(json!({"data":[{"id":"other-project","roots":[{"path":"/other"}]}],"nextCursor":"page-2"}))
            } else {
                assert_eq!(params, json!({"limit":100,"cursor":"page-2"}));
                Ok(json!({"data":[{"id":"workspace-project","name":"existing label","roots":[{"path":"/workspace"}]}],"nextCursor":null}))
            }
        })
        .unwrap();
        assert_eq!(pages, 2);
    }

    #[test]
    fn workspace_registration_creates_once_and_preserves_the_existing_name() {
        let mut project = None;
        let mut creations = 0;
        for label in ["Project (review)", "changed label"] {
            ensure_workspace_project(&Id::new("environment-review").unwrap(), label, |method, params| {
                match method {
                    "project/list" => Ok(json!({"data":project.iter().collect::<Vec<_>>(),"nextCursor":null})),
                    "project/create" => {
                        creations += 1;
                        assert_eq!(params, json!({"idempotencyKey":"spacesuit-project:environment-review","name":"Project (review)","roots":[{"path":"/workspace"}]}));
                        let created = json!({"id":"workspace-project","name":params["name"],"roots":params["roots"]});
                        project = Some(created.clone());
                        Ok(json!({"project":created}))
                    }
                    _ => panic!("unexpected project bootstrap method"),
                }
            })
            .unwrap();
        }
        assert_eq!(creations, 1);
        assert_eq!(project.unwrap()["name"], "Project (review)");
    }

    #[test]
    fn malformed_or_ambiguous_project_discovery_never_creates_a_project() {
        let workspace = json!({"id":"workspace-project","roots":[{"path":"/workspace"}]});
        for page in [
            json!({"data":{}}),
            json!({"data":[{"roots":[]}]}),
            json!({"data":[{"id":"","roots":[]}]}),
            json!({"data":[workspace.clone(), workspace.clone()]}),
            json!({"data":[workspace.clone(),{"id":"another-project","roots":[{"path":"/workspace"}]}]}),
            json!({"data":[{"id":"workspace-project","roots":[{"path":"/workspace"},{"path":"/other"}]}]}),
            json!({"data":[],"nextCursor":42}),
            json!({"data":[],"nextCursor":""}),
            json!({"data":[],"nextCursor":"x".repeat(4097)}),
            json!({"data":vec![workspace;101]}),
        ] {
            assert!(
                ensure_workspace_project(
                    &Id::new("environment").unwrap(),
                    "project",
                    |method, _| {
                        assert_eq!(method, "project/list");
                        Ok(page.clone())
                    }
                )
                .is_err()
            );
        }
    }

    #[test]
    fn incomplete_or_cyclic_project_catalogs_fail_without_creation() {
        for cyclic in [false, true] {
            let mut requests = 0;
            let outcome = ensure_workspace_project(
                &Id::new("environment").unwrap(),
                "project",
                |method, _| {
                    assert_eq!(method, "project/list");
                    requests += 1;
                    let cursor = if cyclic {
                        "same".to_owned()
                    } else {
                        format!("page-{requests}")
                    };
                    Ok(json!({"data":[],"nextCursor":cursor}))
                },
            );
            assert!(outcome.is_err());
            assert_eq!(requests, if cyclic { 2 } else { 10 });
        }
    }

    #[test]
    fn project_registration_cannot_succeed_after_request_or_creation_failure() {
        let environment = Id::new("environment").unwrap();
        let mut requests = 0;
        assert!(
            ensure_workspace_project(&environment, "project", |_, _| {
                requests += 1;
                Err(HostControlError::backend_failure(false))
            })
            .is_err()
        );
        assert_eq!(requests, 1);
        for result in [
            json!({}),
            json!({"project":{"id":"","roots":[{"path":"/workspace"}]}}),
            json!({"project":{"id":"project","roots":[]}}),
            json!({"project":{"id":"project","roots":[{"path":"/other"}]}}),
        ] {
            assert!(
                ensure_workspace_project(&environment, "project", |method, _| {
                    Ok(if method == "project/list" {
                        json!({"data":[],"nextCursor":null})
                    } else {
                        result.clone()
                    })
                })
                .is_err()
            );
        }
    }
}
