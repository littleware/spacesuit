use super::*;

// The version in the initialize reply identifies the running app-server. The
// package recorded at environment creation can predate an in-place update.
pub(super) fn supports_paging(initialize: &Value) -> bool {
    let Some(version) = initialize["userAgent"]
        .as_str()
        // The first client can give the server a multi-word product name.
        .and_then(|ua| ua.split_once('/'))
        .and_then(|(_, suffix)| suffix.split_whitespace().next())
    else {
        return false;
    };
    let mut fields = version.split('.');
    let major = fields.next().and_then(|field| field.parse::<u32>().ok());
    let minor = fields.next().and_then(|field| field.parse::<u32>().ok());
    matches!(
        (major, minor),
        (Some(1..), Some(_)) | (Some(0), Some(172..))
    )
}

fn invalid_history() -> RadioError {
    driver_error(
        RadioErrorCode::DriverConflict,
        false,
        "native thread history page is incomplete or inconsistent",
    )
}

impl NativeCodexDriver {
    pub(super) fn request_paged_thread(
        &mut self,
        method: &'static str,
        mut params: Value,
    ) -> Result<Value, RadioError> {
        let thread = opaque_at(&params, "/threadId", "history request omitted its thread")?;
        if method == "thread/resume" {
            params["excludeTurns"] = json!(true);
        } else {
            params["includeTurns"] = json!(false);
        }
        let mut response = self.request_with_timeout(method, params, RESPONSE_TIMEOUT)?;
        self.validate_thread_identity(&response, &thread, method)?;
        let mut turns = Vec::new();
        let mut ids = BTreeSet::new();
        self.history_pages(
            "thread/turns/list",
            json!({"threadId":thread,"itemsView":"notLoaded"}),
            |turn| {
                let id = turn["id"]
                    .as_str()
                    .filter(|value| !value.is_empty())
                    .ok_or_else(invalid_history)?;
                if !ids.insert(id.to_owned()) || turn["itemsView"] != "notLoaded" {
                    return Err(invalid_history());
                }
                turns.push(turn);
                Ok(())
            },
        )?;
        for turn in &mut turns {
            let id = turn["id"].as_str().ok_or_else(invalid_history)?;
            turn["items"] = Value::Array(self.read_turn_items(&thread, id)?);
            turn.as_object_mut()
                .ok_or_else(invalid_history)?
                .remove("itemsView");
        }
        response["thread"]["turns"] = Value::Array(turns);
        Ok(response)
    }

    pub(super) fn read_turn_items(
        &mut self,
        thread: &OpaqueRef,
        id: &str,
    ) -> Result<Vec<Value>, RadioError> {
        let mut items = Vec::new();
        self.history_pages(
            "thread/items/list",
            json!({"threadId":thread,"turnId":id,
            "deferOutput":{"commandExecution":true,"mcpToolCall":true}}),
            |mut entry| {
                if entry["turnId"] != id || !entry["item"].is_object() {
                    return Err(invalid_history());
                }
                let item = entry["item"].take();
                match item["type"].as_str().ok_or_else(invalid_history)? {
                    "userMessage" | "agentMessage" | "contextCompaction" => items.push(item),
                    "functionCallOutput"
                        if item["namespace"] == "spacesuit_collaboration"
                            && item["name"] == "inbox" =>
                    {
                        items.push(item)
                    }
                    // The conversation reader needs to know that a later item
                    // sealed an earlier message. It never consumes tool output.
                    _ if items.last().is_some_and(|i| !i.is_null()) => items.push(Value::Null),
                    _ => {}
                }
                Ok(())
            },
        )?;
        Ok(items)
    }

    /// Read the latest turn header and items belonging to that turn only. A
    /// partial snapshot must never enter full-conversation recovery.
    pub(super) fn current_question_snapshot(
        &mut self,
        active: &ActiveDriverTurn,
    ) -> Result<Value, RadioError> {
        let thread = &active.thread_ref;
        if !self.paged_history {
            return self.request(
                "thread/read",
                json!({"threadId":thread,"includeTurns":true}),
            );
        }
        let mut response = self.request_with_timeout(
            "thread/read",
            json!({"threadId":thread,"includeTurns":false}),
            RESPONSE_TIMEOUT,
        )?;
        self.validate_thread_identity(&response, thread, "thread/read")?;
        let mut page = self.request_with_timeout(
            "thread/turns/list",
            json!({"threadId":thread,"itemsView":"notLoaded","sortDirection":"desc","limit":1}),
            RESPONSE_TIMEOUT,
        )?;
        let Value::Array(mut turns) = page["data"].take() else {
            return Err(invalid_history());
        };
        if turns.len() > 1 || page.get("nextCursor").is_none() {
            return Err(invalid_history());
        }
        if let Some(turn) = turns.first_mut()
            && turn["id"] == active.target.turn_ref.as_str()
            && turn["status"] == "inProgress"
        {
            if turn["itemsView"] != "notLoaded" {
                return Err(invalid_history());
            }
            turn["items"] =
                Value::Array(self.read_turn_items(thread, active.target.turn_ref.as_str())?);
        }
        response["thread"]["turns"] = Value::Array(turns);
        self.observe_async_snapshot(&response)?;
        Ok(response)
    }

    fn history_pages(
        &mut self,
        method: &'static str,
        mut params: Value,
        mut consume: impl FnMut(Value) -> Result<(), RadioError>,
    ) -> Result<(), RadioError> {
        params["sortDirection"] = json!("asc");
        params["limit"] = json!(100);
        let mut cursors = BTreeSet::new();
        loop {
            let mut page = self.request_with_timeout(method, params.clone(), RESPONSE_TIMEOUT)?;
            if page.get("nextCursor").is_none() {
                return Err(invalid_history());
            }
            let cursor = optional_cursor(&page, "nextCursor").map_err(|_| invalid_history())?;
            let Value::Array(rows) = page["data"].take() else {
                return Err(invalid_history());
            };
            for row in rows {
                consume(row)?;
            }
            let Some(next) = cursor else {
                return Ok(());
            };
            if !cursors.insert(next.clone()) {
                return Err(invalid_history());
            }
            params["cursor"] = Value::String(next);
        }
    }
}
