//! Authenticated SDK streams to an exact, already selected container. These
//! effects neither start workloads nor repair an unavailable target.
use crate::{
    Deployment, KubernetesClient, KubernetesError, KubernetesReason, NamespaceBinding, ObjectName,
    ObjectUid,
};

mod capture;
mod observation;
pub(crate) use observation::{IMAGE_METADATA_LIMIT, PACKAGE_METADATA_LIMIT, ReadObservation};

use k8s_openapi::{api::core::v1::Pod, apimachinery::pkg::apis::meta::v1::Status};
use kube::{
    Api,
    api::{AttachParams, AttachedProcess, Portforwarder},
};
use spacesuit_admission_supervisor::EXECUTABLE;
use spacesuit_core::{
    backend::{RuntimeConnection, RuntimeExit},
    process::{CancellationToken, NativeProcessTermination, SupervisedIo, SupervisedTermination},
};
use std::{
    io::{self, Read, Write},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt},
    sync::{oneshot, watch},
};

use crate::{
    client::{API_DEADLINE, executor},
    installation::{NAMESPACE_ANNOTATION, RUNTIME_ANNOTATION},
};

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize)]
pub struct PodSelection {
    pub namespace: NamespaceBinding,
    pub name: ObjectName,
    pub uid: ObjectUid,
    pub container_name: ObjectName,
    pub container_id: String,
    pub restart_count: i32,
    pub node_name: String,
}

fn changed() -> KubernetesError {
    KubernetesError::new(
        KubernetesReason::TargetMismatch,
        "selected Pod or container is absent, changed, stopped or terminating",
    )
}

pub(crate) fn select(
    deployment: &Deployment,
    namespace: &NamespaceBinding,
    pod: Pod,
    container: &ObjectName,
) -> Result<PodSelection, KubernetesError> {
    if ![
        &deployment.system_namespace,
        &deployment.workload_namespace,
        &deployment.network_engine.namespace,
    ]
    .contains(&namespace)
        || pod.metadata.namespace.as_deref() != Some(namespace.name.as_str())
        || pod.metadata.deletion_timestamp.is_some()
        || !pod
            .metadata
            .annotations
            .as_ref()
            .is_some_and(|annotations| {
                annotations.get(RUNTIME_ANNOTATION).map(String::as_str)
                    == Some(deployment.runtime_id.as_str())
                    && annotations.get(NAMESPACE_ANNOTATION).map(String::as_str)
                        == Some(namespace.uid.as_str())
            })
    {
        return Err(changed());
    }
    let status = pod.status.ok_or_else(changed)?;
    let mut containers = status
        .container_statuses
        .unwrap_or_default()
        .into_iter()
        .filter(|status| status.name == container.as_str());
    let status = containers.next().ok_or_else(changed)?;
    if containers.next().is_some()
        || status.restart_count < 0
        || status
            .state
            .as_ref()
            .and_then(|state| state.running.as_ref())
            .is_none()
    {
        return Err(changed());
    }
    let container_id = status
        .container_id
        .filter(|id| !id.is_empty() && id.len() <= 256)
        .ok_or_else(changed)?;
    Ok(PodSelection {
        namespace: namespace.clone(),
        name: ObjectName::new(pod.metadata.name.ok_or_else(changed)?)?,
        uid: ObjectUid::new(pod.metadata.uid.ok_or_else(changed)?)?,
        container_name: container.clone(),
        container_id,
        restart_count: status.restart_count,
        node_name: pod
            .spec
            .and_then(|spec| spec.node_name)
            .ok_or_else(changed)?,
    })
}

impl KubernetesClient {
    pub fn select_pod(
        &self,
        deployment: &Deployment,
        namespace: &NamespaceBinding,
        name: &ObjectName,
        container: &ObjectName,
    ) -> Result<PodSelection, KubernetesError> {
        self.check_installation(deployment)?;
        self.select_current_pod(deployment, namespace, name, container)
    }

    fn select_current_pod(
        &self,
        deployment: &Deployment,
        namespace: &NamespaceBinding,
        name: &ObjectName,
        container: &ObjectName,
    ) -> Result<PodSelection, KubernetesError> {
        let pods: Api<Pod> = Api::namespaced(self.api.clone(), namespace.name.as_str());
        let pod = self
            .call("read selected Pod", false, pods.get_opt(name.as_str()))?
            .ok_or_else(changed)?;
        select(deployment, namespace, pod, container)
    }

    pub fn check_pod(
        &self,
        deployment: &Deployment,
        selected: &PodSelection,
    ) -> Result<(), KubernetesError> {
        self.check_installation(deployment)?;
        self.check_current_pod(deployment, selected)
    }

    fn check_current_pod(
        &self,
        deployment: &Deployment,
        selected: &PodSelection,
    ) -> Result<(), KubernetesError> {
        if self.select_current_pod(
            deployment,
            &selected.namespace,
            &selected.name,
            &selected.container_name,
        )? != *selected
        {
            return Err(changed());
        }
        Ok(())
    }

    /// Owner argv or a fixed product entrypoint, never an API URL/Pod spec.
    /// Callers retain their existing request/output limits and cancellation.
    pub fn exec_stream(
        &self,
        deployment: &Deployment,
        selected: &PodSelection,
        argv: &[String],
        stdin: bool,
        tty: bool,
    ) -> Result<KubernetesStream, KubernetesError> {
        Self::stream_from_process(self.open_exec(deployment, selected, argv, stdin, tty)?)
    }

    fn stream_from_process(
        mut process: AttachedProcess,
    ) -> Result<KubernetesStream, KubernetesError> {
        let active = Arc::new(AtomicBool::new(true));
        let deadline = IoDeadline::default();
        let input = process.stdin().map(|stream| {
            Box::new(Writer::new(stream, active.clone(), deadline.clone())) as Box<dyn Write + Send>
        });
        let output = process.stdout().map(|stream| {
            Box::new(Reader::new(stream, active.clone(), deadline.clone())) as Box<dyn Read + Send>
        });
        let error = process.stderr().map(|stream| {
            Box::new(Reader::new(stream, active.clone(), deadline.clone())) as Box<dyn Read + Send>
        });
        let status = process
            .take_status()
            .expect("new exec has one status receiver");
        let (tx, rx) = oneshot::channel();
        executor()?.spawn(async move {
            let _ = tx.send(exit_status(status.await));
        });
        Ok(KubernetesStream {
            owner: StreamOwner::Exec(process),
            input,
            output,
            error,
            result: rx,
            exit: None,
            active,
            deadline,
        })
    }

    fn open_exec(
        &self,
        deployment: &Deployment,
        selected: &PodSelection,
        argv: &[String],
        stdin: bool,
        tty: bool,
    ) -> Result<AttachedProcess, KubernetesError> {
        self.check_pod(deployment, selected)?;
        self.open_exec_after_selection(deployment, selected, argv, stdin, tty)
    }

    fn open_exec_after_selection(
        &self,
        deployment: &Deployment,
        selected: &PodSelection,
        argv: &[String],
        stdin: bool,
        tty: bool,
    ) -> Result<AttachedProcess, KubernetesError> {
        let mut timing = spacesuit_core::backend::RuntimePhaseTiming::new(
            &deployment.runtime_id,
            "kubernetes.exec-upgrade",
        );
        let process = self.open_selected_exec(selected, argv, stdin, tty)?;
        timing.next("kubernetes.exec-input-fence");
        if let Err(mut error) = self.check_pod(deployment, selected) {
            process.abort();
            error.may_have_mutated = true;
            return Err(error);
        }
        Ok(process)
    }

    fn open_selected_exec(
        &self,
        selected: &PodSelection,
        argv: &[String],
        stdin: bool,
        tty: bool,
    ) -> Result<AttachedProcess, KubernetesError> {
        if argv.is_empty() || argv.iter().any(|arg| arg.contains('\0')) {
            return Err(KubernetesError::new(
                KubernetesReason::UnsupportedCapability,
                "exec requires valid argv",
            ));
        }
        let pods: Api<Pod> = Api::namespaced(self.api.clone(), selected.namespace.name.as_str());
        let params = AttachParams {
            container: Some(selected.container_name.as_str().into()),
            stdin,
            stdout: true,
            stderr: !tty,
            tty,
            ..Default::default()
        };
        self.call(
            "open selected exec stream",
            true,
            pods.exec(selected.name.as_str(), argv.to_vec(), &params),
        )
    }

    /// The only forwarded environment endpoint is its declared SSH port. The
    /// shared SSH client still verifies the exact saved host identity.
    pub fn forward_ssh(
        &self,
        deployment: &Deployment,
        selected: &PodSelection,
    ) -> Result<KubernetesStream, KubernetesError> {
        if selected.namespace != deployment.workload_namespace {
            return Err(changed());
        }
        self.check_pod(deployment, selected)?;
        let pods: Api<Pod> = Api::namespaced(self.api.clone(), selected.namespace.name.as_str());
        let mut forward = self.call(
            "open selected SSH forward",
            false,
            pods.portforward(selected.name.as_str(), &[2222]),
        )?;
        if let Err(error) = self.check_pod(deployment, selected) {
            forward.abort();
            return Err(error);
        }
        let stream = forward
            .take_stream(2222)
            .expect("selected port has one stream");
        let status = forward
            .take_error(2222)
            .expect("selected port has one error receiver");
        let (reader, writer) = tokio::io::split(stream);
        let active = Arc::new(AtomicBool::new(true));
        let deadline = IoDeadline::default();
        let (tx, rx) = oneshot::channel();
        executor()?.spawn(async move {
            let _ = tx.send(RuntimeExit {
                exit_code: Some(i32::from(status.await.is_some())),
            });
        });
        Ok(KubernetesStream {
            owner: StreamOwner::Forward(forward),
            input: Some(Box::new(Writer::new(
                writer,
                active.clone(),
                deadline.clone(),
            ))),
            output: Some(Box::new(Reader::new(
                reader,
                active.clone(),
                deadline.clone(),
            ))),
            error: None,
            result: rx,
            exit: None,
            active,
            deadline,
        })
    }
}

fn exit_status(status: Option<Status>) -> RuntimeExit {
    let exit_code = status.and_then(|status| {
        if status.status.as_deref() == Some("Success") {
            return Some(0);
        }
        status
            .details
            .and_then(|details| details.causes)
            .and_then(|causes| {
                causes
                    .into_iter()
                    .find(|cause| cause.reason.as_deref() == Some("ExitCode"))
            })
            .and_then(|cause| cause.message)
            .and_then(|code| code.parse().ok())
    });
    RuntimeExit { exit_code }
}

enum StreamOwner {
    Exec(AttachedProcess),
    Forward(Portforwarder),
}

pub struct KubernetesStream {
    owner: StreamOwner,
    input: Option<Box<dyn Write + Send>>,
    output: Option<Box<dyn Read + Send>>,
    error: Option<Box<dyn Read + Send>>,
    result: oneshot::Receiver<RuntimeExit>,
    exit: Option<RuntimeExit>,
    active: Arc<AtomicBool>,
    deadline: IoDeadline,
}

/// The original exec channel and exact process lifetime it launched. Only an
/// explicit caller interruption issues the fixed stop command.
pub struct NativeExecution {
    data: KubernetesStream,
    client: KubernetesClient,
    deployment: Deployment,
    selected: PodSelection,
    boot_nonce: String,
    pid: u32,
    start_ticks: u64,
}

fn unknown_completion() -> io::Error {
    io::Error::other("remote process completion is unconfirmed")
}

fn process_status(exit: RuntimeExit) -> io::Result<NativeProcessTermination> {
    let exit_code = exit
        .exit_code
        .and_then(|code| u32::try_from(code).ok())
        .ok_or_else(unknown_completion)?;
    Ok(NativeProcessTermination::Exit { exit_code })
}

fn read_process_identity(
    output: &mut dyn Read,
    configured: bool,
) -> io::Result<Option<(u32, u64)>> {
    let mut identity = [0; 12];
    output.read_exact(&mut identity)?;
    let pid = u32::from_be_bytes(identity[..4].try_into().expect("four PID bytes"));
    let start = u64::from_be_bytes(identity[4..].try_into().expect("eight start bytes"));
    if configured && (pid, start) == (0, 0) {
        return Ok(None);
    }
    if pid <= 1 || start == 0 {
        return Err(unknown_completion());
    }
    Ok(Some((pid, start)))
}

impl NativeExecution {
    pub(crate) fn into_stream(self) -> KubernetesStream {
        self.data
    }

    pub(crate) fn open(
        client: &KubernetesClient,
        deployment: &Deployment,
        selected: &PodSelection,
        boot_nonce: &str,
        supervisor_digest: &str,
        argv: &[String],
    ) -> Result<Self, KubernetesError> {
        client.check_pod(deployment, selected)?;
        Self::open_after_selection(
            client,
            deployment,
            selected,
            boot_nonce,
            supervisor_digest,
            argv,
        )
    }

    /// The owning caller has just selected and validated this exact Pod.
    pub(crate) fn open_after_selection(
        client: &KubernetesClient,
        deployment: &Deployment,
        selected: &PodSelection,
        boot_nonce: &str,
        supervisor_digest: &str,
        argv: &[String],
    ) -> Result<Self, KubernetesError> {
        Self::open_expected_after_selection(
            client,
            deployment,
            selected,
            boot_nonce,
            supervisor_digest,
            argv,
            None,
        )
        .map(|execution| execution.expect("direct exec requires a process identity"))
    }

    #[allow(clippy::too_many_arguments)] // One selected boot and its expected managed process.
    pub(crate) fn open_configured_after_selection(
        client: &KubernetesClient,
        deployment: &Deployment,
        selected: &PodSelection,
        boot_nonce: &str,
        supervisor_digest: &str,
        generation: u64,
        runtime_digest: &str,
        argv: &[String],
    ) -> Result<Option<Self>, KubernetesError> {
        Self::open_expected_after_selection(
            client,
            deployment,
            selected,
            boot_nonce,
            supervisor_digest,
            argv,
            Some((generation, runtime_digest)),
        )
    }

    fn open_expected_after_selection(
        client: &KubernetesClient,
        deployment: &Deployment,
        selected: &PodSelection,
        boot_nonce: &str,
        supervisor_digest: &str,
        argv: &[String],
        expected: Option<(u64, &str)>,
    ) -> Result<Option<Self>, KubernetesError> {
        let mut arguments = vec![
            EXECUTABLE.into(),
            if expected.is_some() {
                "exec-start-configured".into()
            } else {
                "exec-start".into()
            },
            boot_nonce.into(),
            supervisor_digest.into(),
        ];
        if let Some((generation, runtime_digest)) = expected {
            arguments.extend([generation.to_string(), runtime_digest.to_owned()]);
        }
        arguments.push("--".into());
        arguments.extend_from_slice(argv);
        let mut data = KubernetesClient::stream_from_process(
            client.open_exec_after_selection(deployment, selected, &arguments, true, false)?,
        )?;
        let identity = (|| {
            data.set_deadline(Instant::now() + API_DEADLINE)?;
            read_process_identity(
                data.output
                    .as_mut()
                    .ok_or_else(unknown_completion)?
                    .as_mut(),
                expected.is_some(),
            )
        })()
        .map_err(|_| KubernetesError {
            reason: KubernetesReason::AdmissionFailed,
            detail: "process completion is unknown; the command was not replayed",
            may_have_mutated: true,
        })?;
        let Some((pid, start_ticks)) = identity else {
            return Ok(None);
        };
        data.clear_deadline();
        Ok(Some(Self {
            data,
            client: client.clone(),
            deployment: deployment.clone(),
            selected: selected.clone(),
            boot_nonce: boot_nonce.into(),
            pid,
            start_ticks,
        }))
    }
}

impl SupervisedIo for NativeExecution {
    fn take_stdin(&mut self) -> Option<Box<dyn Write + Send>> {
        self.data.input.take()
    }
    fn take_stdout(&mut self) -> Option<Box<dyn Read + Send>> {
        self.data.output.take()
    }
    fn take_stderr(&mut self) -> Option<Box<dyn Read + Send>> {
        self.data.error.take()
    }
    fn poll_exit(&mut self) -> io::Result<Option<NativeProcessTermination>> {
        self.data.try_wait()?.map(process_status).transpose()
    }
    fn abort(&mut self) -> io::Result<NativeProcessTermination> {
        let status = self.poll_exit();
        self.data.terminate();
        status?.ok_or_else(unknown_completion)
    }
    fn cancel(&mut self) -> io::Result<(SupervisedTermination, NativeProcessTermination)> {
        if let Some(status) = self.poll_exit()? {
            return Ok((SupervisedTermination::Natural, status));
        }
        let result = (|| {
            let stopped = self
                .client
                .exec_captured(
                    &self.deployment,
                    &self.selected,
                    &[
                        EXECUTABLE.into(),
                        "kill-one".into(),
                        self.boot_nonce.clone(),
                        self.pid.to_string(),
                        self.start_ticks.to_string(),
                    ],
                    zeroize::Zeroizing::default(),
                    1024,
                    API_DEADLINE,
                    CancellationToken::default(),
                )
                .map_err(|_| unknown_completion())?;
            if stopped.exit_code != Some(0)
                || !stopped.stdout.is_empty()
                || !stopped.stderr.is_empty()
            {
                return Err(unknown_completion());
            }
            // The stop receipt alone cannot supply the original command's exit.
            if self.data.exit.is_none() {
                self.data.exit = Some(
                    executor()
                        .map_err(io::Error::other)?
                        .block_on(async {
                            tokio::time::timeout(Duration::from_secs(5), &mut self.data.result)
                                .await
                        })
                        .map_err(|_| unknown_completion())?
                        .map_err(|_| unknown_completion())?,
                );
            }
            let status = process_status(self.data.exit.clone().ok_or_else(unknown_completion)?)?;
            Ok((SupervisedTermination::Cancelled, status))
        })();
        if result.is_err() {
            self.data.terminate();
        }
        result
    }
    fn bound_io(&mut self, deadline: Instant) -> io::Result<()> {
        self.data.set_deadline(deadline)
    }
}

#[derive(Clone)]
struct IoDeadline(watch::Sender<Option<Instant>>);

impl Default for IoDeadline {
    fn default() -> Self {
        Self(watch::channel(None).0)
    }
}

impl KubernetesStream {
    pub(crate) fn wait_exit(&mut self) -> io::Result<RuntimeExit> {
        if self.exit.is_none() {
            self.exit = Some(
                executor()
                    .map_err(io::Error::other)?
                    .block_on(&mut self.result)
                    .map_err(|_| io::Error::other("Kubernetes exec ended without exit status"))?,
            );
        }
        Ok(self.exit.clone().expect("completed exec status"))
    }

    /// A finite product exchange can bound all frame I/O by one deadline.
    /// Interactive streams keep their existing caller-controlled lifetime.
    pub fn set_deadline(&mut self, deadline: Instant) -> io::Result<()> {
        self.deadline.0.send_replace(Some(deadline));
        Ok(())
    }

    fn clear_deadline(&mut self) {
        self.deadline.0.send_replace(None);
    }
}

async fn bounded_io<T>(
    deadline: &IoDeadline,
    action: impl std::future::Future<Output = io::Result<T>>,
) -> io::Result<T> {
    use futures_util::future::{Either, select};
    let expired = || {
        io::Error::new(
            io::ErrorKind::TimedOut,
            "Kubernetes stream deadline expired",
        )
    };
    let mut updates = deadline.0.subscribe();
    let mut action = Box::pin(action);
    loop {
        let bound = *updates.borrow_and_update();
        if bound.is_some_and(|bound| Instant::now() >= bound) {
            return Err(expired());
        }
        let changed = Box::pin(updates.changed());
        let next = select(action.as_mut(), changed);
        let next = match bound {
            Some(bound) => tokio::time::timeout_at(bound.into(), next)
                .await
                .map_err(|_| expired())?,
            None => next.await,
        };
        match next {
            Either::Left((result, changed)) => {
                drop(changed);
                if deadline
                    .0
                    .borrow()
                    .is_some_and(|bound| Instant::now() >= bound)
                {
                    return Err(expired());
                }
                return result;
            }
            Either::Right((changed, _)) => changed.map_err(|_| expired())?,
        }
    }
}

impl RuntimeConnection for KubernetesStream {
    fn take_stdin(&mut self) -> Option<Box<dyn Write + Send>> {
        self.input.take()
    }
    fn take_stdout(&mut self) -> Option<Box<dyn Read + Send>> {
        self.output.take()
    }
    fn take_stderr(&mut self) -> Option<Box<dyn Read + Send>> {
        self.error.take()
    }
    fn try_wait(&mut self) -> io::Result<Option<RuntimeExit>> {
        if self.exit.is_none() {
            match self.result.try_recv() {
                Ok(exit) => self.exit = Some(exit),
                Err(oneshot::error::TryRecvError::Empty) => {}
                Err(oneshot::error::TryRecvError::Closed) => {
                    self.exit = Some(RuntimeExit { exit_code: None })
                }
            }
        }
        Ok(self.exit.clone())
    }
    fn terminate(&mut self) {
        self.active.store(false, Ordering::Release);
        self.deadline.0.send_replace(Some(Instant::now()));
        match &self.owner {
            StreamOwner::Exec(process) => process.abort(),
            StreamOwner::Forward(forward) => forward.abort(),
        }
    }
}

impl Drop for KubernetesStream {
    fn drop(&mut self) {
        self.terminate();
    }
}

struct Reader<T> {
    stream: T,
    active: Arc<AtomicBool>,
    deadline: IoDeadline,
}
impl<T> Reader<T> {
    fn new(stream: T, active: Arc<AtomicBool>, deadline: IoDeadline) -> Self {
        Self {
            stream,
            active,
            deadline,
        }
    }
}
impl<T: AsyncRead + Unpin> Read for Reader<T> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        live(&self.active)?;
        let read = executor()
            .map_err(io::Error::other)?
            .block_on(bounded_io(&self.deadline, self.stream.read(buffer)))?;
        live(&self.active)?;
        Ok(read)
    }
}

struct Writer<T: AsyncWrite + Unpin + Send + 'static> {
    stream: Option<T>,
    active: Arc<AtomicBool>,
    deadline: IoDeadline,
}
impl<T: AsyncWrite + Unpin + Send + 'static> Writer<T> {
    fn new(stream: T, active: Arc<AtomicBool>, deadline: IoDeadline) -> Self {
        Self {
            stream: Some(stream),
            active,
            deadline,
        }
    }
}
impl<T: AsyncWrite + Unpin + Send + 'static> Write for Writer<T> {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        live(&self.active)?;
        executor().map_err(io::Error::other)?.block_on(bounded_io(
            &self.deadline,
            self.stream.as_mut().expect("open writer").write(buffer),
        ))
    }
    fn flush(&mut self) -> io::Result<()> {
        live(&self.active)?;
        executor().map_err(io::Error::other)?.block_on(bounded_io(
            &self.deadline,
            self.stream.as_mut().expect("open writer").flush(),
        ))
    }
}
impl<T: AsyncWrite + Unpin + Send + 'static> Drop for Writer<T> {
    fn drop(&mut self) {
        // API streaming v5 carries stdin EOF without closing stdout. Finite
        // shutdown is on the continuing executor, never another resident thread.
        if let Some(mut stream) = self.stream.take()
            && let Ok(runtime) = executor()
        {
            runtime.spawn(async move {
                let _ = tokio::time::timeout(crate::client::API_DEADLINE, stream.shutdown()).await;
            });
        }
    }
}

fn live(active: &AtomicBool) -> io::Result<()> {
    if active.load(Ordering::Acquire) {
        Ok(())
    } else {
        Err(io::Error::new(
            io::ErrorKind::NotConnected,
            "Kubernetes stream is closed",
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn native_identity_prefix_preserves_binary_program_output() {
        let tail: Vec<u8> = (0..=255).collect();
        let mut bytes = 23u32.to_be_bytes().to_vec();
        bytes.extend_from_slice(&456u64.to_be_bytes());
        bytes.extend_from_slice(&tail);
        for configured in [false, true] {
            let mut output = io::Cursor::new(&bytes);
            assert_eq!(
                read_process_identity(&mut output, configured).unwrap(),
                Some((23, 456))
            );
            let mut captured = Vec::new();
            io::Read::read_to_end(&mut output, &mut captured).unwrap();
            assert_eq!(captured, tail);
            assert!(read_process_identity(&mut &bytes[..11], configured).is_err());
        }
    }

    #[test]
    fn only_configured_exec_accepts_the_exact_not_started_prefix() {
        assert_eq!(
            read_process_identity(&mut &[0; 12][..], true).unwrap(),
            None
        );
        assert!(read_process_identity(&mut &[0; 12][..], false).is_err());
        for (pid, start) in [(0u32, 1u64), (1, 1), (2, 0)] {
            let bytes = [pid.to_be_bytes().as_slice(), start.to_be_bytes().as_slice()].concat();
            for configured in [false, true] {
                assert!(read_process_identity(&mut &bytes[..], configured).is_err());
            }
        }
    }

    #[test]
    fn updated_deadline_wakes_already_pending_io() {
        executor().unwrap().block_on(async {
            let deadline = IoDeadline::default();
            let trigger = deadline.clone();
            let (entered, waiting) = oneshot::channel();
            let reader = tokio::spawn(async move {
                entered.send(()).unwrap();
                bounded_io(&deadline, std::future::pending::<io::Result<()>>()).await
            });
            waiting.await.unwrap();
            trigger.0.send_replace(Some(Instant::now()));
            assert_eq!(
                reader.await.unwrap().unwrap_err().kind(),
                io::ErrorKind::TimedOut
            );
        });
    }

    #[test]
    fn finite_exchange_deadline_rejects_pending_io_and_late_buffered_bytes() {
        let runtime = executor().unwrap();
        let deadline = IoDeadline::default();
        deadline
            .0
            .send_replace(Some(Instant::now() + std::time::Duration::from_millis(50)));
        let (stream, mut peer) = tokio::io::duplex(8);
        let mut reader = Reader::new(stream, Arc::new(AtomicBool::new(true)), deadline.clone());
        assert_eq!(
            reader.read(&mut [0; 4]).unwrap_err().kind(),
            io::ErrorKind::TimedOut
        );
        runtime.block_on(peer.write_all(b"late")).unwrap();
        assert_eq!(
            reader.read(&mut [0; 4]).unwrap_err().kind(),
            io::ErrorKind::TimedOut
        );
    }

    #[test]
    fn transport_selection_binds_namespace_pod_and_running_container() {
        // TC-CON-BACKEND-KUBERNETES-001 / K02,K14: labels alone are not a selection.
        let deployment: Deployment =
            serde_json::from_value(crate::test_support::deployment()).unwrap();
        let namespace = &deployment.workload_namespace;
        let pod: Pod = serde_json::from_value(json!({"apiVersion":"v1","kind":"Pod",
            "metadata":{"name":"primary-0","namespace":namespace.name,
                "uid":"00000000-0000-0000-0000-000000000010", "annotations":{
                    RUNTIME_ANNOTATION:deployment.runtime_id, NAMESPACE_ANNOTATION:namespace.uid}},
            "spec":{"containers":[{"name":"environment","image":"fixture"}],"nodeName":"worker"},
            "status":{"containerStatuses":[{"name":"environment","containerID":"containerd://first",
                "image":"fixture","imageID":"fixture","ready":false,"restartCount":0,"state":{"running":{}}}]}
        })).unwrap();
        let container = ObjectName::new("environment").unwrap();
        let selected = select(&deployment, namespace, pod.clone(), &container).unwrap();
        let mut restarted = pod.clone();
        let status = &mut restarted
            .status
            .as_mut()
            .unwrap()
            .container_statuses
            .as_mut()
            .unwrap()[0];
        status.container_id = Some("containerd://second".into());
        status.restart_count = 1;
        assert_ne!(
            selected,
            select(&deployment, namespace, restarted, &container).unwrap()
        );
        let mut foreign = pod.clone();
        foreign.metadata.annotations = None;
        assert!(select(&deployment, namespace, foreign, &container).is_err());
        let mut stopped = pod;
        stopped
            .status
            .as_mut()
            .unwrap()
            .container_statuses
            .as_mut()
            .unwrap()[0]
            .state = None;
        assert!(select(&deployment, namespace, stopped, &container).is_err());
    }

    #[test]
    fn missing_exec_exit_is_unknown_and_cancellation_closes_taken_pipes() {
        assert!(process_status(RuntimeExit { exit_code: None }).is_err());
        for code in [130, 137] {
            assert_eq!(
                process_status(RuntimeExit {
                    exit_code: Some(code)
                })
                .unwrap(),
                NativeProcessTermination::Exit {
                    exit_code: code as u32
                },
            );
        }
        assert_eq!(exit_status(None).exit_code, None);
        let success: Status = serde_json::from_value(json!({"status":"Success"})).unwrap();
        assert_eq!(exit_status(Some(success)).exit_code, Some(0));
        let failed: Status = serde_json::from_value(
            json!({"status":"Failure","details":{"causes":[{"reason":"ExitCode","message":"7"}]}}),
        )
        .unwrap();
        assert_eq!(exit_status(Some(failed)).exit_code, Some(7));
        let active = Arc::new(AtomicBool::new(true));
        let (writer, mut reader) = tokio::io::duplex(32);
        let mut writer = Writer::new(writer, active.clone(), IoDeadline::default());
        writer.write_all(b"bounded").unwrap();
        let mut bytes = [0; 7];
        executor()
            .unwrap()
            .block_on(reader.read_exact(&mut bytes))
            .unwrap();
        assert_eq!(&bytes, b"bounded");
        active.store(false, Ordering::Release);
        assert!(writer.write_all(b"retired").is_err());
    }

    #[test]
    fn cancellation_during_read_does_not_deliver_a_buffered_frame() {
        struct CancelledRead(Arc<AtomicBool>);
        impl AsyncRead for CancelledRead {
            fn poll_read(
                self: std::pin::Pin<&mut Self>,
                _: &mut std::task::Context<'_>,
                buffer: &mut tokio::io::ReadBuf<'_>,
            ) -> std::task::Poll<io::Result<()>> {
                self.0.store(false, Ordering::Release);
                buffer.put_slice(b"late");
                std::task::Poll::Ready(Ok(()))
            }
        }
        let active = Arc::new(AtomicBool::new(true));
        let mut reader = Reader::new(CancelledRead(active.clone()), active, IoDeadline::default());
        assert_eq!(
            reader.read(&mut [0; 4]).unwrap_err().kind(),
            io::ErrorKind::NotConnected
        );
    }
}
