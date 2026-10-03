//! Implements TC-CON-RADIO-004 and TC-SEC-RADIO-005 with deterministic fault boundaries.
use super::*;

struct Harness {
    state: State,
    facts: Facts,
    sequence: u64,
}
impl Harness {
    fn new() -> Self {
        Self {
            state: State::default(),
            facts: Facts {
                project: "project".into(),
                configuration: Configuration {
                    enabled: true,
                    ..Configuration::default()
                },
                configuration_generation: 1,
                participants: ["a", "b", "c"]
                    .into_iter()
                    .map(|id| Participant {
                        id: id.into(),
                        project: "project".into(),
                        environment: format!("env-{id}"),
                        thread: format!("thread-{id}"),
                        description: String::new(),
                        ready: true,
                    })
                    .collect(),
                mirror_ready: true,
                now: 1000,
            },
            sequence: 0,
        }
    }
    fn input(&mut self, event: Event) -> Evaluate {
        self.sequence += 1;
        Evaluate {
            correlation: Correlation {
                version: WORKER_VERSION,
                release: "0".repeat(64),
                worker_generation: 1,
                request_sequence: self.sequence,
                configuration_generation: self.facts.configuration_generation,
                state_revision: self.state.revision,
            },
            state: self.state.clone(),
            facts: self.facts.clone(),
            event,
        }
    }
    fn event(&mut self, event: Event) -> Vec<Action> {
        let input = self.input(event);
        let proposal = evaluate(input).unwrap();
        self.state = proposal.state;
        proposal.actions
    }
    fn request(&mut self, from: &str, id: &str, attempt: u128, operation: Operation) -> Outcome {
        let mut actions = self.event(Event::Request {
            source: from.into(),
            frame: CommandFrame {
                version: VERSION,
                attempt: format!("{attempt:032x}"),
                request: Request {
                    version: VERSION,
                    request_id: id.into(),
                    expires_at: 1500,
                    configuration_generation: self.facts.configuration_generation,
                    operation,
                },
            },
            body_ref: Some(digest(format!("body-{id}").as_bytes())),
        });
        while let [Action::RemoveBody { message, .. }] = actions.as_slice() {
            actions = self.event(Event::BodyRemoved {
                message: message.clone(),
            });
        }
        let [Action::StageReceipt { receipt, .. }] = actions.as_slice() else {
            panic!("expected one admission receipt, got {actions:?}")
        };
        let outcome = receipt.outcome.clone();
        let next = self.event(Event::ReceiptResult {
            attempt: receipt.attempt.clone(),
        });
        self.finish_non_delivery(next);
        outcome
    }
    fn finish_non_delivery(&mut self, mut actions: Vec<Action>) {
        loop {
            match actions.as_slice() {
                [Action::CreateMirror { room }] => {
                    actions = self.event(Event::MirrorResult {
                        room: room.clone(),
                        message: None,
                        result: Publication::Confirmed,
                    })
                }
                [Action::Publish { room, message, .. }] => {
                    actions = self.event(Event::MirrorResult {
                        room: room.clone(),
                        message: Some(message.clone()),
                        result: Publication::Confirmed,
                    })
                }
                [Action::RemoveBody { message, .. }] => {
                    actions = self.event(Event::BodyRemoved {
                        message: message.clone(),
                    })
                }
                _ => return,
            }
        }
    }
    fn open(&mut self, kind: RoomKind) -> String {
        let members = match kind {
            RoomKind::Direct => vec!["a".into(), "b".into()],
            RoomKind::Group => vec!["a".into(), "b".into(), "c".into()],
        };
        let Outcome::Room { room, .. } = self.request(
            "a",
            "open",
            1,
            Operation::Open {
                room_kind: kind,
                scope: RoomScope::Consultation,
                members,
            },
        ) else {
            panic!()
        };
        room
    }
    fn send(&mut self, id: &str, attempt: u128, room: &str) -> String {
        let Outcome::Admitted { message } = self.request(
            "a",
            id,
            attempt,
            Operation::Send {
                room: room.into(),
                generation: 1,
                text: "Check the boundary condition.".into(),
            },
        ) else {
            panic!()
        };
        message
    }
    fn project(&self) -> &ProjectState {
        &self.state.projects["project"]
    }
    fn input_result(&mut self, message: &str, recipient: &str, result: Delivery) -> Vec<Action> {
        let r = self
            .project()
            .messages
            .iter()
            .find(|m| m.id == message)
            .unwrap()
            .recipients
            .iter()
            .find(|r| r.participant.id == recipient)
            .unwrap();
        self.event(Event::InputResult {
            message: message.into(),
            recipient: recipient.into(),
            attempt: r.attempt.clone().unwrap(),
            result,
        })
    }
}

#[test]
fn mirror_repair_preserves_members_and_uncertainty_without_replaying_old_inputs() {
    let mut h = Harness::new();
    let room = h.open(RoomKind::Group);
    let first = h.send("before-loss", 2, &room);
    h.input_result(&first, "b", Delivery::Unknown);
    let actions = h.input_result(&first, "c", Delivery::Accepted);
    h.finish_non_delivery(actions);
    h.facts.mirror_ready = false;
    let queued = h.send("queued-before-repair", 3, &room);
    let members = h.project().rooms[0].members.clone();
    let guards = h.state.guards.clone();
    let completed = h
        .project()
        .messages
        .iter()
        .find(|m| m.id == first)
        .unwrap()
        .clone();
    assert!(matches!(
        evaluate(h.input(Event::ReattachMirror {
            room: room.clone(),
            generation: 2
        })),
        Err(Error::Stale)
    ));
    h.facts.mirror_ready = true;
    let mut actions = h.event(Event::ReattachMirror {
        room: room.clone(),
        generation: 1,
    });
    while let [Action::RemoveBody { message, .. }] = actions.as_slice() {
        assert_eq!(message, &queued);
        actions = h.event(Event::BodyRemoved {
            message: message.clone(),
        });
    }
    assert!(
        matches!(actions.as_slice(), [Action::CreateMirror { room: selected }] if selected == &room)
    );
    assert_eq!(h.project().rooms[0].members, members);
    assert_eq!(h.project().rooms[0].generation, 1);
    assert_eq!(h.state.guards, guards);
    assert_eq!(
        h.project().messages.iter().find(|m| m.id == first),
        Some(&completed)
    );
    assert!(
        h.project()
            .messages
            .iter()
            .find(|m| m.id == queued)
            .unwrap()
            .recipients
            .iter()
            .all(|r| r.disposition == Delivery::Revoked)
    );
    let actions = h.event(Event::MirrorResult {
        room: room.clone(),
        message: None,
        result: Publication::Confirmed,
    });
    assert!(actions.is_empty());
    h.finish_non_delivery(actions);
    h.send("after-repair", 4, &room);
    let latest = h.project().messages.last().unwrap();
    assert_eq!(latest.recipients[0].disposition, Delivery::Queued);
    assert_eq!(latest.recipients[1].disposition, Delivery::Attempting);
    assert_eq!(h.state.guards, guards);
}

#[test]
fn direct_and_group_input_have_exact_recipients_and_mirror_precedes_attempt() {
    for kind in [RoomKind::Direct, RoomKind::Group] {
        let mut h = Harness::new();
        let room = h.open(kind);
        let message = h.send("message", 2, &room);
        let m = h
            .project()
            .messages
            .iter()
            .find(|m| m.id == message)
            .unwrap();
        assert_eq!(m.mirror, Publication::Confirmed);
        assert_eq!(
            m.recipients
                .iter()
                .map(|r| r.participant.id.as_str())
                .collect::<Vec<_>>(),
            if kind == RoomKind::Direct {
                vec!["b"]
            } else {
                vec!["b", "c"]
            }
        );
        assert_eq!(m.recipients[0].disposition, Delivery::Attempting);
        let actions = h.input_result(&message, "b", Delivery::Accepted);
        if kind == RoomKind::Group {
            assert!(
                matches!(actions.as_slice(), [Action::Deliver { recipient, .. }] if recipient.id == "c")
            );
        } else {
            assert!(matches!(actions.as_slice(), [Action::RemoveBody { .. }]));
        }
    }
}

#[test]
fn duplicate_logical_request_returns_original_admission_and_changed_reuse_conflicts() {
    let mut h = Harness::new();
    let room = h.open(RoomKind::Direct);
    let first = h.send("message", 2, &room);
    let second = h.send("message", 3, &room);
    assert_eq!(first, second);
    assert_eq!(h.project().messages.len(), 1);
    assert_eq!(h.project().messages[0].recipients[0].attempts, 1);
    let changed = h.request(
        "a",
        "message",
        4,
        Operation::Send {
            room,
            generation: 1,
            text: "Different advice".into(),
        },
    );
    assert_eq!(
        changed,
        Outcome::Rejected {
            error: Error::Conflict
        }
    );
}

#[test]
fn crash_after_attempt_preserves_unknown_hold_through_expiry_and_reenable() {
    let mut h = Harness::new();
    let room = h.open(RoomKind::Direct);
    h.send("message", 2, &room);
    h.event(Event::Recover);
    assert_eq!(h.state.guards.len(), 1);
    let later = h.send("later", 3, &room);
    assert_eq!(
        h.project()
            .messages
            .iter()
            .find(|m| m.id == later)
            .unwrap()
            .recipients[0]
            .disposition,
        Delivery::Queued
    );
    h.facts.now = 1501;
    let actions = h.event(Event::Drive);
    h.finish_non_delivery(actions);
    h.facts.configuration.enabled = false;
    h.facts.configuration_generation += 1;
    h.event(Event::Drive);
    assert_eq!(h.state.guards.len(), 1);
    h.facts.configuration.enabled = true;
    h.facts.configuration_generation += 1;
    h.event(Event::Drive);
    assert_eq!(h.state.guards.len(), 1);
    let recipient = h.facts.participants[1].clone();
    h.facts.participants.retain(|p| p.id != "b");
    h.event(Event::Drive);
    h.facts.participants.push(recipient);
    h.event(Event::Drive);
    assert_eq!(h.state.guards.len(), 1);
}

#[test]
fn membership_changes_revoke_undispatched_snapshot_without_expanding_it() {
    let mut h = Harness::new();
    let room = h.open(RoomKind::Group);
    let message = h.send("message", 2, &room);
    h.request(
        "a",
        "members",
        3,
        Operation::Members {
            room,
            generation: 1,
            members: vec!["a".into(), "b".into()],
        },
    );
    let m = h
        .project()
        .messages
        .iter()
        .find(|m| m.id == message)
        .unwrap();
    assert_eq!(m.recipients[0].disposition, Delivery::Attempting);
    assert_eq!(m.recipients[1].disposition, Delivery::Revoked);
    h.event(Event::Recover);
    assert_eq!(h.state.guards.len(), 1);
}

#[test]
fn missing_mirror_confirmation_never_submits_agent_input() {
    let mut h = Harness::new();
    let open = Operation::Open {
        room_kind: RoomKind::Direct,
        scope: RoomScope::Consultation,
        members: vec!["a".into(), "b".into()],
    };
    let actions = h.event(Event::Request {
        source: "a".into(),
        frame: CommandFrame {
            version: VERSION,
            attempt: format!("{:032x}", 1),
            request: Request {
                version: VERSION,
                request_id: "open".into(),
                expires_at: 1500,
                configuration_generation: 1,
                operation: open,
            },
        },
        body_ref: None,
    });
    let [Action::StageReceipt { receipt, .. }] = actions.as_slice() else {
        panic!()
    };
    let Outcome::Room { room, .. } = receipt.outcome.clone() else {
        panic!()
    };
    h.event(Event::ReceiptResult {
        attempt: receipt.attempt.clone(),
    });
    h.event(Event::Recover);
    h.send("message", 2, &room);
    assert_eq!(h.project().rooms[0].mirror, Publication::Unknown);
    assert_eq!(
        h.project().messages[0].recipients[0].disposition,
        Delivery::Queued
    );
}

#[test]
fn task_reconnect_preserves_rooms_receipts_deduplication_and_ordering() {
    for kind in [RoomKind::Direct, RoomKind::Group] {
        let mut h = Harness::new();
        let room = h.open(kind);
        let message = h.send("message", 2, &room);
        let members = h.project().rooms[0].members.clone();
        for participant in &mut h.facts.participants {
            participant.ready = false;
            participant.description = "Reconnected task agent".into();
        }
        h.event(Event::Drive);
        h.state = serde_json::from_slice(&canonical(&h.state).unwrap()).unwrap();
        h.event(Event::Recover);
        assert_eq!(h.project().rooms[0].members, members);
        assert_eq!(h.state.guards.len(), 1);
        for participant in &mut h.facts.participants {
            participant.ready = true;
        }
        let discovered = h.request("a", "discover", 3, Operation::Discover);
        assert!(
            matches!(discovered, Outcome::Participants { you, participants }
            if you == "a" && participants.iter().map(|p| p.id.as_str()).collect::<Vec<_>>() == ["a", "b", "c"])
        );
        let reused = h.request(
            "a",
            "reuse",
            4,
            Operation::Open {
                room_kind: kind,
                scope: RoomScope::Consultation,
                members: members.iter().map(|p| p.id.clone()).collect(),
            },
        );
        assert_eq!(
            reused,
            Outcome::Room {
                room: room.clone(),
                generation: 1
            }
        );
        assert_eq!(h.send("message", 5, &room), message);
        assert_eq!(h.project().rooms.len(), 1);
        assert_eq!(h.project().messages.len(), 1);
        assert_eq!(h.project().traffic.len(), 1);
        assert_eq!(
            h.project().messages[0].recipients[0].disposition,
            Delivery::Unknown
        );
        assert_eq!(h.project().messages[0].recipients[0].attempts, 1);
        assert_eq!(h.state.guards.len(), 1);
        let changed = h.request(
            "a",
            "message",
            6,
            Operation::Send {
                room,
                generation: 1,
                text: "A different request".into(),
            },
        );
        assert_eq!(
            changed,
            Outcome::Rejected {
                error: Error::Conflict
            }
        );
    }
}

#[test]
fn queued_and_definitely_unsubmitted_input_follow_the_same_tasks_current_agent() {
    let mut h = Harness::new();
    let room = h.open(RoomKind::Direct);
    h.facts.participants[1].ready = false;
    let message = h.send("message", 2, &room);
    assert_eq!(
        h.project().messages[0].recipients[0].disposition,
        Delivery::Queued
    );
    h.facts.participants[1].description = "Current task agent".into();
    h.facts.participants[1].ready = true;
    let actions = h.event(Event::Drive);
    let [
        Action::Deliver {
            recipient,
            attempt: first_attempt,
            ..
        },
    ] = actions.as_slice()
    else {
        panic!("the task's queued input must become deliverable");
    };
    assert!(recipient.same_task(&h.facts.participants[1]));
    h.input_result(&message, "b", Delivery::DefinitelyUnsubmitted);
    h.facts.participants[1].ready = false;
    h.facts.now += 1;
    assert!(h.event(Event::Drive).is_empty());
    h.facts.participants[1].ready = true;
    let retry = h.event(Event::Drive);
    assert!(
        matches!(retry.as_slice(), [Action::Deliver { recipient, attempt, .. }]
        if recipient.same_task(&h.facts.participants[1]) && attempt != first_attempt)
    );
    let settled = h.input_result(&message, "b", Delivery::Accepted);
    h.finish_non_delivery(settled);
    assert!(h.event(Event::Recover).is_empty());
    assert!(h.state.guards.is_empty());
    assert_eq!(h.project().messages[0].recipients[0].attempts, 2);
    assert_eq!(
        h.project().messages[0].recipients[0].disposition,
        Delivery::Accepted
    );
}

#[test]
fn forged_member_crossed_project_and_another_task_have_no_authority() {
    let mut h = Harness::new();
    let rejected = h.request(
        "a",
        "crossed",
        100,
        Operation::Open {
            room_kind: RoomKind::Direct,
            scope: RoomScope::Consultation,
            members: vec!["a".into(), "outside".into()],
        },
    );
    assert_eq!(
        rejected,
        Outcome::Rejected {
            error: Error::Authority
        }
    );
    let room = h.open(RoomKind::Direct);
    let nonmember = h.request(
        "c",
        "message",
        2,
        Operation::Send {
            room: room.clone(),
            generation: 1,
            text: "advice".into(),
        },
    );
    assert_eq!(
        nonmember,
        Outcome::Rejected {
            error: Error::Authority
        }
    );
    h.facts.participants[0].id = "another-task".into();
    h.facts.participants[0].thread = "another-thread".into();
    let another_task = h.request(
        "another-task",
        "send",
        3,
        Operation::Send {
            room,
            generation: 1,
            text: "advice".into(),
        },
    );
    assert_eq!(
        another_task,
        Outcome::Rejected {
            error: Error::Authority
        }
    );
    h.facts.participants[0].project = "elsewhere".into();
    let input = h.input(Event::Drive);
    assert_eq!(evaluate(input), Err(Error::Authority));
}

#[test]
fn owner_input_is_human_attributed_and_reaches_each_member_once() {
    let mut h = Harness::new();
    let room = h.open(RoomKind::Group);
    let event = Event::OwnerMessage {
        room,
        event_id: "owner-event".into(),
        body_ref: digest(b"body-owner"),
        body_digest: digest(b"advice"),
        expires_at: 1500,
    };
    let actions = h.event(event.clone());
    assert!(
        matches!(actions.as_slice(), [Action::Deliver { recipient, source: Source::Owner, .. }] if recipient.id == "a")
    );
    h.event(event);
    assert_eq!(h.project().messages.len(), 1);
    assert_eq!(h.project().messages[0].recipients.len(), 3);
    assert_eq!(h.project().rooms[0].members.len(), 3);
}

#[test]
fn configuration_revocation_fences_queued_input_and_keeps_possible_submissions() {
    let mut h = Harness::new();
    let room = h.open(RoomKind::Group);
    h.send("message", 2, &room);
    h.facts.configuration.enabled = false;
    h.facts.configuration_generation += 1;
    let actions = h.event(Event::Drive);
    assert_eq!(
        h.project().messages[0].recipients[0].disposition,
        Delivery::Unknown
    );
    assert_eq!(
        h.project().messages[0].recipients[1].disposition,
        Delivery::Revoked
    );
    assert!(!actions.iter().any(|a| matches!(a, Action::Deliver { .. })));
    assert_eq!(h.state.guards.len(), 1);
}

#[test]
fn traffic_limit_survives_room_closure_and_new_configuration() {
    let mut h = Harness::new();
    let room = h.open(RoomKind::Direct);
    h.state.projects.get_mut("project").unwrap().traffic = (0..12)
        .map(|_| Traffic {
            source: "a".into(),
            at: h.facts.now,
        })
        .collect();
    let result = h.request(
        "a",
        "limited",
        2,
        Operation::Send {
            room,
            generation: 1,
            text: "advice".into(),
        },
    );
    assert_eq!(
        result,
        Outcome::Rejected {
            error: Error::Limit
        }
    );
    h.facts.configuration_generation += 1;
    h.event(Event::Drive);
    assert_eq!(h.project().traffic.len(), 12);
}

#[test]
fn stale_worker_response_inputs_and_oversize_state_fail_without_transition() {
    let mut h = Harness::new();
    let mut input = h.input(Event::Drive);
    input.correlation.state_revision += 1;
    assert_eq!(evaluate(input), Err(Error::Stale));
    let mut input = h.input(Event::Drive);
    input.facts.configuration.instructions = "x".repeat(MAX_TEXT + 1);
    assert_eq!(evaluate(input), Err(Error::Limit));
    assert_eq!(h.state, State::default());
}

#[test]
fn a_never_enabled_project_creates_no_worker_state() {
    let mut h = Harness::new();
    h.facts.configuration.enabled = false;
    let input = h.input(Event::Drive);
    assert_eq!(evaluate(input), Err(Error::Disabled));
    assert!(h.state.projects.is_empty());
}

#[test]
fn definite_pre_submission_failures_retry_three_times_without_extending_the_deadline() {
    let mut h = Harness::new();
    let room = h.open(RoomKind::Direct);
    let message = h.send("retry", 2, &room);
    for attempt in 1..=MAX_ATTEMPTS {
        assert_eq!(h.project().messages[0].recipients[0].attempts, attempt);
        let actions = h.input_result(&message, "b", Delivery::DefinitelyUnsubmitted);
        assert!(!actions.iter().any(|a| matches!(a, Action::Deliver { .. })));
        if attempt < MAX_ATTEMPTS {
            h.facts.now += 1;
            assert!(matches!(
                h.event(Event::Drive).as_slice(),
                [Action::Deliver { .. }]
            ));
        } else {
            assert!(matches!(actions.as_slice(), [Action::RemoveBody { .. }]));
            assert_eq!(
                h.project().messages[0].recipients[0].disposition,
                Delivery::Expired
            );
        }
        assert_eq!(h.project().messages[0].expires_at, 1500);
    }
}

#[test]
fn exact_late_acceptance_retires_the_hold_after_content_expiry() {
    let mut h = Harness::new();
    let room = h.open(RoomKind::Direct);
    let message = h.send("unknown", 2, &room);
    let attempt = h.project().messages[0].recipients[0]
        .attempt
        .clone()
        .unwrap();
    let actions = h.input_result(&message, "b", Delivery::Unknown);
    h.finish_non_delivery(actions);
    h.facts.now = 1600;
    h.event(Event::Drive);
    assert!(h.project().messages.is_empty());
    assert_eq!(h.state.guards.len(), 1);
    let changed = h.input(Event::InputResult {
        message: message.clone(),
        recipient: "b".into(),
        attempt: "f".repeat(64),
        result: Delivery::Accepted,
    });
    assert!(evaluate(changed).is_err());
    h.event(Event::InputResult {
        message,
        recipient: "b".into(),
        attempt,
        result: Delivery::Accepted,
    });
    assert!(h.state.guards.is_empty());
}

#[test]
fn receipt_failure_has_a_bounded_retry_and_does_not_block_other_room_work() {
    let mut h = Harness::new();
    let event = Event::Request {
        source: "a".into(),
        frame: CommandFrame {
            version: VERSION,
            attempt: "a".repeat(32),
            request: Request {
                version: VERSION,
                request_id: "discover".into(),
                expires_at: 1500,
                configuration_generation: 1,
                operation: Operation::Discover,
            },
        },
        body_ref: None,
    };
    assert!(matches!(
        h.event(event).as_slice(),
        [Action::StageReceipt { .. }]
    ));
    for count in 1..=MAX_ATTEMPTS {
        assert_eq!(h.project().receipts[0].stage_attempts, count);
        assert!(
            h.event(Event::ReceiptUnavailable {
                attempt: "a".repeat(32)
            })
            .is_empty()
        );
        h.facts.now += 5;
        let actions = h.event(Event::Drive);
        if count < MAX_ATTEMPTS {
            assert!(matches!(actions.as_slice(), [Action::StageReceipt { .. }]));
        } else {
            assert!(actions.is_empty());
        }
    }
    let room = h.open(RoomKind::Direct);
    assert!(h.project().rooms.iter().any(|r| r.id == room));
}

#[test]
fn provider_outage_leaves_pending_publication_without_a_retry_loop() {
    let mut h = Harness::new();
    h.facts.mirror_ready = false;
    let room = h.open(RoomKind::Direct);
    for _ in 0..3 {
        assert!(h.event(Event::Drive).is_empty());
    }
    assert_eq!(h.project().rooms[0].mirror, Publication::Pending);
    h.facts.mirror_ready = true;
    assert!(
        matches!(h.event(Event::Drive).as_slice(), [Action::CreateMirror { room: id }] if id == &room)
    );
}

#[test]
fn global_capacity_returns_a_stable_rejection_without_admitting_an_extra_record() {
    let mut h = Harness::new();
    for project in 0..MAX_ALL_REQUESTS / MAX_REQUESTS {
        h.state.projects.insert(
            format!("other-{project}"),
            ProjectState {
                configuration_generation: 1,
                requests: (0..MAX_REQUESTS)
                    .map(|n| RequestRecord {
                        source: "source".into(),
                        request_id: format!("request-{n}"),
                        digest: "a".repeat(64),
                        expires_at: 1500,
                        outcome: Outcome::Rejected {
                            error: Error::Limit,
                        },
                    })
                    .collect(),
                ..ProjectState::default()
            },
        );
    }
    let rejected = Outcome::Rejected {
        error: Error::Limit,
    };
    assert_eq!(h.request("a", "bounded", 1, Operation::Discover), rejected);
    assert_eq!(
        h.state
            .projects
            .values()
            .map(|p| p.requests.len())
            .sum::<usize>(),
        MAX_ALL_REQUESTS
    );
    h.state
        .projects
        .get_mut("other-0")
        .unwrap()
        .requests
        .clear();
    assert_eq!(h.request("a", "bounded", 2, Operation::Discover), rejected);
    assert!(matches!(
        h.request("a", "fresh", 3, Operation::Discover),
        Outcome::Participants { .. }
    ));
}
