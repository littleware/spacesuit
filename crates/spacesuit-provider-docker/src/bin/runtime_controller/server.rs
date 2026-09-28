//! Socket I/O never owns Controller state. One execution loop serializes all
//! durable work, while connections read a bounded committed capability view.
use std::{
    collections::{BTreeMap, BTreeSet},
    io::{self, Read},
    os::unix::net::{UnixListener, UnixStream},
    sync::{
        Arc, RwLock, Weak,
        atomic::{AtomicUsize, Ordering},
        mpsc::{self, Receiver, SyncSender},
    },
    thread,
    time::{Duration, Instant},
};

use spacesuit_core::runtime_control::{
    FreshClaimFence, FreshWaitLease, PreparedProjectInputCleanup, ProjectCapability,
    ProjectExecution, ProjectLaunchOperation, ProjectUnavailableReason, RuntimeBackendFailure,
    RuntimeControllerCapabilitySnapshot, RuntimeControllerError, RuntimeControllerErrorCode,
    RuntimeControllerOperation, RuntimeControllerOutcome, RuntimeControllerReceipt,
    RuntimeControllerRemoteReceipt, RuntimeControllerRemoteRequest, RuntimeControllerRequest,
    RuntimeDeleteExecution, RuntimeEnvironmentObservation, RuntimeLaunchDisposition,
    RuntimeLaunchReason,
};
use spacesuit_provider_docker::{
    DockerAbsenceCheck, DockerCleanupReceipt, DockerFoundationProvider,
    DockerFreshEnvironmentImport, DockerFreshHostResult, DockerResourceSet,
    DockerRetainedCheckpoint, DockerRetainedExecution, DockerRuntimeClientConnection,
    DockerRuntimeClientRequest, DockerRuntimeLaunchCheckpoint, DockerServiceObservation,
    RuntimeExecutionJournal, RuntimeJournalAppend,
};

use super::*;

const CONNECTION_LIMIT: usize = 32;
const QUEUE_LIMIT: usize = 2 * CONNECTION_LIMIT;
const IO_TIMEOUT: Duration = Duration::from_secs(5);
const WAIT_TIMEOUT: Duration = Duration::from_secs(90);
const DISCONNECT_CHECK: Duration = Duration::from_millis(100);

enum Work {
    Control(
        RuntimeControllerControlRequest,
        SyncSender<RuntimeControllerControlResponse>,
    ),
    Admin(Box<DockerControllerAdminRequest>, SyncSender<AdminReply>),
    ListenerFailed(io::Error),
}

impl Work {
    fn needs_lifecycle(&self) -> bool {
        match self {
            Self::Control(RuntimeControllerControlRequest::Runtime { request }, _) => !matches!(
                request.as_ref(),
                RuntimeControllerRemoteRequest::CreateRuntime(_)
                    | RuntimeControllerRemoteRequest::RuntimeOperation(_)
            ),
            Self::Admin(request, _) => matches!(
                request.as_ref(),
                DockerControllerAdminRequest::AttachRuntimeClient { .. }
                    | DockerControllerAdminRequest::ReconcileEnvironment { .. }
                    | DockerControllerAdminRequest::ImportEnvironment { .. }
                    | DockerControllerAdminRequest::ReleaseEnvironment { .. }
                    | DockerControllerAdminRequest::UnregisterEnvironment { .. }
                    | DockerControllerAdminRequest::CompleteFreshLaunch { .. }
                    | DockerControllerAdminRequest::CompleteDeleteEnvironment { .. }
            ),
            _ => false,
        }
    }

    fn unavailable(self) -> io::Result<()> {
        match self {
            Self::Control(_, reply) => {
                let _ = reply.send(RuntimeControllerControlResponse::Failed {
                    failure: RuntimeControllerControlFailure::Unavailable,
                });
            }
            Self::Admin(_, reply) => {
                let _ = reply.send(AdminReply::Complete(Box::new(
                    DockerControllerAdminResponse::Failed {
                        failure: RuntimeControllerControlFailure::Unavailable,
                    },
                )));
            }
            Self::ListenerFailed(error) => return Err(error),
        }
        Ok(())
    }
}

enum AdminReply {
    Complete(Box<DockerControllerAdminResponse>),
    Waiting {
        lease: Arc<FreshWaitLease>,
        completion: Receiver<DockerControllerAdminResponse>,
    },
}

struct Published {
    capability: Result<RuntimeControllerCapabilitySnapshot, RuntimeControllerControlFailure>,
    runtime_owned: BTreeSet<Id>,
    project_checks: BTreeMap<Id, (ProjectCapability, Instant)>,
    // A snapshot must not extend connection authority or retain a true liveness
    // bit while Docker blocks the next publication.
    lease: Weak<FreshWaitLease>,
}

impl Published {
    fn health(&self) -> RuntimeControllerControlResponse {
        match &self.capability {
            Ok(capability) => {
                let mut capability = capability.clone();
                capability.projects = capability
                    .projects
                    .into_iter()
                    .map(|project| inspected_project_capability(project, &self.project_checks))
                    .collect();
                if self.lease.strong_count() == 0 {
                    if let Some(host) = &mut capability.fresh_host {
                        host.available = false;
                    }
                    for environment in &mut capability.environments {
                        if !self.runtime_owned.contains(&environment.environment_id) {
                            environment.delete_supported = false;
                        }
                    }
                    for project in &mut capability.projects {
                        if project.execution == ProjectExecution::NativeStrong {
                            project.launchable = false;
                            project.reason = Some(ProjectUnavailableReason::HostDependent);
                            project.operations.clear();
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

fn inspected_project_capability(
    project: ProjectCapability,
    checks: &BTreeMap<Id, (ProjectCapability, Instant)>,
) -> ProjectCapability {
    match checks.get(&project.project_id) {
        Some((checked, at))
            if checked.runtime_id == project.runtime_id
                && checked.definition_revision == project.definition_revision
                && checked.execution == project.execution
                && at.elapsed() < Duration::from_secs(60) =>
        {
            checked.clone()
        }
        _ => project,
    }
}

#[derive(Clone)]
struct Connections {
    work: SyncSender<Work>,
    published: Arc<RwLock<Published>>,
    quota: RuntimeControllerQuota,
}

struct Waiting {
    runtime_id: Id,
    host_id: Id,
    host_generation: u64,
    allow_delete: bool,
    completion: SyncSender<DockerControllerAdminResponse>,
}

struct Owner {
    service: DockerRuntimeControllerService,
    published: Arc<RwLock<Published>>,
    lease: Weak<FreshWaitLease>,
    waiting: Option<Waiting>,
    lifecycle: Option<ActiveLifecycle>,
    retained_failed: Option<Id>,
    reported_recovery_failure: bool,
    project_checks: BTreeMap<Id, (ProjectCapability, Instant)>,
}

enum ActiveLifecycle {
    Launch(ActiveLaunch),
    InspectProject {
        capability: ProjectCapability,
        worker: thread::JoinHandle<Result<(), ProjectUnavailableReason>>,
    },
    AttachClient {
        job: Box<DockerRetainedExecution>,
        reply: SyncSender<AdminReply>,
        worker: thread::JoinHandle<Result<DockerRuntimeClientConnection, HostControlError>>,
    },
    NativeAbsence {
        check: Box<DockerAbsenceCheck>,
        request: Box<DockerControllerAdminRequest>,
        reply: SyncSender<AdminReply>,
        worker: thread::JoinHandle<Result<bool, RuntimeBackendFailure>>,
    },
    Register {
        import: Box<DockerFreshEnvironmentImport>,
        fresh: Option<Box<FreshClaimFence>>,
        reply: SyncSender<AdminReply>,
        worker: thread::JoinHandle<Result<DockerResourceSet, HostControlError>>,
    },
    Observe {
        job: Box<DockerRetainedExecution>,
        reply: SyncSender<RuntimeControllerControlResponse>,
        worker: thread::JoinHandle<Result<Option<DockerServiceObservation>, RuntimeBackendFailure>>,
    },
    InspectServices {
        job: Box<DockerRetainedExecution>,
        deferred: Vec<Work>,
        worker: thread::JoinHandle<Result<DockerServiceObservation, RuntimeBackendFailure>>,
    },
    Retained {
        job: Box<DockerRetainedExecution>,
        checkpoints: Receiver<RetainedCheckpointCommit>,
        replies: Vec<SyncSender<RuntimeControllerControlResponse>>,
        observation: Option<
            Box<(
                RuntimeControllerRequest,
                SyncSender<RuntimeControllerControlResponse>,
            )>,
        >,
        worker: thread::JoinHandle<Result<RuntimeEnvironmentObservation, RuntimeBackendFailure>>,
    },
    Delete {
        job: Box<RuntimeDeleteExecution>,
        journal: Receiver<RuntimeJournalAppend>,
        worker: thread::JoinHandle<
            Result<DockerCleanupReceipt, spacesuit_core::host_control::HostControlError>,
        >,
    },
    InputCleanup {
        cleanup: PreparedProjectInputCleanup,
        worker: thread::JoinHandle<Result<(), spacesuit_core::host_control::HostControlError>>,
    },
}

struct LaunchCheckpointCommit {
    checkpoint: DockerRuntimeLaunchCheckpoint,
    reply: SyncSender<Result<(), RuntimeLaunchReason>>,
}

struct RetainedCheckpointCommit {
    checkpoint: DockerRetainedCheckpoint,
    reply: SyncSender<Result<(), RuntimeBackendFailure>>,
}

fn retained_uncertain() -> RuntimeBackendFailure {
    RuntimeBackendFailure {
        retryable: true,
        may_have_mutated: true,
    }
}

fn retained_response(
    result: Result<RuntimeControllerReceipt, spacesuit_core::host_control::HostControlError>,
) -> RuntimeControllerControlResponse {
    match result {
        Ok(receipt) => RuntimeControllerControlResponse::Runtime {
            receipt: Box::new(RuntimeControllerRemoteReceipt::Retained(receipt)),
        },
        Err(error) => RuntimeControllerControlResponse::Failed {
            failure: classify_error(&error),
        },
    }
}

struct ActiveLaunch {
    operation: Id,
    attempt: u32,
    journal: Receiver<RuntimeJournalAppend>,
    checkpoints: Receiver<LaunchCheckpointCommit>,
    cancellation_inspection: bool,
    worker: thread::JoinHandle<Result<LaunchOutcome, RuntimeLaunchReason>>,
}

enum LaunchOutcome {
    Ready(Box<DockerRuntimeLaunchCheckpoint>),
    Cancelled(RuntimeLaunchDisposition),
}

impl Owner {
    fn start_project_inspection(&mut self) -> io::Result<()> {
        let snapshot = self
            .service
            .capability_snapshot()
            .map_err(|_| io::Error::other("project inventory is unavailable"))?;
        self.project_checks.retain(|id, _| {
            snapshot
                .projects
                .iter()
                .any(|project| &project.project_id == id)
        });
        let Some(mut capability) = snapshot
            .projects
            .into_iter()
            .filter(|project| {
                project.execution == ProjectExecution::Runtime
                    && self
                        .project_checks
                        .get(&project.project_id)
                        .is_none_or(|(checked, at)| {
                            checked.definition_revision != project.definition_revision
                                || at.elapsed() >= Duration::from_secs(30)
                        })
            })
            .min_by_key(|project| {
                self.project_checks
                    .get(&project.project_id)
                    .map(|(_, at)| *at)
            })
        else {
            return Ok(());
        };
        let definition = match self.service.project_definition_for_capability(&capability) {
            Ok(definition) => definition,
            Err(_) => {
                capability.reason = Some(ProjectUnavailableReason::InputUnavailable);
                self.project_checks
                    .insert(capability.project_id.clone(), (capability, Instant::now()));
                return self.publish();
            }
        };
        // The persisted project identity owns this bounded input probe. Its
        // stable ID lets the existing checker remove an interrupted probe after
        // restart or publication replacement without retaining another journal.
        let identity = spacesuit_core::configuration::Digest::of_json(&serde_json::json!([
            capability.runtime_id,
            capability.project_id
        ]))
        .map_err(|_| io::Error::other("project probe identity is invalid"))?;
        let operation = Id::new(format!("project-check-{}", &identity.as_str()[7..31]))
            .map_err(|_| io::Error::other("project probe identity is invalid"))?;
        let target = self.service.runtime_target().clone();
        let worker = thread::Builder::new()
            .name("controller-lifecycle".into())
            .spawn(move || {
                let configuration = definition
                    .configuration
                    .clone()
                    .into_document()
                    .map_err(|_| ProjectUnavailableReason::InputUnavailable)?;
                if spacesuit_core::runtime_control::runtime_inputs_require_native_owner(
                    &configuration,
                    &definition.live_bindings,
                ) {
                    return Err(ProjectUnavailableReason::HostDependent);
                }
                DockerFoundationProvider::new_for_mounted_engine(target)
                    .check_runtime_project_inputs(&definition, &operation)
            })?;
        self.lifecycle = Some(ActiveLifecycle::InspectProject { capability, worker });
        Ok(())
    }

    fn start_native_absence(
        &mut self,
        request: Box<DockerControllerAdminRequest>,
        reply: SyncSender<AdminReply>,
    ) -> io::Result<()> {
        let result = match self.service.prepare_native_absence(&request) {
            Ok(Some(check)) => {
                let target = self.service.runtime_target().clone();
                let execution = check.clone();
                let worker = thread::Builder::new()
                    .name("controller-lifecycle".into())
                    .spawn(move || {
                        DockerFoundationProvider::new_for_mounted_engine(target)
                            .inspect_native_absence(&execution)
                    })?;
                self.lifecycle = Some(ActiveLifecycle::NativeAbsence {
                    check: Box::new(check),
                    request,
                    reply,
                    worker,
                });
                return self.publish();
            }
            Ok(None) => self.service.complete_native_absence(*request, None),
            Err(error) => Err(error),
        };
        let response = result.unwrap_or_else(|error| DockerControllerAdminResponse::Failed {
            failure: classify_error(&error),
        });
        let _ = reply.send(AdminReply::Complete(Box::new(response)));
        self.complete_wait()
    }

    fn start_client_attachment(
        &mut self,
        request: &DockerRuntimeClientRequest,
        reply: SyncSender<AdminReply>,
    ) -> io::Result<()> {
        let job = match self.service.prepare_client_attachment(request) {
            Ok(job) => job,
            Err(error) => {
                let _ = reply.send(AdminReply::Complete(Box::new(
                    DockerControllerAdminResponse::Failed {
                        failure: classify_error(&error),
                    },
                )));
                return Ok(());
            }
        };
        let target = self.service.runtime_target().clone();
        let execution = job.clone();
        let worker = thread::Builder::new()
            .name("controller-lifecycle".into())
            .spawn(move || {
                DockerFoundationProvider::new_for_mounted_engine(target)
                    .attach_runtime_client(&execution)
            })?;
        self.lifecycle = Some(ActiveLifecycle::AttachClient {
            job: Box::new(job),
            reply,
            worker,
        });
        self.publish()
    }

    fn start_registration(
        &mut self,
        import: DockerFreshEnvironmentImport,
        fresh: Option<Box<FreshClaimFence>>,
        reply: SyncSender<AdminReply>,
    ) -> io::Result<()> {
        let target = self.service.runtime_target().clone();
        let execution = import.clone();
        let worker = thread::Builder::new()
            .name("controller-lifecycle".into())
            .spawn(move || {
                DockerFoundationProvider::new_for_mounted_engine(target)
                    .inspect_environment_import(&execution)
            })?;
        self.lifecycle = Some(ActiveLifecycle::Register {
            import: Box::new(import),
            fresh,
            reply,
            worker,
        });
        self.publish()
    }

    fn start_observation(
        &mut self,
        request: RuntimeControllerRequest,
        reply: SyncSender<RuntimeControllerControlResponse>,
    ) -> io::Result<()> {
        let job = match self.service.prepare_environment_observation(&request) {
            Ok(job) => job,
            Err(error) => {
                let response = if error.code == RuntimeControllerErrorCode::Forbidden {
                    RuntimeControllerControlResponse::Failed {
                        failure: RuntimeControllerControlFailure::Invalid,
                    }
                } else {
                    retained_response(Ok(RuntimeControllerReceipt::failed(&request, error)))
                };
                let _ = reply.send(response);
                return Ok(());
            }
        };
        if let Some(pending) = self
            .service
            .pending_retained_execution()
            .map_err(|_| io::Error::other("pending retained operation could not be loaded"))?
        {
            // Preserve recovery-before-observation without running its Docker
            // effects on the owner or taking a snapshot before recovery finishes.
            self.start_retained(pending, Vec::new())?;
            let Some(ActiveLifecycle::Retained { observation, .. }) = &mut self.lifecycle else {
                unreachable!()
            };
            *observation = Some(Box::new((request, reply)));
            return Ok(());
        }
        let target = self.service.runtime_target().clone();
        let execution = job.clone();
        let worker = thread::Builder::new()
            .name("controller-lifecycle".into())
            .spawn(move || {
                DockerFoundationProvider::new_for_mounted_engine(target)
                    .observe_runtime_environment(&execution)
            })?;
        self.lifecycle = Some(ActiveLifecycle::Observe {
            job: Box::new(job),
            reply,
            worker,
        });
        Ok(())
    }

    fn report_recovery(&mut self, result: Result<Option<&RuntimeControllerReceipt>, ()>) {
        let failed = match result {
            Ok(Some(receipt)) if receipt.outcome == RuntimeControllerOutcome::Restarted => {
                eprintln!(
                    "Restored retained client services for {}.",
                    receipt.environment_id
                );
                self.reported_recovery_failure = false;
                false
            }
            Ok(Some(receipt)) => receipt.error_code.is_some(),
            Ok(None) => false,
            Err(()) => true,
        };
        if failed && !self.reported_recovery_failure {
            eprintln!("Retained service recovery is blocked; inspect the affected environment.");
            self.reported_recovery_failure = true;
        }
    }

    fn start_service_inspection(&mut self, after: &mut Option<Id>) -> io::Result<()> {
        let job = match self.service.next_service_inspection(after) {
            Ok(Some(job)) => job,
            Ok(None) => return Ok(()),
            Err(_) => {
                self.report_recovery(Err(()));
                return Ok(());
            }
        };
        let target = self.service.runtime_target().clone();
        let execution = job.clone();
        let worker = thread::Builder::new()
            .name("controller-lifecycle".into())
            .spawn(move || {
                DockerFoundationProvider::new_for_mounted_engine(target)
                    .inspect_runtime_services(&execution)
            })?;
        self.lifecycle = Some(ActiveLifecycle::InspectServices {
            job: Box::new(job),
            deferred: Vec::new(),
            worker,
        });
        Ok(())
    }

    fn start_retained(
        &mut self,
        job: DockerRetainedExecution,
        replies: Vec<SyncSender<RuntimeControllerControlResponse>>,
    ) -> io::Result<()> {
        let target = self.service.runtime_target().clone();
        let execution = job.clone();
        let (checkpoints, received) = mpsc::sync_channel::<RetainedCheckpointCommit>(1);
        let worker =
            thread::Builder::new()
                .name("controller-lifecycle".into())
                .spawn(move || {
                    DockerFoundationProvider::new_for_mounted_engine(target)
                        .execute_retained_runtime(&execution, |checkpoint| {
                            let (reply, acknowledgement) = mpsc::sync_channel(1);
                            checkpoints
                                .try_send(RetainedCheckpointCommit { checkpoint, reply })
                                .map_err(|_| retained_uncertain())?;
                            acknowledgement
                                .recv_timeout(Duration::from_secs(30))
                                .map_err(|_| retained_uncertain())?
                        })
                })?;
        self.retained_failed = None;
        self.lifecycle = Some(ActiveLifecycle::Retained {
            job: Box::new(job),
            checkpoints: received,
            replies,
            observation: None,
            worker,
        });
        self.publish()
    }

    /// The owner services bounded worker messages between client requests.
    /// Docker and payload I/O stay on one worker without a mutable store handle.
    fn advance_lifecycle(&mut self, now_ms: u64) -> io::Result<()> {
        if let Some(ActiveLifecycle::InspectProject { worker, .. }) = &self.lifecycle {
            if !worker.is_finished() {
                return Ok(());
            }
            let Some(ActiveLifecycle::InspectProject {
                mut capability,
                worker,
            }) = self.lifecycle.take()
            else {
                unreachable!()
            };
            match worker
                .join()
                .unwrap_or(Err(ProjectUnavailableReason::RuntimeUnavailable))
            {
                Ok(()) => {
                    capability.launchable = true;
                    capability.reason = None;
                    capability.operations = vec![ProjectLaunchOperation::CreateRuntimeEnvironment];
                }
                Err(reason) => capability.reason = Some(reason),
            }
            self.project_checks
                .insert(capability.project_id.clone(), (capability, Instant::now()));
            return self.publish();
        }
        if let Some(ActiveLifecycle::AttachClient { worker, .. }) = &self.lifecycle {
            if !worker.is_finished() {
                return Ok(());
            }
            let Some(ActiveLifecycle::AttachClient { job, reply, worker }) = self.lifecycle.take()
            else {
                unreachable!()
            };
            let response = worker
                .join()
                .unwrap_or_else(|_| Err(HostControlError::backend_failure(true)))
                .and_then(|connection| self.service.complete_client_attachment(&job, connection))
                .map(|connection| DockerControllerAdminResponse::RuntimeClient {
                    connection: Box::new(connection),
                })
                .unwrap_or_else(|error| DockerControllerAdminResponse::Failed {
                    failure: classify_error(&error),
                });
            let _ = reply.send(AdminReply::Complete(Box::new(response)));
            return self.publish();
        }
        if let Some(ActiveLifecycle::NativeAbsence { worker, .. }) = &self.lifecycle {
            if !worker.is_finished() {
                return Ok(());
            }
            let Some(ActiveLifecycle::NativeAbsence {
                check,
                request,
                reply,
                worker,
            }) = self.lifecycle.take()
            else {
                unreachable!()
            };
            let result = worker.join().unwrap_or(Err(RuntimeBackendFailure {
                retryable: true,
                may_have_mutated: false,
            }));
            let response = self
                .service
                .complete_native_absence(*request, Some((*check, result)))
                .unwrap_or_else(|error| DockerControllerAdminResponse::Failed {
                    failure: classify_error(&error),
                });
            let _ = reply.send(AdminReply::Complete(Box::new(response)));
            return self.complete_wait();
        }
        if let Some(ActiveLifecycle::Register { worker, .. }) = &self.lifecycle {
            if !worker.is_finished() {
                return Ok(());
            }
            let Some(ActiveLifecycle::Register {
                import,
                fresh,
                reply,
                worker,
            }) = self.lifecycle.take()
            else {
                unreachable!()
            };
            let result = worker
                .join()
                .unwrap_or_else(|_| Err(HostControlError::backend_failure(true)))
                .and_then(|observed| {
                    if let Some(fence) = fresh {
                        self.service
                            .complete_fresh_environment_import(&fence, *import, observed)
                            .map(|receipt| DockerControllerAdminResponse::FreshCompleted {
                                receipt,
                            })
                    } else {
                        let response = DockerControllerAdminResponse::Registered {
                            profile_id: import.profile.profile_id.clone(),
                            profile_generation: import.profile.generation,
                            app_server_process_generation: import
                                .readiness
                                .app_server_process_generation,
                        };
                        self.service
                            .complete_environment_import(*import, observed)
                            .map(|()| response)
                    }
                });
            let response = result.unwrap_or_else(|error| DockerControllerAdminResponse::Failed {
                failure: classify_error(&error),
            });
            let _ = reply.send(AdminReply::Complete(Box::new(response)));
            return self.complete_wait();
        }
        if let Some(ActiveLifecycle::Observe { worker, .. }) = &self.lifecycle {
            if !worker.is_finished() {
                return Ok(());
            }
            let Some(ActiveLifecycle::Observe { job, reply, worker }) = self.lifecycle.take()
            else {
                unreachable!()
            };
            let result = worker.join().unwrap_or(Err(RuntimeBackendFailure {
                retryable: true,
                may_have_mutated: false,
            }));
            let receipt = self.service.complete_environment_observation(&job, result);
            let _ = reply.send(retained_response(receipt));
            return self.publish();
        }
        if let Some(ActiveLifecycle::InspectServices { worker, .. }) = &self.lifecycle {
            if !worker.is_finished() {
                return Ok(());
            }
            let Some(ActiveLifecycle::InspectServices {
                job,
                deferred,
                worker,
            }) = self.lifecycle.take()
            else {
                unreachable!("selected service inspection")
            };
            let result = worker.join().unwrap_or_else(|_| Err(retained_uncertain()));
            if !deferred.is_empty() {
                // Queued user lifecycle work takes precedence over automatic
                // repair. Discard this read-only result before executing it.
                for work in deferred {
                    self.handle(work)?;
                }
                return self.publish();
            }
            let result = result.map_err(|_| ()).and_then(|observed| {
                self.service
                    .complete_service_inspection(&job, observed)
                    .map_err(|_| ())
            });
            self.report_recovery(
                result
                    .as_ref()
                    .map(|receipt| receipt.as_ref())
                    .map_err(|_| ()),
            );
            return self.publish();
        }
        if let Some(ActiveLifecycle::Retained {
            job,
            checkpoints,
            worker,
            ..
        }) = &self.lifecycle
        {
            if let Ok(commit) = checkpoints.try_recv() {
                let result = self
                    .service
                    .commit_retained_checkpoint(job, commit.checkpoint)
                    .map_err(|_| retained_uncertain());
                let _ = commit.reply.send(result);
            }
            if !worker.is_finished() {
                return Ok(());
            }
            let Some(ActiveLifecycle::Retained {
                job,
                replies,
                observation,
                worker,
                ..
            }) = self.lifecycle.take()
            else {
                unreachable!("selected retained operation")
            };
            let result = worker.join().unwrap_or_else(|_| Err(retained_uncertain()));
            let receipt = self.service.complete_retained_execution(&job, result);
            if replies.is_empty() {
                self.report_recovery(receipt.as_ref().map(Some).map_err(|_| ()));
            }
            let uncertain = receipt
                .as_ref()
                .is_ok_and(|receipt| receipt.outcome == RuntimeControllerOutcome::Uncertain);
            if uncertain {
                // Do not spin on uncertain Docker failures. An explicit replay
                // or Controller reopen resumes the same durable operation.
                self.retained_failed = Some(job.core.request.idempotency_key.clone());
            }
            let failed_commit = receipt.is_err();
            let response = retained_response(receipt);
            for reply in replies {
                let _ = reply.send(response.clone());
            }
            self.publish()?;
            if failed_commit {
                return Err(io::Error::other(
                    "retained operation completion could not be persisted",
                ));
            }
            if let Some(observation) = observation {
                let (request, reply) = *observation;
                if uncertain {
                    let _ = reply.send(retained_response(Ok(RuntimeControllerReceipt::failed(
                        &request,
                        RuntimeControllerError::new(RuntimeControllerErrorCode::Uncertain, true),
                    ))));
                } else {
                    self.start_observation(request, reply)?;
                }
            }
            return Ok(());
        }
        if let Some(ActiveLifecycle::Delete {
            job,
            journal,
            worker,
        }) = &self.lifecycle
        {
            if let Ok(append) = journal.try_recv() {
                let _ = self
                    .service
                    .commit_runtime_delete_event(&job.operation_id, append, now_ms);
            }
            if !worker.is_finished() {
                return Ok(());
            }
            let Some(ActiveLifecycle::Delete { job, worker, .. }) = self.lifecycle.take() else {
                unreachable!("selected deletion")
            };
            match worker.join().unwrap_or_else(|_| {
                Err(spacesuit_core::host_control::HostControlError::partial_state())
            }) {
                Ok(receipt) => {
                    // A failed metadata commit requires reopen. Do not repeat
                    // physical removal after core has durably accepted it.
                    self.service
                        .complete_runtime_delete(&job, &receipt)
                        .map_err(|_| {
                            io::Error::other("runtime deletion completion could not be persisted")
                        })?;
                }
                Err(_) => {
                    self.service
                        .defer_runtime_delete(&job.operation_id, now_ms)
                        .map_err(|_| {
                            io::Error::other("runtime deletion failure could not be persisted")
                        })?;
                    eprintln!(
                        "Runtime deletion is incomplete. Resolve the runtime error and confirm deletion again if the attempt expired."
                    );
                }
            }
            return self.publish();
        }
        if let Some(ActiveLifecycle::InputCleanup { worker, .. }) = &self.lifecycle {
            if !worker.is_finished() {
                return Ok(());
            }
            let Some(ActiveLifecycle::InputCleanup { cleanup, worker }) = self.lifecycle.take()
            else {
                unreachable!("selected input cleanup")
            };
            let result = worker.join().unwrap_or_else(|_| {
                Err(spacesuit_core::host_control::HostControlError::partial_state())
            });
            if self
                .service
                .complete_project_input_cleanup(&cleanup, result)
                .is_err()
            {
                eprintln!(
                    "Deferred copied-input cleanup failed. Resolve the storage error and restart the Runtime Controller to retry."
                );
            }
            return self.publish();
        }
        if let Some(ActiveLifecycle::Launch(active)) = &self.lifecycle {
            if let Ok(append) = active.journal.try_recv() {
                // Rejection wakes the worker and prevents its next effect.
                let _ = self.service.commit_runtime_launch_event(
                    &active.operation,
                    active.attempt,
                    append,
                    now_ms,
                );
            }
            if let Ok(commit) = active.checkpoints.try_recv() {
                let result = self
                    .service
                    .commit_runtime_launch_checkpoint(commit.checkpoint, now_ms)
                    .map(|_| ());
                let _ = commit.reply.send(result);
            }
            if !active.worker.is_finished() {
                return Ok(());
            }
            let Some(ActiveLifecycle::Launch(active)) = self.lifecycle.take() else {
                unreachable!("selected launch")
            };
            let result = active
                .worker
                .join()
                .unwrap_or(Err(RuntimeLaunchReason::Uncertain));
            if active.cancellation_inspection {
                let observed = match result {
                    Ok(LaunchOutcome::Cancelled(observed)) => observed,
                    _ => RuntimeLaunchDisposition::Uncertain,
                };
                self.service
                    .settle_runtime_launch_cancellation(&active.operation, active.attempt, observed)
                    .map_err(|_| {
                        io::Error::other("runtime cancellation observation could not be persisted")
                    })?;
            } else if !self
                .service
                .runtime_launch_cancellation_requested(&active.operation, active.attempt)
                .map_err(|_| io::Error::other("runtime cancellation state could not be read"))?
            {
                let result = result
                    .and_then(|outcome| {
                        let LaunchOutcome::Ready(checkpoint) = outcome else {
                            return Err(RuntimeLaunchReason::OperationConflict);
                        };
                        self.service
                            .commit_runtime_launch_checkpoint(*checkpoint, now_ms)
                    })
                    .and_then(|_| {
                        self.service.complete_runtime_launch(
                            &active.operation,
                            active.attempt,
                            now_ms,
                        )
                    });
                if let Err(reason) = result {
                    self.service
                        .fail_runtime_launch(&active.operation, active.attempt, reason)
                        .map_err(|_| {
                            io::Error::other("runtime launch outcome could not be persisted")
                        })?;
                }
            }
            // A cancelled launch worker is now joined. Its next queue selection
            // performs read-only inspection; its result cannot become Ready.
            self.publish()?;
            return Ok(());
        }
        if let Some(job) = self
            .service
            .pending_retained_execution()
            .map_err(|_| io::Error::other("retained operation recovery could not be loaded"))?
            && self.retained_failed.as_ref() != Some(&job.core.request.idempotency_key)
        {
            return self.start_retained(job, Vec::new());
        }
        if let Some((job, resources)) = self
            .service
            .next_runtime_delete_execution()
            .map_err(|_| io::Error::other("runtime deletion recovery could not be loaded"))?
        {
            let target = self.service.runtime_target().clone();
            let (mut journal, events) = RuntimeExecutionJournal::from_records(job.journal.clone());
            let operation = job.operation_id.clone();
            let preview = job.preview.clone();
            let authorization = preview.as_ref().map_or_else(
                || job.request.idempotency_key.clone(),
                |preview| preview.destructive_authorization_id.clone(),
            );
            let worker = thread::Builder::new()
                .name("controller-lifecycle".into())
                .spawn(move || {
                    DockerFoundationProvider::new_for_mounted_engine(target)
                        .remove_runtime_environment(
                            &resources,
                            preview.as_ref(),
                            &authorization,
                            &operation,
                            &mut journal,
                            &mut || jiff::Timestamp::now().to_string(),
                        )
                })?;
            self.lifecycle = Some(ActiveLifecycle::Delete {
                job: Box::new(job),
                journal: events,
                worker,
            });
            return self.publish();
        }
        let next = self
            .service
            .next_runtime_launch_execution(now_ms)
            .map_err(|_| io::Error::other("runtime launch recovery could not be loaded"))?;
        self.publish()?;
        let Some((execution, retained)) = next else {
            if let Some(cleanup) = self
                .service
                .next_project_input_cleanup()
                .map_err(|_| io::Error::other("deferred input cleanup could not be loaded"))?
            {
                let work = cleanup.clone();
                let worker = thread::Builder::new()
                    .name("controller-lifecycle".into())
                    .spawn(move || work.execute())?;
                self.lifecycle = Some(ActiveLifecycle::InputCleanup { cleanup, worker });
            }
            return Ok(());
        };
        let operation = execution.receipt.operation_id.clone();
        let attempt = execution.receipt.attempt;
        let cancellation_inspection = execution.receipt.cancellation_requested;
        let prior = if cancellation_inspection {
            None
        } else {
            match self
                .service
                .runtime_launch_prior(&execution, retained.as_ref())
            {
                Ok(prior) => prior,
                Err(reason) => {
                    self.service
                        .fail_runtime_launch(&operation, attempt, reason)
                        .map_err(|_| io::Error::other("launch failure could not be saved"))?;
                    return self.publish();
                }
            }
        };
        let target = self.service.runtime_target().clone();
        let (mut journal, events) =
            RuntimeExecutionJournal::from_records(execution.journal.clone());
        let (checkpoints, received) = mpsc::sync_channel::<LaunchCheckpointCommit>(1);
        let worker = thread::Builder::new()
            .name("controller-lifecycle".into())
            .spawn(move || {
                let mut provider = DockerFoundationProvider::new_for_mounted_engine(target);
                let mut clock = jiff::Timestamp::now;
                if cancellation_inspection {
                    if execution.removal_requested {
                        return provider
                            .remove_cancelled_runtime_launch(
                                &execution,
                                retained.as_ref(),
                                &mut journal,
                                &mut || clock().to_string(),
                            )
                            .map(LaunchOutcome::Cancelled);
                    }
                    return Ok(LaunchOutcome::Cancelled(
                        provider.observe_runtime_launch_cancellation(&execution, retained.as_ref()),
                    ));
                }
                let mut commit = |checkpoint| {
                    let (reply, acknowledgement) = mpsc::sync_channel(1);
                    checkpoints
                        .try_send(LaunchCheckpointCommit { checkpoint, reply })
                        .map_err(|_| RuntimeLaunchReason::RuntimeUnavailable)?;
                    acknowledgement
                        .recv_timeout(Duration::from_secs(30))
                        .map_err(|_| RuntimeLaunchReason::Uncertain)?
                };
                let (authentication, checkpoint) = provider.realize_runtime_workspace(
                    &execution,
                    retained,
                    prior,
                    &mut journal,
                    &mut commit,
                    &mut clock,
                )?;
                provider
                    .realize_runtime_services(
                        &execution,
                        authentication,
                        &checkpoint,
                        &mut commit,
                        &mut journal,
                        &mut clock,
                    )
                    .map(|checkpoint| LaunchOutcome::Ready(Box::new(checkpoint)))
            })?;
        self.lifecycle = Some(ActiveLifecycle::Launch(ActiveLaunch {
            operation,
            attempt,
            cancellation_inspection,
            journal: events,
            checkpoints: received,
            worker,
        }));
        Ok(())
    }

    fn publish(&self) -> io::Result<()> {
        // Validate and build before taking the publication lock. No filesystem
        // or provider operation can run while a connection is reading it.
        let capability = self
            .service
            .capability_snapshot()
            .map_err(|e| classify_error(&e));
        let runtime_owned = capability
            .as_ref()
            .map(|snapshot| {
                snapshot
                    .environments
                    .iter()
                    .filter(|environment| {
                        self.service
                            .runtime_owns_environment(&environment.environment_id)
                    })
                    .map(|environment| environment.environment_id.clone())
                    .collect()
            })
            .unwrap_or_default();
        *self
            .published
            .write()
            .map_err(|_| io::Error::other("controller publication failed"))? = Published {
            capability,
            runtime_owned,
            project_checks: self.project_checks.clone(),
            lease: self.lease.clone(),
        };
        Ok(())
    }

    fn complete_wait(&mut self) -> io::Result<()> {
        if self.lease.strong_count() == 0 {
            self.waiting = None;
        }
        if self.lifecycle.is_some() {
            // A native strong-mode claim must not acquire lifecycle ownership
            // while the runtime worker is executing an admitted operation.
            return self.publish();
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
                    return Ok(Some(DockerControllerAdminResponse::DeleteClaim {
                        claim: Box::new(claim),
                    }));
                }
                if let Some(claim) = self.service.claim_fresh_launch(
                    &wait.runtime_id,
                    &wait.host_id,
                    wait.host_generation,
                )? {
                    return Ok(Some(DockerControllerAdminResponse::FreshClaim {
                        claim: Box::new(claim),
                    }));
                }
                let available =
                    self.service
                        .capability_snapshot()?
                        .fresh_host
                        .is_some_and(|host| {
                            host.host_id == wait.host_id
                                && host.host_generation == wait.host_generation
                                && host.available
                        });
                Ok((!available).then_some(DockerControllerAdminResponse::FreshEmpty))
            })();
            match claim {
                Ok(response) => response,
                Err(error) => Some(DockerControllerAdminResponse::Failed {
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

    fn handle(&mut self, work: Work) -> io::Result<()> {
        if let Work::Control(request, reply) = &work
            && request.validate().is_err()
        {
            let _ = reply.send(RuntimeControllerControlResponse::Failed {
                failure: RuntimeControllerControlFailure::Invalid,
            });
            return Ok(());
        }
        if let (Some(ActiveLifecycle::InspectProject { capability, .. }), Work::Admin(request, _)) =
            (&self.lifecycle, &work)
            && matches!(request.as_ref(), DockerControllerAdminRequest::UnregisterProject(request) if request.project_id == capability.project_id)
        {
            return work.unavailable();
        }
        if work.needs_lifecycle()
            && let Some(ActiveLifecycle::InspectServices { deferred, .. }) = &mut self.lifecycle
        {
            if deferred.len() == QUEUE_LIMIT {
                return work.unavailable();
            }
            deferred.push(work);
            return Ok(());
        }
        if let (
            Some(ActiveLifecycle::Retained { job, replies, .. }),
            Work::Control(RuntimeControllerControlRequest::Runtime { request }, reply),
        ) = (&mut self.lifecycle, &work)
            && matches!(request.as_ref(), RuntimeControllerRemoteRequest::Retained(request) if request == &job.core.request)
        {
            if replies.len() < CONNECTION_LIMIT {
                replies.push(reply.clone());
            } else {
                let _ = reply.send(RuntimeControllerControlResponse::Failed {
                    failure: RuntimeControllerControlFailure::Unavailable,
                });
            }
            return Ok(());
        }
        let deletion_replay = matches!((&self.lifecycle, &work),
            (Some(ActiveLifecycle::Delete { job, .. }), Work::Control(RuntimeControllerControlRequest::Runtime { request }, _))
            if matches!(request.as_ref(), spacesuit_core::runtime_control::RuntimeControllerRemoteRequest::Retained(request)
                if request == &job.request));
        if self.lifecycle.is_some() && !deletion_replay && work.needs_lifecycle() {
            return work.unavailable();
        }
        match work {
            Work::ListenerFailed(error) => return Err(error),
            Work::Control(request, reply) => {
                if let RuntimeControllerControlRequest::Runtime { request } = &request
                    && let RuntimeControllerRemoteRequest::Retained(request) = request.as_ref()
                    && request.operation == RuntimeControllerOperation::ObserveEnvironment
                {
                    return self.start_observation(request.clone(), reply);
                }
                if let RuntimeControllerControlRequest::Runtime { request } = &request
                    && let RuntimeControllerRemoteRequest::Retained(request) = request.as_ref()
                    && matches!(
                        request.operation,
                        RuntimeControllerOperation::StopEnvironment
                            | RuntimeControllerOperation::RestartEnvironment
                    )
                {
                    match self.service.admit_retained_execution(request.clone()) {
                        Ok(None) => {
                            let job = self
                                .service
                                .pending_retained_execution()
                                .map_err(|_| {
                                    io::Error::other(
                                        "admitted retained operation could not be loaded",
                                    )
                                })?
                                .ok_or_else(|| {
                                    io::Error::other("admitted retained operation is missing")
                                })?;
                            return self.start_retained(job, vec![reply]);
                        }
                        result => {
                            let response = retained_response(
                                result.map(|receipt| receipt.expect("terminal admission")),
                            );
                            self.complete_wait()?;
                            let _ = reply.send(response);
                            return Ok(());
                        }
                    }
                }
                let response = control_response(&mut self.service, request);
                self.complete_wait()?;
                let _ = reply.send(response);
            }
            Work::Admin(request, reply) => {
                if let DockerControllerAdminRequest::ProjectStatus(request) = request.as_ref() {
                    let response = match self.service.project_status(request) {
                        Ok(mut status) => {
                            status.capability = status.capability.map(|project| {
                                inspected_project_capability(project, &self.project_checks)
                            });
                            DockerControllerAdminResponse::ProjectStatus(status)
                        }
                        Err(error) => DockerControllerAdminResponse::Failed {
                            failure: classify_error(&error),
                        },
                    };
                    let _ = reply.send(AdminReply::Complete(Box::new(response)));
                    return Ok(());
                }
                if let DockerControllerAdminRequest::AttachRuntimeClient { request } =
                    request.as_ref()
                {
                    return self.start_client_attachment(request, reply);
                }
                if matches!(
                    request.as_ref(),
                    DockerControllerAdminRequest::ReleaseEnvironment { .. }
                        | DockerControllerAdminRequest::UnregisterEnvironment { .. }
                        | DockerControllerAdminRequest::CompleteDeleteEnvironment { .. }
                        | DockerControllerAdminRequest::CompleteFreshLaunch {
                            result: DockerFreshHostResult::NoEffect { .. },
                            ..
                        }
                ) {
                    return self.start_native_absence(request, reply);
                }
                let registration = match request.as_ref() {
                    DockerControllerAdminRequest::ReconcileEnvironment {
                        plan_fingerprint,
                        project_quota,
                        environment_generation,
                        readiness,
                        resources,
                    } => Some((
                        self.service.prepare_reconciled_environment(
                            plan_fingerprint.clone(),
                            *project_quota,
                            *environment_generation,
                            readiness.clone(),
                            *resources.clone(),
                        ),
                        None,
                    )),
                    DockerControllerAdminRequest::ImportEnvironment {
                        profile,
                        realization,
                        environment_generation,
                        readiness,
                        resources,
                    } => Some((
                        self.service.prepare_environment_import(
                            profile.clone(),
                            realization.clone(),
                            *environment_generation,
                            readiness.clone(),
                            *resources.clone(),
                        ),
                        None,
                    )),
                    DockerControllerAdminRequest::CompleteFreshLaunch {
                        fence,
                        result: DockerFreshHostResult::Created { import },
                    } => match self.service.prepare_fresh_environment_import(fence, import) {
                        Ok(Some(receipt)) => {
                            let _ = reply.send(AdminReply::Complete(Box::new(
                                DockerControllerAdminResponse::FreshCompleted { receipt },
                            )));
                            return self.complete_wait();
                        }
                        Ok(None) => Some((Ok(*import.clone()), Some(Box::new(fence.clone())))),
                        Err(error) => Some((Err(error), None)),
                    },
                    _ => None,
                };
                if let Some((prepared, fresh)) = registration {
                    match prepared {
                        Ok(import) => return self.start_registration(import, fresh, reply),
                        Err(error) => {
                            let _ = reply.send(AdminReply::Complete(Box::new(
                                DockerControllerAdminResponse::Failed {
                                    failure: classify_error(&error),
                                },
                            )));
                            return self.complete_wait();
                        }
                    }
                }
                let allow_delete = matches!(
                    *request,
                    DockerControllerAdminRequest::WaitAndClaimHostOperation { .. }
                );
                let response = if let DockerControllerAdminRequest::WaitAndClaimFreshLaunch {
                    runtime_id,
                    host_id,
                    host_generation,
                }
                | DockerControllerAdminRequest::WaitAndClaimHostOperation {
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
                        Err(error) => DockerControllerAdminResponse::Failed {
                            failure: classify_error(&error),
                        },
                    }
                } else {
                    admin_response(&mut self.service, *request)
                };
                self.complete_wait()?;
                let _ = reply.send(AdminReply::Complete(Box::new(response)));
            }
        }
        Ok(())
    }
}

impl Drop for Owner {
    fn drop(&mut self) {
        if let Ok(mut published) = self.published.write() {
            published.capability = Err(RuntimeControllerControlFailure::Unavailable);
        }
    }
}

pub(super) fn serve(configuration: ServeConfiguration) -> Result<(), Box<dyn Error>> {
    let service = open_service(configuration.runtime)?;
    let published = Arc::new(RwLock::new(Published {
        capability: Ok(service.capability_snapshot()?),
        runtime_owned: BTreeSet::new(),
        project_checks: BTreeMap::new(),
        lease: Weak::new(),
    }));
    let (work, requests) = mpsc::sync_channel(QUEUE_LIMIT);
    let connections = Connections {
        work,
        published: Arc::clone(&published),
        quota: service.installation_quota(),
    };
    // Only Hub and Controller mount the control volume. Its socket allows the
    // unprivileged Hub to connect without inheriting the engine socket group.
    let control = bind_socket(&configuration.socket, 0o711, 0o666)?;
    let admin = bind_socket(&configuration.admin_socket, 0o700, 0o600)?;
    listen(control, connections.clone(), false)?;
    listen(admin, connections, true)?;
    let mut owner = Owner {
        service,
        published,
        lease: Weak::new(),
        waiting: None,
        lifecycle: None,
        retained_failed: None,
        reported_recovery_failure: false,
        project_checks: BTreeMap::new(),
    };
    let mut recovery_cursor = None;
    loop {
        let now_ms = u64::try_from(jiff::Timestamp::now().as_millisecond())
            .map_err(|_| io::Error::other("controller clock precedes the Unix epoch"))?;
        owner.advance_lifecycle(now_ms)?;
        // Queued requests run before the next recovery tick. Nothing in the
        // acceptors or health/quota path waits for this loop or for Docker.
        match requests.recv_timeout(if owner.lifecycle.is_some() {
            Duration::from_millis(25)
        } else {
            Duration::from_secs(1)
        }) {
            Ok(work) => owner.handle(work)?,
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                return Err(io::Error::other("controller listeners stopped").into());
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {
                if owner.lifecycle.is_some()
                    || owner
                        .service
                        .pending_retained_execution()
                        .map_err(|_| {
                            io::Error::other("retained operation recovery could not be loaded")
                        })?
                        .is_some()
                {
                    continue;
                }
                // Completing a worker can leave admitted work queued. Select
                // it before another background inspection, even without a new
                // socket request to wake the owner between inspection ticks.
                owner.advance_lifecycle(now_ms)?;
                if owner.lifecycle.is_none() {
                    owner.start_project_inspection()?;
                }
                if owner.lifecycle.is_none() {
                    owner.start_service_inspection(&mut recovery_cursor)?;
                }
                owner.complete_wait()?;
            }
        }
    }
}

struct ConnectionPermit(Arc<AtomicUsize>);

impl ConnectionPermit {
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

fn listen(listener: UnixListener, connections: Connections, admin: bool) -> io::Result<()> {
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

fn dispatch(
    mut stream: UnixStream,
    connections: Connections,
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
                    connections.control(&mut stream)
                }
            })();
        })?;
    Ok(())
}

impl Connections {
    fn submit<T>(
        &self,
        work: impl FnOnce(SyncSender<T>) -> Work,
    ) -> Result<Receiver<T>, RuntimeControllerControlFailure> {
        let (reply, receiver) = mpsc::sync_channel(1);
        self.work
            .try_send(work(reply))
            .map_err(|_| RuntimeControllerControlFailure::Unavailable)?;
        Ok(receiver)
    }

    fn control(&self, stream: &mut UnixStream) -> io::Result<()> {
        let response =
            match spacesuit_core::runtime_control::read_runtime_controller_frame_with_limit(
                &mut *stream,
                spacesuit_core::runtime_control::MAX_RUNTIME_CONTROLLER_REQUEST_BYTES,
            ) {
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
        write_runtime_controller_frame(stream, &response)
    }

    fn admin(&self, stream: &mut UnixStream) -> io::Result<()> {
        let response =
            match read_runtime_controller_frame::<DockerControllerAdminRequest>(&mut *stream) {
                Ok(DockerControllerAdminRequest::QueryInstallationQuota {}) => {
                    DockerControllerAdminResponse::InstallationQuota { quota: self.quota }
                }
                Ok(request) => {
                    let waiting = matches!(
                        request,
                        DockerControllerAdminRequest::WaitAndClaimFreshLaunch { .. }
                            | DockerControllerAdminRequest::WaitAndClaimHostOperation { .. }
                    );
                    match self.submit(|reply| Work::Admin(Box::new(request), reply)) {
                        Ok(reply) if waiting => {
                            return wait_for_host(stream, reply, Instant::now() + WAIT_TIMEOUT);
                        }
                        Ok(reply) => match reply.recv() {
                            Ok(AdminReply::Complete(response)) => *response,
                            _ => DockerControllerAdminResponse::Failed {
                                failure: RuntimeControllerControlFailure::Unavailable,
                            },
                        },
                        Err(failure) => DockerControllerAdminResponse::Failed { failure },
                    }
                }
                Err(_) => DockerControllerAdminResponse::Failed {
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

fn wait_for_host(
    stream: &mut UnixStream,
    reply: Receiver<AdminReply>,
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
        None => None,
    }
    .unwrap_or(DockerControllerAdminResponse::FreshEmpty);
    stream.set_nonblocking(false)?;
    write_runtime_controller_frame(stream, &response)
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
