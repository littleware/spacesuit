use super::*;
use spacesuit_radio::CollaborationRoot;

#[derive(Clone)]
struct Item {
    id: String,
    parent: Option<ProviderRef>,
    text: String,
    metadata: ProviderMetadata,
}
struct Provider {
    binding: Binding,
    items: Vec<Item>,
    writes: usize,
    uncertain_write: Option<usize>,
}
impl Provider {
    fn new() -> Self {
        Self {
            binding: Binding {
                project_id: "project".into(),
                provider_kind: "memory".into(),
                provider_installation_id: "installation".into(),
                tenant_id: "tenant".into(),
                space_id: "space".into(),
                application_id: "app".into(),
                credential_ref: "credential".into(),
                configuration_generation: 1,
                lobby_id: "lobby".into(),
                owner_id: "owner".into(),
            },
            items: vec![Item {
                id: "lobby".into(),
                parent: None,
                text: "Discovery lobby".into(),
                metadata: ProviderMetadata::Lobby { version: VERSION },
            }],
            writes: 0,
            uncertain_write: None,
        }
    }
    fn reference(&self, kind: ReferenceKind, id: &str, root: Option<&str>) -> ProviderRef {
        ReferenceData {
            version: 1,
            provider_kind: self.binding.provider_kind.clone(),
            tenant_id: self.binding.tenant_id.clone(),
            space_id: self.binding.space_id.clone(),
            kind,
            object_id: id.into(),
            root_id: root.map(str::to_owned),
        }
        .reference()
        .unwrap()
    }
    fn root_record(&self, item: &Item) -> CollaborationRoot {
        let (kind, parent) = if matches!(item.metadata, ProviderMetadata::Discovery { .. }) {
            (ReferenceKind::Query, Some(self.binding.lobby_id.as_str()))
        } else {
            (ReferenceKind::Conversation, None)
        };
        CollaborationRoot {
            reference: self.reference(kind, &item.id, parent),
            message: self.message(item),
            metadata: item.metadata.clone(),
        }
    }
    fn message(&self, item: &Item) -> Message {
        let parent = item
            .parent
            .as_ref()
            .map(|p| p.resolve(&self.binding).unwrap().object_id)
            .unwrap_or_else(|| item.id.clone());
        let author = match &item.metadata {
            ProviderMetadata::Conversation { agent, .. }
            | ProviderMetadata::Message { agent, .. }
            | ProviderMetadata::Discovery { agent, .. } => Author::Agent {
                agent: agent.clone(),
            },
            _ => Author::External {
                provider_author: self.reference(ReferenceKind::Author, "app", None),
            },
        };
        Message {
            message: self.reference(ReferenceKind::Message, &item.id, Some(&parent)),
            author,
            text: Some(item.text.clone()),
            content_state: ContentState::Complete,
            metadata: Some(item.metadata.public(&self.binding).unwrap()),
        }
    }
    fn call(&self, who: &str, operation: Operation) -> WorkerCall {
        let catalog = matches!(operation, Operation::Discover { .. }).then(|| CatalogPage {
            agents: vec![
                Agent::observed(self.binding.agent("b").unwrap(), Some("observed-model")),
                Agent::observed(self.binding.agent("c").unwrap(), None),
            ],
            observed_at: "2026-10-04T00:00:00Z".into(),
            unavailable_sources: 1,
            next_cursor: Some(
                CursorData::Catalog {
                    version: 1,
                    space_hash: self.binding.space_hash(),
                    configuration_generation: 1,
                    environment_id: "next-environment".into(),
                    query: None,
                    native_cursor: None,
                }
                .encoded()
                .unwrap(),
            ),
        });
        WorkerCall {
            kind: RecordKind::Call,
            version: VERSION,
            call_id: "a".repeat(32),
            release: "b".repeat(64),
            worker_generation: 1,
            binding: self.binding.clone(),
            caller: Some(self.binding.agent(who).unwrap()),
            caller_locator: Some(TaskLocator {
                environment_id: "environment".into(),
                thread_id: who.into(),
            }),
            request: Some(Request {
                version: VERSION,
                operation,
            }),
            catalog,
            maintenance: None,
        }
    }
    fn invoke(&mut self, who: &str, operation: Operation) -> WorkerResult {
        let call = self.call(who, operation);
        let result = execute(&call, self);
        result.validate_for(&call).unwrap();
        result
    }
    fn post_question(&mut self, who: &str, to: &[&str]) -> ProviderRef {
        let result = self.invoke(
            who,
            Operation::Post {
                to: to
                    .iter()
                    .map(|task| self.binding.agent(task).unwrap())
                    .collect(),
                text: "Can you explain the current parser invariant?".into(),
            },
        );
        let WorkerOutcome::Agent(Outcome::Posted(posted)) = result.result else {
            panic!("post failed");
        };
        posted.conversation
    }
}
impl CollaborationProvider for Provider {
    fn lobby(&mut self) -> Result<CollaborationRoot, Failure> {
        Ok(self.root_record(&self.items[0]))
    }
    fn root(&mut self, reference: &ProviderRef) -> Result<CollaborationRoot, Failure> {
        let data = reference.resolve(&self.binding)?;
        self.items
            .iter()
            .find(|i| i.id == data.object_id)
            .map(|i| self.root_record(i))
            .ok_or_else(|| Failure::new(ErrorCode::NotFound))
    }
    fn list(
        &mut self,
        cursor: Option<&Cursor>,
        page_size: usize,
        state: ListState,
    ) -> Result<(Vec<CollaborationRoot>, Option<Cursor>), Failure> {
        let offset = match cursor.map(|c| c.resolve(&self.binding)).transpose()? {
            Some(CursorData::ProviderList {
                native_cursor,
                state: current,
                ..
            }) if state == current => native_cursor.parse::<usize>().map_err(|_| invalid())?,
            None => 0,
            _ => return Err(invalid()),
        };
        let entries = self.items.iter().skip(offset).take(page_size).filter(|item| matches!(item.metadata, ProviderMetadata::Conversation { state: s, .. } if state.includes(s))).map(|item| self.root_record(item)).collect();
        let next = (offset + page_size < self.items.len())
            .then(|| {
                CursorData::ProviderList {
                    version: 1,
                    space_hash: self.binding.space_hash(),
                    configuration_generation: 1,
                    native_cursor: (offset + page_size).to_string(),
                    state,
                }
                .encoded()
            })
            .transpose()?;
        Ok((entries, next))
    }
    fn read(
        &mut self,
        root: &CollaborationRoot,
        cursor: Option<&Cursor>,
        page_size: usize,
    ) -> Result<Outcome, Failure> {
        let offset = match cursor.map(|c| c.resolve(&self.binding)).transpose()? {
            Some(CursorData::ProviderRead {
                native_cursor,
                conversation,
                ..
            }) if conversation == root.reference => {
                native_cursor.parse::<usize>().map_err(|_| invalid())?
            }
            None => 0,
            _ => return Err(invalid()),
        };
        let data = root.reference.resolve(&self.binding)?;
        let parent = if data.kind == ReferenceKind::Query {
            self.reference(ReferenceKind::Conversation, &self.binding.lobby_id, None)
        } else {
            root.reference.clone()
        };
        let rows: Vec<_> = self
            .items
            .iter()
            .filter(|i| i.parent.as_ref() == Some(&parent))
            .collect();
        let messages = rows.iter().skip(offset).take(page_size).filter(|i| data.kind != ReferenceKind::Query || matches!(&i.metadata, ProviderMetadata::DiscoveryResponse { query_id, .. } if query_id == &data.object_id)).map(|i| self.message(i)).collect();
        let next_cursor = (offset + page_size < rows.len())
            .then(|| {
                CursorData::ProviderRead {
                    version: 1,
                    space_hash: self.binding.space_hash(),
                    configuration_generation: 1,
                    conversation: root.reference.clone(),
                    native_cursor: (offset + page_size).to_string(),
                }
                .encoded()
            })
            .transpose()?;
        Ok(Outcome::Messages {
            conversation: root.reference.clone(),
            root: root.message.clone(),
            messages,
            next_cursor,
        })
    }
    fn post(
        &mut self,
        parent: Option<&ProviderRef>,
        text: &str,
        metadata: &ProviderMetadata,
    ) -> Result<Posted, Failure> {
        metadata.validate(&self.binding)?;
        let id = format!("message-{}", self.items.len());
        let parent_id = parent.map(|p| p.resolve(&self.binding).unwrap().object_id);
        self.items.push(Item {
            id: id.clone(),
            parent: parent.cloned(),
            text: text.into(),
            metadata: metadata.clone(),
        });
        self.writes += 1;
        if self.uncertain_write == Some(self.writes) {
            return Err(Failure::new(ErrorCode::OutcomeUnknown));
        }
        let conversation = match metadata {
            ProviderMetadata::Discovery { .. } => {
                self.reference(ReferenceKind::Query, &id, Some(&self.binding.lobby_id))
            }
            ProviderMetadata::DiscoveryResponse { query_id, .. } => {
                self.reference(ReferenceKind::Query, query_id, Some(&self.binding.lobby_id))
            }
            _ => self.reference(
                ReferenceKind::Conversation,
                parent_id.as_deref().unwrap_or(&id),
                None,
            ),
        };
        Ok(Posted {
            conversation,
            message: self.reference(
                ReferenceKind::Message,
                &id,
                Some(parent_id.as_deref().unwrap_or(&id)),
            ),
            notifications: Vec::new(),
        })
    }
    fn close(&mut self, root: &CollaborationRoot) -> Result<ProviderRef, Failure> {
        let id = root.reference.resolve(&self.binding)?.object_id;
        let item = self
            .items
            .iter_mut()
            .find(|i| i.id == id)
            .ok_or_else(invalid)?;
        let ProviderMetadata::Conversation { state, .. } = &mut item.metadata else {
            return Err(invalid());
        };
        *state = DiscussionState::Closed;
        Ok(root.reference.clone())
    }
}

#[test]
fn useful_question_read_reply_keeps_provider_and_native_outcomes_separate() {
    let mut provider = Provider::new();
    let conversation = provider.post_question("a", &["b", "c"]);
    let answer = provider.invoke(
        "b",
        Operation::Reply {
            conversation: conversation.clone(),
            text: "The parser checks scope before exposing provider data.".into(),
        },
    );
    let plan = answer.notify.unwrap();
    assert_eq!(
        plan.targets.into_iter().collect::<BTreeSet<_>>(),
        ["a", "c"]
            .into_iter()
            .map(|t| provider.binding.agent(t).unwrap())
            .collect()
    );
    let WorkerOutcome::Agent(Outcome::Posted(posted)) = answer.result else {
        panic!("missing post");
    };
    assert!(posted.notifications.is_empty());
    let read = provider.invoke(
        "a",
        Operation::Read {
            conversation,
            cursor: None,
            page_size: None,
        },
    );
    let WorkerOutcome::Agent(Outcome::Messages { root, messages, .. }) = read.result else {
        panic!("missing history");
    };
    assert!(root.text.unwrap().contains("parser invariant"));
    assert_eq!(messages.len(), 1);
    assert!(messages[0].text.as_ref().unwrap().contains("scope"));
}

#[test]
fn discovery_is_correlated_provider_content_and_partial_response_stays_visible() {
    let mut provider = Provider::new();
    provider.uncertain_write = Some(2);
    let result = provider.invoke(
        "a",
        Operation::Discover {
            query: None,
            cursor: None,
        },
    );
    let WorkerOutcome::Agent(Outcome::Discovery {
        query,
        response,
        next_cursor,
        unavailable_sources,
    }) = result.result
    else {
        panic!("missing query");
    };
    assert!(matches!(
        response,
        Publication::Error(Failure {
            code: ErrorCode::OutcomeUnknown,
            ..
        })
    ));
    assert_eq!(unavailable_sources, 1);
    assert_eq!(provider.writes, 2);
    assert!(result.notify.is_none());
    let read = provider.invoke(
        "a",
        Operation::Read {
            conversation: query.clone(),
            cursor: None,
            page_size: None,
        },
    );
    assert!(
        matches!(read.result, WorkerOutcome::Agent(Outcome::Messages { messages, .. }) if messages.len() == 1)
    );
    let before = provider.writes;
    provider.invoke(
        "a",
        Operation::Discover {
            query: Some(query),
            cursor: next_cursor,
        },
    );
    assert_eq!(provider.writes, before + 1);
    assert_eq!(
        provider
            .items
            .iter()
            .filter(|i| matches!(i.metadata, ProviderMetadata::Discovery { .. }))
            .count(),
        1
    );
}

#[test]
fn paging_includes_empty_filtered_pages_without_a_total_conversation_cap() {
    let mut provider = Provider::new();
    for _ in 0..25 {
        provider.post_question("a", &["b"]);
    }
    let mut cursor = None;
    let mut count = 0;
    let mut empty_pages = 0;
    loop {
        let result = provider.invoke(
            "a",
            Operation::List {
                cursor,
                page_size: Some(1),
                state: None,
            },
        );
        let WorkerOutcome::Agent(Outcome::Conversations {
            entries,
            next_cursor,
        }) = result.result
        else {
            panic!("missing page");
        };
        count += entries.len();
        empty_pages += usize::from(entries.is_empty());
        cursor = next_cursor;
        if cursor.is_none() {
            break;
        }
    }
    assert_eq!(count, 25);
    assert_eq!(empty_pages, 1);
}

#[test]
fn closure_requires_the_creator_retains_history_and_prevents_further_reply() {
    let mut provider = Provider::new();
    let conversation = provider.post_question("a", &["b"]);
    let other = provider.post_question("c", &["b"]);
    let mut call = provider.call(
        "a",
        Operation::List {
            cursor: None,
            page_size: None,
            state: None,
        },
    );
    call.caller = None;
    call.caller_locator = None;
    call.request = None;
    call.maintenance = Some(Maintenance::Close {
        conversation: conversation.clone(),
        creator: provider.binding.agent("c").unwrap(),
    });
    assert!(matches!(
        execute(&call, &mut provider).result,
        WorkerOutcome::Agent(Outcome::Error(Failure {
            code: ErrorCode::Unauthorized,
            ..
        }))
    ));
    call.maintenance = Some(Maintenance::Close {
        conversation: conversation.clone(),
        creator: provider.binding.agent("a").unwrap(),
    });
    let closed = execute(&call, &mut provider);
    closed.validate_for(&call).unwrap();
    let before = provider.writes;
    let denied = provider.invoke(
        "b",
        Operation::Reply {
            conversation: conversation.clone(),
            text: "late".into(),
        },
    );
    assert!(matches!(
        denied.result,
        WorkerOutcome::Agent(Outcome::Error(Failure {
            code: ErrorCode::Closed,
            ..
        }))
    ));
    assert_eq!(provider.writes, before);
    assert!(matches!(
        provider
            .invoke(
                "a",
                Operation::Read {
                    conversation,
                    cursor: None,
                    page_size: None
                }
            )
            .result,
        WorkerOutcome::Agent(Outcome::Messages { .. })
    ));
    assert!(
        matches!(provider.invoke("a", Operation::List { cursor: None, page_size: None, state: None }).result,
        WorkerOutcome::Agent(Outcome::Conversations { entries, .. }) if entries.len() == 1 && entries[0].conversation == other)
    );
}

#[test]
fn uncertain_posts_and_crossed_addresses_never_trigger_an_automatic_write() {
    let mut provider = Provider::new();
    provider.uncertain_write = Some(1);
    let result = provider.invoke(
        "a",
        Operation::Post {
            to: vec![provider.binding.agent("b").unwrap()],
            text: "question".into(),
        },
    );
    assert!(matches!(
        result.result,
        WorkerOutcome::Agent(Outcome::Error(Failure {
            code: ErrorCode::OutcomeUnknown,
            ..
        }))
    ));
    assert!(result.notify.is_none());
    assert_eq!(provider.writes, 1);
    let mut foreign = provider.binding.clone();
    foreign.space_id = "other-space".into();
    let call = provider.call(
        "a",
        Operation::Post {
            to: vec![foreign.agent("b").unwrap()],
            text: "question".into(),
        },
    );
    assert!(matches!(
        execute(&call, &mut provider).result,
        WorkerOutcome::Agent(Outcome::Error(Failure {
            code: ErrorCode::Unauthorized,
            ..
        }))
    ));
    assert_eq!(provider.writes, 1);
}
