use super::*;
use crate::OpaqueRef;

impl<D: CodexDriverPort> RadioController<D> {
    #[cfg(unix)]
    pub(crate) fn issue_question_submission(
        &mut self,
        locator: &OpaqueRef,
        request: &OpaqueRef,
        observed_at: &RadioTimestamp,
    ) -> Result<OpaqueRef, RadioError> {
        let eligible = self.core.owner_request_launcher(
            locator,
            crate::state::PendingOwnerRequestKind::Question,
            observed_at,
        );
        if eligible.is_none_or(|entry| entry.request_ref != *request) {
            return Err(RadioError::new(
                RadioErrorCode::Authority,
                false,
                "question is no longer open",
            ));
        }
        let token = self.spool.seal_interaction_correlation(request)?;
        let mut next = self.core.clone();
        next.register_question_submission(
            token.clone(),
            request.clone(),
            expires_at(observed_at, JOB_ADMISSION_TTL_SECONDS)?,
            observed_at,
        )?;
        self.state_store.write(&next)?;
        self.core = next;
        Ok(token)
    }

    pub(super) fn stage_async_question(
        &mut self,
        target: &TurnTarget,
        request: &OpaqueRef,
        questions: &[InteractiveQuestion],
        at: &RadioTimestamp,
    ) -> Result<Vec<ProviderOutboundEnvelope>, RadioError> {
        self.ensure_active_target(target)?;
        if let Some(card) = self
            .core
            .async_question_cards
            .values()
            .find(|card| !card.closed && card.request_ref == *request)
            && (self.core.has_question_interaction(&card.correlation)
                || self.core.has_question_submission(request))
        {
            return Ok(Vec::new());
        }
        let questions = provider_questions(questions)?;
        let previous = self.core.clone();
        let correlation = self.spool.seal_interaction_correlation(request)?;
        self.core.register_question_launcher(
            correlation.clone(),
            request.clone(),
            true,
            expires_at(at, JOB_ADMISSION_TTL_SECONDS)?,
        )?;
        let observation = stable_id("observation", &[correlation.as_str(), "async-question"])?;
        let presentation = stable_id("presentation", &[observation.as_str(), "async-question"])?;
        for card in self
            .core
            .async_question_cards
            .values_mut()
            .filter(|c| c.request_ref == *request)
        {
            card.closed = true;
        }
        self.core.async_question_cards.insert(
            presentation,
            crate::state::AsyncQuestionCard {
                request_ref: request.clone(),
                correlation: correlation.clone(),
                target: target.clone(),
                message_id: None,
                closed: false,
            },
        );
        match self.stage_observed_presentation(
            &observation,
            OutboundPresentation::RequestUserInput {
                interaction_correlation_ref: correlation,
                questions,
            },
            NotificationHint::Attention,
            at,
            "async-question",
        ) {
            Ok(envelope) => Ok(vec![envelope]),
            Err(error) => {
                self.core = previous;
                Err(error)
            }
        }
    }

    pub(super) fn close_async_question_cards(
        &mut self,
        at: &RadioTimestamp,
    ) -> Result<Vec<ProviderOutboundEnvelope>, RadioError> {
        let active = self.core.active_turn();
        let closing = self
            .core
            .async_question_cards
            .iter()
            .filter_map(|(id, card)| {
                let active = active.is_some_and(|turn| {
                    turn.turn_ref == card.target.turn_ref
                        && turn.turn_generation == card.target.turn_generation
                });
                (card.closed || !active)
                    .then(|| Some((id.clone(), card.message_id.clone()?)))
                    .flatten()
            })
            .collect::<Vec<_>>();
        let mut outbound = Vec::new();
        for (id, message_id) in closing {
            // Retire the receipt and stage the idempotent edit in the same journal write.
            let observation = stable_id("observation", &[id.as_str(), "question-closed"])?;
            let card = self
                .core
                .async_question_cards
                .remove(&id)
                .expect("selected card");
            match self.stage_observed_presentation(
                &observation,
                OutboundPresentation::QuestionClosed {
                    provider_message_id: message_id,
                },
                NotificationHint::None,
                at,
                "question-closed",
            ) {
                Ok(envelope) => outbound.push(envelope),
                Err(error) => {
                    self.core.async_question_cards.insert(id, card);
                    return Err(error);
                }
            }
        }
        Ok(outbound)
    }
}
