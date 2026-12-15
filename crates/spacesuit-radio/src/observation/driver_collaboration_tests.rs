//! Native communication authority, recovery and projection boundaries.
use super::*;
use crate::{DriverArchitecture, RadioFence};
use std::sync::{Arc, Mutex};

#[test]
fn native_context_budget_is_shared_across_environments_and_retained_results() {
    let budget = Arc::<NativeContextBudget>::default();
    let ready = format!(
        "{}\n",
        communication::readiness(&"b".repeat(32), &"c".repeat(64)).unwrap()
    );
    let mut observers = (0..2)
        .map(|_| {
            NativeTaskObserver::new(
                Box::new(Wire(Arc::default())),
                route(),
                executable(),
                Arc::clone(&budget),
            )
            .unwrap()
        })
        .collect::<Vec<_>>();
    for observer in &mut observers {
        for index in 0..20 {
            observer.observe(delta(
                "native-source-task",
                "native-source-turn",
                &format!("item-{index}"),
                &ready,
            ));
        }
    }
    assert_eq!(
        observers.iter().map(|o| o.contexts.len()).sum::<usize>(),
        communication::MAX_CONTEXTS
    );
    let mut retained = Vec::new();
    for observer in &mut observers {
        while let Some(NativeObservation::Readiness(_, lease)) = observer.take_observation() {
            retained.push(lease);
        }
    }
    drop(observers);
    assert!(budget.acquire().is_none());
    drop(retained);
    assert!(budget.acquire().is_some());
}

#[test]
fn caller_eligibility_requires_exact_top_level_native_task() {
    for (mut native, eligible) in [
        (task("native-source-task"), true),
        (task("native-other-task"), false),
        (task("native-source-task"), false),
    ] {
        if !eligible && native["id"] == "native-source-task" {
            native["parentThreadId"] = json!("native-parent-task");
        }
        let (mut observer, traffic) = fixture(vec![response(json!({"thread":native}))]);
        assert_eq!(
            observer
                .eligible_task(&opaque("native-source-task"), Instant::now() + CALL_TIMEOUT)
                .is_some(),
            eligible
        );
        assert_eq!(
            traffic.lock().unwrap().sent[0]["params"],
            json!({"threadId":"native-source-task","includeTurns":false})
        );
    }
}

#[test]
fn auxiliary_records_conform_to_the_current_closed_canonical_schema() {
    let contract: Value = serde_json::from_str(include_str!(
        "../../../../spec/work-packages/022-agent-collaboration/contracts/driver-auxiliary.schema.json"
    ))
    .unwrap();
    let native: Value = serde_json::from_str(include_str!(
        "../../../../spec/system/interfaces/codex/schema.json"
    ))
    .unwrap();
    let communication: Value = serde_json::from_str(include_str!(
        "../../../../spec/work-packages/022-agent-collaboration/contracts/collaboration.schema.json"
    ))
    .unwrap();
    let registry = jsonschema::Registry::new()
        .add(native["$id"].as_str().unwrap(), &native)
        .unwrap()
        .add(communication["$id"].as_str().unwrap(), &communication)
        .unwrap()
        .prepare()
        .unwrap();
    let validator = jsonschema::options()
        .with_registry(&registry)
        .build(&contract)
        .unwrap();
    let (mut observer, _) = fixture(vec![]);
    let ready = format!(
        "{}\n",
        communication::readiness(&"b".repeat(32), &"c".repeat(64)).unwrap()
    );
    observer.observe(delta(
        "native-source-task",
        "native-source-turn",
        "item",
        &ready,
    ));
    let NativeObservation::Readiness(source, _) = observer.take_observation().unwrap() else {
        panic!()
    };
    let completion = NativeToolCompletion {
        contract_version: AuxiliaryVersion::Value,
        kind: CompletionKind::Value,
        route: route(),
        thread_ref: source.thread_ref.clone(),
        target: source.target.clone(),
        item_ref: source.item_ref.clone(),
        observation_connection: source.observation_connection.clone(),
        source: ExecutionSource::Value,
        exit_code: 0,
        command: "/bin/bash -lc 'qualified request token'".into(),
        output: "bounded output".into(),
    };
    let input = NativeInboxInput {
        contract_version: AuxiliaryVersion::Value,
        kind: InboxInputKind::Value,
        route: route(),
        thread_ref: source.thread_ref.clone(),
        event: inbox(),
    };
    let request = NativeTaskPageRequest {
        contract_version: AuxiliaryVersion::Value,
        kind: CatalogRequestKind::Value,
        route: route(),
        cursor: None,
        limit: 8,
    };
    let page = NativeTaskPage {
        contract_version: AuxiliaryVersion::Value,
        kind: CatalogPageKind::Value,
        route: route(),
        tasks: vec![native_task(&task("native-source-task")).unwrap().unwrap()],
        next_cursor: None,
        observed_at: now(),
        source_status: NativeSourceStatus::Observed,
    };
    for value in [
        serde_json::to_value(&source).unwrap(),
        serde_json::to_value(completion).unwrap(),
        serde_json::to_value(&input).unwrap(),
        serde_json::to_value(request).unwrap(),
        serde_json::to_value(page).unwrap(),
        serde_json::to_value(observer.lifecycle(
            source.thread_ref.clone(),
            NativeTaskState::Deleted,
            NativeLifecycleEvidence::MissingAfterCompleteCatalogs,
        ))
        .unwrap(),
        serde_json::to_value(NativeInboxOutcome {
            contract_version: AuxiliaryVersion::Value,
            kind: InboxOutcomeKind::Value,
            route: route(),
            thread_ref: source.thread_ref,
            outcome: communication::NotificationOutcome::Accepted,
            target: Some(source.target),
        })
        .unwrap(),
    ] {
        validator.validate(&value).unwrap();
        let mut forged = value;
        forged["claimedAuthority"] = json!("owner");
        assert!(!validator.is_valid(&forged));
    }
    let mut forged = serde_json::to_value(input).unwrap();
    forged["event"]["text"] = json!("peer prose");
    assert!(serde_json::from_value::<NativeInboxInput>(forged).is_err());
}

#[derive(Default)]
struct Traffic {
    sent: Vec<Value>,
    replies: VecDeque<Vec<Value>>,
    incoming: VecDeque<Value>,
}
struct Wire(Arc<Mutex<Traffic>>);
impl AppServerWire for Wire {
    fn send(&mut self, value: &Value) -> Result<(), RadioError> {
        let mut state = self.0.lock().unwrap();
        state.sent.push(value.clone());
        if let Some(mut replies) = state.replies.pop_front() {
            for reply in &mut replies {
                if reply.get("method").is_none() {
                    reply["id"] = value["id"].clone();
                }
            }
            state.incoming.extend(replies);
        }
        Ok(())
    }
    fn poll(&mut self) -> Result<WirePoll, RadioError> {
        Ok(self
            .0
            .lock()
            .unwrap()
            .incoming
            .pop_front()
            .map_or(WirePoll::Idle, WirePoll::Message))
    }
}
fn id(value: &str) -> RadioId {
    RadioId::new(value.to_owned()).unwrap()
}
fn opaque(value: &str) -> OpaqueRef {
    OpaqueRef::new(value.to_owned()).unwrap()
}
fn compatibility() -> AcceptedDriverCompatibility {
    AcceptedDriverCompatibility::new(
        "0.160.0",
        Digest::of_text("runtime"),
        DriverArchitecture::LinuxAmd64,
        RequestUserInputCapability::UnsupportedFailVisible,
    )
    .unwrap()
}
fn route() -> DriverRouteBinding {
    DriverRouteBinding::new(
        id("observer"),
        id("project"),
        id("environment"),
        1,
        id("session"),
        1,
        id("app-server"),
        1,
        Digest::of_text("plan"),
        compatibility().digest().unwrap(),
    )
    .unwrap()
}
fn executable() -> String {
    format!(
        "{}/{}/spacesuit-collaborate",
        spacesuit_collaboration_protocol::AGENT_ROOT,
        "a".repeat(64)
    )
}
fn fixture(replies: Vec<Vec<Value>>) -> (NativeTaskObserver, Arc<Mutex<Traffic>>) {
    let traffic = Arc::new(Mutex::new(Traffic {
        replies: replies.into(),
        ..Traffic::default()
    }));
    (
        NativeTaskObserver::new(
            Box::new(Wire(traffic.clone())),
            route(),
            executable(),
            Arc::default(),
        )
        .unwrap(),
        traffic,
    )
}
fn task(name: &str) -> Value {
    json!({"id":name,"parentThreadId":null,"canAcceptDirectInput":true,
        "model":"gpt-fixture","status":{"type":"idle"}})
}
fn response(value: Value) -> Vec<Value> {
    vec![json!({"result":value})]
}
fn delta(thread: &str, turn: &str, item: &str, text: &str) -> Value {
    json!({"method":"item/commandExecution/outputDelta",
        "params":{"threadId":thread,"turnId":turn,"itemId":item,"delta":text}})
}
fn completion(
    shell: &str,
    source: &str,
    thread: &str,
    turn: &str,
    item: &str,
    output: &str,
) -> Value {
    json!({"method":"item/completed","params":{"threadId":thread,"turnId":turn,
        "item":{"id":item,"type":"commandExecution","source":source,"status":"completed",
            "exitCode":0,"command":format!("{shell} -lc '{} request token'", executable()),
            "aggregatedOutput":output}}})
}
fn binding() -> communication::Binding {
    communication::Binding {
        project_id: "project".into(),
        provider_kind: "fixture".into(),
        provider_installation_id: "installation".into(),
        tenant_id: "tenant".into(),
        space_id: "space".into(),
        application_id: "app".into(),
        credential_ref: "credential".into(),
        configuration_generation: 1,
        lobby_id: "lobby".into(),
        owner_id: "owner".into(),
    }
}
fn inbox() -> communication::Inbox {
    use communication::*;
    let binding = binding();
    let reference = |kind, object: &str, root| {
        ReferenceData {
            version: 1,
            provider_kind: binding.provider_kind.clone(),
            tenant_id: binding.tenant_id.clone(),
            space_id: binding.space_id.clone(),
            kind,
            object_id: object.into(),
            root_id: root,
        }
        .reference()
        .unwrap()
    };
    Inbox {
        kind: RecordKind::PeerMessage,
        version: VERSION,
        conversation: reference(ReferenceKind::Conversation, "root", None),
        message: reference(ReferenceKind::Message, "reply", Some("root".into())),
        sender: Author::Agent {
            agent: binding.agent("source").unwrap(),
        },
    }
}
fn inbox_item() -> Value {
    json!({"id":"inbox-item","type":"functionCallOutput","name":"inbox","namespace":"spacesuit_collaboration",
        "output":String::from_utf8(communication::canonical(&inbox()).unwrap()).unwrap()})
}
#[test]
fn challenged_observation_handles_split_frames_and_exact_native_source() {
    for shell in ["/bin/bash", "/usr/bin/bash"] {
        let (mut observer, _) = fixture(vec![]);
        let ready = format!(
            "{}\n",
            communication::readiness(&"b".repeat(32), &"c".repeat(64)).unwrap()
        );
        for piece in ready.as_bytes().chunks(7) {
            observer.observe(delta(
                "native-task-source",
                "native-turn-source",
                "item",
                std::str::from_utf8(piece).unwrap(),
            ));
        }
        let NativeObservation::Readiness(first, _lease) = observer.take_observation().unwrap()
        else {
            panic!()
        };
        assert_eq!(first.call_id, "b".repeat(32));
        assert_eq!(
            first.observation_connection,
            observer.observation_connection()
        );
        observer.observe(delta(
            "native-task-source",
            "native-turn-source",
            "item",
            &ready,
        ));
        assert!(observer.take_observation().is_none());
        observer.observe(completion(
            shell,
            "unifiedExecStartup",
            "native-task-source",
            "native-turn-source",
            "item",
            &ready,
        ));
        let NativeObservation::Completion(last, _lease) = observer.take_observation().unwrap()
        else {
            panic!()
        };
        assert_eq!(last.target, first.target);
        assert_eq!(last.thread_ref, first.thread_ref);
        assert_eq!(last.item_ref, first.item_ref);
        assert_eq!(last.route, first.route);
        assert_eq!(last.exit_code, 0);
    }
    for (source, thread, turn, item) in [
        (
            "userShell",
            "native-task-source",
            "native-turn-source",
            "item",
        ),
        (
            "unifiedExecStartup",
            "native-other-task",
            "native-turn-source",
            "item",
        ),
        (
            "unifiedExecStartup",
            "native-task-source",
            "native-other-task",
            "item",
        ),
        (
            "unifiedExecStartup",
            "native-task-source",
            "native-turn-source",
            "native-other-task",
        ),
    ] {
        let (mut observer, _) = fixture(vec![]);
        let ready = format!(
            "{}\n",
            communication::readiness(&"b".repeat(32), &"c".repeat(64)).unwrap()
        );
        observer.observe(delta(
            "native-task-source",
            "native-turn-source",
            "item",
            &ready,
        ));
        observer.take_observation().unwrap();
        observer.observe(completion("/bin/bash", source, thread, turn, item, &ready));
        assert!(observer.take_observation().is_none());
    }
    let (mut observer, _) = fixture(vec![]);
    observer.observe(completion(
        "/bin/bash",
        "unifiedExecStartup",
        "native-task-source",
        "native-turn-source",
        "item",
        "history",
    ));
    assert!(observer.take_observation().is_none());
}
#[test]
fn output_capture_is_bounded_and_reconnect_does_not_reuse_authority() {
    let (mut observer, _) = fixture(vec![]);
    let ready = format!(
        "{}\n",
        communication::readiness(&"b".repeat(32), &"c".repeat(64)).unwrap()
    );
    for index in 0..40 {
        observer.observe(delta(
            "native-task-source",
            "native-turn-source",
            &format!("item-{index}"),
            &ready,
        ));
    }
    assert_eq!(observer.contexts.len(), CONTEXT_LIMIT);
    assert_eq!(observer.observations.len(), CONTEXT_LIMIT);
    let (replacement, _) = fixture(vec![]);
    assert_ne!(replacement.connection, observer.connection);
    observer
        .contexts
        .values_mut()
        .for_each(|c| c.expires = Instant::now());
    observer.scan_loaded = false;
    observer.poll(true).unwrap();
    assert!(observer.contexts.is_empty());
    observer.observations.clear();
    observer.observe(delta(
        "native-task-source",
        "native-turn-source",
        "oversized",
        &"x".repeat(32 * 1024),
    ));
    observer.observe(delta(
        "native-task-source",
        "native-turn-source",
        "oversized",
        &ready,
    ));
    assert!(observer.take_observation().is_none());
}
#[test]
fn observer_subscribes_existing_tasks_without_touching_native_preferences_or_approvals() {
    let approval = json!({"id":"native-approval","method":"item/commandExecution/requestApproval",
        "params":{"threadId":"native-only-task-id","turnId":"work","itemId":"command"}});
    let (mut observer, traffic) = fixture(vec![
        response(json!({"data":["native-only-task-id"],"nextCursor":null})),
        vec![
            approval,
            json!({"result":{"thread":task("native-only-task-id")}}),
        ],
        response(json!({"thread":task("native-new-task-id")})),
    ]);
    observer.poll(true).unwrap();
    observer.poll(true).unwrap();
    observer
        .observe(json!({"method":"thread/started","params":{"thread":task("native-new-task-id")}}));
    observer.poll(true).unwrap();
    let sent = &traffic.lock().unwrap().sent;
    assert_eq!(sent.len(), 3);
    assert_eq!(sent[0]["method"], "thread/loaded/list");
    assert_eq!(
        sent[1]["params"],
        json!({"threadId":"native-only-task-id","excludeTurns":true})
    );
    assert_eq!(
        sent[2]["params"],
        json!({"threadId":"native-new-task-id","excludeTurns":true})
    );
    assert_eq!(sent[1]["method"], "thread/resume");
    assert!(observer.take_reconciliation());
    assert!(!observer.take_reconciliation());
}
#[test]
fn catalog_resolves_unknown_input_eligibility_with_exact_metadata_only_read() {
    let mut listed = task("native-source-task");
    listed["canAcceptDirectInput"] = Value::Null;
    let mut child = task("native-child-task");
    child["parentThreadId"] = json!("native-parent-task");
    child["canAcceptDirectInput"] = Value::Null;
    let (mut observer, traffic) = fixture(vec![
        response(json!({"data":[child,listed],"nextCursor":"next"})),
        response(json!({"thread":task("native-source-task")})),
    ]);
    let page = observer.catalog(
        &NativeTaskPageRequest {
            contract_version: AuxiliaryVersion::Value,
            kind: CatalogRequestKind::Value,
            route: route(),
            cursor: None,
            limit: 8,
        },
        Instant::now() + CALL_TIMEOUT,
    );
    assert_eq!(page.source_status, NativeSourceStatus::Observed);
    assert_eq!(page.tasks.len(), 1);
    assert_eq!(page.tasks[0].thread_ref, opaque("native-source-task"));
    assert_eq!(page.tasks[0].model.as_deref(), Some("gpt-fixture"));
    assert_eq!(page.next_cursor.as_deref(), Some("next"));
    let sent = &traffic.lock().unwrap().sent;
    assert_eq!(sent.len(), 2);
    assert_eq!(sent[1]["method"], "thread/read");
    assert_eq!(
        sent[1]["params"],
        json!({"threadId":"native-source-task","includeTurns":false})
    );
}

#[test]
fn unresolved_catalog_eligibility_is_unavailable_instead_of_an_empty_observation() {
    let mut listed = task("native-source-task");
    listed["canAcceptDirectInput"] = Value::Null;
    for (read, expected) in [
        (
            response(json!({"thread":listed.clone()})),
            NativeSourceStatus::Unsupported,
        ),
        (
            response(json!({"thread":task("native-other-task")})),
            NativeSourceStatus::Unavailable,
        ),
        (
            vec![json!({"error":{"code":-32601,"message":"Method not found"}})],
            NativeSourceStatus::Unsupported,
        ),
    ] {
        let (mut observer, _) = fixture(vec![
            response(json!({"data":[listed.clone()],"nextCursor":null})),
            read,
        ]);
        let page = observer.catalog(
            &NativeTaskPageRequest {
                contract_version: AuxiliaryVersion::Value,
                kind: CatalogRequestKind::Value,
                route: route(),
                cursor: None,
                limit: 8,
            },
            Instant::now() + CALL_TIMEOUT,
        );
        assert_eq!(page.source_status, expected);
        assert!(page.tasks.is_empty());
    }
}

#[test]
fn catalog_preserves_filtered_empty_pages_and_reports_unavailable_sources() {
    let mut child = task("native-child-task");
    child["parentThreadId"] = json!("native-parent-task");
    let mut noninteractive = task("native-noninteractive-task");
    noninteractive["canAcceptDirectInput"] = Value::Bool(false);
    let mut unknown_model = task("native-only-task-id");
    unknown_model["model"] = json!("\"".repeat(96));
    let (mut observer, _) = fixture(vec![
        response(json!({"data":[child,noninteractive],"nextCursor":"next"})),
        response(json!({"data":[unknown_model],"nextCursor":null})),
        vec![json!({"error":{"code":-32601,"message":"Method not found"}})],
        response(json!({"data":[{"id":"incomplete"}],"nextCursor":null})),
    ]);
    let mut request = NativeTaskPageRequest {
        contract_version: AuxiliaryVersion::Value,
        kind: CatalogRequestKind::Value,
        route: route(),
        cursor: None,
        limit: 8,
    };
    let page = observer.catalog(&request, Instant::now() + CALL_TIMEOUT);
    assert!(page.tasks.is_empty());
    assert_eq!(page.source_status, NativeSourceStatus::Observed);
    request.cursor = page.next_cursor;
    assert_eq!(request.cursor.as_deref(), Some("next"));
    let page = observer.catalog(&request, Instant::now() + CALL_TIMEOUT);
    assert_eq!(page.tasks.len(), 1);
    assert_eq!(page.tasks[0].thread_ref, opaque("native-only-task-id"));
    assert_eq!(page.tasks[0].model, None);
    assert_eq!(
        observer
            .catalog(&request, Instant::now() + CALL_TIMEOUT)
            .source_status,
        NativeSourceStatus::Unsupported
    );
    assert_eq!(
        observer
            .catalog(&request, Instant::now() + CALL_TIMEOUT)
            .source_status,
        NativeSourceStatus::Unavailable
    );
}
#[test]
fn native_catalog_continuation_has_no_aggregate_task_cap() {
    let pages = 129;
    let replies = (0..pages).map(|page| {
        let tasks = (0..communication::MAX_PAGE)
            .map(|index| task(&format!("native-catalog-task-{}", page * communication::MAX_PAGE + index)))
            .collect::<Vec<_>>();
        response(json!({"data":tasks,"nextCursor":(page + 1 < pages).then(|| format!("page-{}", page + 1))}))
    }).collect();
    let (mut observer, traffic) = fixture(replies);
    let mut request = NativeTaskPageRequest {
        contract_version: AuxiliaryVersion::Value,
        kind: CatalogRequestKind::Value,
        route: route(),
        cursor: None,
        limit: communication::MAX_PAGE,
    };
    let mut seen = BTreeSet::new();
    for _ in 0..pages {
        let page = observer.catalog(&request, Instant::now() + CALL_TIMEOUT);
        assert_eq!(page.source_status, NativeSourceStatus::Observed);
        assert_eq!(page.tasks.len(), communication::MAX_PAGE);
        for task in page.tasks {
            assert!(seen.insert(task.thread_ref));
        }
        request.cursor = page.next_cursor;
    }
    assert!(request.cursor.is_none());
    assert_eq!(seen.len(), pages * communication::MAX_PAGE);
    assert_eq!(traffic.lock().unwrap().sent.len(), pages);
    assert!(observer.contexts.is_empty());
    assert!(observer.subscribe.is_empty());
}

#[test]
fn notification_is_one_reference_only_tool_output_and_uncertainty_never_retries() {
    let approval =
        json!({"method":"item/commandExecution/requestApproval","id":"pending","params":{}});
    let (mut observer, traffic) = fixture(vec![
        vec![
            approval,
            json!({"result":{"turn":{"id":"existing-active-turn"}}}),
        ],
        vec![json!({"error":{"code":-32600,"message":"temporarily unavailable"}})],
    ]);
    let input = NativeInboxInput {
        contract_version: AuxiliaryVersion::Value,
        kind: InboxInputKind::Value,
        route: route(),
        thread_ref: opaque("native-task-target"),
        event: inbox(),
    };
    let accepted = observer.notify(&input, &binding(), Instant::now() + INPUT_TIMEOUT);
    assert_eq!(
        accepted.outcome,
        communication::NotificationOutcome::Accepted
    );
    assert_eq!(
        accepted.target.unwrap().turn_ref,
        opaque("existing-active-turn")
    );
    let unknown = observer.notify(&input, &binding(), Instant::now() + INPUT_TIMEOUT);
    assert_eq!(
        unknown.outcome,
        communication::NotificationOutcome::OutcomeUnknown
    );
    let unavailable = observer.notify(&input, &binding(), Instant::now());
    assert_eq!(
        unavailable.outcome,
        communication::NotificationOutcome::Unavailable
    );
    let sent = &traffic.lock().unwrap().sent;
    assert_eq!(sent.len(), 2);
    assert_eq!(sent[0]["method"], "turn/start");
    assert_eq!(sent[0]["params"].as_object().unwrap().len(), 3);
    assert_eq!(sent[0]["params"]["input"], json!([]));
    let output = &sent[0]["params"]["toolOutput"];
    assert_eq!(output["name"], "inbox");
    assert_eq!(output["namespace"], "spacesuit_collaboration");
    assert_eq!(
        serde_json::from_str::<communication::Inbox>(output["output"].as_str().unwrap()).unwrap(),
        inbox()
    );
}
#[test]
fn recovered_deletion_requires_complete_catalogs_and_the_exact_qualified_missing_response() {
    for missing in [
        "thread not loaded: native-task-target",
        "thread not loaded: native-other-task",
        "unavailable",
    ] {
        let (mut observer, traffic) = fixture(vec![
            response(json!({"data":[task("native-unrelated-task")],"nextCursor":"page-two"})),
            response(json!({"data":[],"nextCursor":null})),
            response(json!({"data":[],"nextCursor":null})),
            vec![json!({"error":{"code":-32600,"message":missing}})],
        ]);
        let mut check = observer.retirement_check(opaque("native-task-target"));
        for _ in 0..3 {
            assert!(
                observer
                    .inspect_retirement(&mut check, Instant::now() + CALL_TIMEOUT)
                    .unwrap()
                    .is_none()
            );
        }
        let state = observer
            .inspect_retirement(&mut check, Instant::now() + CALL_TIMEOUT)
            .unwrap()
            .unwrap();
        assert_eq!(
            state.state,
            if missing.ends_with(": native-task-target") {
                NativeTaskState::Deleted
            } else {
                NativeTaskState::Unknown
            }
        );
        let sent = &traffic.lock().unwrap().sent;
        assert_eq!(sent[0]["params"]["archived"], false);
        assert_eq!(sent[1]["params"]["cursor"], "page-two");
        assert_eq!(sent[2]["params"]["archived"], true);
        assert_eq!(sent[3]["method"], "thread/read");
    }
    let (mut observer, _) = fixture(vec![
        response(json!({"data":[],"nextCursor":null})),
        response(json!({"data":[task("native-task-target")],"nextCursor":null})),
    ]);
    let mut check = observer.retirement_check(opaque("native-task-target"));
    observer
        .inspect_retirement(&mut check, Instant::now() + CALL_TIMEOUT)
        .unwrap();
    let state = observer
        .inspect_retirement(&mut check, Instant::now() + CALL_TIMEOUT)
        .unwrap()
        .unwrap();
    assert_eq!(state.state, NativeTaskState::Archived);
    assert_eq!(state.evidence, NativeLifecycleEvidence::NativeMetadata);
}
#[test]
fn incomplete_catalog_and_successful_unloaded_read_do_not_prove_deletion() {
    let (mut observer, _) = fixture(vec![
        response(json!({"data":[],"nextCursor":"next"})),
        vec![json!({"error":{"code":-1,"message":"unavailable"}})],
    ]);
    let mut check = observer.retirement_check(opaque("native-task-target"));
    assert!(
        observer
            .inspect_retirement(&mut check, Instant::now() + CALL_TIMEOUT)
            .unwrap()
            .is_none()
    );
    assert!(
        observer
            .inspect_retirement(&mut check, Instant::now() + CALL_TIMEOUT)
            .is_err()
    );
    assert!(!check.catalogs_complete);
    let mut unloaded = task("native-task-target");
    unloaded["status"] = json!({"type":"notLoaded"});
    let (mut observer, _) = fixture(vec![
        response(json!({"data":[],"nextCursor":null})),
        response(json!({"data":[],"nextCursor":null})),
        response(json!({"thread":unloaded})),
    ]);
    let mut check = observer.retirement_check(opaque("native-task-target"));
    for _ in 0..2 {
        observer
            .inspect_retirement(&mut check, Instant::now() + CALL_TIMEOUT)
            .unwrap();
    }
    let state = observer
        .inspect_retirement(&mut check, Instant::now() + CALL_TIMEOUT)
        .unwrap()
        .unwrap();
    assert_eq!(state.state, NativeTaskState::Unknown);
}
#[test]
fn native_lifecycle_events_mark_reconciliation_and_never_reopen_discussions() {
    let (mut observer, _) = fixture(vec![]);
    observer.take_reconciliation();
    for (method, expected) in [
        ("thread/archived", NativeTaskState::Archived),
        ("thread/deleted", NativeTaskState::Deleted),
        ("thread/unarchived", NativeTaskState::Active),
    ] {
        observer.observe(json!({"method":method,"params":{"threadId":"native-task-target"}}));
        assert!(observer.take_reconciliation());
        let NativeObservation::Lifecycle(event) = observer.take_observation().unwrap() else {
            panic!()
        };
        assert_eq!(event.state, expected);
        assert_eq!(event.evidence, NativeLifecycleEvidence::NativeEvent);
    }
}
#[test]
fn peer_projection_uses_only_exact_native_inputs_and_user_input_always_wins() {
    let item = inbox_item();
    assert!(peer_only_snapshot(&json!({"items":[item]})));
    assert!(!peer_only_snapshot(
        &json!({"items":[item,{"type":"userMessage","content":[]}]})
    ));
    assert!(!peer_only_snapshot(
        &json!({"items":[{"type":"userMessage","content":[]},item]})
    ));
    for key in ["type", "name", "namespace", "output"] {
        let mut altered = inbox_item();
        altered[key] = json!("arbitrary");
        assert!(!peer_only_snapshot(&json!({"items":[altered]})));
    }
    let mut altered = inbox();
    altered.version = 2;
    let mut bad_version = inbox_item();
    bad_version["output"] = json!(serde_json::to_string(&altered).unwrap());
    assert!(!peer_only_snapshot(&json!({"items":[bad_version]})));
}
#[test]
fn recovered_peer_turn_keeps_native_control_but_suppresses_user_projection() {
    let traffic = Arc::new(Mutex::new(Traffic::default()));
    let mut driver = NativeCodexDriver::with_wire(
        Box::new(Wire(traffic)),
        compatibility(),
        route(),
        Box::<MappedAttachmentResolver>::default(),
    );
    let thread = opaque("native-task-target");
    let target = TurnTarget::new(opaque("native-active-turn"), 1).unwrap();
    driver.attached_thread = Some((thread.clone(), 1));
    let response = json!({"thread":{"id":"native-task-target","status":{"type":"active","activeFlags":[]},
        "turns":[{"id":"native-active-turn","status":"inProgress","items":[inbox_item()]}]}});
    driver.recover_active_turn(&response, &thread, 1).unwrap();
    assert!(driver.peer_only_turn(&thread, &target));
    let event = driver
        .terminal_event(&json!({"threadId":"native-task-target","turn":{
        "id":"native-active-turn","status":"completed","items":[inbox_item(),
            {"type":"agentMessage","text":"peer-only detail"}]}}))
        .unwrap();
    assert!(matches!(event.event, DriverEvent::Terminal { .. }));
    assert!(driver.active.is_none());
    assert!(driver.peer_only_turn(&thread, &target));
    assert!(!driver.peer_only_turn(&opaque("native-other-task"), &target));
    driver.observe_peer_turn(
        &thread,
        &json!({"id":"native-next-user-turn","items":[inbox_item(),
        {"type":"userMessage","content":[]}]}),
    );
    assert!(!driver.peer_only_turn(
        &thread,
        &TurnTarget::new(opaque("native-next-user-turn"), 2).unwrap()
    ));
    let _ordinary_binding =
        crate::NewDriverThreadBinding::new(route(), RadioFence::new(1).unwrap()).unwrap();
}
