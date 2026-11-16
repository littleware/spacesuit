//! Reconcile native tasks into the existing provider attachments (WP-021 T004).
use super::*;

const SCAN_INTERVAL: Duration = Duration::from_secs(15);
const SCAN_TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Clone, Debug, Eq, PartialEq)]
struct Context {
    provider: HubProviderRegistration,
    project: HubProjectRoute,
    environment: HubEnvironmentRoute,
}

impl Context {
    fn current(&self, state: &HubState) -> bool {
        state.mode().enabled()
            && state.provider(&self.provider.provider_registration_id) == Some(&self.provider)
            && state.project(&self.project.project_id) == Some(&self.project)
            && state.environment(&self.environment.environment_id) == Some(&self.environment)
            && state.environment_ready(&self.environment.environment_id)
            && self.project.provider_registration_id == self.provider.provider_registration_id
            && self.environment.project_id == self.project.project_id
            && self
                .project
                .authorized_principals
                .contains(&self.provider.owner_user_id)
    }
}

struct Pending {
    context: Context,
    deadline: Arc<crate::hub_ssh::SshIoDeadline>,
    worker: Option<thread::JoinHandle<Result<Vec<DriverThreadRecord>, RadioError>>>,
}

impl Drop for Pending {
    fn drop(&mut self) {
        // Cancel blocked native I/O before joining; provider changes and Hub
        // shutdown must not leave an observation connection behind.
        let _ = self.deadline.arm(Instant::now());
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

#[derive(Default)]
pub(super) struct Discovery {
    pending: Option<Pending>,
    catalog: Option<(Context, VecDeque<DriverThreadRecord>)>,
    next_scan: BTreeMap<RadioId, Instant>,
}

impl Discovery {
    pub(super) fn reconcile(&mut self, state: &HubState) {
        if self
            .pending
            .as_ref()
            .is_some_and(|pending| !pending.context.current(state))
        {
            self.pending = None;
        }
        if self
            .catalog
            .as_ref()
            .is_some_and(|(context, _)| !context.current(state))
        {
            self.catalog = None;
        }
        self.next_scan
            .retain(|id, _| state.environment(id).is_some());
    }

    pub(super) fn step(
        &mut self,
        runtime: &mut HubRuntime,
        config: &HubConfig,
        provider_id: &RadioId,
        mut post_root: impl FnMut(&RadioId, &RadioId, &str) -> Result<RadioId, RadioError>,
    ) -> Result<(), RadioError> {
        self.reconcile(&runtime.state);
        if self.pending.as_ref().is_some_and(|pending| {
            pending
                .worker
                .as_ref()
                .is_some_and(thread::JoinHandle::is_finished)
        }) {
            let mut pending = self.pending.take().expect("finished catalog request");
            let result = pending.worker.take().expect("catalog worker").join();
            if let Ok(Ok(threads)) = result {
                self.catalog = Some((pending.context.clone(), threads.into()));
            }
        }
        if let Some((context, threads)) = &mut self.catalog {
            // Publish at most one task per pump. The existing per-task service
            // then reads/resumes this exact thread and supplies its current view.
            if let Some(record) = threads.pop_front() {
                attach_native_task(runtime, context, &record, &mut post_root)?;
                return Ok(());
            }
            self.catalog = None;
        }
        if self.pending.is_some() {
            return Ok(());
        }
        let Some(provider) = runtime.state.provider(provider_id) else {
            return Ok(());
        };
        let now = Instant::now();
        let context = runtime
            .state
            .environment_routes()
            .filter(|environment| {
                self.next_scan
                    .get(&environment.environment_id)
                    .is_none_or(|at| *at <= now)
            })
            .filter_map(|environment| {
                let project = runtime.state.project(&environment.project_id)?;
                let context = Context {
                    provider: provider.clone(),
                    project: project.clone(),
                    environment: environment.clone(),
                };
                context.current(&runtime.state).then_some(context)
            })
            .min_by_key(|context| {
                self.next_scan
                    .get(&context.environment.environment_id)
                    .copied()
            });
        let Some(context) = context else {
            return Ok(());
        };
        self.next_scan.insert(
            context.environment.environment_id.clone(),
            now + SCAN_INTERVAL,
        );
        let credentials = HubSshCredentialStore::open(&config.secrets_root)?;
        let deadline = Arc::new(crate::hub_ssh::SshIoDeadline::default());
        deadline
            .arm(now + SCAN_TIMEOUT)
            .map_err(|_| discovery_error())?;
        let worker_deadline = Arc::clone(&deadline);
        let environment = context.environment.clone();
        let worker = thread::Builder::new()
            .name("spacesuit-native-task-catalog".to_owned())
            .spawn(move || {
                let route_id = RadioId::new(format!("catalog:{}", environment.environment_id))?;
                inspect_hub_thread_catalog(
                    &credentials,
                    &environment,
                    &route_id,
                    &route_id,
                    Some(worker_deadline),
                )
            })
            .map_err(|_| discovery_error())?;
        self.pending = Some(Pending {
            context,
            deadline,
            worker: Some(worker),
        });
        Ok(())
    }
}

fn discovery_error() -> RadioError {
    radio_error(
        RadioErrorCode::DriverSession,
        true,
        "Native task discovery is unavailable",
    )
}

fn attach_native_task(
    runtime: &mut HubRuntime,
    context: &Context,
    record: &DriverThreadRecord,
    mut post_root: impl FnMut(&RadioId, &RadioId, &str) -> Result<RadioId, RadioError>,
) -> Result<(), RadioError> {
    if !context.current(&runtime.state) || record.state != DriverThreadState::Active {
        return Ok(());
    }
    let thread_id = RadioId::new(record.thread_ref.as_str())?;
    // Existing routes include archived/deleted tombstones. Discovery neither
    // replaces a provider conversation nor resurrects retired native work.
    if runtime.state.thread(&thread_id).is_some() {
        return Ok(());
    }
    let digest = Digest::of_json(&json!([
        &context.provider.provider_registration_id,
        &context.provider.installation_id,
        &context.project.project_channel_registration_id,
        &context.environment.environment_id,
        &thread_id,
    ]))
    .map_err(|_| discovery_error())?;
    let request_id = RadioId::new(format!(
        "native-task:{}",
        digest.as_str().trim_start_matches("sha256:")
    ))?;
    let attachment_for = |root: RadioId| -> Result<HubProviderAttachment, RadioError> {
        let candidate = ProviderRouteCandidate {
            provider: context.provider.identity(),
            owner_user_id: context.provider.owner_user_id.clone(),
            conversation_id: context.project.conversation_id.clone(),
            provider_thread_id: root.clone(),
            is_new_root: true,
        };
        Ok(HubProviderAttachment {
            input_after: None,
            provider_attachment_id: deterministic_attachment_id(
                &context.provider.provider_registration_id,
                &candidate,
            )?,
            project_id: context.project.project_id.clone(),
            environment_id: context.environment.environment_id.clone(),
            provider_registration_id: context.provider.provider_registration_id.clone(),
            conversation_id: context.project.conversation_id.clone(),
            provider_thread_id: root,
            principal_id: context.provider.owner_user_id.clone(),
            target: HubAttachmentTarget::Reserved {
                environment_route_generation: context.environment.route_generation,
            },
        })
    };
    // Check storage capacity and all core attachment invariants before posting.
    let mut checked = runtime.state.clone();
    checked.attach_existing_provider_root(
        attachment_for(request_id.clone())?,
        thread_id.clone(),
        record.thread_generation,
    )?;
    let title = record
        .title
        .as_ref()
        .map_or("Codex task", BoundedText::as_str);
    let text = format!(
        "{title}\nReply here to continue this task. It shares this environment's workspace with Codex."
    );
    let root = post_root(&context.project.conversation_id, &request_id, &text)?;
    let mut next = runtime.state.clone();
    next.attach_existing_provider_root(attachment_for(root)?, thread_id, record.thread_generation)?;
    runtime.commit(next)?;
    harden_state_files(runtime.store.root()).map_err(|_| {
        radio_error(
            RadioErrorCode::Storage,
            true,
            "Native task attachment permissions could not be restricted",
        )
    })
}

#[cfg(test)]
#[path = "hub_discovery_tests.rs"]
mod tests;
