//! TC-CON-RADIO-004 / TC-SEC-RADIO-005: independently reject unsafe proposals.
use super::*;

fn fixture() -> (wire::Evaluate, wire::Proposal) {
    let participant = |name: &str| Participant {
        id: name.into(),
        project: "project".into(),
        environment: format!("env-{name}"),
        environment_generation: 1,
        app_server: format!("app-{name}"),
        process_generation: 1,
        thread: format!("thread-{name}"),
        description: String::new(),
        ready: true,
    };
    let source = participant("source");
    let recipient = participant("recipient");
    let room = wire::Room {
        id: "a".repeat(64),
        kind: wire::RoomKind::Direct,
        scope: wire::RoomScope::Consultation,
        members: vec![source.clone(), recipient.clone()],
        generation: 1,
        created_at: 1000,
        touched_at: 1000,
        expires_at: 1500,
        mirror: wire::Publication::Confirmed,
        closed: false,
    };
    let message = wire::Message {
        id: "b".repeat(64),
        request_id: "request".into(),
        room: room.id.clone(),
        room_generation: 1,
        source: wire::Source::Agent {
            participant: source.clone(),
        },
        body_ref: "c".repeat(64),
        body_digest: wire::digest(b"Advice"),
        created_at: 1000,
        expires_at: 1400,
        position: 1,
        mirror: wire::Publication::Confirmed,
        recipients: vec![wire::Recipient {
            participant: recipient.clone(),
            disposition: wire::Delivery::Queued,
            attempts: 0,
            last_attempt_at: 0,
            attempt: None,
        }],
        body_removed: false,
    };
    let project = wire::ProjectState {
        configuration_generation: 1,
        rooms: vec![room],
        messages: vec![message.clone()],
        next_position: 1,
        ..wire::ProjectState::default()
    };
    let state = wire::State {
        revision: 4,
        projects: BTreeMap::from([("project".into(), project)]),
        ..wire::State::default()
    };
    let facts = wire::Facts {
        project: "project".into(),
        configuration: wire::Configuration {
            enabled: true,
            ..wire::Configuration::default()
        },
        configuration_generation: 1,
        participants: vec![source, recipient.clone()],
        mirror_ready: true,
        now: 1100,
    };
    let input = wire::Evaluate {
        correlation: wire::Correlation {
            version: 1,
            release: "d".repeat(64),
            worker_generation: 1,
            request_sequence: 2,
            configuration_generation: 1,
            state_revision: 4,
        },
        state,
        facts,
        event: Event::Drive,
    };
    let attempt = "e".repeat(64);
    let mut proposal = wire::Proposal {
        correlation: input.correlation.clone(),
        state: input.state.clone(),
        deadline: Some(1400),
        failure: None,
        actions: vec![Action::Deliver {
            message: message.id,
            recipient,
            attempt: attempt.clone(),
            body_ref: message.body_ref,
            source: message.source,
        }],
    };
    proposal.state.revision = 5;
    let next = &mut proposal.state.projects.get_mut("project").unwrap().messages[0].recipients[0];
    next.disposition = wire::Delivery::Attempting;
    next.attempts = 1;
    next.last_attempt_at = 1100;
    next.attempt = Some(attempt);
    (input, proposal)
}

#[test]
fn worker_cannot_rewrite_admitted_content_identity_deadline_or_snapshot() {
    let (input, proposal) = fixture();
    validate_proposal(&input, &proposal, &input.facts).unwrap();
    for field in [
        "body",
        "expiry",
        "source",
        "snapshot",
        "position",
        "project",
        "correlation",
    ] {
        let mut forged = proposal.clone();
        let message = &mut forged.state.projects.get_mut("project").unwrap().messages[0];
        match field {
            "body" => message.body_ref = "f".repeat(64),
            "expiry" => message.expires_at += 1,
            "source" => message.source = wire::Source::Owner,
            "snapshot" => message.recipients[0].participant.thread = "another-thread".into(),
            "position" => message.position += 1,
            "project" => {
                forged
                    .state
                    .projects
                    .insert("other".into(), input.state.projects["project"].clone());
            }
            "correlation" => forged.correlation.request_sequence += 1,
            _ => unreachable!(),
        }
        assert!(
            validate_proposal(&input, &forged, &input.facts).is_err(),
            "{field}"
        );
    }
}

#[test]
fn worker_cannot_resend_a_persisted_attempt_or_clear_an_unsettled_hold() {
    let (mut input, proposal) = fixture();
    input.state = proposal.state.clone();
    input.correlation.state_revision = input.state.revision;
    let mut replay = proposal.clone();
    replay.correlation = input.correlation.clone();
    replay.state.revision += 1;
    assert!(validate_proposal(&input, &replay, &input.facts).is_err());

    let (mut input, mut proposal) = fixture();
    let guard = wire::Guard {
        participant: input.facts.participants[1].clone(),
        message: "b".repeat(64),
        attempt: "f".repeat(64),
    };
    input.state.guards.push(guard.clone());
    proposal.actions.clear();
    proposal.state = input.state.clone();
    proposal.state.revision += 1;
    proposal.state.guards.clear();
    assert!(validate_proposal(&input, &proposal, &input.facts).is_err());
    proposal.state.guards.push(guard);
    validate_proposal(&input, &proposal, &input.facts).unwrap();
}

#[test]
fn metadata_rejects_duplicate_destinations_and_escaping_content_references() {
    let (input, _) = fixture();
    let mut duplicate = input.state.clone();
    let recipients = &mut duplicate.projects.get_mut("project").unwrap().messages[0].recipients;
    recipients.push(recipients[0].clone());
    assert!(duplicate.validate_bounds().is_err());
    let mut escaping = input.state;
    escaping.projects.get_mut("project").unwrap().messages[0].body_ref = "../other".into();
    assert!(escaping.validate_bounds().is_err());
}
