//! Request-driven provider communication; no local conversation state or queue.
//! Implements SPEC-RADIO-004-AGENT-COLLABORATION / TC-CON-RADIO-004.
use spacesuit_collaboration_protocol::communication::*;
use spacesuit_radio::CollaborationProvider;
use std::collections::BTreeSet;

pub fn execute(call: &WorkerCall, provider: &mut impl CollaborationProvider) -> WorkerResult {
    let result = call
        .validate()
        .map_err(Failure::from)
        .and_then(|()| dispatch(call, provider));
    match result {
        Ok((outcome, notify)) => call.response(outcome, notify),
        Err(failure) => call.response(WorkerOutcome::Agent(Outcome::Error(failure)), None),
    }
}

fn dispatch(
    call: &WorkerCall,
    provider: &mut impl CollaborationProvider,
) -> Result<(WorkerOutcome, Option<NotificationPlan>), Failure> {
    if let Some(maintenance) = &call.maintenance {
        let result = match maintenance {
            Maintenance::InspectRetirement { cursor } => {
                let (roots, next_cursor) =
                    provider.list(cursor.as_ref(), MAX_PAGE, ListState::All)?;
                let entries = roots
                    .into_iter()
                    .map(|root| {
                        let ProviderMetadata::Conversation {
                            agent,
                            state,
                            creator_locator,
                            ..
                        } = root.metadata
                        else {
                            return Err(Failure::new(ErrorCode::Unsupported));
                        };
                        Ok(InternalConversation {
                            conversation: root.reference,
                            creator: agent,
                            creator_locator,
                            state,
                        })
                    })
                    .collect::<Result<Vec<_>, Failure>>()?;
                MaintenanceResult::RetirementPage {
                    entries,
                    next_cursor,
                }
            }
            Maintenance::Close {
                conversation,
                creator,
            } => {
                let root = provider.root(conversation)?;
                if !matches!(&root.metadata, ProviderMetadata::Conversation { agent, .. } if agent == creator)
                {
                    return Err(Failure::new(ErrorCode::Unauthorized));
                }
                MaintenanceResult::Closed {
                    conversation: provider.close(&root)?,
                }
            }
        };
        return Ok((WorkerOutcome::Maintenance(result), None));
    }
    let caller = call.caller.as_ref().ok_or_else(invalid)?;
    let request = call.request.as_ref().ok_or_else(invalid)?;
    let mut notify = None;
    let outcome = match &request.operation {
        Operation::Discover { query, .. } => {
            let lobby = provider.lobby()?;
            let query = match query {
                Some(query) => {
                    let existing = provider.root(query)?;
                    if !matches!(&existing.metadata, ProviderMetadata::Discovery { .. }) {
                        return Err(invalid());
                    }
                    query.clone()
                }
                None => {
                    provider
                        .post(
                            Some(&lobby.reference),
                            "Agent discovery query",
                            &ProviderMetadata::Discovery {
                                version: VERSION,
                                agent: caller.clone(),
                            },
                        )?
                        .conversation
                }
            };
            let catalog = call.catalog.as_ref().ok_or_else(invalid)?;
            let query_id = query.resolve(&call.binding)?.object_id;
            let metadata = ProviderMetadata::DiscoveryResponse {
                version: VERSION,
                observed_at: catalog.observed_at.clone(),
                agents: catalog.agents.clone(),
                unavailable_sources: catalog.unavailable_sources,
                has_more: catalog.next_cursor.is_some(),
                query_id,
            };
            let response = match provider.post(
                Some(&lobby.reference),
                "Observed project agents; read the structured response for addresses and models.",
                &metadata,
            ) {
                Ok(posted) => Publication::Posted(posted),
                Err(error) => Publication::Error(error),
            };
            let next_cursor = catalog
                .next_cursor
                .as_ref()
                .map(|cursor| {
                    let CursorData::Catalog {
                        version,
                        space_hash,
                        configuration_generation,
                        environment_id,
                        native_cursor,
                        ..
                    } = cursor.resolve(&call.binding)?
                    else {
                        return Err(spacesuit_collaboration_protocol::Error::Invalid);
                    };
                    CursorData::Catalog {
                        version,
                        space_hash,
                        configuration_generation,
                        environment_id,
                        native_cursor,
                        query: Some(query.clone()),
                    }
                    .encoded()
                })
                .transpose()?;
            Outcome::Discovery {
                query,
                response,
                next_cursor,
                unavailable_sources: catalog.unavailable_sources,
            }
        }
        Operation::List {
            cursor,
            page_size,
            state,
        } => {
            let (roots, next_cursor) = provider.list(
                cursor.as_ref(),
                page_size.unwrap_or(MAX_PAGE),
                state.unwrap_or_default(),
            )?;
            let entries = roots
                .into_iter()
                .map(|root| {
                    let ProviderMetadata::Conversation { agent, state, .. } = root.metadata else {
                        return Err(invalid());
                    };
                    Ok(Conversation {
                        conversation: root.reference,
                        purpose: ConversationPurpose::Conversation,
                        author: agent,
                        state,
                    })
                })
                .collect::<Result<Vec<_>, Failure>>()?;
            Outcome::Conversations {
                entries,
                next_cursor,
            }
        }
        Operation::Read {
            conversation,
            cursor,
            page_size,
        } => {
            let root = provider.root(conversation)?;
            provider.read(&root, cursor.as_ref(), page_size.unwrap_or(MAX_PAGE))?
        }
        Operation::Post { to, text } => {
            let metadata = ProviderMetadata::Conversation {
                version: VERSION,
                agent: caller.clone(),
                to: to.clone(),
                state: DiscussionState::Open,
                creator_locator: call.caller_locator.clone().ok_or_else(invalid)?,
            };
            let posted = provider.post(None, text, &metadata)?;
            notify = Some(notification(&posted, caller, to.iter().cloned()));
            Outcome::Posted(posted)
        }
        Operation::Reply { conversation, text } => {
            let root = provider.root(conversation)?;
            let mut plan = root.notification(
                root.message.message.clone(),
                Author::Agent {
                    agent: caller.clone(),
                },
            )?;
            let posted = provider.post(
                Some(&root.reference),
                text,
                &ProviderMetadata::Message {
                    version: VERSION,
                    agent: caller.clone(),
                },
            )?;
            plan.message = posted.message.clone();
            notify = Some(plan);
            Outcome::Posted(posted)
        }
    };
    Ok((WorkerOutcome::Agent(outcome), notify))
}
fn notification(
    posted: &Posted,
    caller: &AgentRef,
    targets: impl Iterator<Item = AgentRef>,
) -> NotificationPlan {
    NotificationPlan {
        conversation: posted.conversation.clone(),
        message: posted.message.clone(),
        sender: Author::Agent {
            agent: caller.clone(),
        },
        targets: targets
            .filter(|a| a != caller)
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect(),
    }
}
fn invalid() -> Failure {
    Failure::new(ErrorCode::Invalid)
}

#[cfg(test)]
mod tests;
