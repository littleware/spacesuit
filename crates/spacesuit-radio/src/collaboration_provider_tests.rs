use super::*;

fn binding() -> Binding {
    Binding {
        project_id: "project".into(),
        provider_kind: "slack".into(),
        provider_installation_id: "installation".into(),
        tenant_id: "T123".into(),
        space_id: "CAGENT".into(),
        application_id: "A123".into(),
        credential_ref: "credential".into(),
        configuration_generation: 1,
        lobby_id: "100.0001".into(),
        owner_id: "UOWNER".into(),
    }
}
fn provider() -> SlackCollaborationProvider {
    SlackCollaborationProvider::new(
        SlackCredentials::new("xapp-fixture-token".into(), "xoxb-fixture-token".into()).unwrap(),
        binding(),
    )
    .unwrap()
}
fn discussion() -> ProviderMetadata {
    let binding = binding();
    ProviderMetadata::Conversation {
        version: VERSION,
        agent: binding.agent("task-a").unwrap(),
        to: vec![binding.agent("task-b").unwrap()],
        state: DiscussionState::Open,
        creator_locator: TaskLocator {
            environment_id: "environment".into(),
            thread_id: "task-a".into(),
        },
    }
}
fn message(id: &str, parent: Option<&str>, text: &str, metadata: &ProviderMetadata) -> Value {
    let mut value = json!({"ts":id,"channel":"CAGENT","app_id":"A123","bot_id":"BBOT","text":escape_slack_text(text),
        "metadata":{"event_type":"spacesuit_collaboration","event_payload":metadata}});
    if let Some(parent) = parent {
        value["thread_ts"] = json!(parent);
    }
    value
}

#[test]
fn author_and_metadata_require_the_native_app_and_current_project_scope() {
    let provider = provider();
    let native = message("200.0001", None, "question", &discussion());
    assert!(matches!(
        provider.message(&native, "200.0001").unwrap().author,
        Author::Agent { .. }
    ));
    let mut foreign = native.clone();
    foreign["app_id"] = json!("OTHERAPP");
    let parsed = provider.message(&foreign, "200.0001").unwrap();
    assert!(matches!(parsed.author, Author::External { .. }));
    assert!(parsed.metadata.is_none());
    let mut malformed = native.clone();
    malformed["metadata"]["event_payload"]["arbitrary_control"] = json!("archive");
    assert!(
        provider
            .message(&malformed, "200.0001")
            .unwrap()
            .metadata
            .is_none()
    );
    let mut crossed = native.clone();
    crossed["channel"] = json!("OTHERCHANNEL");
    assert!(provider.message(&crossed, "200.0001").is_err());
    let mut human =
        json!({"ts":"200.0002","thread_ts":"200.0001","user":"UOWNER","text":"human contribution"});
    assert!(matches!(
        provider.message(&human, "200.0001").unwrap().author,
        Author::Human { .. }
    ));
    human["thread_ts"] = json!("other-parent");
    assert!(provider.message(&human, "200.0001").is_err());
}

#[test]
fn decoded_text_bounds_preserve_authored_text_and_mark_oversized_content() {
    let provider = provider();
    let text = "<".repeat(MAX_TEXT);
    let native = message("200.0001", None, &text, &discussion());
    let parsed = provider.message(&native, "200.0001").unwrap();
    assert_eq!(parsed.text.as_deref(), Some(text.as_str()));
    assert_eq!(parsed.content_state, ContentState::Complete);
    let oversized = message(
        "200.0001",
        None,
        &"é".repeat(MAX_TEXT / 2 + 1),
        &discussion(),
    );
    let parsed = provider.message(&oversized, "200.0001").unwrap();
    assert_eq!(parsed.text, None);
    assert_eq!(parsed.content_state, ContentState::ContentLimit);
}

#[test]
fn lost_response_or_invalid_post_response_headers_remain_possible_submission() {
    for code in [
        RadioErrorCode::ProviderUnauthorized,
        RadioErrorCode::Malformed,
        RadioErrorCode::ProviderUnavailable,
    ] {
        let failure = provider_failure(
            RadioError::new(code, false, "test response failure"),
            true,
            Submission::Possible,
        );
        assert_eq!(failure.code, ErrorCode::OutcomeUnknown);
        assert_eq!(failure.submission, Submission::Possible);
    }
    let failure = provider_failure(
        RadioError::new(
            RadioErrorCode::ProviderUnauthorized,
            false,
            "test rejection",
        ),
        true,
        Submission::Rejected,
    );
    assert_eq!(failure.code, ErrorCode::Rejected);
    assert_eq!(failure.submission, Submission::Rejected);
}

#[cfg(unix)]
mod http {
    use super::*;

    fn fixture(
        extra: Vec<(&'static str, Value)>,
    ) -> (
        SlackCollaborationProvider,
        std::thread::JoinHandle<Vec<Value>>,
    ) {
        let mut responses = vec![
            ("auth.test", json!({"ok":true,"team_id":"T123"})),
            (
                "conversations.info",
                json!({"ok":true,"channel":{"id":"CAGENT","is_private":true,"is_member":true,"is_archived":false}}),
            ),
        ];
        responses.extend(extra);
        let (transport, server) = crate::slack_transport::collaboration_test_transport(responses);
        let mut provider = provider();
        provider.transport = transport;
        (provider, server)
    }

    #[test]
    fn post_confirms_native_coordinates_metadata_and_inert_text_formatting() {
        let text = "<@U123> & a link";
        let native = message("200.0001", None, text, &discussion());
        let (mut provider, server) = fixture(vec![(
            "chat.postMessage",
            json!({"ok":true,"channel":"CAGENT","ts":"200.0001","message":native}),
        )]);
        let posted = provider.post(None, text, &discussion()).unwrap();
        posted.validate(&binding()).unwrap();
        assert!(posted.notifications.is_empty());
        let requests = server.join().unwrap();
        let body = &requests[2];
        assert_eq!(body["text"], "&lt;@U123&gt; &amp; a link");
        for key in ["mrkdwn", "link_names", "unfurl_links", "unfurl_media"] {
            assert_eq!(body[key], false);
        }
        assert_eq!(body["parse"], "none");
    }

    #[test]
    fn metadata_warning_is_a_confirmed_partial_publication_without_retry() {
        let (mut provider, server) = fixture(vec![(
            "chat.postMessage",
            json!({"ok":true,"channel":"CAGENT","ts":"200.0001","warning":"metadata_rejected"}),
        )]);
        let failure = provider.post(None, "question", &discussion()).unwrap_err();
        assert_eq!(failure.submission, Submission::Confirmed);
        assert_eq!(failure.code, ErrorCode::Unsupported);
        assert_eq!(
            failure
                .provider_message
                .unwrap()
                .resolve(&binding())
                .unwrap()
                .object_id,
            "200.0001"
        );
        assert_eq!(server.join().unwrap().len(), 3);
    }

    #[test]
    fn uncertain_post_and_rate_limit_do_not_issue_a_second_write() {
        for (response, code, submission, retry) in [
            (
                Value::Null,
                ErrorCode::OutcomeUnknown,
                Submission::Possible,
                None,
            ),
            (
                json!({"ok":false,"error":"ratelimited"}),
                ErrorCode::RateLimited,
                Submission::NotSubmitted,
                Some(7000),
            ),
            (
                json!({"ok":false,"error":"invalid_arguments"}),
                ErrorCode::Rejected,
                Submission::Rejected,
                None,
            ),
        ] {
            let (mut provider, server) = fixture(vec![("chat.postMessage", response)]);
            let failure = provider.post(None, "question", &discussion()).unwrap_err();
            assert_eq!(
                (failure.code, failure.submission, failure.retry_after_ms),
                (code, submission, retry)
            );
            assert_eq!(server.join().unwrap().len(), 3);
        }
    }

    #[test]
    fn provider_pages_keep_progress_when_filtered_and_deduplicate_the_parent() {
        let root = message("200.0001", None, "question", &discussion());
        let reply = message(
            "200.0002",
            Some("200.0001"),
            "answer",
            &ProviderMetadata::Message {
                version: VERSION,
                agent: binding().agent("task-b").unwrap(),
            },
        );
        let (mut provider, server) = fixture(vec![
            (
                "conversations.history",
                json!({"ok":true,"messages":[message("100.0001",None,"lobby",&ProviderMetadata::Lobby{version:VERSION})],"response_metadata":{"next_cursor":"page/2"}}),
            ),
            (
                "conversations.history",
                json!({"ok":true,"messages":[root.clone()],"response_metadata":{"next_cursor":""}}),
            ),
            (
                "conversations.replies",
                json!({"ok":true,"messages":[root.clone(),reply],"response_metadata":{"next_cursor":"read/2"}}),
            ),
        ]);
        let (empty, cursor) = provider.list(None, 1, ListState::Open).unwrap();
        assert!(empty.is_empty());
        assert!(cursor.is_some());
        let (entries, next) = provider.list(cursor.as_ref(), 1, ListState::Open).unwrap();
        assert_eq!(entries.len(), 1);
        assert!(next.is_none());
        let read = provider.read(&entries[0], None, 1).unwrap();
        read.validate(&binding()).unwrap();
        let Outcome::Messages {
            messages,
            next_cursor,
            ..
        } = read
        else {
            panic!("missing page");
        };
        assert_eq!(messages.len(), 1);
        assert!(next_cursor.is_some());
        let requests = server.join().unwrap();
        assert_eq!(requests[3]["cursor"], "page%2F2");
    }

    #[test]
    fn closure_preserves_the_question_and_confirms_the_owned_metadata_update() {
        let root = message("200.0001", None, "Original <question>", &discussion());
        let mut closed_metadata = discussion();
        let ProviderMetadata::Conversation { state, .. } = &mut closed_metadata else {
            unreachable!()
        };
        *state = DiscussionState::Closed;
        let closed = message("200.0001", None, "Original <question>", &closed_metadata);
        let (mut provider, server) = fixture(vec![
            (
                "conversations.history",
                json!({"ok":true,"messages":[root.clone()]}),
            ),
            (
                "chat.update",
                json!({"ok":true,"channel":"CAGENT","ts":"200.0001","message":closed}),
            ),
        ]);
        let expected = provider.root_record(&root).unwrap();
        assert_eq!(provider.close(&expected).unwrap(), expected.reference);
        let requests = server.join().unwrap();
        assert_eq!(requests[3]["text"], "Original &lt;question&gt;");
        assert_eq!(
            requests[3]["blocks"][1]["text"]["text"],
            "Original <question>"
        );
        assert_eq!(requests[3]["metadata"]["event_payload"]["state"], "closed");
    }

    #[test]
    fn owner_reply_requires_current_human_identity_and_notifies_only_root_participants() {
        for valid_owner in [true, false] {
            let root = message("200.0001", None, "question", &discussion());
            let owner = if valid_owner { "UOWNER" } else { "UOTHER" };
            let (mut provider, server) = fixture(vec![
                (
                    "conversations.history",
                    json!({"ok":true,"messages":[root]}),
                ),
                (
                    "conversations.replies",
                    json!({"ok":true,"messages":[{
                    "ts":"200.0002","thread_ts":"200.0001","user":owner,
                    "text":"An ordinary contribution, including words such as stop."}]}),
                ),
            ]);
            let conversation = provider
                .reference(ReferenceKind::Conversation, "200.0001", None)
                .unwrap();
            let reply = provider
                .reference(ReferenceKind::Message, "200.0002", Some("200.0001"))
                .unwrap();
            let outcome = provider.owner_notification(&conversation, &reply);
            if valid_owner {
                let plan = outcome.unwrap();
                plan.validate(&binding()).unwrap();
                assert_eq!(
                    plan.targets
                        .into_iter()
                        .collect::<std::collections::BTreeSet<_>>(),
                    [
                        binding().agent("task-a").unwrap(),
                        binding().agent("task-b").unwrap()
                    ]
                    .into()
                );
                assert!(matches!(plan.sender, Author::Human { .. }));
                assert!(
                    !String::from_utf8(canonical(&plan.message).unwrap())
                        .unwrap()
                        .contains("ordinary contribution")
                );
            } else {
                assert_eq!(outcome.unwrap_err().code, ErrorCode::Unauthorized);
            }
            assert_eq!(server.join().unwrap().len(), 4);
        }
    }

    fn setup(phase: crate::CompanionSetupPhase) -> crate::CompanionSetup {
        crate::CompanionSetup {
            intent: "a".repeat(32),
            provider_registration_id: crate::RadioId::new("provider").unwrap(),
            phase,
            channel: None,
            cursor: None,
            failure: None,
        }
    }
    fn owned_channel(creator: &str) -> Value {
        json!({"id":"CAGENT","creator":creator,
            "name":format!("spacesuit-agents-{}-{}",&spacesuit_collaboration_protocol::digest(b"project")[..10],"a".repeat(32)),
            "is_private":true,"is_member":true,"is_archived":false})
    }
    fn provision(
        transport: &SlackTransport,
        setup: &crate::CompanionSetup,
    ) -> Result<CompanionProgress, Failure> {
        let id = |value| crate::RadioId::new(value).unwrap();
        provision_companion(
            transport,
            &crate::SlackAuthIdentity {
                team_id: id("T123"),
                bot_user_id: id("UBOT"),
                bot_id: id("BBOT"),
            },
            &id("A123"),
            &id("project"),
            &id("UOWNER"),
            setup,
        )
    }

    #[test]
    fn uncertain_channel_creation_recovers_only_the_exact_owned_intent_by_read() {
        use crate::CompanionSetupPhase as Phase;
        let (transport, server) = crate::slack_transport::collaboration_test_transport(vec![
            ("conversations.create", Value::Null),
            (
                "conversations.list",
                json!({"ok":true,"channels":[owned_channel("UBOT")]}),
            ),
        ]);
        let failure = provision(&transport, &setup(Phase::CreatingChannel))
            .err()
            .unwrap();
        assert_eq!(
            (failure.code, failure.submission),
            (ErrorCode::OutcomeUnknown, Submission::Possible)
        );
        let CompanionProgress::Pending(recovered) =
            provision(&transport, &setup(Phase::FindChannel)).unwrap()
        else {
            panic!("channel still requires owner and lobby");
        };
        assert_eq!(recovered.phase, Phase::InviteOwner);
        assert_eq!(recovered.channel.unwrap().as_str(), "CAGENT");
        assert_eq!(server.join().unwrap().len(), 2);
    }

    #[test]
    fn setup_name_collision_never_adopts_another_creators_channel() {
        let (transport, server) = crate::slack_transport::collaboration_test_transport(vec![(
            "conversations.list",
            json!({"ok":true,"channels":[owned_channel("UOTHER")]}),
        )]);
        assert_eq!(
            provision(&transport, &setup(crate::CompanionSetupPhase::FindChannel))
                .err()
                .unwrap()
                .code,
            ErrorCode::Unauthorized
        );
        assert_eq!(server.join().unwrap().len(), 1);
    }

    #[test]
    fn uncertain_lobby_recovery_uses_current_native_app_metadata_without_reposting() {
        use crate::CompanionSetupPhase as Phase;
        let (transport, server) = crate::slack_transport::collaboration_test_transport(vec![
            (
                "conversations.info",
                json!({"ok":true,"channel":owned_channel("UBOT")}),
            ),
            ("chat.postMessage", Value::Null),
            (
                "conversations.info",
                json!({"ok":true,"channel":owned_channel("UBOT")}),
            ),
            (
                "conversations.history",
                json!({"ok":true,"messages":[message("100.0001",None,"Lobby",&ProviderMetadata::Lobby{version:VERSION})]}),
            ),
        ]);
        let mut intent = setup(Phase::CreatingLobby);
        intent.channel = Some(crate::RadioId::new("CAGENT").unwrap());
        assert_eq!(
            provision(&transport, &intent).err().unwrap().code,
            ErrorCode::OutcomeUnknown
        );
        intent.phase = Phase::FindLobby;
        let CompanionProgress::Ready { channel, lobby } = provision(&transport, &intent).unwrap()
        else {
            panic!("owned lobby should be recovered");
        };
        assert_eq!((channel.as_str(), lobby.as_str()), ("CAGENT", "100.0001"));
        assert_eq!(server.join().unwrap().len(), 4);
    }
}
