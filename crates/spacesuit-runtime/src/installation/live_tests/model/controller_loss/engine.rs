//! Deny only the installed Controller's exec into its namespace engines.
use super::*;
use spacesuit_provider_kubernetes::PodSelection;

pub(super) struct RoleFault {
    original: Value,
    injected: Value,
    binding: Value,
    workload: Value,
    controller: PodSelection,
    engine: PodSelection,
}

impl RoleFault {
    fn role(fixture: &InstalledFixture) -> Value {
        let namespace = &fixture.deployment.network_engine.namespace;
        let role = kubectl(&["get", "role", "controller", "-n", namespace.name.as_str()]);
        let metadata = &role["metadata"];
        assert!(
            metadata["annotations"]["spacesuit.dev/runtime-id"]
                == fixture.deployment.runtime_id.as_str()
                && metadata["annotations"]["spacesuit.dev/namespace-uid"] == namespace.uid.as_str()
                && metadata["ownerReferences"].as_array().unwrap().iter().any(
                    |owner| owner["kind"] == "Namespace"
                        && owner["name"] == namespace.name.as_str()
                        && owner["uid"] == namespace.uid.as_str()
                ),
            "engine Role ownership changed"
        );
        role
    }

    pub(super) fn prepare(fixture: &InstalledFixture, current: &Connection) -> Self {
        fixture
            .client
            .check_installation(&fixture.deployment)
            .unwrap();
        let original = Self::role(fixture);
        let injected =
            json!([{"apiGroups":[""],"resources":["pods"],"verbs":["get","list","watch"]}]);
        assert!(
            original["rules"]
                == json!([
                    injected[0], {"apiGroups":[""],"resources":["pods/exec"],"verbs":["get","create"]}
                ]),
            "engine Role does not have the expected isolated exec rule"
        );
        let binding = kubectl(&[
            "get",
            "rolebinding",
            "controller",
            "-n",
            fixture.deployment.network_engine.namespace.name.as_str(),
        ]);
        assert!(
            binding["roleRef"]
                == json!({"apiGroup":"rbac.authorization.k8s.io","kind":"Role","name":"controller"})
                && binding["subjects"]
                    == json!([{"kind":"ServiceAccount","name":"controller",
                "namespace":fixture.deployment.system_namespace.name.as_str()}])
        );
        let workload = kubectl(&[
            "get",
            "role",
            "controller",
            "-n",
            fixture.deployment.workload_namespace.name.as_str(),
        ]);
        let controller = fixture
            .client
            .select_pod(
                &fixture.deployment,
                &fixture.deployment.system_namespace,
                &ObjectName::new("controller-0").unwrap(),
                &ObjectName::new("controller").unwrap(),
            )
            .unwrap();
        let engine = fixture
            .client
            .network_engine_on_node(
                &fixture.deployment,
                &current
                    .resources
                    .physical()
                    .unwrap()
                    .network
                    .binding
                    .target
                    .node_name,
            )
            .unwrap();
        Self {
            original,
            injected,
            binding,
            workload,
            controller,
            engine,
        }
    }

    fn replace(&self, fixture: &InstalledFixture, current: &Value, rules: &Value) {
        let patch = json!([
            {"op":"test","path":"/metadata/uid","value":current["metadata"]["uid"]},
            {"op":"test","path":"/metadata/resourceVersion","value":current["metadata"]["resourceVersion"]},
            {"op":"test","path":"/rules","value":current["rules"]},
            {"op":"replace","path":"/rules","value":rules}
        ]).to_string();
        kubectl(&[
            "patch",
            "role",
            "controller",
            "-n",
            fixture.deployment.network_engine.namespace.name.as_str(),
            "--type=json",
            "-p",
            &patch,
        ]);
    }

    pub(super) fn block(&self, fixture: &InstalledFixture) {
        self.unchanged(fixture);
        self.replace(fixture, &self.original, &self.injected);
        self.check(fixture);
    }

    pub(super) fn unchanged(&self, fixture: &InstalledFixture) {
        for pod in [&self.controller, &self.engine] {
            fixture.client.check_pod(&fixture.deployment, pod).unwrap();
        }
        assert!(
            kubectl(&[
                "get",
                "rolebinding",
                "controller",
                "-n",
                fixture.deployment.network_engine.namespace.name.as_str()
            ]) == self.binding
                && kubectl(&[
                    "get",
                    "role",
                    "controller",
                    "-n",
                    fixture.deployment.workload_namespace.name.as_str()
                ]) == self.workload,
            "engine loss changed unrelated Controller authority"
        );
    }

    pub(super) fn check(&self, fixture: &InstalledFixture) {
        self.unchanged(fixture);
        let current = Self::role(fixture);
        assert!(
            current["metadata"]["uid"] == self.original["metadata"]["uid"]
                && current["rules"] == self.injected,
            "engine exec denial changed"
        );
    }

    pub(super) fn restore(&self, fixture: &InstalledFixture) {
        // Restoration is fenced by Role identity and rules, even if a Pod changed.
        let current = Self::role(fixture);
        assert!(
            current["metadata"]["uid"] == self.original["metadata"]["uid"],
            "cannot restore a replaced engine Role"
        );
        if current["rules"] != self.original["rules"] {
            assert!(
                current["rules"] == self.injected,
                "engine Role rules changed externally"
            );
            self.replace(fixture, &current, &self.original["rules"]);
        }
        let restored = Self::role(fixture);
        assert!(
            restored["metadata"]["uid"] == self.original["metadata"]["uid"]
                && restored["rules"] == self.original["rules"],
            "engine Role restoration failed"
        );
    }

    pub(super) fn report_cleanup_failure(&self, fixture: &InstalledFixture) -> ! {
        panic!(
            "engine Role restoration failed; installation retained for recovery: runtime {}, namespace {}, Role/controller uid {}",
            fixture.deployment.runtime_id,
            fixture.deployment.network_engine.namespace.name.as_str(),
            self.original["metadata"]["uid"].as_str().unwrap()
        );
    }
}
