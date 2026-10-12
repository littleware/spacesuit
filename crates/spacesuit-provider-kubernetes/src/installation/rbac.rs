use super::{CONTROLLER, metadata, workloads::HUB};
use crate::Deployment;
use k8s_openapi::api::{
    core::v1::ServiceAccount,
    rbac::v1::{ClusterRole, ClusterRoleBinding, PolicyRule, Role, RoleBinding, RoleRef, Subject},
};

pub(crate) struct ControllerRoles {
    pub account: ServiceAccount,
    pub workload: Role,
    pub workload_binding: RoleBinding,
    pub engine: Role,
    pub engine_binding: RoleBinding,
    pub namespaces: ClusterRole,
    pub namespaces_binding: ClusterRoleBinding,
    pub renewal: Option<(Role, RoleBinding)>,
}

fn rule(group: &str, resources: &[&str], verbs: &[&str]) -> PolicyRule {
    PolicyRule {
        api_groups: Some(vec![group.into()]),
        resources: Some(resources.iter().map(|value| (*value).into()).collect()),
        verbs: verbs.iter().map(|value| (*value).into()).collect(),
        ..Default::default()
    }
}

impl ControllerRoles {
    pub fn new(deployment: &Deployment) -> Self {
        let principal = Subject {
            kind: "ServiceAccount".into(),
            name: CONTROLLER.into(),
            namespace: Some(deployment.system_namespace.name.as_str().into()),
            ..Default::default()
        };
        let role_binding = |namespace: &crate::NamespaceBinding, name: &str| RoleBinding {
            metadata: metadata(deployment, namespace, name, CONTROLLER),
            role_ref: RoleRef {
                api_group: Some("rbac.authorization.k8s.io".into()),
                kind: "Role".into(),
                name: name.into(),
            },
            subjects: Some(vec![principal.clone()]),
        };
        let workload = Role {
            metadata: metadata(
                deployment,
                &deployment.workload_namespace,
                CONTROLLER,
                CONTROLLER,
            ),
            rules: Some(vec![
                rule(
                    "apps",
                    &["statefulsets"],
                    &[
                        "get", "list", "watch", "create", "update", "patch", "delete",
                    ],
                ),
                rule("apps", &["statefulsets/scale"], &["get", "update", "patch"]),
                rule(
                    "",
                    &["pods", "persistentvolumeclaims", "services", "configmaps"],
                    &[
                        "get", "list", "watch", "create", "update", "patch", "delete",
                    ],
                ),
                rule("", &["pods/exec", "pods/portforward"], &["get", "create"]),
                rule("discovery.k8s.io", &["endpointslices"], &["list"]),
            ]),
        };
        let engine = Role {
            metadata: metadata(
                deployment,
                &deployment.network_engine.namespace,
                CONTROLLER,
                CONTROLLER,
            ),
            rules: Some(vec![
                rule("", &["pods"], &["get", "list", "watch"]),
                rule("", &["pods/exec"], &["get", "create"]),
            ]),
        };
        let mut namespaces_rule = rule("", &["namespaces"], &["get"]);
        namespaces_rule.resource_names = Some(
            [
                &deployment.system_namespace,
                &deployment.workload_namespace,
                &deployment.network_engine.namespace,
            ]
            .into_iter()
            .map(|namespace| namespace.name.as_str().into())
            .collect(),
        );
        // Bind cluster-scoped names to this installation's immutable identity;
        // logical IDs do not need to fit Kubernetes's label/name grammar.
        let name = format!(
            "spacesuit-{}-namespaces",
            &spacesuit_core::configuration::Digest::of_text(deployment.runtime_id.as_str())
                .as_str()[7..31]
        );
        let mut cluster_metadata =
            metadata(deployment, &deployment.system_namespace, &name, CONTROLLER);
        cluster_metadata.namespace = None;
        let namespaces = ClusterRole {
            metadata: cluster_metadata.clone(),
            rules: Some(vec![namespaces_rule]),
            ..Default::default()
        };
        let namespaces_binding = ClusterRoleBinding {
            metadata: cluster_metadata,
            role_ref: RoleRef {
                api_group: Some("rbac.authorization.k8s.io".into()),
                kind: "ClusterRole".into(),
                name,
            },
            subjects: Some(vec![principal.clone()]),
        };
        let renewal = deployment.control_tls.as_ref().map(|tls| {
            let mut renewal = rule("", &["secrets"], &["get", "update", "patch"]);
            renewal.resource_names = Some(vec![
                tls.controller_secret_name.as_str().into(),
                tls.hub_secret_name.as_str().into(),
            ]);
            let mut hub_pod = rule("", &["pods"], &["get"]);
            hub_pod.resource_names = Some(vec![format!("{HUB}-0")]);
            let mut hub_workload = rule("apps", &["statefulsets"], &["get"]);
            hub_workload.resource_names = Some(vec![HUB.into()]);
            (
                Role {
                    metadata: metadata(
                        deployment,
                        &deployment.system_namespace,
                        "control-tls-renewal",
                        CONTROLLER,
                    ),
                    rules: Some(vec![renewal, hub_pod, hub_workload]),
                },
                role_binding(&deployment.system_namespace, "control-tls-renewal"),
            )
        });
        Self {
            account: ServiceAccount {
                metadata: metadata(
                    deployment,
                    &deployment.system_namespace,
                    CONTROLLER,
                    CONTROLLER,
                ),
                automount_service_account_token: Some(true),
                ..Default::default()
            },
            workload,
            workload_binding: role_binding(&deployment.workload_namespace, CONTROLLER),
            engine,
            engine_binding: role_binding(&deployment.network_engine.namespace, CONTROLLER),
            namespaces,
            namespaces_binding,
            renewal,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ControlTls, ObjectName};

    fn permits(rules: &[PolicyRule], group: &str, resource: &str, verb: &str, name: &str) -> bool {
        rules.iter().any(|rule| {
            rule.api_groups
                .as_ref()
                .unwrap()
                .iter()
                .any(|value| value == group)
                && rule
                    .resources
                    .as_ref()
                    .unwrap()
                    .iter()
                    .any(|value| value == resource)
                && rule.verbs.iter().any(|value| value == verb)
                && rule
                    .resource_names
                    .as_ref()
                    .is_none_or(|names| names.iter().any(|value| value == name))
        })
    }

    #[test]
    fn controller_authority_is_scoped_to_workloads_engines_and_fixed_identities() {
        // TC-SEC-BACKEND-KUBERNETES-001: installation RBAC, K14/K17.
        let mut deployment: Deployment =
            serde_json::from_value(crate::test_support::deployment()).unwrap();
        let no_radio = ControllerRoles::new(&deployment);
        assert!(no_radio.renewal.is_none());
        deployment.radio_enabled = true;
        deployment.images.hub = Some(deployment.images.controller.clone());
        deployment.storage.hub_gib = Some(1);
        deployment.resources.hub = Some(deployment.resources.controller);
        deployment.control_tls = Some(ControlTls {
            controller_secret_name: ObjectName::new("controller-tls").unwrap(),
            hub_secret_name: ObjectName::new("hub-tls").unwrap(),
        });
        deployment.validate().unwrap();
        let roles = ControllerRoles::new(&deployment);
        let workload = roles.workload.rules.as_deref().unwrap();
        assert!(permits(
            workload,
            "apps",
            "statefulsets",
            "create",
            "environment"
        ));
        assert!(permits(workload, "", "pods/exec", "get", "environment-0"));
        assert!(permits(
            workload,
            "discovery.k8s.io",
            "endpointslices",
            "list",
            ""
        ));
        for verb in ["create", "update", "patch", "delete"] {
            assert!(!permits(
                workload,
                "discovery.k8s.io",
                "endpointslices",
                verb,
                "policy"
            ));
        }
        assert!(!permits(
            workload,
            "",
            "serviceaccounts/token",
            "create",
            "environment"
        ));
        assert!(!permits(
            workload,
            "rbac.authorization.k8s.io",
            "roles",
            "create",
            "elevated"
        ));
        let engine = roles.engine.rules.as_deref().unwrap();
        assert!(permits(engine, "", "pods/exec", "get", "engine-1"));
        assert!(!permits(engine, "", "pods", "create", "helper"));
        let namespaces = roles.namespaces.rules.as_deref().unwrap();
        assert!(permits(
            namespaces,
            "",
            "namespaces",
            "get",
            deployment.workload_namespace.name.as_str()
        ));
        assert!(!permits(namespaces, "", "namespaces", "get", "foreign"));
        assert!(!permits(namespaces, "", "namespaces", "list", ""));
        assert!(!permits(namespaces, "", "nodes/proxy", "get", "node"));
        let renewal = roles.renewal.as_ref().unwrap().0.rules.as_deref().unwrap();
        for rules in [engine, namespaces, renewal] {
            assert!(!permits(
                rules,
                "discovery.k8s.io",
                "endpointslices",
                "list",
                ""
            ));
        }
        assert!(permits(renewal, "", "secrets", "update", "controller-tls"));
        assert!(!permits(renewal, "", "secrets", "get", "hub-state"));
        assert!(!permits(renewal, "", "pods/exec", "create", "hub"));
        assert!(!permits(renewal, "", "secrets", "create", "controller-tls"));
        for (group, resource, name, other) in [
            ("", "pods", "hub-0", "controller-0"),
            ("apps", "statefulsets", "hub", "controller"),
        ] {
            assert!(permits(renewal, group, resource, "get", name));
            assert!(!permits(renewal, group, resource, "get", other));
            for verb in ["list", "watch", "create", "update", "patch", "delete"] {
                assert!(!permits(renewal, group, resource, verb, name));
            }
        }
        assert!(!permits(renewal, "", "pods/portforward", "get", "hub-0"));
        for binding in [
            &roles.workload_binding,
            &roles.engine_binding,
            &roles.renewal.as_ref().unwrap().1,
        ] {
            assert_eq!(binding.subjects.as_ref().unwrap().len(), 1);
            assert_eq!(
                binding.subjects.as_ref().unwrap()[0].namespace.as_deref(),
                Some(deployment.system_namespace.name.as_str())
            );
        }
        assert_eq!(
            roles.namespaces_binding.subjects.as_ref().unwrap()[0].name,
            CONTROLLER
        );
        assert_eq!(roles.account.automount_service_account_token, Some(true));
    }
}
