use super::*;

const REPLY_START: &str = "<send_user_message_question_reply>";
const REPLY_END: &str = "</send_user_message_question_reply>";

#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct QuestionReply {
    question_item_id: String,
    question: String,
    answer: String,
}

fn replies(text: &str) -> Option<Vec<QuestionReply>> {
    let body = text
        .trim()
        .strip_prefix(REPLY_START)?
        .strip_suffix(REPLY_END)?
        .trim();
    let replies: Vec<QuestionReply> = serde_json::from_str(body)
        .ok()
        .or_else(|| serde_json::from_str(body).ok().map(|one| vec![one]))?;
    replies
        .iter()
        .all(|r| {
            serde_json::from_str::<(String, String, usize)>(&r.question_item_id)
                .is_ok_and(|(kind, item, _)| kind == "request_user_input_async" && !item.is_empty())
        })
        .then_some(replies)
}

pub(crate) fn answer_text(text: &str) -> Option<String> {
    let answers = replies(text)?;
    (!answers.is_empty()).then(|| {
        answers
            .into_iter()
            .map(|r| r.answer)
            .collect::<Vec<_>>()
            .join("\n")
    })
}

fn item_replies(item: &Value) -> Vec<QuestionReply> {
    if item["type"] != "userMessage" {
        return Vec::new();
    }
    item["content"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|p| p["type"] == "text")
        .filter_map(|p| p["text"].as_str().and_then(replies))
        .flatten()
        .collect()
}

fn question_items(item: &Value) -> impl Iterator<Item = (String, &Value)> {
    let questions = (item["type"] == "agentMessage" && item["delivery"] == "async")
        .then(|| item["questions"].as_array())
        .flatten();
    let id = item["id"].as_str().filter(|id| !id.is_empty());
    questions
        .into_iter()
        .flatten()
        .enumerate()
        .filter_map(move |(index, question)| {
            Some((
                json!(["request_user_input_async", id?, index]).to_string(),
                question,
            ))
        })
}

fn interactive(raw: &Value) -> Result<InteractiveQuestion, RadioError> {
    let invalid = || {
        driver_error(
            RadioErrorCode::Unsupported,
            false,
            "invalid native asynchronous question",
        )
    };
    let title = raw["title"]
        .as_str()
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(invalid)?;
    let options = match &raw["options"] {
        Value::Null => Vec::new(),
        Value::Array(items) if items.len() <= 20 => items
            .iter()
            .map(|s| {
                BoundedText::new(
                    s.as_str()
                        .filter(|s| !s.trim().is_empty())
                        .ok_or_else(invalid)?,
                )
            })
            .collect::<Result<Vec<_>, _>>()?,
        _ => return Err(invalid()),
    };
    Ok(InteractiveQuestion {
        question_id: RadioId::new("answer")?,
        text: BoundedText::new(title)?,
        response_mode: if options.is_empty() {
            QuestionResponseMode::FreeText
        } else {
            QuestionResponseMode::SingleChoice
        },
        choice_details: (!options.is_empty())
            .then(|| QuestionChoiceDetails::new(true, vec![None; options.len()])),
        options,
    })
}

fn async_ref(thread: &OpaqueRef, turn: &OpaqueRef, key: &str) -> Result<OpaqueRef, RadioError> {
    let digest = Digest::of_json(&json!(["async-question", thread, turn, key])).map_err(|_| {
        driver_error(
            RadioErrorCode::DriverSession,
            false,
            "cannot identify native question",
        )
    })?;
    OpaqueRef::new(digest.as_str())
}

fn active_items<'a>(response: &'a Value, active: &ActiveDriverTurn) -> Option<&'a Vec<Value>> {
    let thread = &response["thread"];
    let turn = thread["turns"].as_array()?.last()?;
    (thread["id"] == active.thread_ref.as_str()
        && turn["id"] == active.target.turn_ref.as_str()
        && turn["status"] == "inProgress"
        && thread["status"]["type"] != "idle")
        .then(|| turn["items"].as_array())
        .flatten()
}

impl NativeCodexDriver {
    pub(crate) fn is_async_question(&self, request: &OpaqueRef) -> bool {
        self.pending
            .get(request)
            .is_some_and(|p| matches!(p.kind, PendingRequestKind::AsyncQuestion(_)))
    }

    pub(super) fn observe_async_item(&mut self, params: &Value) -> Result<(), RadioError> {
        let Some(active) = self.active.clone() else {
            return Ok(());
        };
        if params["threadId"] != active.thread_ref.as_str()
            || params["turnId"] != active.target.turn_ref.as_str()
        {
            return Ok(());
        }
        let item = &params["item"];
        for reply in item_replies(item) {
            self.observe_async_answer(&active, &reply.question_item_id)?;
        }
        for (key, raw) in question_items(item) {
            self.observe_async_question(&active, &key, raw, false)?;
        }
        Ok(())
    }

    pub(super) fn observe_async_snapshot(&mut self, response: &Value) -> Result<(), RadioError> {
        let Some(active) = self.active.clone() else {
            return Ok(());
        };
        let Some(items) = active_items(response, &active) else {
            return Ok(());
        };
        let answered: BTreeSet<_> = items
            .iter()
            .flat_map(item_replies)
            .map(|r| r.question_item_id)
            .collect();
        for (index, item) in items.iter().enumerate() {
            // A later item seals an older un-timestamped message. The current
            // tail needs a completion timestamp or the live completion event.
            if item
                .get("completedAtMs")
                .map_or(index + 1 == items.len(), Value::is_null)
            {
                continue;
            }
            for (key, raw) in question_items(item) {
                self.observe_async_question(&active, &key, raw, answered.contains(&key))?;
            }
        }
        Ok(())
    }

    fn observe_async_question(
        &mut self,
        active: &ActiveDriverTurn,
        key: &str,
        raw: &Value,
        answered: bool,
    ) -> Result<(), RadioError> {
        let request_ref = async_ref(&active.thread_ref, &active.target.turn_ref, key)?;
        if self.pending.contains_key(&request_ref) {
            if answered {
                self.observe_async_answer(active, key)?;
            }
            return Ok(());
        }
        let question = interactive(raw)?;
        let content_digest = Digest::of_json(raw).map_err(|_| {
            driver_error(
                RadioErrorCode::DriverSession,
                false,
                "cannot identify native question content",
            )
        })?;
        let questions = vec![question];
        self.pending.insert(
            request_ref.clone(),
            PendingRequest {
                #[cfg(any(unix, test))]
                question_preview: Some(question_preview(&questions[0].text)),
                upstream_id: json!(key),
                kind: PendingRequestKind::AsyncQuestion(if answered {
                    AsyncQuestionState::Answered
                } else {
                    AsyncQuestionState::Open
                }),
                target: active.target.clone(),
                content_digest,
                display: None,
            },
        );
        let event = if answered {
            DriverEvent::ServerRequestResolved {
                target: active.target.clone(),
                request_ref,
            }
        } else {
            DriverEvent::AsyncQuestion {
                target: active.target.clone(),
                request_ref,
                questions,
            }
        };
        let event = self.event_for_active(event)?;
        self.buffered_events.push_back(event);
        Ok(())
    }

    fn observe_async_answer(
        &mut self,
        active: &ActiveDriverTurn,
        key: &str,
    ) -> Result<(), RadioError> {
        let request_ref = async_ref(&active.thread_ref, &active.target.turn_ref, key)?;
        if let Some(pending) = self.pending.get_mut(&request_ref)
            && pending.target == active.target
            && let PendingRequestKind::AsyncQuestion(state) = &mut pending.kind
            && *state != AsyncQuestionState::Answered
        {
            *state = AsyncQuestionState::Answered;
            pending.display = None;
            let event = self.event_for_active(DriverEvent::ServerRequestResolved {
                target: active.target.clone(),
                request_ref,
            })?;
            self.buffered_events.push_back(event);
        }
        Ok(())
    }

    pub(super) fn answer_async_question(
        &mut self,
        command: &RadioId,
        target: &TurnTarget,
        request: &OpaqueRef,
        answers: &[DriverQuestionAnswer],
    ) -> Result<DriverEventEnvelope, RadioError> {
        let state = self.submit_async_answer(command, target, request, answers)?;
        self.server_request_result(command, target, request, state)
    }

    pub(crate) fn current_async_question(
        &mut self,
        target: &TurnTarget,
        request: &OpaqueRef,
    ) -> Result<Option<(String, InteractiveQuestion)>, RadioError> {
        let Some(active) = self
            .active
            .clone()
            .filter(|active| active.target == *target)
        else {
            return Ok(None);
        };
        let open = |p: &&PendingRequest| {
            p.target == *target
                && matches!(
                    p.kind,
                    PendingRequestKind::AsyncQuestion(AsyncQuestionState::Open)
                )
        };
        let Some(pending) = self.pending.get(request).filter(open).cloned() else {
            return Ok(None);
        };
        let snapshot = self.current_question_snapshot(&active)?;
        let Some(items) = active_items(&snapshot, &active) else {
            return Ok(None);
        };
        let key = pending.upstream_id.as_str().unwrap_or_default();
        let Some((_, raw)) = items
            .iter()
            .flat_map(question_items)
            .find(|(id, _)| id == key)
        else {
            return Ok(None);
        };
        // The read also consumes live events and reconciles native replies.
        if !self.target_is_active(target)
            || self.pending.get(request).filter(open).is_none()
            || Digest::of_json(raw).ok().as_ref() != Some(&pending.content_digest)
        {
            return Ok(None);
        }
        Ok(Some((key.to_owned(), interactive(raw)?)))
    }

    fn submit_async_answer(
        &mut self,
        command: &RadioId,
        target: &TurnTarget,
        request: &OpaqueRef,
        answers: &[DriverQuestionAnswer],
    ) -> Result<DriverServerRequestState, RadioError> {
        use DriverServerRequestState::{Applied, Denied, Stale};
        let Some((key, question)) = self.current_async_question(target, request)? else {
            return Ok(Stale);
        };
        let thread = self.active_thread_ref()?;
        let [answer] = answers else {
            return Ok(Denied);
        };
        let [value] = answer.values.as_slice() else {
            return Ok(Denied);
        };
        if answer.question_id.as_str() != "answer" || value.as_str().trim().is_empty() {
            return Ok(Denied);
        }
        let payload = json!([QuestionReply {
            question_item_id: key.to_owned(),
            question: question.text.as_str().to_owned(),
            answer: value.as_str().to_owned()
        }]);
        let text = format!("{REPLY_START}\n{payload}\n{REPLY_END}");
        // Native user history owns resolution. Reserve the in-flight answer so
        // a lost steer response or replay cannot submit twice.
        self.pending
            .get_mut(request)
            .expect("revalidated pending question")
            .kind = PendingRequestKind::AsyncQuestion(AsyncQuestionState::Submitted);
        let result = self.request(
            "turn/steer",
            json!({"threadId":thread, "expectedTurnId":target.turn_ref,
            "clientUserMessageId":command, "input":[{"type":"text","text":text}]}),
        )?;
        Ok(if result["turnId"] == target.turn_ref.as_str() {
            Applied
        } else {
            Denied
        })
    }
}
