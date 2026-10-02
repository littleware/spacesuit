//! Optional worker policy. This crate is never a dependency of a default binary.
//! Implements SPEC-RADIO-004-AGENT-COLLABORATION.

use spacesuit_collaboration_protocol::*;

pub fn evaluate(input: Evaluate) -> Result<Proposal, Error> {
    let Evaluate {
        correlation,
        mut state,
        facts,
        event,
    } = input;
    validate_input(&correlation, &state, &facts)?;
    let original = state.clone();
    let request_capacity = state
        .projects
        .values()
        .map(|p| p.requests.len())
        .sum::<usize>()
        < MAX_ALL_REQUESTS;
    let other_attempts = state
        .projects
        .iter()
        .filter(|(id, _)| *id != &facts.project)
        .flat_map(|(_, p)| &p.messages)
        .flat_map(|m| &m.recipients)
        .filter(|r| r.disposition == Delivery::Attempting)
        .count();
    if !state.projects.contains_key(&facts.project) {
        if !facts.configuration.enabled {
            return Err(Error::Disabled);
        }
        if state.projects.len() >= MAX_PROJECTS {
            return Err(Error::Limit);
        }
        state
            .projects
            .insert(facts.project.clone(), ProjectState::default());
    }
    let project = state
        .projects
        .get_mut(&facts.project)
        .ok_or(Error::Invalid)?;
    if project.configuration_generation != facts.configuration_generation
        || !facts.configuration.enabled
    {
        recover(project, &mut state.guards)?;
        for room in &mut project.rooms {
            room.closed = true;
        }
        for message in &mut project.messages {
            revoke_queued(message);
        }
        project.configuration_generation = facts.configuration_generation;
    }
    collect(project, &facts);
    let mut actions = Vec::new();
    match event {
        Event::Request {
            source,
            frame,
            body_ref,
        } => {
            accept_request(project, &facts, &source, frame, body_ref, request_capacity)?;
        }
        Event::OwnerMessage {
            room,
            event_id,
            body_ref,
            body_digest,
            expires_at,
        } => {
            if !facts.configuration.enabled || !facts.configuration.allow_owner_messages {
                return Err(Error::Disabled);
            }
            if !identifier(&event_id) || !identifier(&body_ref) || body_digest.len() != 64 {
                return Err(Error::Invalid);
            }
            validate_deadline(expires_at, facts.now)?;
            let id = digest(format!("owner:{}:{event_id}", facts.project).as_bytes());
            if let Some(existing) = project.messages.iter().find(|m| m.id == id) {
                if existing.body_digest != body_digest || existing.room != room {
                    return Err(Error::Conflict);
                }
            } else {
                let room = project
                    .rooms
                    .iter()
                    .find(|r| r.id == room && !r.closed && r.mirror == Publication::Confirmed)
                    .ok_or(Error::Authority)?
                    .clone();
                admit_message(
                    project,
                    &facts,
                    &room,
                    MessageInput {
                        id,
                        request_id: event_id,
                        source: Source::Owner,
                        body_ref,
                        body_digest,
                        expires_at,
                    },
                )?;
            }
        }
        Event::ReattachMirror { room, generation } => {
            if !facts.configuration.enabled {
                return Err(Error::Disabled);
            }
            let current = project
                .rooms
                .iter_mut()
                .find(|r| {
                    r.id == room
                        && r.generation == generation
                        && !r.closed
                        && r.expires_at > facts.now
                })
                .ok_or(Error::Stale)?;
            if current.mirror == Publication::Attempting {
                return Err(Error::Conflict);
            }
            current.mirror = Publication::Pending;
            // Repair authorizes a new mirror, never replay of an older input.
            // Completed and uncertain attempts remain unchanged.
            for message in project.messages.iter_mut().filter(|m| m.room == room) {
                revoke_queued(message);
            }
        }
        Event::MirrorResult {
            room,
            message,
            result,
        } => {
            if !matches!(
                result,
                Publication::Confirmed | Publication::Unknown | Publication::Pending
            ) {
                return Err(Error::Invalid);
            }
            let current = project
                .rooms
                .iter_mut()
                .find(|r| r.id == room)
                .ok_or(Error::Stale)?;
            let publication = if let Some(message) = message {
                &mut project
                    .messages
                    .iter_mut()
                    .find(|m| m.id == message && m.room == room)
                    .ok_or(Error::Stale)?
                    .mirror
            } else {
                &mut current.mirror
            };
            // Unknown publication can be settled only by the Hub's exact provider receipt.
            if !matches!(publication, Publication::Attempting | Publication::Unknown)
                || (*publication == Publication::Unknown && result == Publication::Pending)
            {
                return Err(Error::Conflict);
            }
            *publication = result;
        }
        Event::InputResult {
            message,
            recipient,
            attempt,
            result,
        } => {
            if !matches!(
                result,
                Delivery::Accepted | Delivery::DefinitelyUnsubmitted | Delivery::Unknown
            ) {
                return Err(Error::Invalid);
            }
            // Exact late acceptance can settle an uncertainty guard even after
            // the message body and status record have reached their deadline.
            let settled = result == Delivery::Accepted
                && state.guards.iter().any(|g| {
                    g.participant.project == facts.project
                        && g.participant.id == recipient
                        && g.message == message
                        && g.attempt == attempt
                });
            if settled {
                state.guards.retain(|g| {
                    !(g.participant.project == facts.project
                        && g.participant.id == recipient
                        && g.message == message
                        && g.attempt == attempt)
                });
            }
            if let Some(message) = project.messages.iter_mut().find(|m| m.id == message) {
                let recipient = message
                    .recipients
                    .iter_mut()
                    .find(|r| {
                        r.participant.id == recipient && r.attempt.as_deref() == Some(&attempt)
                    })
                    .ok_or(Error::Stale)?;
                if !matches!(
                    recipient.disposition,
                    Delivery::Attempting | Delivery::Unknown
                ) || (recipient.disposition == Delivery::Unknown
                    && result == Delivery::DefinitelyUnsubmitted)
                {
                    return Err(Error::Conflict);
                }
                recipient.disposition = result;
                if result == Delivery::Unknown {
                    add_guard(
                        &mut state.guards,
                        &recipient.participant,
                        &message.id,
                        &attempt,
                    )?;
                }
                if result == Delivery::Accepted {
                    state.guards.retain(|g| {
                        !(g.attempt == attempt
                            && g.message == message.id
                            && g.participant.same_incarnation(&recipient.participant))
                    });
                }
            } else if !settled {
                return Err(Error::Stale);
            }
        }
        Event::ReceiptResult { attempt } => {
            project
                .receipts
                .iter_mut()
                .find(|r| r.receipt.attempt == attempt)
                .ok_or(Error::Stale)?
                .published = true;
        }
        Event::ReceiptRemoved { attempt } => {
            project.receipts.retain(|r| r.receipt.attempt != attempt);
        }
        Event::ReceiptUnavailable { attempt } => {
            let receipt = project
                .receipts
                .iter_mut()
                .find(|r| r.receipt.attempt == attempt)
                .ok_or(Error::Stale)?;
            receipt.retry_at = facts.now.saturating_add(5);
        }
        Event::BodyRemoved { message } => {
            project
                .messages
                .iter_mut()
                .find(|m| m.id == message)
                .ok_or(Error::Stale)?
                .body_removed = true;
        }
        Event::RetireProcess {
            environment,
            app_server,
            process_generation,
        } => {
            // This event is supplied only by the Hub after authoritative lifecycle proof.
            if facts.participants.iter().any(|p| {
                p.environment == environment
                    && p.app_server == app_server
                    && p.process_generation == process_generation
            }) {
                return Err(Error::Authority);
            }
            state.guards.retain(|g| {
                !(g.participant.project == facts.project
                    && g.participant.environment == environment
                    && g.participant.app_server == app_server
                    && g.participant.process_generation == process_generation)
            });
        }
        Event::Recover => recover(project, &mut state.guards)?,
        Event::Drive => {}
    }
    collect(project, &facts);
    revalidate(project, &facts);
    // At most one external effect per call. The Hub schedules projects fairly.
    let reserved_guards = state.guards.len()
        + other_attempts
        + project
            .messages
            .iter()
            .flat_map(|m| &m.recipients)
            .filter(|r| r.disposition == Delivery::Attempting)
            .count();
    if let Some(action) = next_action(project, &facts, &state.guards, reserved_guards)? {
        actions.push(action);
    }
    let deadline = next_deadline(project, &facts);
    if state != original {
        state.revision = original.revision.checked_add(1).ok_or(Error::Limit)?;
    }
    state.validate_bounds()?;
    Ok(Proposal {
        correlation,
        state,
        actions,
        deadline,
        failure: None,
    })
}

fn validate_input(c: &Correlation, state: &State, facts: &Facts) -> Result<(), Error> {
    if c.version != VERSION
        || c.state_revision != state.revision
        || c.worker_generation == 0
        || c.request_sequence == 0
        || c.configuration_generation != facts.configuration_generation
        || facts.configuration_generation == 0
        || c.release.len() != 64
        || !c.release.bytes().all(|v| v.is_ascii_hexdigit())
        || !identifier(&facts.project)
        || facts.now == 0
    {
        return Err(Error::Stale);
    }
    state.validate_bounds()?;
    facts.configuration.validate()?;
    if facts.participants.len() > MAX_PARTICIPANTS
        || facts
            .participants
            .iter()
            .map(|p| &p.id)
            .collect::<std::collections::BTreeSet<_>>()
            .len()
            != facts.participants.len()
    {
        return Err(Error::Limit);
    }
    for p in &facts.participants {
        p.validate()?;
        if p.project != facts.project {
            return Err(Error::Authority);
        }
    }
    Ok(())
}

fn validate_deadline(expires: u64, now: u64) -> Result<(), Error> {
    if expires <= now {
        Err(Error::Expired)
    } else if expires.saturating_sub(now) > MAX_TTL {
        Err(Error::Limit)
    } else {
        Ok(())
    }
}

fn accept_request(
    project: &mut ProjectState,
    facts: &Facts,
    source_id: &str,
    frame: CommandFrame,
    body_ref: Option<String>,
    request_capacity: bool,
) -> Result<(), Error> {
    if !facts.configuration.enabled {
        return Err(Error::Disabled);
    }
    frame.request.validate()?;
    if frame.version != VERSION || !nonce(&frame.attempt) {
        return Err(Error::Invalid);
    }
    let source = facts
        .participants
        .iter()
        .find(|p| p.id == source_id && p.ready)
        .ok_or(Error::Authority)?;
    let request = &frame.request;
    let digest = request.content_digest()?;
    if let Some(receipt) = project
        .receipts
        .iter()
        .find(|r| r.receipt.attempt == frame.attempt)
    {
        return if receipt.source.same_incarnation(source)
            && receipt.receipt.digest == digest
            && receipt.receipt.request_id == request.request_id
        {
            Ok(())
        } else {
            Err(Error::Conflict)
        };
    }
    if project.receipts.len() >= MAX_REQUESTS {
        return Err(Error::Limit);
    }
    let outcome = if let Err(error) = validate_deadline(request.expires_at, facts.now) {
        Outcome::Rejected { error }
    } else if request.configuration_generation != facts.configuration_generation {
        Outcome::Rejected {
            error: Error::Stale,
        }
    } else if let Some(record) = project
        .requests
        .iter()
        .find(|r| r.source == source_id && r.request_id == request.request_id)
    {
        if record.digest == digest {
            record.outcome.clone()
        } else {
            Outcome::Rejected {
                error: Error::Conflict,
            }
        }
    } else if let Some(previous) = project.receipts.iter().find(|r| {
        r.expires_at > facts.now
            && r.source.same_incarnation(source)
            && r.receipt.request_id == request.request_id
    }) {
        if previous.receipt.digest == digest {
            previous.receipt.outcome.clone()
        } else {
            Outcome::Rejected {
                error: Error::Conflict,
            }
        }
    } else if !request_capacity || project.requests.len() >= MAX_REQUESTS {
        // A bounded rejection receipt retains the result without admitting a
        // request record past the global quota. Fresh nonce retries see it.
        Outcome::Rejected {
            error: Error::Limit,
        }
    } else {
        let mut candidate = project.clone();
        let outcome = match apply_operation(&mut candidate, facts, source, request, body_ref) {
            Ok(outcome) => {
                *project = candidate;
                outcome
            }
            Err(error) => Outcome::Rejected { error },
        };
        project.requests.push(RequestRecord {
            source: source_id.to_owned(),
            request_id: request.request_id.clone(),
            digest: digest.clone(),
            expires_at: request.expires_at,
            outcome: outcome.clone(),
        });
        outcome
    };
    let receipt = Receipt {
        version: VERSION,
        attempt: frame.attempt,
        request_id: request.request_id.clone(),
        digest,
        outcome,
    };
    receipt.bytes()?;
    project.receipts.push(ReceiptRecord {
        source: source.clone(),
        receipt,
        expires_at: request.expires_at.min(facts.now.saturating_add(MAX_TTL)),
        published: false,
        stage_attempts: 0,
        retry_at: 0,
    });
    Ok(())
}

fn apply_operation(
    project: &mut ProjectState,
    facts: &Facts,
    source: &Participant,
    request: &Request,
    body_ref: Option<String>,
) -> Result<Outcome, Error> {
    match &request.operation {
        Operation::Discover => Ok(Outcome::Participants {
            you: source.id.clone(),
            participants: facts.participants.iter().map(Peer::from).collect(),
        }),
        Operation::Open {
            room_kind,
            scope,
            members,
        } => {
            if (*room_kind == RoomKind::Direct
                && (!facts.configuration.allow_direct || members.len() != 2))
                || (*room_kind == RoomKind::Group && !facts.configuration.allow_group)
            {
                return Err(Error::Authority);
            }
            let selected = select_members(facts, source, members)?;
            if let Some(room) = project.rooms.iter().find(|r| {
                !r.closed
                    && r.kind == *room_kind
                    && r.scope == *scope
                    && r.members
                        .iter()
                        .zip(&selected)
                        .all(|(a, b)| a.same_incarnation(b))
                    && r.members.len() == selected.len()
            }) {
                return Ok(Outcome::Room {
                    room: room.id.clone(),
                    generation: room.generation,
                });
            }
            if project.rooms.len() >= MAX_ROOMS {
                return Err(Error::Limit);
            }
            let id = digest(&canonical(&(
                facts.project.as_str(),
                facts.configuration_generation,
                source.id.as_str(),
                request.request_id.as_str(),
                request.expires_at,
            ))?);
            project.rooms.push(Room {
                id: id.clone(),
                kind: *room_kind,
                scope: *scope,
                members: selected,
                generation: 1,
                created_at: facts.now,
                touched_at: facts.now,
                expires_at: facts.now.saturating_add(match scope {
                    RoomScope::Consultation => 900,
                    RoomScope::Sustained => 86400,
                }),
                mirror: Publication::Pending,
                closed: false,
            });
            Ok(Outcome::Room {
                room: id,
                generation: 1,
            })
        }
        Operation::Members {
            room,
            generation,
            members,
        } => {
            if !facts.configuration.allow_membership_changes {
                return Err(Error::Authority);
            }
            let selected = select_members(facts, source, members)?;
            let current = authorized_room(project, source, room, *generation)?;
            if current.kind != RoomKind::Group {
                return Err(Error::Authority);
            }
            current.members = selected;
            current.generation = current.generation.checked_add(1).ok_or(Error::Limit)?;
            current.touched_at = facts.now;
            Ok(Outcome::Room {
                room: room.clone(),
                generation: current.generation,
            })
        }
        Operation::Close { room, generation } => {
            if !facts.configuration.allow_close {
                return Err(Error::Authority);
            }
            authorized_room(project, source, room, *generation)?.closed = true;
            Ok(Outcome::Closed { room: room.clone() })
        }
        Operation::Send {
            room,
            generation,
            text,
        } => {
            let room = authorized_room(project, source, room, *generation)?.clone();
            let body_ref = body_ref.filter(|r| identifier(r)).ok_or(Error::Storage)?;
            let id = digest(&canonical(&(
                facts.project.as_str(),
                source.id.as_str(),
                request.request_id.as_str(),
                request.expires_at,
            ))?);
            admit_message(
                project,
                facts,
                &room,
                MessageInput {
                    id: id.clone(),
                    request_id: request.request_id.clone(),
                    source: Source::Agent {
                        participant: source.clone(),
                    },
                    body_ref,
                    body_digest: digest(text.as_bytes()),
                    expires_at: request.expires_at,
                },
            )?;
            Ok(Outcome::Admitted { message: id })
        }
        Operation::Status { request_id } => {
            let record = project
                .requests
                .iter()
                .find(|r| r.source == source.id && r.request_id == *request_id)
                .ok_or(Error::Stale)?;
            if let Outcome::Admitted { message } = &record.outcome {
                let message = project
                    .messages
                    .iter()
                    .find(|m| m.id == *message)
                    .ok_or(Error::Expired)?;
                Ok(Outcome::Status {
                    message: message.id.clone(),
                    mirror: message.mirror,
                    recipients: message
                        .recipients
                        .iter()
                        .map(|r| (r.participant.id.clone(), r.disposition))
                        .collect(),
                })
            } else {
                Ok(record.outcome.clone())
            }
        }
    }
}

fn select_members(
    facts: &Facts,
    source: &Participant,
    members: &[String],
) -> Result<Vec<Participant>, Error> {
    if !members.contains(&source.id) {
        return Err(Error::Authority);
    }
    let mut selected = Vec::new();
    for id in members {
        selected.push(
            facts
                .participants
                .iter()
                .find(|p| p.id == *id && p.ready)
                .ok_or(Error::Authority)?
                .clone(),
        );
    }
    selected.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(selected)
}
fn authorized_room<'a>(
    project: &'a mut ProjectState,
    source: &Participant,
    id: &str,
    generation: u64,
) -> Result<&'a mut Room, Error> {
    let room = project
        .rooms
        .iter_mut()
        .find(|r| r.id == id && !r.closed)
        .ok_or(Error::Stale)?;
    if room.generation != generation {
        return Err(Error::Stale);
    }
    if !room.members.iter().any(|p| p.same_incarnation(source)) {
        return Err(Error::Authority);
    }
    Ok(room)
}
struct MessageInput {
    id: String,
    request_id: String,
    source: Source,
    body_ref: String,
    body_digest: String,
    expires_at: u64,
}
fn admit_message(
    project: &mut ProjectState,
    facts: &Facts,
    room: &Room,
    input: MessageInput,
) -> Result<(), Error> {
    let source_key = match &input.source {
        Source::Agent { participant } => participant.id.as_str(),
        Source::Owner => "owner",
    };
    if project.messages.len() >= MAX_MESSAGES
        || project.traffic.len() >= 60
        || project
            .traffic
            .iter()
            .filter(|t| t.source == source_key && t.at.saturating_add(60) > facts.now)
            .count()
            >= 12
    {
        return Err(Error::Limit);
    }
    let recipients = room.members.iter().filter(|p| !matches!(&input.source, Source::Agent { participant } if participant.same_incarnation(p)))
        .map(|p| Recipient { participant: p.clone(), disposition: Delivery::Queued, attempts: 0, last_attempt_at: 0, attempt: None }).collect();
    project.next_position = project.next_position.checked_add(1).ok_or(Error::Limit)?;
    project.traffic.push(Traffic {
        source: source_key.to_owned(),
        at: facts.now,
    });
    let mirror = if matches!(input.source, Source::Owner) {
        Publication::Confirmed
    } else {
        Publication::Pending
    };
    project.messages.push(Message {
        id: input.id,
        request_id: input.request_id,
        room: room.id.clone(),
        room_generation: room.generation,
        source: input.source,
        body_ref: input.body_ref,
        body_digest: input.body_digest,
        created_at: facts.now,
        expires_at: input.expires_at.min(room.expires_at),
        position: project.next_position,
        mirror,
        recipients,
        body_removed: false,
    });
    if let Some(room) = project.rooms.iter_mut().find(|r| r.id == room.id) {
        room.touched_at = facts.now;
    }
    Ok(())
}

fn collect(project: &mut ProjectState, facts: &Facts) {
    project
        .traffic
        .retain(|t| t.at.saturating_add(600) > facts.now);
    project
        .requests
        .retain(|r| r.expires_at > facts.now && facts.configuration.enabled);
    project.messages.retain(|m| {
        !((m.expires_at <= facts.now || !facts.configuration.enabled)
            && m.body_removed
            && m.recipients.iter().all(|r| r.disposition.terminal()))
    });
    for room in &mut project.rooms {
        if room.expires_at <= facts.now
            || room.touched_at.saturating_add(900) <= facts.now
            || !facts.configuration.enabled
        {
            room.closed = true;
        }
    }
    project
        .rooms
        .retain(|r| !r.closed || project.messages.iter().any(|m| m.room == r.id));
}
fn revoke_queued(message: &mut Message) {
    for recipient in &mut message.recipients {
        if matches!(
            recipient.disposition,
            Delivery::Queued | Delivery::DefinitelyUnsubmitted
        ) {
            recipient.disposition = Delivery::Revoked;
        }
    }
}
fn revalidate(project: &mut ProjectState, facts: &Facts) {
    for message in &mut project.messages {
        let room = project
            .rooms
            .iter()
            .find(|r| r.id == message.room && !r.closed && r.generation == message.room_generation);
        let source_valid = match &message.source {
            Source::Owner => facts.configuration.allow_owner_messages,
            Source::Agent { participant } => {
                room.is_some_and(|r| r.members.iter().any(|p| p.same_incarnation(participant)))
                    && facts
                        .participants
                        .iter()
                        .any(|p| p.same_incarnation(participant))
            }
        };
        for recipient in &mut message.recipients {
            if !matches!(
                recipient.disposition,
                Delivery::Queued | Delivery::DefinitelyUnsubmitted
            ) {
                continue;
            }
            recipient.disposition = if message.expires_at <= facts.now {
                Delivery::Expired
            } else if !facts.configuration.enabled
                || !source_valid
                || room.is_none_or(|r| {
                    !r.members
                        .iter()
                        .any(|p| p.same_incarnation(&recipient.participant))
                })
                || !facts
                    .participants
                    .iter()
                    .any(|p| p.same_incarnation(&recipient.participant))
            {
                Delivery::Revoked
            } else {
                recipient.disposition
            };
        }
        if message.expires_at <= facts.now && message.mirror == Publication::Pending {
            message.mirror = Publication::Expired;
        }
    }
}
fn add_guard(
    guards: &mut Vec<Guard>,
    participant: &Participant,
    message: &str,
    attempt: &str,
) -> Result<(), Error> {
    if guards
        .iter()
        .any(|g| g.participant.same_incarnation(participant))
    {
        return Ok(());
    }
    if guards.len() >= MAX_GUARDS {
        return Err(Error::Limit);
    }
    guards.push(Guard {
        participant: participant.clone(),
        message: message.to_owned(),
        attempt: attempt.to_owned(),
    });
    Ok(())
}
fn recover(project: &mut ProjectState, guards: &mut Vec<Guard>) -> Result<(), Error> {
    for room in &mut project.rooms {
        if room.mirror == Publication::Attempting {
            room.mirror = Publication::Unknown;
        }
    }
    for message in &mut project.messages {
        if message.mirror == Publication::Attempting {
            message.mirror = Publication::Unknown;
        }
        for recipient in &mut message.recipients {
            if recipient.disposition == Delivery::Attempting {
                recipient.disposition = Delivery::Unknown;
                add_guard(
                    guards,
                    &recipient.participant,
                    &message.id,
                    recipient.attempt.as_deref().ok_or(Error::Invalid)?,
                )?;
            }
        }
    }
    Ok(())
}

fn next_action(
    project: &mut ProjectState,
    facts: &Facts,
    guards: &[Guard],
    reserved_guards: usize,
) -> Result<Option<Action>, Error> {
    // Content reclamation is independent of provider connectivity or permission.
    for m in &project.messages {
        if !m.body_removed
            && (m.expires_at <= facts.now || m.recipients.iter().all(|r| r.disposition.terminal()))
        {
            return Ok(Some(Action::RemoveBody {
                message: m.id.clone(),
                body_ref: m.body_ref.clone(),
            }));
        }
    }
    if let Some(r) = project.receipts.iter_mut().find(|r| {
        (r.expires_at <= facts.now || !facts.configuration.enabled) && r.retry_at <= facts.now
    }) {
        r.retry_at = facts.now.saturating_add(5);
        return Ok(Some(Action::RemoveReceipt {
            source: r.source.clone(),
            receipt: r.receipt.clone(),
        }));
    }
    if !facts.configuration.enabled {
        return Ok(None);
    }
    if let Some(r) = project.receipts.iter_mut().find(|r| {
        !r.published
            && r.stage_attempts < MAX_ATTEMPTS
            && r.retry_at <= facts.now
            && r.expires_at > facts.now
            && facts
                .participants
                .iter()
                .any(|p| p.ready && p.same_incarnation(&r.source))
    }) {
        r.stage_attempts += 1;
        r.retry_at = facts.now.saturating_add(5);
        return Ok(Some(Action::StageReceipt {
            source: r.source.clone(),
            receipt: r.receipt.clone(),
        }));
    }
    if let Some(room) = project
        .rooms
        .iter_mut()
        .find(|r| facts.mirror_ready && !r.closed && r.mirror == Publication::Pending)
    {
        room.mirror = Publication::Attempting;
        return Ok(Some(Action::CreateMirror {
            room: room.id.clone(),
        }));
    }
    let mut waiting = Vec::<Participant>::new();
    for message in &mut project.messages {
        if message.body_removed || message.expires_at <= facts.now {
            continue;
        }
        let room = project
            .rooms
            .iter()
            .find(|r| r.id == message.room && !r.closed);
        if facts.mirror_ready
            && room.is_some_and(|r| r.mirror == Publication::Confirmed)
            && message.mirror == Publication::Pending
            && message.recipients.iter().any(|r| !r.disposition.terminal())
        {
            message.mirror = Publication::Attempting;
            return Ok(Some(Action::Publish {
                room: message.room.clone(),
                message: message.id.clone(),
                body_ref: message.body_ref.clone(),
                source: message.source.clone(),
            }));
        }
        for recipient in &mut message.recipients {
            if recipient.disposition.terminal() {
                continue;
            }
            let blocked = waiting
                .iter()
                .any(|p| p.same_incarnation(&recipient.participant))
                || guards
                    .iter()
                    .any(|g| g.participant.same_incarnation(&recipient.participant));
            waiting.push(recipient.participant.clone());
            if blocked
                || message.mirror != Publication::Confirmed
                || !facts
                    .participants
                    .iter()
                    .any(|p| p.ready && p.same_incarnation(&recipient.participant))
                || !matches!(
                    recipient.disposition,
                    Delivery::Queued | Delivery::DefinitelyUnsubmitted
                )
            {
                continue;
            }
            if recipient.attempts >= MAX_ATTEMPTS {
                recipient.disposition = Delivery::Expired;
                continue;
            }
            if recipient.attempts > 0 && recipient.last_attempt_at.saturating_add(1) > facts.now {
                continue;
            }
            if reserved_guards >= MAX_GUARDS {
                continue;
            }
            recipient.attempts += 1;
            recipient.last_attempt_at = facts.now;
            let attempt = digest(&canonical(&(
                &message.id,
                &recipient.participant,
                recipient.attempts,
            ))?);
            recipient.attempt = Some(attempt.clone());
            recipient.disposition = Delivery::Attempting;
            return Ok(Some(Action::Deliver {
                message: message.id.clone(),
                recipient: recipient.participant.clone(),
                attempt,
                body_ref: message.body_ref.clone(),
                source: message.source.clone(),
            }));
        }
    }
    Ok(project
        .messages
        .iter()
        .find(|m| !m.body_removed && m.recipients.iter().all(|r| r.disposition.terminal()))
        .map(|m| Action::RemoveBody {
            message: m.id.clone(),
            body_ref: m.body_ref.clone(),
        }))
}
fn next_deadline(project: &ProjectState, facts: &Facts) -> Option<u64> {
    project
        .rooms
        .iter()
        .filter(|r| !r.closed)
        .map(|r| r.expires_at.min(r.touched_at.saturating_add(900)))
        .chain(project.messages.iter().map(|m| m.expires_at))
        .chain(project.requests.iter().map(|r| r.expires_at))
        .chain(project.receipts.iter().map(|r| r.expires_at))
        .chain(project.receipts.iter().map(|r| r.retry_at))
        .chain(
            project
                .messages
                .iter()
                .flat_map(|m| &m.recipients)
                .filter(|r| {
                    r.disposition == Delivery::DefinitelyUnsubmitted && r.attempts < MAX_ATTEMPTS
                })
                .map(|r| r.last_attempt_at.saturating_add(1)),
        )
        .chain(project.traffic.iter().map(|t| t.at.saturating_add(600)))
        .filter(|at| *at > facts.now)
        .min()
}

#[cfg(test)]
mod tests;
