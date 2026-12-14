//! Best-effort idle observation and bounded preparation for the lifecycle owner.
//! No conversation content is retained. Independent client requests can race the
//! final idle check; only the upstream non-escalating drain handles that race.
use spacesuit_core::backend::{RuntimeProvider, RuntimeResources};
use spacesuit_core::codex::DrainIdentity;
pub(crate) use spacesuit_core::codex::PreparedPackage;
use std::{
    collections::BTreeMap,
    path::PathBuf,
    sync::mpsc::{self, Receiver, TryRecvError},
    thread,
    time::{Duration, Instant},
};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use spacesuit_core::{
    codex::{CodexError, CodexErrorCode},
    configuration::Digest,
    host_control::{HostControlError, Id},
};

use crate::{
    AppServerProcess, CodexRuntimeIdentity, DockerResourceSet, codex_preparation,
    codex_update::{OfficialCodexRelease, is_newer},
    runtime_control::EnvironmentReadinessRegistration,
};

const MAX_THREADS: usize = 64;
pub(crate) const POLL_INTERVAL: Duration = Duration::from_secs(2);
const MAX_OBSERVATION_GAP: Duration = Duration::from_secs(15);

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct UpdateNotice {
    pub previous_release: String,
    pub release: String,
    pub threads: Vec<String>,
}

impl UpdateNotice {
    fn message(&self) -> Result<String, &'static str> {
        if [&self.previous_release, &self.release].iter().any(|value| {
            value.is_empty()
                || value.len() > 64
                || !value
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'-' | b'+'))
        }) {
            return Err("update notice has an invalid version");
        }
        Ok(format!(
            "Spacesuit: Codex updated from {} to {}. Your conversation is ready to continue.",
            self.previous_release, self.release
        ))
    }

    fn command(&self) -> Result<String, &'static str> {
        Ok(format!("printf '%s\\n' '{}'", self.message()?))
    }
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct EnvironmentUpdate {
    pub prepared: Option<PreparedPackage>,
    pub drain: Option<DrainIdentity>,
    pub restoring: Option<CodexRuntimeIdentity>,
    pub notice: Option<UpdateNotice>,
    pub reason: Option<String>,
    pub manual: bool,
    pub attempted: Option<Digest>,
}

impl EnvironmentUpdate {
    pub fn validate(&self) -> Result<(), HostControlError> {
        if self.reason.as_ref().is_some_and(|value| value.len() > 256)
            || self
                .prepared
                .as_ref()
                .is_some_and(|value| !value.release.valid())
            || self
                .drain
                .as_ref()
                .is_some_and(|value| value.proxies.len() > 128)
            || self.notice.as_ref().is_some_and(|value| {
                value.threads.len() > MAX_THREADS
                    || value.command().is_err()
                    || value.threads.iter().any(|id| !valid_thread_id(id))
            })
        {
            return Err(HostControlError::provider_contract_mismatch());
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Activation {
    pub package: PreparedPackage,
    pub process: AppServerProcess,
    pub activity: Digest,
    pub threads: Vec<String>,
    pub policy: Digest,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Activity {
    pub process: AppServerProcess,
    pub fingerprint: Digest,
    pub threads: Vec<String>,
}

pub(crate) fn observe<P: RuntimeProvider + ?Sized>(
    provider: &mut P,
    resources: &P::ResourceSet,
    process: &AppServerProcess,
) -> Result<Activity, &'static str> {
    let lifetime = provider
        .process_lifetime(resources, process)
        .map_err(observation_failure)?;
    let mut unavailable = "Codex activity transport is unavailable; the idle interval will restart";
    let mut activity = crate::app_server_session(provider, resources, process, |request| {
        observe_using(process, request).map_err(|reason| {
            unavailable = reason;
            spacesuit_core::codex::CodexError::new(
                spacesuit_core::codex::CodexErrorCode::TransportLost,
                true,
                reason,
            )
        })
    })
    .map_err(|_| unavailable)?;
    if provider
        .process_lifetime(resources, process)
        .map_err(observation_failure)?
        != lifetime
    {
        return Err("the serving Codex process changed");
    }
    activity.fingerprint =
        Digest::of_json(&json!({"activity":activity.fingerprint,"lifetime":lifetime}))
            .map_err(|_| "Codex activity identity could not be verified")?;
    Ok(activity)
}

fn observation_failure(failure: spacesuit_core::backend::ProviderFailure) -> &'static str {
    // Provider diagnostics are static, redacted reasons, never upstream data.
    failure.diagnostic.map_or(
        "the serving Codex process could not be verified",
        |diagnostic| diagnostic.detail,
    )
}

fn observe_using(
    process: &AppServerProcess,
    request: &mut dyn FnMut(&str, &Value) -> Result<Value, spacesuit_core::codex::CodexError>,
) -> Result<Activity, &'static str> {
    const INCOMPLETE: &str =
        "Codex activity observation is incomplete; the idle interval will restart";
    let mut list = || {
        let response = request("thread/loaded/list", &json!({"limit":MAX_THREADS}))
            .map_err(|_| "Codex loaded threads could not be read")?;
        let mut ids = response
            .get("data")
            .and_then(Value::as_array)
            .ok_or(INCOMPLETE)?
            .iter()
            .map(|id| {
                id.as_str()
                    .filter(|id| valid_thread_id(id))
                    .map(str::to_owned)
                    .ok_or(INCOMPLETE)
            })
            .collect::<Result<Vec<_>, _>>()?;
        if ids.len() > MAX_THREADS
            || response
                .get("nextCursor")
                .is_some_and(|value| !value.is_null())
        {
            return Err(INCOMPLETE);
        }
        ids.sort();
        if ids.windows(2).any(|pair| pair[0] == pair[1]) {
            return Err(INCOMPLETE);
        }
        Ok(ids)
    };
    let ids = list()?;
    let mut stamps = Vec::with_capacity(ids.len());
    for id in &ids {
        let response = request("thread/read", &json!({"threadId":id,"includeTurns":false}))
            .map_err(|_| "Codex thread activity could not be read")?;
        let thread = response.get("thread").ok_or(INCOMPLETE)?;
        if thread.pointer("/status/type").and_then(Value::as_str) != Some("idle") {
            return Err(
                "Codex has active or unavailable thread activity; the idle interval will restart",
            );
        }
        let updated = thread
            .get("updatedAt")
            .and_then(Value::as_i64)
            .ok_or(INCOMPLETE)?;
        let terminals = request(
            "thread/backgroundTerminals/list",
            &json!({"threadId":id,"limit":100}),
        )
        .map_err(|_| "Codex background commands could not be read")?;
        if !terminals
            .get("data")
            .and_then(Value::as_array)
            .is_some_and(Vec::is_empty)
            || terminals
                .get("nextCursor")
                .is_some_and(|value| !value.is_null())
        {
            return Err(
                "Codex has active or unavailable background commands; the idle interval will restart",
            );
        }
        stamps.push((id, updated));
    }
    let final_list = request("thread/loaded/list", &json!({"limit":MAX_THREADS}))
        .map_err(|_| "Codex loaded threads could not be read")?;
    let mut final_ids = final_list
        .get("data")
        .and_then(Value::as_array)
        .ok_or(INCOMPLETE)?
        .iter()
        .map(|id| id.as_str().map(str::to_owned).ok_or(INCOMPLETE))
        .collect::<Result<Vec<_>, _>>()?;
    final_ids.sort();
    if final_ids != ids
        || final_list
            .get("nextCursor")
            .is_some_and(|value| !value.is_null())
    {
        return Err("Codex loaded threads changed; the idle interval will restart");
    }
    let fingerprint =
        Digest::of_json(&json!({"process":process,"threads":stamps})).map_err(|_| INCOMPLETE)?;
    Ok(Activity {
        process: process.clone(),
        fingerprint,
        threads: ids,
    })
}

fn valid_thread_id(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 128
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
}

fn notify<P: RuntimeProvider + ?Sized>(
    provider: &mut P,
    resources: &P::ResourceSet,
    process: &AppServerProcess,
    notice: &UpdateNotice,
) -> Result<Option<Vec<String>>, &'static str> {
    let command = notice.command()?;
    let message = notice.message()?;
    // The notice identifies the installed release, including after a live swap.
    let paged = is_newer("0.172.0", &notice.release) == Some(false);
    crate::app_server_session(provider, resources, process, |request| {
        let mut threads = notice.threads.clone();
        if threads.is_empty() {
            let loaded = request("thread/loaded/list", &json!({"limit":MAX_THREADS}))?;
            threads = loaded
                .get("data")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .filter(|id| valid_thread_id(id))
                .take(MAX_THREADS)
                .map(str::to_owned)
                .collect();
            if threads.is_empty() {
                return Ok(None);
            }
        }
        let mut remaining = Vec::new();
        for id in &threads {
            if !notify_thread(request, id, paged, &message, &command)? {
                remaining.push(id.clone());
            }
        }
        Ok(Some(remaining))
    })
    .map_err(|_| "Codex was updated; its completion notice is awaiting delivery on reconnect")
}

fn notify_thread(
    request: &mut dyn FnMut(&str, &Value) -> Result<Value, CodexError>,
    id: &str,
    paged: bool,
    message: &str,
    command: &str,
) -> Result<bool, CodexError> {
    // Fetching all turns on resume would exceed the transport limit before
    // paging can start. Resume attaches the thread without running the model.
    let mut params = json!({"threadId":id});
    if paged {
        params["excludeTurns"] = json!(true);
    }
    let resumed = request("thread/resume", &params)?;
    if resumed["thread"]["status"]["type"] != "idle" {
        return Ok(false);
    }
    if notice_recorded(request, id, paged, message)? {
        return Ok(true);
    }
    // A new turn can begin while checking the older pages.
    let current = request("thread/read", &json!({"threadId":id,"includeTurns":false}))?;
    if current["thread"]["status"]["type"] != "idle" {
        return Ok(false);
    }
    request(
        "thread/shellCommand",
        &json!({"threadId":id,"command":command}),
    )?;
    notice_recorded(request, id, paged, message)
}

fn notice_recorded(
    request: &mut dyn FnMut(&str, &Value) -> Result<Value, CodexError>,
    id: &str,
    paged: bool,
    message: &str,
) -> Result<bool, CodexError> {
    let incomplete = || {
        CodexError::new(
            CodexErrorCode::Incompatible,
            true,
            "incomplete Codex notice history",
        )
    };
    if !paged {
        let history = request("thread/read", &json!({"threadId":id,"includeTurns":true}))?;
        for turn in history["thread"]["turns"]
            .as_array()
            .ok_or_else(incomplete)?
        {
            let items = turn["items"].as_array().ok_or_else(incomplete)?;
            if items.iter().any(|item| is_notice(item, message)) {
                return Ok(true);
            }
        }
        return Ok(false);
    }

    // Confirm a fresh notice on the newest page. A lost acknowledgement
    // can be anywhere in the retained thread.
    let mut params = json!({"threadId":id,"sortDirection":"desc","limit":100});
    let mut cursors = std::collections::BTreeSet::new();
    loop {
        let page = request("thread/items/list", &params)?;
        let entries = page["data"].as_array().ok_or_else(incomplete)?;
        for entry in entries {
            let item = &entry["item"];
            if !item["type"].is_string() {
                return Err(incomplete());
            }
            if is_notice(item, message) {
                return Ok(true);
            }
        }
        match page.get("nextCursor") {
            Some(Value::Null) => return Ok(false),
            Some(Value::String(next)) if !next.is_empty() && cursors.insert(next.clone()) => {
                params["cursor"] = json!(next);
            }
            _ => return Err(incomplete()),
        }
    }
}

fn is_notice(item: &Value, message: &str) -> bool {
    item["type"] == "commandExecution"
        && item["source"] == "userShell"
        && item["aggregatedOutput"]
            .as_str()
            .is_some_and(|output| output.trim_end_matches('\n') == message)
        && item["exitCode"].as_i64() == Some(0)
        && item["status"] == "completed"
}

struct IdleWindow {
    policy: Digest,
    activity: Activity,
    since: Instant,
    last: Instant,
}

pub(crate) struct Worker<R: RuntimeResources = DockerResourceSet> {
    receiver: Option<Receiver<Event<R>>>,
    pub cursor: Option<Id>,
    pub next_poll: Option<Instant>,
    idle: BTreeMap<Id, IdleWindow>,
}

pub(crate) struct Work<R: RuntimeResources = DockerResourceSet> {
    pub resources: R,
    pub readiness: EnvironmentReadinessRegistration,
    pub policy: Digest,
    pub kind: WorkKind,
}

pub(crate) enum WorkKind {
    Stage(OfficialCodexRelease, PathBuf),
    Observe,
    Notice(UpdateNotice),
}

pub(crate) enum WorkResult {
    Staged(PreparedPackage),
    Ineligible,
    Observed(Activity),
    Notified(Option<Vec<String>>),
}

pub(crate) struct Event<R: RuntimeResources = DockerResourceSet> {
    pub work: Work<R>,
    pub started: Instant,
    pub candidate_checked: bool,
    pub result: Result<WorkResult, &'static str>,
}

impl<R: RuntimeResources> Default for Worker<R> {
    fn default() -> Self {
        Self {
            receiver: None,
            cursor: None,
            next_poll: None,
            idle: BTreeMap::new(),
        }
    }
}

impl<R: RuntimeResources> Worker<R> {
    pub fn next_environment<'a>(
        &self,
        environments: impl Iterator<Item = &'a Id> + Clone,
    ) -> Option<Id> {
        // Finish one continuous idle observation before rotating. A full scan
        // can exceed the observation gap even when every environment is idle.
        environments
            .clone()
            .find(|id| self.idle.contains_key(*id))
            .or_else(|| {
                environments
                    .clone()
                    .find(|id| self.cursor.as_ref().is_none_or(|after| *id > after))
            })
            .or_else(|| environments.clone().next())
            .cloned()
    }

    pub fn retain_environments(&mut self, exists: impl Fn(&Id) -> bool) {
        self.idle.retain(|id, _| exists(id));
    }
    pub fn reset(&mut self, environment: &Id) {
        self.idle.remove(environment);
    }

    pub fn idle_for(
        &mut self,
        environment: &Id,
        policy: &Digest,
        activity: Activity,
        now: Instant,
    ) -> Duration {
        let previous = self.idle.get(environment);
        if previous.is_some_and(|previous| {
            previous.policy != *policy
                || previous.activity != activity
                || now.saturating_duration_since(previous.last) > MAX_OBSERVATION_GAP
        }) {
            // New activity releases the slot so a busy environment cannot
            // prevent others from completing their idle interval.
            self.idle.remove(environment);
            return Duration::ZERO;
        }
        if previous.is_none() {
            self.idle.insert(
                environment.clone(),
                IdleWindow {
                    policy: policy.clone(),
                    activity,
                    since: now,
                    last: now,
                },
            );
            Duration::ZERO
        } else {
            let previous = self
                .idle
                .get_mut(environment)
                .expect("observed idle window");
            previous.last = now;
            now.saturating_duration_since(previous.since)
        }
    }

    pub fn busy(&self) -> bool {
        self.receiver.is_some()
    }

    pub fn start(
        &mut self,
        mut provider: Box<dyn RuntimeProvider<ResourceSet = R>>,
        work: Work<R>,
    ) -> Result<(), HostControlError> {
        if self.busy() {
            return Err(HostControlError::backend_failure(true));
        }
        let (sender, receiver) = mpsc::sync_channel(1);
        let started = Instant::now();
        thread::Builder::new().name("codex-environment-preparation".to_owned()).spawn(move || {
            let mut candidate_checked = false;
            let result = (|| {
                // Package/process inspection can execute provider commands. It
                // belongs to this existing worker, never the Controller tick.
                let (current, process) = provider
                    .inspect_app_server_runtime(&work.resources, &work.readiness.app_server_instance_id)
                    .map_err(|_| "the serving Codex process could not be observed")?;
                let process = process.filter(|process| {
                    work.readiness.matches_process(&work.resources, process, work.readiness.app_server_process_generation)
                        && current.primary_container_id == process.primary_container_id
                        && current.runtime_digest == process.runtime_digest
                }).ok_or("the serving Codex identity changed; preparation was deferred")?;
                match &work.kind {
                    WorkKind::Stage(release, root) => {
                        candidate_checked = true;
                        if current.architecture != release.architecture
                            || is_newer(&release.release, &current.release) != Some(true)
                        {
                            return Ok(WorkResult::Ineligible);
                        }
                        let package = PreparedPackage { current, release: release.clone() };
                        let archive = codex_preparation::read_archive(root, release)
                            .map_err(|_| "the verified Codex archive is unavailable")?;
                        provider.prepare_runtime_package(&work.resources, &package, archive)
                            .map_err(|_| "Codex package preparation failed; the serving runtime is unchanged")?;
                        Ok(WorkResult::Staged(package))
                    }
                    WorkKind::Observe => observe(provider.as_mut(), &work.resources, &process).map(WorkResult::Observed),
                    WorkKind::Notice(notice) => notify(provider.as_mut(), &work.resources, &process, notice).map(WorkResult::Notified),
                }
            })();
            let _ = sender.send(Event { work, started, candidate_checked, result });
        }).map_err(|_| HostControlError::backend_failure(true))?;
        self.receiver = Some(receiver);
        Ok(())
    }

    pub fn poll(&mut self) -> Result<Option<Event<R>>, HostControlError> {
        let Some(receiver) = &self.receiver else {
            return Ok(None);
        };
        match receiver.try_recv() {
            Ok(event) => {
                self.receiver = None;
                Ok(Some(event))
            }
            Err(TryRecvError::Empty) => Ok(None),
            Err(TryRecvError::Disconnected) => {
                self.receiver = None;
                self.idle.clear();
                Err(HostControlError::backend_failure(true))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn process() -> AppServerProcess {
        AppServerProcess {
            app_server_instance_id: Id::new("server-1").unwrap(),
            process_generation: 1,
            primary_container_id: Id::new("container-1").unwrap(),
            socket_path: "/run/spacesuit/app-server/test.sock".into(),
            pid: Some(42),
            running: true,
            runtime_digest: Digest::of_text("working"),
        }
    }

    // TC-ACC-HOST-CONTROL-003: time alone cannot make an incomplete, busy, or
    // changed observation qualify. All loaded threads participate.
    #[test]
    fn codex_idle_observation_requires_complete_idle_threads_and_no_background_commands() {
        for (status, terminals, timestamp, expected) in [
            ("idle", json!([]), json!(100), true),
            ("active", json!([]), json!(100), false),
            ("systemError", json!([]), json!(100), false),
            ("idle", json!([{"status":"running"}]), json!(100), false),
            ("idle", json!([]), Value::Null, false),
        ] {
            let observed = observe_using(&process(), &mut |method, params| {
                Ok(match method {
                    "thread/loaded/list" => {
                        json!({"data":["thread-1","thread-2"],"nextCursor":null})
                    }
                    "thread/read" => {
                        json!({"thread":{"status":{"type":if params["threadId"] == "thread-2" {status} else {"idle"}},"updatedAt":timestamp}})
                    }
                    "thread/backgroundTerminals/list" => {
                        json!({"data":terminals,"nextCursor":null})
                    }
                    _ => panic!("unexpected activity request"),
                })
            });
            assert_eq!(observed.is_ok(), expected);
        }
        let mut lists = 0;
        assert!(
            observe_using(&process(), &mut |method, _| Ok(match method {
                "thread/loaded/list" => {
                    lists += 1;
                    json!({"data":if lists == 1 {vec![]} else {vec!["thread-new"]}})
                }
                _ => panic!("unexpected request"),
            }))
            .is_err()
        );
    }

    // TC-ACC-HOST-CONTROL-003: registration count and repeated activity in one
    // environment must not prevent idle environments from qualifying.
    #[test]
    fn codex_idle_updates_progress_across_many_environments_with_new_activity() {
        let mut worker = Worker::<DockerResourceSet>::default();
        let environments: Vec<_> = (0..10)
            .map(|index| Id::new(format!("environment-{index}")).unwrap())
            .collect();
        let policy = Digest::of_text("policy");
        let now = Instant::now();
        let mut updated = std::collections::BTreeSet::new();
        for poll in 0..320 {
            let id = worker.next_environment(environments.iter()).unwrap();
            worker.cursor = Some(id.clone());
            if id == environments[0] || updated.contains(&id) {
                worker.reset(&id);
                continue;
            }
            let elapsed = worker.idle_for(
                &id,
                &policy,
                Activity {
                    process: process(),
                    fingerprint: Digest::of_text(&if id == environments[1] {
                        format!("new-work-{poll}")
                    } else {
                        id.to_string()
                    }),
                    threads: vec![],
                },
                now + POLL_INTERVAL * poll,
            );
            if elapsed >= Duration::from_secs(60) {
                updated.insert(id.clone());
                worker.reset(&id);
            }
        }
        assert_eq!(updated, environments[2..].iter().cloned().collect());
    }

    #[test]
    fn codex_idle_interval_resets_on_activity_policy_gaps_and_restart() {
        let mut worker = Worker::<DockerResourceSet>::default();
        let id = Id::new("environment-1").unwrap();
        let policy = Digest::of_text("policy-1");
        let mut activity = Activity {
            process: process(),
            fingerprint: Digest::of_text("idle-1"),
            threads: vec![],
        };
        let now = Instant::now();
        for second in 0..=60 {
            assert_eq!(
                worker.idle_for(
                    &id,
                    &policy,
                    activity.clone(),
                    now + Duration::from_secs(second)
                ),
                Duration::from_secs(second)
            );
        }
        activity.fingerprint = Digest::of_text("completed-new-turn");
        assert_eq!(
            worker.idle_for(
                &id,
                &policy,
                activity.clone(),
                now + Duration::from_secs(61)
            ),
            Duration::ZERO
        );
        let changed = Digest::of_text("policy-2");
        assert_eq!(
            worker.idle_for(
                &id,
                &changed,
                activity.clone(),
                now + Duration::from_secs(62)
            ),
            Duration::ZERO
        );
        assert_eq!(
            worker.idle_for(
                &id,
                &changed,
                activity.clone(),
                now + Duration::from_secs(90)
            ),
            Duration::ZERO
        );
        worker.reset(&id);
        assert_eq!(
            worker.idle_for(
                &id,
                &changed,
                activity.clone(),
                now + Duration::from_secs(91)
            ),
            Duration::ZERO
        );
        assert_eq!(
            Worker::<DockerResourceSet>::default().idle_for(
                &id,
                &changed,
                activity,
                now + Duration::from_secs(200)
            ),
            Duration::ZERO
        );
    }

    // TC-ACC-HOST-CONTROL-003: reconnect must reconcile the complete history
    // before issuing another shell command.
    #[test]
    fn codex_notice_reconciles_an_older_page_without_replay() {
        let mut request = |method: &str, params: &Value| {
            assert_eq!(params["threadId"], "thread");
            Ok(match method {
                "thread/resume" => {
                    assert_eq!(params["excludeTurns"], true);
                    json!({"thread":{"status":{"type":"idle"}}})
                }
                "thread/items/list" if params.get("cursor").is_none() => {
                    assert_eq!(params["sortDirection"], "desc");
                    json!({"data":[{"item":{"type":"agentMessage"}}],"nextCursor":"older"})
                }
                "thread/items/list" => {
                    assert_eq!(params["cursor"], "older");
                    json!({"data":[{"item":{"type":"commandExecution","source":"userShell",
                        "aggregatedOutput":"done\n","exitCode":0,"status":"completed"}}],"nextCursor":null})
                }
                _ => panic!("unexpected {method}"),
            })
        };
        assert!(notify_thread(&mut request, "thread", true, "done", "printf done").unwrap());
    }

    #[test]
    fn codex_notice_defers_on_incomplete_history_or_a_repeated_cursor() {
        for page in [
            json!({"data":[]}),
            json!({"data":[{}],"nextCursor":null}),
            json!({"data":[],"nextCursor":"cycle"}),
        ] {
            let mut reads = 0;
            let mut request = |method: &str, _: &Value| {
                Ok(match method {
                    "thread/resume" => json!({"thread":{"status":{"type":"idle"}}}),
                    "thread/items/list" => {
                        reads += 1;
                        assert!(reads <= 2);
                        page.clone()
                    }
                    _ => panic!("unexpected {method}"),
                })
            };
            assert!(notify_thread(&mut request, "thread", true, "done", "printf done").is_err());
        }
    }

    #[test]
    fn codex_notice_rechecks_idle_and_confirms_the_new_item() {
        for idle in [false, true] {
            let mut commands = 0;
            let mut request = |method: &str, params: &Value| {
                Ok(match method {
                    "thread/resume" => json!({"thread":{"status":{"type":"idle"}}}),
                    "thread/items/list" if commands == 0 => json!({"data":[],"nextCursor":null}),
                    "thread/read" => {
                        assert_eq!(params["includeTurns"], false);
                        json!({"thread":{"status":{"type":if idle {"idle"} else {"active"}}}})
                    }
                    "thread/shellCommand" => {
                        assert!(idle);
                        commands += 1;
                        json!({})
                    }
                    "thread/items/list" => json!({"data":[{"item":{"type":"commandExecution",
                        "source":"userShell","aggregatedOutput":"done","exitCode":0,"status":"completed"}}],
                        "nextCursor":"older"}),
                    _ => panic!("unexpected {method}"),
                })
            };
            assert_eq!(
                notify_thread(&mut request, "thread", true, "done", "printf done").unwrap(),
                idle
            );
            assert_eq!(commands, u32::from(idle));
        }
    }

    #[test]
    fn codex_notice_reconciles_only_its_completed_fixed_command() {
        let notice = UpdateNotice {
            previous_release: "0.157.0".into(),
            release: "0.160.0".into(),
            threads: vec![],
        };
        let message = notice.message().unwrap();
        for (status, expected) in [
            ("completed", true),
            ("inProgress", false),
            ("failed", false),
        ] {
            let history = json!({"thread":{"turns":[{"items":[{"type":"commandExecution","source":"userShell","aggregatedOutput":format!("{message}\n"),"exitCode":0,"status":status}]}]}});
            assert_eq!(
                notice_recorded(
                    &mut |method, params| {
                        assert_eq!(method, "thread/read");
                        assert_eq!(params["includeTurns"], true);
                        Ok(history.clone())
                    },
                    "thread",
                    false,
                    &message
                )
                .unwrap(),
                expected
            );
        }
        assert!(!is_notice(
            &json!({"type":"agentMessage","text":message}),
            &message
        ));
        assert!(
            UpdateNotice {
                release: "$(id)".into(),
                ..notice
            }
            .command()
            .is_err()
        );
    }
}
