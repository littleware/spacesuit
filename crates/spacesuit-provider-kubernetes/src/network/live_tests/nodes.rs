//! TC-SEC-BACKEND-KUBERNETES-001 / K01: the installed DaemonSet prepares a new
//! eligible node. A check Pod blocked on its missing profile recovers by itself.
use super::*;
use k8s_openapi::api::core::v1::Node;
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};

fn node_command(stage: &str, arguments: &[&str]) -> String {
    private_command(stage, arguments, zeroize::Zeroizing::new(Vec::new())).to_string()
}

fn k3d(arguments: &[&str]) {
    fixture_command(
        "k3d",
        "temporary node fixture",
        arguments,
        zeroize::Zeroizing::new(Vec::new()),
        Duration::from_secs(300),
    );
}

struct AddedNode {
    client: KubernetesClient,
    context: String,
    cluster: String,
    name: String,
    container_id: String,
    uid: crate::ObjectUid,
    preserve: bool,
}

impl AddedNode {
    fn create(client: &KubernetesClient, identity: &Id, context: String, cluster: String) -> Self {
        let label = format!("spacesuit.wp026.fixture={identity}");
        k3d(&[
            "node",
            "create",
            identity.as_str(),
            "--cluster",
            &cluster,
            "--role",
            "agent",
            "--runtime-label",
            &label,
            "--wait",
            "--timeout",
            "120s",
        ]);
        let ids = node_command(
            "find owned added node",
            &[
                "--context",
                &context,
                "ps",
                "-aq",
                "--no-trunc",
                "--filter",
                &format!("label={label}"),
            ],
        );
        let ids = ids.lines().collect::<Vec<_>>();
        assert_eq!(
            ids.len(),
            1,
            "one exclusively owned fixture node is required"
        );
        let container_id = ids[0].to_owned();
        let name = node_command(
            "read added node name",
            &[
                "--context",
                &context,
                "inspect",
                "--format",
                "{{.Name}}",
                &container_id,
            ],
        );
        let name = name.trim().trim_start_matches('/').to_owned();
        let api: Api<Node> = Api::all(client.api.clone());
        let node = client
            .call("bind added fixture node", false, api.get(&name))
            .unwrap();
        let uid = crate::ObjectUid::new(node.metadata.uid.unwrap()).unwrap();
        let owned = Self {
            client: client.clone(),
            context,
            cluster,
            name,
            container_id,
            uid,
            preserve: false,
        };
        // Bound the exact new node before qualification work. k3d may also
        // inherit a cap and synthetic meminfo mount from its template node.
        node_command(
            "bound added node resources",
            &[
                "--context",
                &owned.context,
                "update",
                "--cpus",
                "2",
                "--memory",
                "2g",
                "--memory-swap",
                "4g",
                &owned.container_id,
            ],
        );
        let limits: serde_json::Value = serde_json::from_str(&node_command(
            "verify added node limits",
            &[
                "--context",
                &owned.context,
                "inspect",
                "--format",
                "{{json .HostConfig}}",
                &owned.container_id,
            ],
        ))
        .unwrap();
        assert_eq!(limits["NanoCpus"], 2_000_000_000u64);
        assert_eq!(limits["Memory"], 2 * 1024 * 1024 * 1024u64);
        assert_eq!(limits["MemorySwap"], 4 * 1024 * 1024 * 1024u64);
        let mounts: Vec<serde_json::Value> = serde_json::from_str(&node_command(
            "inspect added node fixture mounts",
            &[
                "--context",
                &owned.context,
                "inspect",
                "--format",
                "{{json .Mounts}}",
                &owned.container_id,
            ],
        ))
        .unwrap();
        let synthetic = mounts
            .iter()
            .filter(|mount| mount["Destination"] == "/proc/meminfo")
            .collect::<Vec<_>>();
        assert!(synthetic.len() <= 1);
        if let Some(mount) = synthetic.first() {
            assert_eq!(mount["Type"], "bind");
            assert_eq!(mount["RW"], false);
            assert!(
                mount["Source"]
                    .as_str()
                    .unwrap()
                    .replace('\\', "/")
                    .ends_with(&format!("/.{}/meminfo", owned.name))
            );
            node_command(
                "remove owned k3d synthetic meminfo mount",
                &[
                    "--context",
                    &owned.context,
                    "exec",
                    &owned.container_id,
                    "sh",
                    "-ec",
                    "awk '$5 == \"/proc/meminfo\" { n++ } END { exit n != 1 }' /proc/self/mountinfo; umount /proc/meminfo",
                ],
            );
        }
        node_command(
            "verify added node has an unmasked proc filesystem",
            &[
                "--context",
                &owned.context,
                "exec",
                &owned.container_id,
                "sh",
                "-ec",
                "awk '$5 == \"/proc/meminfo\" { found=1 } END { exit found }' /proc/self/mountinfo",
            ],
        );
        owned
    }

    // Candidate images are ordinary fixture inputs. Their identity is checked
    // before import; this never substitutes for anonymous public-release checks.
    fn import(&self, images: &[&ImagePin]) {
        let mut tags = Vec::new();
        for image in images {
            let value: serde_json::Value = serde_json::from_str(&node_command(
                "inspect candidate image before added-node import",
                &[
                    "--context",
                    &self.context,
                    "image",
                    "inspect",
                    "--format",
                    r#"{"id":{{json .Id}},"tags":{{json .RepoTags}}}"#,
                    image.as_str(),
                ],
            ))
            .unwrap();
            assert_eq!(
                value["id"].as_str(),
                image.as_str().split_once('@').map(|(_, digest)| digest)
            );
            let tag = value["tags"]
                .as_array()
                .unwrap()
                .iter()
                .filter_map(|tag| tag.as_str())
                .find(|tag| tag.starts_with("spacesuit-") && !tag.contains('/'))
                .expect("explicit local candidate tag")
                .to_owned();
            tags.push(tag);
        }
        let mut args = vec!["image", "import", "--cluster", self.cluster.as_str()];
        args.extend(tags.iter().map(String::as_str));
        k3d(&args);
        for (image, tag) in images.iter().zip(tags) {
            node_command(
                "bind imported added-node image pin",
                &[
                    "--context",
                    &self.context,
                    "exec",
                    &self.container_id,
                    "ctr",
                    "-n",
                    "k8s.io",
                    "images",
                    "tag",
                    "--force",
                    &format!("docker.io/library/{tag}"),
                    image.as_str(),
                ],
            );
        }
    }

    fn remove(&mut self) {
        let identity = node_command(
            "verify added node before removal",
            &[
                "--context",
                &self.context,
                "inspect",
                "--format",
                "{{.Id}}",
                &self.name,
            ],
        );
        assert_eq!(
            identity.trim(),
            self.container_id,
            "fixture node container was replaced"
        );
        let api: Api<Node> = Api::all(self.client.api.clone());
        if let Some(node) = self
            .client
            .call("read added fixture node", false, api.get_opt(&self.name))
            .unwrap()
        {
            assert_eq!(node.metadata.uid.as_deref(), Some(self.uid.as_str()));
            self.client
                .call(
                    "remove exact added fixture node",
                    true,
                    api.delete(
                        &self.name,
                        &DeleteParams {
                            preconditions: Some(Preconditions {
                                uid: Some(self.uid.as_str().into()),
                                resource_version: node.metadata.resource_version,
                            }),
                            ..Default::default()
                        },
                    ),
                )
                .unwrap();
        }
        k3d(&["node", "delete", &self.name]);
        assert!(
            self.client
                .call("confirm added node removal", false, api.get_opt(&self.name))
                .unwrap()
                .is_none()
        );
        assert!(
            node_command(
                "confirm added node container removal",
                &[
                    "--context",
                    &self.context,
                    "ps",
                    "-aq",
                    "--filter",
                    &format!("id={}", self.container_id)
                ]
            )
            .trim()
            .is_empty()
        );
        self.container_id.clear();
    }
}

impl Drop for AddedNode {
    fn drop(&mut self) {
        if self.preserve && !self.container_id.is_empty() {
            eprintln!("exact added node retained because installation teardown is incomplete");
            return;
        }
        if !self.container_id.is_empty()
            && catch_unwind(AssertUnwindSafe(|| self.remove())).is_err()
        {
            eprintln!("exact added-node fixture cleanup is incomplete");
        }
    }
}

#[test]
#[ignore = "requires the owned local k3d fixture; temporarily adds and removes one worker"]
fn installed_engine_prepares_added_node_and_unblocks_waiting_sandbox() {
    let setting = |key| std::env::var(key).expect("explicit added-node qualification setting");
    let cluster = setting("SPACESUIT_K8S_TEST_CLUSTER");
    let context = setting("SPACESUIT_K8S_DOCKER_CONTEXT");
    assert_eq!(
        std::env::var("DOCKER_CONTEXT").ok().as_deref(),
        Some(context.as_str())
    );
    let image = ImagePin::new(setting("SPACESUIT_K8S_NETWORK_TEST_IMAGE")).unwrap();
    let executable = Digest::try_from(setting("SPACESUIT_K8S_ENGINE_EXECUTABLE")).unwrap();
    let (client, facts, deployment, mut cleanup) = installed_engine_fixture("node-check");
    let engines: Api<k8s_openapi::api::apps::v1::DaemonSet> = Api::namespaced(
        client.api.clone(),
        deployment.network_engine.namespace.name.as_str(),
    );
    let before = client
        .call(
            "read installed engine template",
            false,
            engines.get("network-engine"),
        )
        .unwrap();
    let mut node = AddedNode::create(&client, &deployment.runtime_id, context, cluster);
    node.preserve = true;
    let mut sandbox_uid = None;
    let checked = catch_unwind(AssertUnwindSafe(|| {
        assert!(
            !facts
                .nodes
                .iter()
                .any(|original| original.name == node.name)
        );
        let expanded = client.discover_cluster().unwrap();
        assert_eq!(expanded.nodes.len(), facts.nodes.len() + 1);
        assert!(
            expanded
                .nodes
                .iter()
                .any(|observed| observed.name == node.name && observed.uid == node.uid)
        );
        assert_eq!(expanded.network, facts.network);
        assert_eq!(expanded.profile_digest, facts.profile_digest);
        node.import(&[&image]);
        let profile_path = format!(
            "{}/spacesuit/codex.json",
            deployment.network_engine.profile_directory
        );
        node_command(
            "require absent added-node profile before engine import",
            &[
                "--context",
                &node.context,
                "exec",
                &node.container_id,
                "test",
                "!",
                "-e",
                &profile_path,
            ],
        );
        assert!(
            client
                .network_engine_on_node(&deployment, &node.name)
                .is_err()
        );
        let pods: Api<Pod> = Api::namespaced(
            client.api.clone(),
            deployment.workload_namespace.name.as_str(),
        );
        let desired: Pod = serde_json::from_value(json!({
            "apiVersion":"v1", "kind":"Pod", "metadata":{"name":"waiting-sandbox", "annotations":{
                "spacesuit.dev/runtime-id":deployment.runtime_id,
                "spacesuit.dev/namespace-uid":deployment.workload_namespace.uid
            }},
            "spec":{"nodeName":node.name, "hostUsers":false, "automountServiceAccountToken":false,
                "enableServiceLinks":false, "restartPolicy":"Never", "terminationGracePeriodSeconds":1,
                "securityContext":{"runAsUser":1000,"runAsGroup":1000,
                    "seccompProfile":{"type":"Localhost", "localhostProfile":deployment.default_runtime.seccomp.profile_name.as_str()}},
                "containers":[{"name":"environment", "image":image, "imagePullPolicy":"IfNotPresent",
                    "command":["/usr/bin/sleep","3600"],
                    "resources":{"requests":{"cpu":"50m","memory":"64Mi"},"limits":{"cpu":"250m","memory":"128Mi"}},
                    "securityContext":{"allowPrivilegeEscalation":false,"readOnlyRootFilesystem":true,"capabilities":{"drop":["ALL"]}}
                }]}
        })).unwrap();
        let created = client
            .call(
                "create waiting sandbox check",
                true,
                pods.create(&PostParams::default(), &desired),
            )
            .unwrap();
        let uid = created.metadata.uid.unwrap();
        sandbox_uid = Some(uid.clone());
        let deadline = Instant::now() + Duration::from_secs(120);
        loop {
            let current = client
                .call(
                    "observe missing-profile refusal",
                    false,
                    pods.get("waiting-sandbox"),
                )
                .unwrap();
            assert_eq!(current.metadata.uid.as_deref(), Some(uid.as_str()));
            let status = current
                .status
                .and_then(|status| status.container_statuses)
                .unwrap_or_default();
            assert!(status.iter().all(|status| {
                status
                    .state
                    .as_ref()
                    .is_none_or(|state| state.running.is_none())
            }));
            if status.iter().any(|status| {
                status
                    .state
                    .as_ref()
                    .and_then(|state| state.waiting.as_ref())
                    .and_then(|state| state.message.as_ref())
                    .is_some_and(|message| {
                        message.contains("seccomp") && message.contains("no such file")
                    })
            }) {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "waiting check did not report its missing node profile"
            );
            thread::sleep(Duration::from_millis(500));
        }
        eprintln!("added-node check: sandbox stayed closed while its node profile was absent");
        node.import(&[
            &deployment.images.controller,
            &deployment.network_engine.image,
        ]);
        let deadline = Instant::now() + Duration::from_secs(180);
        let selected = loop {
            if let Ok(engine) = client.network_engine_on_node(&deployment, &node.name)
                && let Ok(selected) = client.select_pod(
                    &deployment,
                    &deployment.workload_namespace,
                    &ObjectName::new("waiting-sandbox").unwrap(),
                    &ObjectName::new("environment").unwrap(),
                )
            {
                assert_eq!(selected.uid.as_str(), uid);
                assert_eq!(
                    client
                        .network_engine_executable(&deployment, &engine)
                        .unwrap(),
                    executable
                );
                break selected;
            }
            assert!(
                Instant::now() < deadline,
                "new node did not prepare itself and unblock the same check Pod"
            );
            thread::sleep(Duration::from_millis(500));
        };
        let installed = node_command(
            "read automatically installed added-node profile",
            &[
                "--context",
                &node.context,
                "exec",
                &node.container_id,
                "cat",
                &profile_path,
            ],
        );
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&installed).unwrap(),
            serde_json::from_str::<serde_json::Value>(&facts.profile).unwrap()
        );
        assert_eq!(
            exec(
                &client,
                &deployment,
                &selected,
                &[
                    "/bin/sh",
                    "-ec",
                    "test \"$(id -u)\" = 1000; awk '$1 == 0 && $2 > 0 { found=1 } END { exit !found }' /proc/self/uid_map; grep -Eq '^Seccomp:[[:space:]]+2$' /proc/self/status; test ! -e /var/run/secrets/kubernetes.io/serviceaccount/token; printf prepared"
                ]
            ),
            ("prepared".into(), 0)
        );
        let after = client
            .call(
                "verify automatic engine preparation",
                false,
                engines.get("network-engine"),
            )
            .unwrap();
        assert_eq!(before.metadata.uid, after.metadata.uid);
        assert_eq!(before.metadata.generation, after.metadata.generation);
        assert_eq!(before.spec, after.spec);
        eprintln!(
            "added-node check: unchanged DaemonSet installed the exact profile; same Pod started confined without a restart request"
        );
    }));
    // Namespace deletion alone leaves the installed profiles on the original
    // nodes. Retire the exact check Pod, then use the provider's owned teardown.
    let removed = catch_unwind(AssertUnwindSafe(
        || -> Result<(), crate::KubernetesError> {
            let pods: Api<Pod> = Api::namespaced(
                client.api.clone(),
                deployment.workload_namespace.name.as_str(),
            );
            if let Some(current) = client.call(
                "read added-node check for removal",
                false,
                pods.get_opt("waiting-sandbox"),
            )? {
                assert!(sandbox_uid.is_some());
                assert_eq!(current.metadata.uid, sandbox_uid);
                client.call(
                    "remove exact added-node check",
                    true,
                    pods.delete(
                        "waiting-sandbox",
                        &DeleteParams {
                            preconditions: Some(Preconditions {
                                uid: sandbox_uid.clone(),
                                resource_version: current.metadata.resource_version,
                            }),
                            ..Default::default()
                        },
                    ),
                )?;
                let deadline = Instant::now() + Duration::from_secs(120);
                while let Some(current) = client.call(
                    "confirm added-node check removal",
                    false,
                    pods.get_opt("waiting-sandbox"),
                )? {
                    assert_eq!(current.metadata.uid, sandbox_uid);
                    assert!(
                        Instant::now() < deadline,
                        "added-node check removal remains pending"
                    );
                    thread::sleep(Duration::from_millis(200));
                }
            }
            if checked.is_err() {
                // A failed check may precede image delivery; cleanup still
                // needs the exact Controller image on the exclusively owned node.
                node.import(&[&deployment.images.controller]);
            }
            let targets = client.node_removal_targets(&deployment)?;
            client.set_installation_removing(&deployment, true)?;
            client.remove_node_files(&deployment, &targets)?;
            client.stop_node_engine(&deployment, &targets.engine_uid)
        },
    ));
    match removed {
        Ok(Ok(())) => {}
        Ok(Err(error)) => {
            cleanup.namespaces.clear();
            panic!("added-node fixture teardown incomplete; exact installation retained: {error}");
        }
        Err(failure) => {
            cleanup.namespaces.clear();
            resume_unwind(failure);
        }
    }
    cleanup.finish();
    node.remove();
    let nodes: Api<Node> = Api::all(client.api.clone());
    for original in &facts.nodes {
        let observed = client
            .call(
                "verify original node retained",
                false,
                nodes.get(&original.name),
            )
            .unwrap();
        assert_eq!(
            observed.metadata.uid.as_deref(),
            Some(original.uid.as_str())
        );
    }
    if let Err(error) = checked {
        resume_unwind(error);
    }
}
