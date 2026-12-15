//! Socket I/O never owns Controller state. One execution loop serializes all
//! durable work, while connections read a bounded committed capability view.
use std::{
    io::{self, Read, Write},
    net::{SocketAddr, TcpListener},
    os::unix::net::{UnixListener, UnixStream},
    sync::{
        Arc, RwLock, Weak,
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc::{self, Receiver, SyncSender},
    },
    thread,
    time::{Duration, Instant},
};

use spacesuit_core::backend::{LaunchProgressEvent, LaunchProgressObserver};
use spacesuit_core::runtime_control::{
    FreshOutcome, FreshReceipt, FreshWaitLease, RuntimeControllerCapabilitySnapshot,
    RuntimeControllerOutcome, private_tls::ControlTlsAcceptor,
};

use super::*;

const LIVE_AUTH_POLL_INTERVAL: Duration = Duration::from_secs(10);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum ServiceSurvey {
    Retained,
    LiveAuthentication,
}

impl ServiceSurvey {
    fn due(now: Instant, retained: &QuietInterval, live_auth: &QuietInterval) -> Option<Self> {
        if now >= retained.due {
            Some(Self::Retained)
        } else if now >= live_auth.due {
            Some(Self::LiveAuthentication)
        } else {
            None
        }
    }
}

const CONNECTION_LIMIT: usize = 32;
const QUEUE_LIMIT: usize = 2 * CONNECTION_LIMIT;
const IO_TIMEOUT: Duration = Duration::from_secs(5);
const WAIT_TIMEOUT: Duration = Duration::from_secs(90);
const DISCONNECT_CHECK: Duration = Duration::from_millis(100);
enum Work<R: RuntimeResources = spacesuit_provider_docker::DockerResourceSet> {
    Control(
        RuntimeControllerControlRequest,
        SyncSender<RuntimeControllerControlResponse>,
    ),
    Admin(Box<ControllerAdminRequest<R>>, SyncSender<AdminReply<R>>),
    ListenerFailed(io::Error),
}

impl<R: RuntimeResources> Work<R> {
    fn resets_recovery_quiet_period(&self) -> bool {
        // Native clients observe connections repeatedly while they work. Reads
        // keep queue priority without starving retained-service/security checks.
        !matches!(self, Self::Admin(request, _) if matches!(
            request.as_ref(), ControllerAdminRequest::EnvironmentConnection { .. }
        ))
    }
}

enum AdminReply<R: RuntimeResources = spacesuit_provider_docker::DockerResourceSet> {
    Complete(Box<ControllerAdminResponse<R>>),
    Waiting {
        lease: Arc<FreshWaitLease>,
        completion: Receiver<ControllerAdminResponse<R>>,
    },
    LaunchWaiting {
        pending: Box<FreshReceipt>,
        completion: Receiver<ControllerAdminResponse<R>>,
        live: Arc<()>,
    },
}

struct Published<R: RuntimeResources = spacesuit_provider_docker::DockerResourceSet> {
    capability: Result<RuntimeControllerCapabilitySnapshot, RuntimeControllerControlFailure>,
    // A snapshot must not extend connection authority or retain a true liveness
    // bit while a provider blocks the next publication.
    lease: Weak<FreshWaitLease>,
    native_environments: std::collections::BTreeSet<Id>,
    launch: Option<spacesuit_core::runtime_control::FreshReceipt>,
    launch_progress: Option<LaunchProgressEvent>,
    launch_progress_active: Arc<AtomicBool>,
    workspace: Option<(spacesuit_runtime::WorkspaceReady<R>, bool)>,
    statuses: Result<Vec<ControllerAdminResponse<R>>, RuntimeControllerControlFailure>,
}

impl<R: RuntimeResources> Published<R> {
    fn launch_progress(&self) -> Option<LaunchProgressEvent> {
        self.launch_progress
            .filter(|_| self.launch_progress_active.load(Ordering::Acquire))
    }

    fn environment_status(
        &self,
        project_id: &Id,
        environment_id: &Id,
    ) -> ControllerAdminResponse<R> {
        let statuses = match (&self.capability, &self.statuses) {
            (Ok(_), Ok(statuses)) => statuses,
            (Err(failure), _) | (_, Err(failure)) => {
                return ControllerAdminResponse::Failed { failure: *failure };
            }
        };
        statuses
            .iter()
            .find(|status| {
                matches!(status, ControllerAdminResponse::EnvironmentStatus { report, .. }
                    if &report.project_id == project_id && &report.environment_id == environment_id)
            })
            .cloned()
            .unwrap_or_else(|| ControllerAdminResponse::EnvironmentStatus {
                report: Box::new(spacesuit_core::operations::EnvironmentStatusReport::absent(
                    project_id.clone(),
                    environment_id.clone(),
                )),
                target: None,
            })
    }

    fn health(&self) -> RuntimeControllerControlResponse {
        match &self.capability {
            Ok(capability) => {
                let mut capability = capability.clone();
                if self.lease.strong_count() == 0 {
                    for project in &mut capability.projects {
                        if project.launch_mode == spacesuit_core::runtime_control::RuntimeProjectLaunchMode::NativeStrong {
                            project.available = false;
                        }
                    }
                    for environment in &mut capability.environments {
                        if self
                            .native_environments
                            .contains(&environment.environment_id)
                        {
                            environment.delete_supported = false;
                        }
                    }
                }
                RuntimeControllerControlResponse::Healthy {
                    capability: Box::new(capability),
                }
            }
            Err(failure) => RuntimeControllerControlResponse::Failed { failure: *failure },
        }
    }
}

#[derive(Clone)]
struct Connections<R: RuntimeResources = spacesuit_provider_docker::DockerResourceSet> {
    work: SyncSender<Work<R>>,
    published: Arc<RwLock<Published<R>>>,
    quota: RuntimeControllerQuota,
}

struct Waiting<R: RuntimeResources = spacesuit_provider_docker::DockerResourceSet> {
    runtime_id: Id,
    host_id: Id,
    host_generation: u64,
    allow_delete: bool,
    completion: SyncSender<ControllerAdminResponse<R>>,
}

struct LaunchWaiter<R: RuntimeResources = spacesuit_provider_docker::DockerResourceSet> {
    key: Id,
    wait_for_services: bool,
    // Receiver lifetime only; this carries no launch or host authority.
    live: Weak<()>,
    completion: SyncSender<ControllerAdminResponse<R>>,
}

fn publish_workspace<R: RuntimeResources>(
    published: &RwLock<Published<R>>,
    waiters: &mut Vec<LaunchWaiter<R>>,
    workspace: spacesuit_runtime::WorkspaceReady<R>,
    saved_inputs: bool,
) {
    let Ok(mut view) = published.write() else {
        return;
    };
    view.workspace = Some((workspace.clone(), saved_inputs));
    drop(view);
    let response = ControllerAdminResponse::WorkspaceReady {
        workspace: Box::new(workspace.clone()),
    };
    while let Some(index) = waiters
        .iter()
        .position(|wait| !wait.wait_for_services && wait.key == workspace.receipt.idempotency_key)
    {
        let wait = waiters.swap_remove(index);
        let _ = wait.completion.try_send(response.clone());
    }
}

struct Owner<R: RuntimeResources = spacesuit_provider_docker::DockerResourceSet> {
    service: RuntimeControllerService<R>,
    published: Arc<RwLock<Published<R>>>,
    lease: Weak<FreshWaitLease>,
    waiting: Option<Waiting<R>>,
    launch_waiters: Vec<LaunchWaiter<R>>,
}

impl<R: RuntimeResources> Owner<R> {
    fn prune_launch_waiters(&mut self) {
        self.launch_waiters
            .retain(|wait| wait.live.strong_count() > 0);
    }

    fn launch_reply(
        &mut self,
        response: ControllerAdminResponse<R>,
        wait_for_services: bool,
    ) -> AdminReply<R> {
        self.prune_launch_waiters();
        if let ControllerAdminResponse::Launch { receipt, .. } = &response
            && receipt.outcome == FreshOutcome::Pending
            && self.launch_waiters.len() < CONNECTION_LIMIT
        {
            let live = Arc::new(());
            let (completion, receiver) = mpsc::sync_channel(1);
            self.launch_waiters.push(LaunchWaiter {
                key: receipt.idempotency_key.clone(),
                wait_for_services,
                live: Arc::downgrade(&live),
                completion,
            });
            return AdminReply::LaunchWaiting {
                pending: Box::new(receipt.clone()),
                completion: receiver,
                live,
            };
        }
        AdminReply::Complete(Box::new(response))
    }

    fn complete_launch(&mut self, response: ControllerAdminResponse<R>) {
        let ControllerAdminResponse::Launch { receipt, .. } = &response else {
            return;
        };
        if let Ok(mut view) = self.published.write()
            && view
                .launch
                .as_ref()
                .is_some_and(|pending| pending.idempotency_key == receipt.idempotency_key)
        {
            view.launch_progress = None;
            view.launch_progress_active.store(false, Ordering::Release);
        }
        self.prune_launch_waiters();
        while let Some(index) = self
            .launch_waiters
            .iter()
            .position(|wait| wait.key == receipt.idempotency_key)
        {
            let wait = self.launch_waiters.swap_remove(index);
            let _ = wait.completion.try_send(response.clone());
        }
    }

    fn publish(&self) -> io::Result<()> {
        // Expire workspace handoffs before any observation needed to publish
        // the operation's terminal status, including a late service failure.
        self.published
            .write()
            .map_err(|_| io::Error::other("controller publication failed"))?
            .workspace = None;
        // Validate and build before taking the publication lock. No filesystem
        // or provider operation can run while a connection is reading it.
        let capability = self
            .service
            .capability_snapshot()
            .map_err(|e| classify_error(&e));
        let statuses = self
            .service
            .environment_statuses()
            .map_err(|e| classify_error(&e));
        *self
            .published
            .write()
            .map_err(|_| io::Error::other("controller publication failed"))? = Published {
            capability,
            lease: self.lease.clone(),
            native_environments: self.service.native_environment_ids(),
            launch: self.service.pending_launch_receipt(),
            launch_progress: None,
            launch_progress_active: Arc::new(AtomicBool::new(false)),
            workspace: None,
            statuses,
        };
        Ok(())
    }

    fn complete_wait(&mut self) -> io::Result<()> {
        self.prune_launch_waiters();
        if self.lease.strong_count() == 0 {
            self.waiting = None;
        }
        let response = self.waiting.as_ref().and_then(|wait| {
            let claim = (|| {
                if wait.allow_delete
                    && let Some(claim) = self.service.claim_delete(
                        &wait.runtime_id,
                        &wait.host_id,
                        wait.host_generation,
                    )?
                {
                    return Ok(Some(ControllerAdminResponse::DeleteClaim {
                        claim: Box::new(claim),
                    }));
                }
                if let Some(claim) = self.service.claim_fresh_launch(
                    &wait.runtime_id,
                    &wait.host_id,
                    wait.host_generation,
                )? {
                    return Ok(Some(ControllerAdminResponse::FreshClaim {
                        claim: Box::new(claim),
                    }));
                }
                let available = self.service.native_host_available(
                    &wait.runtime_id,
                    &wait.host_id,
                    wait.host_generation,
                );
                Ok((!available).then_some(ControllerAdminResponse::FreshEmpty))
            })();
            match claim {
                Ok(response) => response,
                Err(error) => Some(ControllerAdminResponse::Failed {
                    failure: classify_error(&error),
                }),
            }
        });
        self.publish()?;
        if let Some(response) = response
            && let Some(wait) = self.waiting.take()
        {
            let _ = wait.completion.send(response);
        }
        Ok(())
    }

    fn handle(&mut self, work: Work<R>) -> io::Result<()> {
        match work {
            Work::ListenerFailed(error) => return Err(error),
            Work::Control(request, reply) => {
                let response = control_response(&mut self.service, request);
                self.complete_wait()?;
                let _ = reply.send(response);
            }
            Work::Admin(request, reply) => {
                let wait_for_services = match &*request {
                    ControllerAdminRequest::LaunchPrepared {
                        wait_for_services, ..
                    }
                    | ControllerAdminRequest::LaunchRegistered {
                        wait_for_services, ..
                    } => *wait_for_services,
                    _ => true,
                };
                let launching = matches!(
                    *request,
                    ControllerAdminRequest::LaunchPrepared { .. }
                        | ControllerAdminRequest::LaunchRegistered { .. }
                );
                let allow_delete = matches!(
                    *request,
                    ControllerAdminRequest::WaitAndClaimHostOperation { .. }
                );
                let response = if let ControllerAdminRequest::WaitAndClaimFreshLaunch {
                    runtime_id,
                    host_id,
                    host_generation,
                }
                | ControllerAdminRequest::WaitAndClaimHostOperation {
                    runtime_id,
                    host_id,
                    host_generation,
                } = *request
                {
                    let admission = if allow_delete {
                        self.service
                            .begin_host_wait(&runtime_id, &host_id, host_generation)
                    } else {
                        self.service
                            .begin_fresh_wait(&runtime_id, &host_id, host_generation)
                    };
                    match admission {
                        Ok(lease) => {
                            let lease = Arc::new(lease);
                            self.lease = Arc::downgrade(&lease);
                            let (completion, receiver) = mpsc::sync_channel(1);
                            self.waiting = Some(Waiting {
                                runtime_id,
                                host_id,
                                host_generation,
                                allow_delete,
                                completion,
                            });
                            // Transfer the only strong lease to the connection.
                            // An abandoned admission drops it here, before claim.
                            let _ = reply.send(AdminReply::Waiting {
                                lease,
                                completion: receiver,
                            });
                            return self.complete_wait();
                        }
                        Err(error) => ControllerAdminResponse::Failed {
                            failure: classify_error(&error),
                        },
                    }
                } else {
                    admin_response(&mut self.service, *request)
                };
                self.complete_wait()?;
                let response = if launching {
                    self.launch_reply(response, wait_for_services)
                } else {
                    AdminReply::Complete(Box::new(response))
                };
                let _ = reply.send(response);
                self.prune_launch_waiters();
            }
        }
        Ok(())
    }
}

impl<R: RuntimeResources> Drop for Owner<R> {
    fn drop(&mut self) {
        if let Ok(mut published) = self.published.write() {
            published.capability = Err(RuntimeControllerControlFailure::Unavailable);
            published.statuses = Err(RuntimeControllerControlFailure::Unavailable);
            published.workspace = None;
            published.launch_progress = None;
            published
                .launch_progress_active
                .store(false, Ordering::Release);
        }
    }
}

pub(super) enum ControlEndpoint {
    Socket(PathBuf),
    PrivateTls {
        socket: PathBuf,
        address: SocketAddr,
        acceptor: ControlTlsAcceptor,
        deployment: Box<spacesuit_provider_kubernetes::Deployment>,
        client: spacesuit_provider_kubernetes::KubernetesClient,
    },
}

pub(super) fn serve<R: RuntimeResources>(
    service: RuntimeControllerService<R>,
    control: ControlEndpoint,
    admin_socket: PathBuf,
) -> Result<(), Box<dyn Error>> {
    let published = Arc::new(RwLock::new(Published {
        capability: Ok(service.capability_snapshot()?),
        lease: Weak::new(),
        native_environments: service.native_environment_ids(),
        launch: service.pending_launch_receipt(),
        launch_progress: None,
        launch_progress_active: Arc::new(AtomicBool::new(false)),
        workspace: None,
        statuses: Ok(service.environment_statuses()?),
    }));
    let (work, requests) = mpsc::sync_channel(QUEUE_LIMIT);
    let connections = Connections {
        work,
        published: Arc::clone(&published),
        quota: service.installation_quota(),
    };
    let admin = bind_socket(&admin_socket, 0o700, 0o600)?;
    let mut private_control = None;
    match control {
        ControlEndpoint::Socket(socket) => {
            // Only Hub and Controller mount the Docker control volume.
            listen(
                bind_socket(&socket, 0o711, 0o666)?,
                connections.clone(),
                false,
            )?;
        }
        ControlEndpoint::PrivateTls {
            socket,
            address,
            acceptor,
            deployment,
            client,
        } => {
            // Native owner exec keeps its existing private control socket when
            // the Hub uses TLS; both transports reach the same serialized owner.
            listen(
                bind_socket(&socket, 0o700, 0o600)?,
                connections.clone(),
                false,
            )?;
            listen_tls(
                TcpListener::bind(address)?,
                acceptor.clone(),
                connections.clone(),
            )?;
            private_control = Some((deployment, client, acceptor));
        }
    }
    listen(admin, connections, true)?;
    let mut owner = Owner {
        service,
        published,
        lease: Weak::new(),
        waiting: None,
        launch_waiters: Vec::new(),
    };
    let mut recovery_cursor = None;
    let mut protection_cursor = None;
    let mut reported_protection_failure = false;
    let mut reported_recovery_failure = false;
    let mut reported_update_failure = false;
    let mut reported_control_failure = false;
    let mut control_renewal_at = Instant::now();
    let mut service_schedule = QuietInterval::new(Instant::now(), SERVICE_RECOVERY_IDLE_INTERVAL);
    let mut auth_schedule = QuietInterval::new(Instant::now(), LIVE_AUTH_POLL_INTERVAL);
    let mut auth_cursor = None;
    let mut active_survey = ServiceSurvey::Retained;
    let mut protection_schedule = QuietInterval::new(Instant::now(), PROTECTION_IDLE_INTERVAL);
    let mut cleanup_retry_at = Instant::now();
    loop {
        if let Some((deployment, client, acceptor)) = &private_control
            && Instant::now() >= control_renewal_at
        {
            let failed = owner
                .service
                .maintain_control_tls(deployment, client, acceptor, std::time::SystemTime::now())
                .is_err();
            if failed && !reported_control_failure {
                eprintln!(
                    "Private control TLS is unavailable; environment work and private administration remain available."
                );
            }
            reported_control_failure = failed;
            control_renewal_at = Instant::now() + MAINTENANCE_INTERVAL;
        }
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        if Instant::now() >= cleanup_retry_at
            && owner.service.collaboration_cleanup_wait_bound(now) == Some(Duration::ZERO)
            && owner.service.recover_collaboration_cleanup(now).is_err()
        {
            // Also bound failures that precede a durable retry write, such as
            // unavailable Controller storage. Other service work keeps its pace.
            cleanup_retry_at = Instant::now() + MAINTENANCE_INTERVAL;
        }
        let update_failed = owner.service.tick_codex_preparation(now).is_err();
        if update_failed && !reported_update_failure {
            eprintln!(
                "Codex preparation is blocked; inspect update status and Controller storage."
            );
        }
        reported_update_failure = update_failed;
        // Admission replies/published snapshots precede long provider effects.
        // A persisted pending creation is also picked up after Controller restart.
        let published = Arc::clone(&owner.published);
        let launch_progress = owner.service.pending_launch_receipt().map(|receipt| {
            launch_progress_observer(Arc::clone(&published), receipt.idempotency_key)
        });
        let waiters = &mut owner.launch_waiters;
        if let Some((receipt, connection)) =
            owner.service.execute_pending_runtime_launch_with_progress(
                &mut |workspace, saved_inputs| {
                    publish_workspace(&published, waiters, workspace, saved_inputs);
                },
                launch_progress,
            )?
        {
            owner.publish()?;
            owner.complete_launch(ControllerAdminResponse::Launch {
                receipt,
                connection: connection.map(Box::new),
            });
        }
        let monotonic_now = Instant::now();
        let mut recovery_wait = service_schedule
            .wait(monotonic_now, owner.service.service_recovery_pending())
            .min(auth_schedule.wait(monotonic_now, owner.service.service_recovery_pending()))
            .min(protection_schedule.wait(
                monotonic_now,
                owner.service.protection_observation_pending(),
            ));
        if private_control.is_some() {
            recovery_wait =
                recovery_wait.min(control_renewal_at.saturating_duration_since(monotonic_now));
        }
        let wait = owner
            .service
            .collaboration_cleanup_wait_bound(now)
            .map(|wait| wait.max(cleanup_retry_at.saturating_duration_since(Instant::now())))
            .map_or(recovery_wait, |wait| wait.min(recovery_wait));
        // Queued requests run before starting or accepting a recovery survey.
        // The acceptors and health/quota path never wait for this loop or provider.
        match requests.recv_timeout(wait) {
            Ok(work) => {
                let resets_recovery = work.resets_recovery_quiet_period();
                owner.handle(work)?;
                if resets_recovery {
                    service_schedule.reset(Instant::now());
                    protection_schedule.reset(Instant::now());
                }
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                return Err(io::Error::other("controller listeners stopped").into());
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {
                let protection_pending = owner.service.protection_observation_pending();
                if protection_pending || Instant::now() >= protection_schedule.due {
                    let result = if protection_pending {
                        owner.service.poll_protection_observation()
                    } else {
                        owner
                            .service
                            .start_protection_observation(&mut protection_cursor)
                    };
                    if !owner.service.protection_observation_pending() {
                        protection_schedule.reset(Instant::now());
                        let failed = result.as_ref().map_or(true, |receipt| {
                            receipt
                                .as_ref()
                                .is_some_and(|receipt| receipt.error_code.is_some())
                        });
                        if failed && !reported_protection_failure {
                            eprintln!(
                                "Retained security observation is blocked; inspect the affected environment."
                            );
                        }
                        reported_protection_failure = failed;
                        owner.complete_wait()?;
                    }
                }
                let pending = owner.service.service_recovery_pending();
                let result = if pending {
                    owner.service.poll_service_recovery()
                } else {
                    let Some(next) =
                        ServiceSurvey::due(Instant::now(), &service_schedule, &auth_schedule)
                    else {
                        continue;
                    };
                    active_survey = next;
                    match next {
                        ServiceSurvey::Retained => {
                            owner.service.start_service_recovery(&mut recovery_cursor)
                        }
                        ServiceSurvey::LiveAuthentication => {
                            owner.service.start_live_auth_observation(&mut auth_cursor)
                        }
                    }
                };
                if owner.service.service_recovery_pending() && matches!(&result, Ok(None)) {
                    continue;
                }
                let failed = match result {
                    Ok(Some(receipt)) if receipt.outcome == RuntimeControllerOutcome::Restarted => {
                        eprintln!(
                            "Restored retained client services for {}.",
                            receipt.environment_id
                        );
                        reported_recovery_failure = false;
                        false
                    }
                    Ok(Some(receipt)) => receipt.error_code.is_some(),
                    Ok(None) => false,
                    Err(_) => true,
                };
                if !owner.service.service_recovery_pending() {
                    match active_survey {
                        ServiceSurvey::Retained => service_schedule.reset(Instant::now()),
                        ServiceSurvey::LiveAuthentication => auth_schedule.reset(Instant::now()),
                    }
                }
                owner.complete_wait()?;
                if failed && !reported_recovery_failure {
                    eprintln!(
                        "Retained service recovery is blocked; inspect the affected environment."
                    );
                    reported_recovery_failure = true;
                }
            }
        }
    }
}

struct ConnectionPermit(Arc<AtomicUsize>);

impl ConnectionPermit {
    #[allow(
        deprecated,
        reason = "Atomic try_update is unstable on the Rust 1.94 minimum"
    )]
    fn acquire(active: &Arc<AtomicUsize>) -> Option<Self> {
        active
            .fetch_update(Ordering::AcqRel, Ordering::Acquire, |count| {
                (count < CONNECTION_LIMIT).then_some(count + 1)
            })
            .ok()
            .map(|_| Self(Arc::clone(active)))
    }
}

impl Drop for ConnectionPermit {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::Release);
    }
}

fn listen<R: RuntimeResources>(
    listener: UnixListener,
    connections: Connections<R>,
    admin: bool,
) -> io::Result<()> {
    thread::Builder::new()
        .name(
            if admin {
                "controller-admin"
            } else {
                "controller-control"
            }
            .to_owned(),
        )
        .spawn(move || {
            let active = Arc::new(AtomicUsize::new(0));
            let result: io::Result<()> = (|| {
                loop {
                    let stream = match listener.accept() {
                        Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                        result => result?.0,
                    };
                    dispatch(stream, connections.clone(), admin, &active)?;
                }
            })();
            if let Err(error) = result {
                let _ = connections.work.send(Work::ListenerFailed(error));
            }
        })?;
    Ok(())
}

fn listen_tls<R: RuntimeResources>(
    listener: TcpListener,
    acceptor: ControlTlsAcceptor,
    connections: Connections<R>,
) -> io::Result<()> {
    thread::Builder::new().name("controller-control".into()).spawn(move || {
        let active = Arc::new(AtomicUsize::new(0));
        let result: io::Result<()> = (|| {
            loop {
                let socket = match listener.accept() {
                    Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                    result => result?.0,
                };
                let Some(permit) = ConnectionPermit::acquire(&active) else { continue; };
                let acceptor = acceptor.clone();
                let connections = connections.clone();
                thread::Builder::new().name("controller-connection".into()).spawn(move || {
                    let _permit = permit;
                    if let Ok(mut stream) = acceptor.accept(socket, IO_TIMEOUT)
                        && matches!(connections.control(&mut stream), Ok(true)) {
                        let _ = stream.confirm_request();
                    }
                })?;
            }
        })();
        if result.is_err() {
            let _ = acceptor.close();
            eprintln!("Private control endpoint is unavailable; local administration remains available.");
        }
    })?;
    Ok(())
}

fn dispatch<R: RuntimeResources>(
    mut stream: UnixStream,
    connections: Connections<R>,
    admin: bool,
    active: &Arc<AtomicUsize>,
) -> io::Result<()> {
    let Some(permit) = ConnectionPermit::acquire(active) else {
        // Capacity exhaustion closes only this connection. Never write a
        // response (or read a frame) on the socket acceptance thread.
        return Ok(());
    };
    thread::Builder::new()
        .name("controller-connection".to_owned())
        .spawn(move || {
            let _permit = permit;
            let _ = (|| {
                stream.set_read_timeout(Some(IO_TIMEOUT))?;
                stream.set_write_timeout(Some(IO_TIMEOUT))?;
                if admin {
                    connections.admin(&mut stream)
                } else {
                    connections.control(&mut stream).map(|_| ())
                }
            })();
        })?;
    Ok(())
}

impl<R: RuntimeResources> Connections<R> {
    fn submit<T>(
        &self,
        work: impl FnOnce(SyncSender<T>) -> Work<R>,
    ) -> Result<Receiver<T>, RuntimeControllerControlFailure> {
        let (reply, receiver) = mpsc::sync_channel(1);
        self.work
            .try_send(work(reply))
            .map_err(|_| RuntimeControllerControlFailure::Unavailable)?;
        Ok(receiver)
    }

    /// Returns whether a valid health response confirmed this protocol.
    fn control(&self, stream: &mut (impl Read + Write)) -> io::Result<bool> {
        let response = match read_runtime_controller_frame(&mut *stream) {
            Ok(RuntimeControllerControlRequest::Health) => match self.published.read() {
                Ok(published) => published.health(),
                Err(_) => RuntimeControllerControlResponse::Failed {
                    failure: RuntimeControllerControlFailure::Unavailable,
                },
            },
            Ok(request) => self
                .submit(|reply| Work::Control(request, reply))
                .and_then(|reply| {
                    reply
                        .recv()
                        .map_err(|_| RuntimeControllerControlFailure::Unavailable)
                })
                .unwrap_or_else(|failure| RuntimeControllerControlResponse::Failed { failure }),
            Err(_) => RuntimeControllerControlResponse::Failed {
                failure: RuntimeControllerControlFailure::Invalid,
            },
        };
        let healthy = matches!(response, RuntimeControllerControlResponse::Healthy { .. });
        write_runtime_controller_frame(stream, &response)?;
        Ok(healthy)
    }

    fn admin(&self, stream: &mut UnixStream) -> io::Result<()> {
        let response = match spacesuit_core::runtime_control::read_runtime_controller_admin_frame::<
            ControllerAdminRequest<R>,
        >(&mut *stream)
        {
            Ok(ControllerAdminRequest::QueryInstallationQuota) => {
                ControllerAdminResponse::InstallationQuota { quota: self.quota }
            }
            Ok(ControllerAdminRequest::PendingWorkspace {
                project_id,
                environment_instance,
            }) => {
                let view = self
                    .published
                    .read()
                    .map_err(|_| io::Error::other("controller publication failed"))?;
                match &view.workspace {
                    Some((workspace, true))
                        if workspace.resources.project_id() == &project_id
                            && workspace.resources.environment_instance_id()
                                == &environment_instance =>
                    {
                        ControllerAdminResponse::WorkspaceReady {
                            workspace: Box::new(workspace.clone()),
                        }
                    }
                    _ => ControllerAdminResponse::NoPendingWorkspace,
                }
            }
            Ok(ControllerAdminRequest::EnvironmentStatus {
                project_id,
                environment_id,
            }) => self
                .published
                .read()
                .map_err(|_| io::Error::other("controller publication failed"))?
                .environment_status(&project_id, &environment_id),
            Ok(request) => {
                // Long provider effects run on the owner, but pending status is
                // already committed and can be read without queuing behind them.
                if let ControllerAdminRequest::QueryLaunch {
                    idempotency_key,
                    observe_progress,
                } = &request
                {
                    let snapshot = self
                        .published
                        .read()
                        .map_err(|_| io::Error::other("controller publication failed"))?;
                    let response = snapshot
                        .launch
                        .as_ref()
                        .filter(|receipt| receipt.idempotency_key == *idempotency_key)
                        .map(|receipt| {
                            let receipt = receipt.clone();
                            if *observe_progress {
                                ControllerAdminResponse::<R>::LaunchProgress {
                                    receipt,
                                    progress: snapshot.launch_progress(),
                                }
                            } else {
                                ControllerAdminResponse::Launch {
                                    receipt,
                                    connection: None,
                                }
                            }
                        });
                    drop(snapshot);
                    if let Some(response) = response {
                        return write_runtime_controller_frame(stream, &response);
                    }
                }
                let waiting = matches!(
                    request,
                    ControllerAdminRequest::WaitAndClaimFreshLaunch { .. }
                        | ControllerAdminRequest::WaitAndClaimHostOperation { .. }
                );
                let launching = matches!(
                    request,
                    ControllerAdminRequest::LaunchPrepared { .. }
                        | ControllerAdminRequest::LaunchRegistered { .. }
                );
                let observe_progress = matches!(
                    request,
                    ControllerAdminRequest::LaunchPrepared {
                        observe_progress: true,
                        ..
                    } | ControllerAdminRequest::LaunchRegistered {
                        observe_progress: true,
                        ..
                    }
                );
                let deadline = Instant::now() + WAIT_TIMEOUT;
                match self.submit(|reply| Work::Admin(Box::new(request), reply)) {
                    Ok(reply) if waiting => {
                        return wait_for_host(stream, reply, deadline);
                    }
                    Ok(reply) if launching => {
                        return wait_for_launch(
                            stream,
                            reply,
                            deadline,
                            observe_progress.then_some(self.published.as_ref()),
                        );
                    }
                    Ok(reply) => match reply.recv() {
                        Ok(AdminReply::Complete(response)) => *response,
                        _ => ControllerAdminResponse::Failed {
                            failure: RuntimeControllerControlFailure::Unavailable,
                        },
                    },
                    Err(failure) => ControllerAdminResponse::Failed { failure },
                }
            }
            Err(_) => ControllerAdminResponse::Failed {
                failure: RuntimeControllerControlFailure::Invalid,
            },
        };
        write_runtime_controller_frame(stream, &response)
    }
}

fn connected(stream: &mut UnixStream) -> bool {
    matches!(stream.read(&mut [0_u8; 1]), Err(error) if error.kind() == io::ErrorKind::WouldBlock)
}

fn receive_while_connected<T>(
    stream: &mut UnixStream,
    reply: Receiver<T>,
    deadline: Instant,
) -> Option<T> {
    while Instant::now() < deadline && connected(stream) {
        let remaining = deadline.saturating_duration_since(Instant::now());
        match reply.recv_timeout(remaining.min(DISCONNECT_CHECK)) {
            Ok(value) => return (Instant::now() < deadline && connected(stream)).then_some(value),
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
    None
}

fn wait_for_host<R: RuntimeResources>(
    stream: &mut UnixStream,
    reply: Receiver<AdminReply<R>>,
    deadline: Instant,
) -> io::Result<()> {
    stream.set_nonblocking(true)?;
    let response = match receive_while_connected(stream, reply, deadline) {
        Some(AdminReply::Waiting { lease, completion }) => {
            let response = receive_while_connected(stream, completion, deadline);
            // Drop on EOF/expiry independently of a blocked state owner.
            drop(lease);
            response
        }
        Some(AdminReply::Complete(response)) => Some(*response),
        Some(AdminReply::LaunchWaiting { .. }) | None => None,
    }
    .unwrap_or(ControllerAdminResponse::FreshEmpty);
    stream.set_nonblocking(false)?;
    write_runtime_controller_frame(stream, &response)
}

fn wait_for_launch<R: RuntimeResources>(
    stream: &mut UnixStream,
    reply: Receiver<AdminReply<R>>,
    deadline: Instant,
    progress: Option<&RwLock<Published<R>>>,
) -> io::Result<()> {
    stream.set_nonblocking(true)?;
    let response = match receive_while_connected(stream, reply, deadline) {
        Some(AdminReply::LaunchWaiting {
            pending,
            completion,
            live,
        }) => {
            let response =
                receive_launch_completion(stream, completion, deadline, &pending, progress)?;
            drop(live);
            response.unwrap_or(ControllerAdminResponse::Launch {
                receipt: *pending,
                connection: None,
            })
        }
        Some(AdminReply::Complete(response)) => *response,
        _ => return Err(io::Error::other("launch admission was not observed")),
    };
    stream.set_nonblocking(false)?;
    write_runtime_controller_frame(stream, &response)
}

fn launch_progress_observer<R: RuntimeResources>(
    published: Arc<RwLock<Published<R>>>,
    key: Id,
) -> LaunchProgressObserver {
    let active = published
        .read()
        .ok()
        .filter(|view| {
            view.launch
                .as_ref()
                .is_some_and(|receipt| receipt.idempotency_key == key)
        })
        .map(|view| Arc::clone(&view.launch_progress_active));
    Arc::new(move |progress| {
        let Some(active) = &active else { return };
        // Clone completion must clear even if a display holds a snapshot lock.
        if progress.is_none() {
            active.store(false, Ordering::Release);
        }
        // Observation is lossy: even brief display contention must not hold up
        // the existing provider stderr reader or the launch owner.
        if let Ok(mut view) = published.try_write()
            && view
                .launch
                .as_ref()
                .is_some_and(|receipt| receipt.idempotency_key == key)
            && Arc::ptr_eq(active, &view.launch_progress_active)
        {
            view.launch_progress = progress;
            if progress.is_some() {
                active.store(true, Ordering::Release);
            }
        }
    })
}

#[derive(Default)]
struct ProgressThrottle {
    last: Option<LaunchProgressEvent>,
    emitted: Option<Instant>,
}

impl ProgressThrottle {
    fn take(&mut self, sample: Option<LaunchProgressEvent>, now: Instant) -> bool {
        if sample == self.last {
            return false;
        }
        let changed_phase = match (sample, self.last) {
            (Some(LaunchProgressEvent::Clone(next)), Some(LaunchProgressEvent::Clone(last))) => {
                next.phase != last.phase
            }
            (next, last) => next != last,
        };
        if changed_phase
            || self
                .emitted
                .is_none_or(|at| now.duration_since(at) >= Duration::from_secs(1))
        {
            self.last = sample;
            self.emitted = Some(now);
            true
        } else {
            false
        }
    }
}

fn receive_launch_completion<R: RuntimeResources>(
    stream: &mut UnixStream,
    completion: Receiver<ControllerAdminResponse<R>>,
    deadline: Instant,
    pending: &FreshReceipt,
    published: Option<&RwLock<Published<R>>>,
) -> io::Result<Option<ControllerAdminResponse<R>>> {
    let Some(published) = published else {
        return Ok(receive_while_connected(stream, completion, deadline));
    };
    let mut throttle = ProgressThrottle::default();
    while Instant::now() < deadline && connected(stream) {
        let remaining = deadline.saturating_duration_since(Instant::now());
        match completion.recv_timeout(remaining.min(DISCONNECT_CHECK)) {
            Ok(response) => {
                return Ok((Instant::now() < deadline && connected(stream)).then_some(response));
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
            Err(mpsc::RecvTimeoutError::Timeout) => {}
        }
        if Instant::now() >= deadline {
            break;
        }
        let sample = published.try_read().ok().and_then(|view| {
            view.launch
                .as_ref()
                .filter(|receipt| receipt.idempotency_key == pending.idempotency_key)
                .map(|_| view.launch_progress())
        });
        if let Some(sample) = sample
            && throttle.take(sample, Instant::now())
        {
            // Completion keeps its separate bounded channel and wakes the wait
            // immediately. Prefer it even when it arrived during sample copying.
            match completion.try_recv() {
                Ok(response) => return Ok(Some(response)),
                Err(mpsc::TryRecvError::Disconnected) => break,
                Err(mpsc::TryRecvError::Empty) => {}
            }
            // The socket is nonblocking. A partial write ends this observer
            // connection; never append a terminal frame to a truncated frame.
            // The admitted operation and its ordinary query recovery survive.
            write_runtime_controller_frame(
                &mut *stream,
                &ControllerAdminResponse::<R>::LaunchProgress {
                    receipt: pending.clone(),
                    progress: sample,
                },
            )?;
        }
    }
    Ok(None)
}

fn bind_socket(
    path: &std::path::Path,
    parent_mode: u32,
    socket_mode: u32,
) -> io::Result<UnixListener> {
    use std::os::unix::fs::{FileTypeExt as _, PermissionsExt as _};

    if !path.is_absolute() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "controller socket path must be absolute",
        ));
    }
    let parent = path.parent().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "controller socket has no parent",
        )
    })?;
    match std::fs::symlink_metadata(parent) {
        Ok(metadata) if metadata.file_type().is_symlink() || !metadata.is_dir() => {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "controller socket parent is not a regular directory",
            ));
        }
        Ok(_) => {
            std::fs::set_permissions(parent, std::fs::Permissions::from_mode(parent_mode))?;
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            std::fs::create_dir_all(parent)?;
            std::fs::set_permissions(parent, std::fs::Permissions::from_mode(parent_mode))?;
        }
        Err(error) => return Err(error),
    }
    match std::fs::symlink_metadata(path) {
        Ok(metadata) if metadata.file_type().is_socket() => match UnixStream::connect(path) {
            Ok(_) => {
                return Err(io::Error::new(
                    io::ErrorKind::AddrInUse,
                    "controller socket already has a live listener",
                ));
            }
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::ConnectionRefused | io::ErrorKind::NotFound
                ) =>
            {
                std::fs::remove_file(path)?;
            }
            Err(error) => return Err(error),
        },
        Ok(_) => {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                "controller socket path is occupied",
            ));
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }
    let listener = UnixListener::bind(path)?;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(socket_mode))?;
    Ok(listener)
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
