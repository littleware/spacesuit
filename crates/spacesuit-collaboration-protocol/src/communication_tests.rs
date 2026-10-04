use super::*;
use serde_json::{Value, json};

fn binding() -> Binding {
    Binding {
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
fn reference(kind: ReferenceKind, object_id: &str) -> ProviderRef {
    let binding = binding();
    ReferenceData {
        version: 1,
        provider_kind: binding.provider_kind,
        tenant_id: binding.tenant_id,
        space_id: binding.space_id,
        kind,
        object_id: object_id.into(),
        root_id: matches!(kind, ReferenceKind::Message | ReferenceKind::Query)
            .then(|| "root".into()),
    }
    .reference()
    .unwrap()
}
fn schema(name: &str, value: &impl Serialize) {
    let mut schema: Value = serde_json::from_str(include_str!(
        "../../../spec/work-packages/022-agent-collaboration/contracts/collaboration.schema.json"
    ))
    .unwrap();
    schema.as_object_mut().unwrap().remove("oneOf");
    schema["$ref"] = json!(format!("#/$defs/{name}"));
    let validator = jsonschema::validator_for(&schema).unwrap();
    validator
        .validate(&serde_json::to_value(value).unwrap())
        .unwrap();
}
fn call(operation: Operation) -> WorkerCall {
    let binding = binding();
    WorkerCall {
        kind: RecordKind::Call,
        version: VERSION,
        call_id: "a".repeat(32),
        release: "b".repeat(64),
        worker_generation: 1,
        caller: Some(binding.agent("task-a").unwrap()),
        caller_locator: Some(TaskLocator {
            environment_id: "environment".into(),
            thread_id: "task-a".into(),
        }),
        request: Some(Request {
            version: VERSION,
            operation,
        }),
        binding,
        catalog: None,
        maintenance: None,
    }
}

#[test]
fn canonical_requests_are_closed_scoped_and_bounded() {
    let binding = binding();
    for operation in [
        Operation::Discover {
            query: None,
            cursor: None,
        },
        Operation::List {
            cursor: None,
            page_size: Some(8),
            state: Some(ListState::All),
        },
        Operation::Read {
            conversation: reference(ReferenceKind::Conversation, "root"),
            cursor: None,
            page_size: None,
        },
        Operation::Post {
            to: vec![binding.agent("task-b").unwrap()],
            text: "question".into(),
        },
        Operation::Reply {
            conversation: reference(ReferenceKind::Conversation, "root"),
            text: "answer".into(),
        },
    ] {
        let request = Request {
            version: VERSION,
            operation,
        };
        request.validate_scope(&binding).unwrap();
        schema("Request", &request);
        assert_eq!(
            Request::decode(&request.encoded().unwrap()).unwrap(),
            request
        );
        let noncanonical = URL_SAFE_NO_PAD.encode(serde_json::to_vec_pretty(&request).unwrap());
        assert!(Request::decode(&noncanonical).is_err());
    }
    let valid = json!({"version":3,"operation":{"op":"list"}});
    for invalid in [
        json!({"version":3,"operation":{"op":"list","cursor":null}}),
        json!({"version":3,"operation":{"op":"list"},"sender":"forged"}),
    ] {
        assert!(serde_json::from_value::<Request>(invalid).is_err());
    }
    let mut request: Request = serde_json::from_value(valid).unwrap();
    request.operation = Operation::Post {
        to: vec![binding.agent("task-b").unwrap(); 2],
        text: "hello".into(),
    };
    assert!(request.validate().is_err());
    request.operation = Operation::Post {
        to: vec![binding.agent("task-b").unwrap()],
        text: "é".repeat(2049),
    };
    assert!(request.validate().is_err());
    let mut other = binding.clone();
    other.space_id = "elsewhere".into();
    request.operation = Operation::Post {
        to: vec![other.agent("task-b").unwrap()],
        text: "hello".into(),
    };
    assert_eq!(request.validate_scope(&binding), Err(Error::Authority));
}

#[test]
fn metadata_hides_native_locator_and_models_fit_the_provider_budget() {
    let binding = binding();
    let metadata = ProviderMetadata::Conversation {
        version: VERSION,
        agent: binding.agent("task-a").unwrap(),
        to: (0..8)
            .map(|n| binding.agent(&format!("task-{n}")).unwrap())
            .collect(),
        state: DiscussionState::Open,
        creator_locator: TaskLocator {
            environment_id: "environment".into(),
            thread_id: "task-a".into(),
        },
    };
    metadata.validate(&binding).unwrap();
    schema("ProviderMetadata", &metadata);
    let public = metadata.public(&binding).unwrap();
    schema("Metadata", &public);
    assert!(
        serde_json::to_value(public)
            .unwrap()
            .get("creator_locator")
            .is_none()
    );
    let response = ProviderMetadata::DiscoveryResponse {
        version: VERSION,
        observed_at: "2026-10-04T00:00:00Z".into(),
        agents: (0..8)
            .map(|n| {
                Agent::observed(
                    binding.agent(&format!("task-{n}")).unwrap(),
                    Some(&"m".repeat(96)),
                )
            })
            .collect(),
        unavailable_sources: 1,
        has_more: true,
        query_id: "12345.6789".into(),
    };
    response.validate(&binding).unwrap();
    assert!(canonical(&response).unwrap().len() <= MAX_METADATA);
    schema("ProviderMetadata", &response);
    assert_eq!(
        Agent::observed(binding.agent("a").unwrap(), Some(&"\"".repeat(96))).model,
        None
    );
}

#[test]
fn challenged_completion_requires_exact_command_output_and_context() {
    let request = Request {
        version: VERSION,
        operation: Operation::List {
            cursor: None,
            page_size: None,
            state: None,
        },
    };
    let challenge = Challenge {
        kind: RecordKind::Challenge,
        version: VERSION,
        call_id: "1".repeat(32),
        request_digest: request.digest().unwrap(),
        challenge: "2".repeat(32),
        expires_at: 120,
    };
    schema("Challenge", &challenge);
    schema("Ticket", &challenge.ticket());
    let executable = format!(
        "{}/{}/spacesuit-collaborate",
        crate::AGENT_ROOT,
        "a".repeat(64)
    );
    let output = format!(
        "{}\n{}\n{}\n",
        readiness(&challenge.call_id, &challenge.request_digest).unwrap(),
        challenge.confirmation().unwrap(),
        String::from_utf8(canonical(&challenge.ticket()).unwrap()).unwrap()
    );
    for bash in ["/bin/bash", "/usr/bin/bash"] {
        let command = format!(
            "{bash} -lc '{executable} request {}'",
            request.encoded().unwrap()
        );
        assert_eq!(
            completed_request(&executable, &command, &output, &challenge).unwrap(),
            request
        );
        let mut changed = challenge.clone();
        changed.challenge = "3".repeat(32);
        assert!(completed_request(&executable, &command, &output, &changed).is_err());
        assert!(
            completed_request(
                &executable,
                &format!("{command}; true"),
                &output,
                &challenge
            )
            .is_err()
        );
        assert!(
            completed_request(
                &executable,
                &command,
                &format!("untrusted\n{output}"),
                &challenge
            )
            .is_err()
        );
    }
}

#[test]
fn worker_records_match_schema_and_fence_results() {
    let binding = binding();
    let call = call(Operation::Post {
        to: vec![binding.agent("task-b").unwrap()],
        text: "question".into(),
    });
    call.validate().unwrap();
    schema("WorkerCall", &call);
    let posted = Posted {
        conversation: reference(ReferenceKind::Conversation, "root"),
        message: reference(ReferenceKind::Message, "root"),
        notifications: Vec::new(),
    };
    let plan = NotificationPlan {
        conversation: posted.conversation.clone(),
        message: posted.message.clone(),
        sender: Author::Agent {
            agent: call.caller.clone().unwrap(),
        },
        targets: vec![binding.agent("task-b").unwrap()],
    };
    let result = call.response(
        WorkerOutcome::Agent(Outcome::Posted(posted)),
        Some(plan.clone()),
    );
    result.validate_for(&call).unwrap();
    schema("WorkerResult", &result);
    let inbox = Inbox::from_plan(&plan);
    inbox.validate(&binding).unwrap();
    schema("Inbox", &inbox);
    let mut changed = result.clone();
    changed.worker_generation += 1;
    assert!(changed.validate_for(&call).is_err());
    let mut value = serde_json::to_value(inbox).unwrap();
    value["text"] = json!("peer prose");
    assert!(serde_json::from_value::<Inbox>(value).is_err());
    for failure in [
        Failure::new(ErrorCode::OutcomeUnknown),
        Failure::new(ErrorCode::Rejected),
        Failure::partial(reference(ReferenceKind::Message, "root")),
    ] {
        failure.validate().unwrap();
        schema("Error", &Outcome::Error(failure));
    }
    let mut maintenance = call.clone();
    maintenance.caller = None;
    maintenance.caller_locator = None;
    maintenance.request = None;
    maintenance.maintenance = Some(Maintenance::InspectRetirement { cursor: None });
    maintenance.validate().unwrap();
    schema("WorkerCall", &maintenance);
}

#[test]
fn crossed_cursor_operation_and_generation_never_authorize_a_read() {
    let binding = binding();
    let cursor = CursorData::ProviderList {
        version: 1,
        space_hash: binding.space_hash(),
        configuration_generation: 1,
        native_cursor: "next".into(),
        state: ListState::Open,
    }
    .encoded()
    .unwrap();
    let mut request = Request {
        version: VERSION,
        operation: Operation::List {
            cursor: Some(cursor.clone()),
            page_size: None,
            state: Some(ListState::All),
        },
    };
    assert!(request.validate_scope(&binding).is_err());
    request.operation = Operation::Read {
        conversation: reference(ReferenceKind::Conversation, "root"),
        cursor: Some(cursor.clone()),
        page_size: None,
    };
    assert!(request.validate_scope(&binding).is_err());
    let mut changed = binding;
    changed.configuration_generation += 1;
    assert!(cursor.resolve(&changed).is_err());
}

#[test]
fn private_frames_reject_truncation_excess_and_unknown_fields() {
    let call = call(Operation::List {
        cursor: None,
        page_size: None,
        state: None,
    });
    let mut bytes = Vec::new();
    write_frame(&mut bytes, &call).unwrap();
    assert_eq!(
        read_frame::<WorkerCall>(&mut bytes.as_slice())
            .unwrap()
            .unwrap(),
        call
    );
    assert!(read_frame::<WorkerCall>(&mut &bytes[..bytes.len() - 1]).is_err());
    assert!(
        read_frame::<WorkerCall>(&mut ((MAX_FRAME + 1) as u32).to_be_bytes().as_slice()).is_err()
    );
    let mut value = serde_json::to_value(call).unwrap();
    value["arbitrary_method"] = json!("anything");
    assert!(serde_json::from_value::<WorkerCall>(value).is_err());
}

#[test]
fn worker_cannot_claim_notifications_or_substitute_a_root_cursor_or_partial_reference() {
    let binding = binding();
    let request = call(Operation::Post {
        to: vec![binding.agent("task-b").unwrap()],
        text: "question".into(),
    });
    let posted = Posted {
        conversation: reference(ReferenceKind::Conversation, "root"),
        message: reference(ReferenceKind::Message, "root"),
        notifications: Vec::new(),
    };
    let plan = NotificationPlan {
        conversation: posted.conversation.clone(),
        message: posted.message.clone(),
        sender: Author::Agent {
            agent: request.caller.clone().unwrap(),
        },
        targets: vec![binding.agent("task-b").unwrap()],
    };
    let result = request.response(WorkerOutcome::Agent(Outcome::Posted(posted)), Some(plan));
    result.validate_for(&request).unwrap();
    let mut missing = result.clone();
    missing.notify = None;
    assert!(missing.validate_for(&request).is_err());
    let mut fake = result.clone();
    let WorkerOutcome::Agent(Outcome::Posted(posted)) = &mut fake.result else {
        unreachable!()
    };
    posted.notifications.push(Notification {
        agent: binding.agent("task-b").unwrap(),
        outcome: NotificationOutcome::Accepted,
    });
    assert!(fake.validate_for(&request).is_err());
    let mut crossed = result.clone();
    let WorkerOutcome::Agent(Outcome::Posted(posted)) = &mut crossed.result else {
        unreachable!()
    };
    posted.conversation = reference(ReferenceKind::Conversation, "other-root");
    crossed.notify.as_mut().unwrap().conversation = posted.conversation.clone();
    assert!(crossed.validate_for(&request).is_err());

    let mut other = reference(ReferenceKind::Message, "root")
        .resolve(&binding)
        .unwrap();
    other.space_id = "another-space".into();
    let uncertain = request.response(
        WorkerOutcome::Agent(Outcome::Error(Failure::partial(other.reference().unwrap()))),
        None,
    );
    assert!(uncertain.validate_for(&request).is_err());

    let request = call(Operation::List {
        cursor: None,
        page_size: Some(1),
        state: Some(ListState::Closed),
    });
    let wrong_cursor = CursorData::ProviderList {
        version: 1,
        space_hash: binding.space_hash(),
        configuration_generation: 1,
        native_cursor: "next".into(),
        state: ListState::Open,
    }
    .encoded()
    .unwrap();
    let result = request.response(
        WorkerOutcome::Agent(Outcome::Conversations {
            entries: vec![],
            next_cursor: Some(wrong_cursor),
        }),
        None,
    );
    assert!(result.validate_for(&request).is_err());
}

#[test]
fn history_pages_keep_exact_root_and_reject_crossed_message_parents() {
    let binding = binding();
    let root = Message {
        message: reference(ReferenceKind::Message, "root"),
        author: Author::Agent {
            agent: binding.agent("task-a").unwrap(),
        },
        text: Some("question".into()),
        content_state: ContentState::Complete,
        metadata: None,
    };
    let request = call(Operation::Read {
        conversation: reference(ReferenceKind::Conversation, "root"),
        cursor: None,
        page_size: Some(1),
    });
    let outcome = Outcome::Messages {
        conversation: reference(ReferenceKind::Conversation, "root"),
        root: root.clone(),
        messages: vec![],
        next_cursor: None,
    };
    let result = request.response(WorkerOutcome::Agent(outcome), None);
    result.validate_for(&request).unwrap();
    let mut crossed = result.clone();
    let WorkerOutcome::Agent(Outcome::Messages { root: actual, .. }) = &mut crossed.result else {
        unreachable!()
    };
    actual.message = reference(ReferenceKind::Message, "different-root");
    assert!(crossed.validate_for(&request).is_err());
    let mut crossed = result;
    let WorkerOutcome::Agent(Outcome::Messages { messages, .. }) = &mut crossed.result else {
        unreachable!()
    };
    let mut reply = root;
    let mut data = reply.message.resolve(&binding).unwrap();
    data.object_id = "reply".into();
    data.root_id = Some("different-parent".into());
    reply.message = data.reference().unwrap();
    messages.push(reply);
    assert!(crossed.validate_for(&request).is_err());
}
