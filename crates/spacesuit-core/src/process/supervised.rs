use std::{
    io::{self, Read, Write},
    process::{Child, ExitStatus},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

use serde::Serialize;
use zeroize::Zeroizing;

use super::StderrObserver;
use crate::host_control::HostControlError;

const READ_CHUNK_BYTES: usize = 8 * 1024;
const SUPERVISION_POLL_INTERVAL: Duration = Duration::from_millis(2);

/// Limits fixed before a child starts. The smaller output byte limit is the
/// effective in-memory cap; the matching reason records which contract bound
/// was exhausted first.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SupervisionLimits {
    maximum_buffered_bytes: usize,
    maximum_retained_bytes: usize,
    timeout: Duration,
    drain_timeout: Duration,
}

impl SupervisionLimits {
    pub fn new(
        maximum_buffered_bytes: u64,
        maximum_retained_bytes: u64,
        timeout: Duration,
    ) -> Result<Self, HostControlError> {
        let maximum_buffered_bytes = usize::try_from(maximum_buffered_bytes)
            .map_err(|_| HostControlError::invalid("process buffer limit is too large"))?;
        let maximum_retained_bytes = usize::try_from(maximum_retained_bytes)
            .map_err(|_| HostControlError::invalid("process retention limit is too large"))?;
        if maximum_buffered_bytes == 0 || maximum_retained_bytes == 0 || timeout.is_zero() {
            return Err(HostControlError::invalid(
                "process supervision limits must be positive",
            ));
        }
        Ok(Self {
            maximum_buffered_bytes,
            maximum_retained_bytes,
            timeout,
            drain_timeout: timeout,
        })
    }

    pub fn with_drain_timeout(mut self, timeout: Duration) -> Result<Self, HostControlError> {
        if timeout.is_zero() {
            return Err(HostControlError::invalid(
                "process drain limit must be positive",
            ));
        }
        self.drain_timeout = timeout;
        Ok(self)
    }

    const fn effective_capacity(self) -> (usize, OutputCapacityReason) {
        if self.maximum_buffered_bytes <= self.maximum_retained_bytes {
            (
                self.maximum_buffered_bytes,
                OutputCapacityReason::BufferCapacityExhausted,
            )
        } else {
            (
                self.maximum_retained_bytes,
                OutputCapacityReason::RetentionCapacityExhausted,
            )
        }
    }
}

/// An explicit, clonable cancellation signal for one owned child.
#[derive(Clone, Debug, Default)]
pub struct CancellationToken(Arc<AtomicBool>);

impl CancellationToken {
    pub fn cancel(&self) {
        self.0.store(true, Ordering::Release);
    }

    #[must_use]
    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum OutputCapacityReason {
    ConsumerStalled,
    BufferCapacityExhausted,
    RetentionCapacityExhausted,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(
    tag = "kind",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase"
)]
pub enum NativeProcessTermination {
    Exit {
        exit_code: u32,
    },
    Signal {
        signal: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        platform_status: Option<u32>,
    },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SupervisedTermination {
    Natural,
    Cancelled,
    TimedOut,
    Backpressure(OutputCapacityReason),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SupervisedProcessOutcome {
    pub termination: SupervisedTermination,
    pub process: NativeProcessTermination,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
    pub buffer_high_water_bytes: u64,
    pub retained_bytes: u64,
}

/// One owned execution, either a native child or an authenticated provider
/// stream. Output limits, input delivery and cancellation have one owner.
pub trait SupervisedIo {
    fn take_stdin(&mut self) -> Option<Box<dyn Write + Send>>;
    fn take_stdout(&mut self) -> Option<Box<dyn Read + Send>>;
    fn take_stderr(&mut self) -> Option<Box<dyn Read + Send>>;
    fn poll_exit(&mut self) -> io::Result<Option<NativeProcessTermination>>;
    /// Return a confirmed status, or an error when remote completion is unknown.
    fn abort(&mut self) -> io::Result<NativeProcessTermination>;
    /// Explicit cancellation is distinct from releasing a remote transport.
    /// The execution owner decides whether natural completion already won.
    fn cancel(&mut self) -> io::Result<(SupervisedTermination, NativeProcessTermination)> {
        self.abort()
            .map(|status| (SupervisedTermination::Cancelled, status))
    }
    /// Bound remaining stream work after the process result is known or lost.
    fn bound_io(&mut self, _deadline: Instant) -> io::Result<()> {
        Ok(())
    }
}

impl SupervisedIo for Child {
    fn take_stdin(&mut self) -> Option<Box<dyn Write + Send>> {
        self.stdin.take().map(|pipe| Box::new(pipe) as _)
    }
    fn take_stdout(&mut self) -> Option<Box<dyn Read + Send>> {
        self.stdout.take().map(|pipe| Box::new(pipe) as _)
    }
    fn take_stderr(&mut self) -> Option<Box<dyn Read + Send>> {
        self.stderr.take().map(|pipe| Box::new(pipe) as _)
    }
    fn poll_exit(&mut self) -> io::Result<Option<NativeProcessTermination>> {
        self.try_wait()
            .map(|status| status.map(process_termination))
    }
    fn abort(&mut self) -> io::Result<NativeProcessTermination> {
        let _ = self.kill();
        self.wait().map(process_termination)
    }
}

pub fn supervise_process(
    process: impl SupervisedIo,
    stdin: Option<Vec<u8>>,
    limits: SupervisionLimits,
    cancellation: CancellationToken,
) -> Result<SupervisedProcessOutcome, HostControlError> {
    supervise_io(
        process,
        stdin.map(Zeroizing::new),
        limits,
        cancellation,
        None,
    )
}

#[derive(Clone, Copy)]
enum StreamKind {
    Stdout,
    Stderr,
}

struct Capture {
    stdout: Vec<u8>,
    stderr: Vec<u8>,
    retained_bytes: usize,
    high_water_bytes: usize,
    capacity_reported: bool,
}

enum WorkerEvent {
    Capacity(OutputCapacityReason),
    Io(io::ErrorKind, Instant),
}

/// Supervise an already-spawned shell-free child. Both output pipes are
/// drained concurrently and retained only to the declared aggregate cap.
pub fn supervise_child(
    child: Child,
    stdin: Option<Vec<u8>>,
    limits: SupervisionLimits,
    cancellation: CancellationToken,
) -> Result<SupervisedProcessOutcome, HostControlError> {
    supervise_child_zeroizing(child, stdin.map(Zeroizing::new), limits, cancellation, None)
}

pub(crate) fn supervise_child_zeroizing(
    child: Child,
    stdin: Option<Zeroizing<Vec<u8>>>,
    limits: SupervisionLimits,
    cancellation: CancellationToken,
    observer: Option<StderrObserver>,
) -> Result<SupervisedProcessOutcome, HostControlError> {
    supervise_io(child, stdin, limits, cancellation, observer)
}

fn supervise_io(
    mut child: impl SupervisedIo,
    stdin: Option<Zeroizing<Vec<u8>>>,
    limits: SupervisionLimits,
    cancellation: CancellationToken,
    observer: Option<StderrObserver>,
) -> Result<SupervisedProcessOutcome, HostControlError> {
    let (capacity, capacity_reason) = limits.effective_capacity();
    let capture = Arc::new(Mutex::new(Capture {
        stdout: Vec::new(),
        stderr: Vec::new(),
        retained_bytes: 0,
        high_water_bytes: 0,
        capacity_reported: false,
    }));
    let (events_tx, events_rx) = mpsc::channel();

    let Some(stdout) = child.take_stdout() else {
        let _ = child.abort();
        return Err(HostControlError::invalid(
            "supervised child stdout is not piped",
        ));
    };
    let Some(stderr) = child.take_stderr() else {
        let _ = child.abort();
        return Err(HostControlError::invalid(
            "supervised child stderr is not piped",
        ));
    };
    let Some(mut child_stdin) = child.take_stdin() else {
        let _ = child.abort();
        return Err(HostControlError::invalid(
            "supervised child stdin is not piped",
        ));
    };
    let stdout_reader = spawn_reader(
        stdout,
        StreamKind::Stdout,
        Arc::clone(&capture),
        events_tx.clone(),
        capacity,
        capacity_reason,
        None,
    );
    let stderr_reader = spawn_reader(
        stderr,
        StreamKind::Stderr,
        Arc::clone(&capture),
        events_tx.clone(),
        capacity,
        capacity_reason,
        observer,
    );

    let stdin_writer = thread::spawn(move || -> io::Result<()> {
        if let Some(input) = stdin {
            match child_stdin.write_all(&input) {
                Ok(()) => child_stdin.flush(),
                Err(error) if error.kind() == io::ErrorKind::BrokenPipe => Ok(()),
                Err(error) => Err(error),
            }
        } else {
            Ok(())
        }
    });

    let started = Instant::now();
    let mut controller_termination = None;
    let mut worker_error = None;
    let mut supervision_error = None;
    let status = loop {
        match child.poll_exit() {
            Ok(Some(status)) => break Ok(status),
            Ok(None) => {}
            Err(error) => {
                supervision_error =
                    Some(HostControlError::io("supervised child inspection", &error));
                break child.abort().map_err(|_| unknown_completion());
            }
        }

        match events_rx.try_recv() {
            Ok(WorkerEvent::Capacity(reason)) => {
                controller_termination = Some(SupervisedTermination::Backpressure(reason));
            }
            Ok(WorkerEvent::Io(kind, observed)) => {
                worker_error = Some((kind, observed));
            }
            Err(mpsc::TryRecvError::Empty) => {}
            Err(mpsc::TryRecvError::Disconnected) => {}
        }
        if controller_termination.is_none() && cancellation.is_cancelled() {
            controller_termination = Some(SupervisedTermination::Cancelled);
        }
        if controller_termination.is_none() && started.elapsed() >= limits.timeout {
            controller_termination = Some(SupervisedTermination::TimedOut);
        }
        if controller_termination.is_some() || worker_error.is_some() {
            break if controller_termination == Some(SupervisedTermination::Cancelled) {
                child.cancel().map(|(termination, status)| {
                    controller_termination =
                        (termination != SupervisedTermination::Natural).then_some(termination);
                    status
                })
            } else {
                child.abort()
            }
            .map_err(|_| unknown_completion());
        }
        thread::sleep(SUPERVISION_POLL_INTERVAL);
    };

    let drain = if status.is_ok() {
        limits.drain_timeout
    } else {
        Duration::ZERO
    };
    let drain_deadline = Instant::now() + drain;
    // Join every worker even on failure. A confirmed wait remains distinct from
    // capture failure; a transport release never manufactures a remote status.
    let io_results = [
        child
            .bound_io(drain_deadline)
            .map_err(|error| HostControlError::io("supervised output deadline", &error)),
        join_reader(stdout_reader),
        join_reader(stderr_reader),
        join_stdin(stdin_writer),
    ];
    let status = status?;
    if let Some(error) = supervision_error.or_else(|| io_results.into_iter().find_map(Result::err))
    {
        return Err(error);
    }
    while let Ok(event) = events_rx.try_recv() {
        match event {
            WorkerEvent::Capacity(reason) => {
                controller_termination.get_or_insert(SupervisedTermination::Backpressure(reason));
            }
            WorkerEvent::Io(kind, observed) => {
                worker_error.get_or_insert((kind, observed));
            }
        }
    }
    if let Some((kind, observed)) = worker_error {
        if kind == io::ErrorKind::TimedOut
            && observed >= drain_deadline
            && controller_termination != Some(SupervisedTermination::Cancelled)
        {
            controller_termination.get_or_insert(SupervisedTermination::Backpressure(
                OutputCapacityReason::ConsumerStalled,
            ));
        } else {
            return Err(HostControlError::io(
                "supervised child output read",
                &io::Error::from(kind),
            ));
        }
    }

    let capture = Arc::try_unwrap(capture)
        .map_err(|_| HostControlError::invalid("supervised output capture is still shared"))?
        .into_inner()
        .map_err(|_| HostControlError::invalid("supervised output capture was poisoned"))?;
    Ok(SupervisedProcessOutcome {
        termination: controller_termination.unwrap_or(SupervisedTermination::Natural),
        process: status,
        stdout: capture.stdout,
        stderr: capture.stderr,
        buffer_high_water_bytes: capture.high_water_bytes as u64,
        retained_bytes: capture.retained_bytes as u64,
    })
}

fn unknown_completion() -> HostControlError {
    HostControlError::backend_rejected(
        "process completion is unknown; the command was not replayed",
    )
}

fn spawn_reader<R: Read + Send + 'static>(
    mut reader: R,
    stream: StreamKind,
    capture: Arc<Mutex<Capture>>,
    events: mpsc::Sender<WorkerEvent>,
    capacity: usize,
    capacity_reason: OutputCapacityReason,
    mut observer: Option<StderrObserver>,
) -> thread::JoinHandle<()> {
    thread::spawn(move || {
        let mut chunk = [0_u8; READ_CHUNK_BYTES];
        loop {
            let count = match reader.read(&mut chunk) {
                Ok(0) => return,
                Ok(count) => count,
                Err(error) => {
                    let _ = events.send(WorkerEvent::Io(error.kind(), Instant::now()));
                    return;
                }
            };
            if let Some(observer) = &mut observer {
                observer(&chunk[..count]);
            }
            let mut captured = match capture.lock() {
                Ok(captured) => captured,
                Err(_) => {
                    let _ = events.send(WorkerEvent::Io(io::ErrorKind::Other, Instant::now()));
                    return;
                }
            };
            let remaining = capacity.saturating_sub(captured.retained_bytes);
            let retained = remaining.min(count);
            match stream {
                StreamKind::Stdout => captured.stdout.extend_from_slice(&chunk[..retained]),
                StreamKind::Stderr => captured.stderr.extend_from_slice(&chunk[..retained]),
            }
            captured.retained_bytes += retained;
            captured.high_water_bytes = captured.high_water_bytes.max(captured.retained_bytes);
            if retained != count && !captured.capacity_reported {
                captured.capacity_reported = true;
                let _ = events.send(WorkerEvent::Capacity(capacity_reason));
            }
        }
    })
}

fn join_reader(reader: thread::JoinHandle<()>) -> Result<(), HostControlError> {
    reader
        .join()
        .map_err(|_| HostControlError::invalid("supervised output reader terminated"))
}

fn join_stdin(writer: thread::JoinHandle<io::Result<()>>) -> Result<(), HostControlError> {
    writer
        .join()
        .map_err(|_| HostControlError::invalid("supervised stdin writer terminated"))?
        .map_err(|error| HostControlError::io("supervised child stdin write", &error))
}

fn process_termination(status: ExitStatus) -> NativeProcessTermination {
    if let Some(code) = status.code() {
        return NativeProcessTermination::Exit {
            exit_code: code as u32,
        };
    }

    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt as _;
        if let Some(signal) = status.signal() {
            return NativeProcessTermination::Signal {
                signal: format!("signal-{signal}"),
                platform_status: None,
            };
        }
    }

    NativeProcessTermination::Signal {
        signal: "platform-termination".to_owned(),
        platform_status: None,
    }
}

#[cfg(test)]
mod tests {
    use std::{
        ffi::OsString,
        io::{self, Read, Write},
        sync::{
            Arc,
            atomic::{AtomicUsize, Ordering},
        },
        thread,
        time::Duration,
    };

    use super::{
        CancellationToken, NativeProcessTermination, OutputCapacityReason, SupervisedIo,
        SupervisedProcessOutcome, SupervisedTermination, SupervisionLimits, supervise_process,
    };
    use crate::{
        host_control::{ErrorCategory, HostControlError, HostControlErrorCode},
        process::NativeCommand,
    };

    const FIXTURE_ENV: &str = "SPACESUIT_SUPERVISED_PROCESS_FIXTURE";

    #[test]
    fn fixture_child() {
        let Ok(mode) = std::env::var(FIXTURE_ENV) else {
            return;
        };
        match mode.as_str() {
            "echo" => {
                let mut input = Vec::new();
                std::io::stdin().read_to_end(&mut input).unwrap();
                std::io::stdout().write_all(&input).unwrap();
                std::io::stderr().write_all(b"fixture-stderr").unwrap();
            }
            "sleep" => thread::sleep(Duration::from_secs(10)),
            "observe" => {
                std::io::stderr().write_all(b"fixture-progress\n").unwrap();
                thread::sleep(Duration::from_secs(10));
            }
            "output" => std::io::stdout().write_all(&vec![b'x'; 64 * 1024]).unwrap(),
            other => panic!("unknown fixture mode {other}"),
        }
    }

    fn fixture(mode: &str) -> NativeCommand {
        NativeCommand::new(std::env::current_exe().unwrap())
            .unwrap()
            .args([
                OsString::from("--exact"),
                OsString::from("process::supervised::tests::fixture_child"),
                OsString::from("--nocapture"),
            ])
            .env(FIXTURE_ENV, mode)
    }

    fn limits(bytes: u64, timeout: Duration) -> SupervisionLimits {
        SupervisionLimits::new(bytes, bytes, timeout).unwrap()
    }

    const PRIVATE_ERROR: &str = "private-supervision-error-canary";

    struct ExitFixture {
        observation: Result<Option<NativeProcessTermination>, io::ErrorKind>,
        termination: Result<NativeProcessTermination, io::ErrorKind>,
        aborts: Arc<AtomicUsize>,
        output_fails: bool,
    }

    impl SupervisedIo for ExitFixture {
        fn take_stdin(&mut self) -> Option<Box<dyn Write + Send>> {
            Some(Box::new(io::sink()))
        }
        fn take_stdout(&mut self) -> Option<Box<dyn Read + Send>> {
            Some(if self.output_fails {
                Box::new(FailedRead)
            } else {
                Box::new(io::empty())
            })
        }
        fn take_stderr(&mut self) -> Option<Box<dyn Read + Send>> {
            Some(Box::new(io::empty()))
        }
        fn poll_exit(&mut self) -> io::Result<Option<NativeProcessTermination>> {
            self.observation
                .clone()
                .map_err(|kind| io::Error::new(kind, PRIVATE_ERROR))
        }
        fn abort(&mut self) -> io::Result<NativeProcessTermination> {
            self.aborts.fetch_add(1, Ordering::SeqCst);
            self.termination
                .clone()
                .map_err(|kind| io::Error::new(kind, PRIVATE_ERROR))
        }
    }

    struct FailedRead;
    impl Read for FailedRead {
        fn read(&mut self, _bytes: &mut [u8]) -> io::Result<usize> {
            Err(io::Error::other(PRIVATE_ERROR))
        }
    }

    fn observed_exit(
        observation: Result<Option<NativeProcessTermination>, io::ErrorKind>,
        termination: Result<NativeProcessTermination, io::ErrorKind>,
        cancel: bool,
        output_fails: bool,
    ) -> (Result<SupervisedProcessOutcome, HostControlError>, usize) {
        let aborts = Arc::new(AtomicUsize::new(0));
        let cancellation = CancellationToken::default();
        if cancel {
            cancellation.cancel();
        }
        let process = ExitFixture {
            observation,
            termination,
            aborts: aborts.clone(),
            output_fails,
        };
        let result = supervise_process(
            process,
            None,
            limits(1024, Duration::from_secs(1)),
            cancellation,
        );
        (result, aborts.load(Ordering::SeqCst))
    }

    #[test]
    fn unconfirmed_observation_and_abort_report_unknown_without_private_errors() {
        for (observation, cancel) in [(Err(io::ErrorKind::Interrupted), false), (Ok(None), true)] {
            let (result, aborts) =
                observed_exit(observation, Err(io::ErrorKind::Interrupted), cancel, false);
            let error = result.unwrap_err();
            assert_eq!(error.code, HostControlErrorCode::BackendFailure);
            assert_eq!(error.category, ErrorCategory::Backend);
            assert_eq!(
                error.message,
                "process completion is unknown; the command was not replayed"
            );
            assert!(!error.retryable);
            assert!(!error.to_string().contains(PRIVATE_ERROR));
            assert_eq!(aborts, 1);
        }
    }

    #[test]
    fn confirmed_abort_preserves_inspection_and_cancellation_results() {
        let exit = NativeProcessTermination::Exit { exit_code: 7 };
        let (result, aborts) = observed_exit(
            Err(io::ErrorKind::BrokenPipe),
            Ok(exit.clone()),
            false,
            false,
        );
        let error = result.unwrap_err();
        assert_eq!(error.category, ErrorCategory::Internal);
        assert_eq!(
            error.message,
            "supervised child inspection failed (BrokenPipe)"
        );
        assert!(!error.to_string().contains(PRIVATE_ERROR));
        assert_eq!(aborts, 1);
        let (result, aborts) = observed_exit(Ok(None), Ok(exit.clone()), true, false);
        let result = result.unwrap();
        assert_eq!(result.termination, SupervisedTermination::Cancelled);
        assert_eq!(result.process, exit);
        assert_eq!(aborts, 1);
    }

    #[test]
    fn confirmed_exit_preserves_success_and_ordinary_output_failure() {
        let exit = NativeProcessTermination::Exit { exit_code: 0 };
        for output_fails in [false, true] {
            let (result, aborts) = observed_exit(
                Ok(Some(exit.clone())),
                Err(io::ErrorKind::Other),
                false,
                output_fails,
            );
            assert_eq!(aborts, 0);
            if output_fails {
                let error = result.unwrap_err();
                assert_eq!(error.category, ErrorCategory::Internal);
                assert_eq!(error.message, "supervised child output read failed (Other)");
                assert!(!error.to_string().contains(PRIVATE_ERROR));
            } else {
                let result = result.unwrap();
                assert_eq!(result.termination, SupervisedTermination::Natural);
                assert_eq!(result.process, exit);
            }
        }
    }

    #[test]
    fn confirmed_cancellation_with_failed_output_drain_is_an_output_error() {
        struct DelayedRead(std::sync::mpsc::Receiver<std::time::Instant>);
        impl Read for DelayedRead {
            fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
                let deadline = self.0.recv().unwrap();
                thread::sleep(deadline.saturating_duration_since(std::time::Instant::now()));
                Err(io::ErrorKind::TimedOut.into())
            }
        }
        struct CancelledDrain {
            reader: Option<DelayedRead>,
            deadline: std::sync::mpsc::Sender<std::time::Instant>,
        }
        impl SupervisedIo for CancelledDrain {
            fn take_stdin(&mut self) -> Option<Box<dyn Write + Send>> {
                Some(Box::new(io::sink()))
            }
            fn take_stdout(&mut self) -> Option<Box<dyn Read + Send>> {
                self.reader.take().map(|reader| Box::new(reader) as _)
            }
            fn take_stderr(&mut self) -> Option<Box<dyn Read + Send>> {
                Some(Box::new(io::empty()))
            }
            fn poll_exit(&mut self) -> io::Result<Option<NativeProcessTermination>> {
                Ok(None)
            }
            fn abort(&mut self) -> io::Result<NativeProcessTermination> {
                Ok(NativeProcessTermination::Exit { exit_code: 137 })
            }
            fn bound_io(&mut self, deadline: std::time::Instant) -> io::Result<()> {
                self.deadline.send(deadline).unwrap();
                Ok(())
            }
        }
        let (deadline, reader) = std::sync::mpsc::channel();
        let process = CancelledDrain {
            reader: Some(DelayedRead(reader)),
            deadline,
        };
        let cancellation = CancellationToken::default();
        cancellation.cancel();
        let error = supervise_process(
            process,
            None,
            limits(1024, Duration::from_secs(1))
                .with_drain_timeout(Duration::from_millis(1))
                .unwrap(),
            cancellation,
        )
        .unwrap_err();
        assert_eq!(error.category, ErrorCategory::Internal);
        assert_eq!(
            error.message,
            "supervised child output read failed (TimedOut)"
        );
    }

    #[test]
    fn limits_are_positive() {
        assert!(SupervisionLimits::new(0, 1, Duration::from_secs(1)).is_err());
        assert!(SupervisionLimits::new(1, 0, Duration::from_secs(1)).is_err());
        assert!(SupervisionLimits::new(1, 1, Duration::ZERO).is_err());
    }

    #[test]
    fn stdin_and_both_outputs_are_drained_without_a_tty() {
        let outcome = fixture("echo")
            .run_supervised(
                Some(b"literal stdin".to_vec()),
                limits(64 * 1024, Duration::from_secs(5)),
                CancellationToken::default(),
            )
            .unwrap();
        assert_eq!(outcome.termination, SupervisedTermination::Natural);
        assert_eq!(
            outcome.process,
            NativeProcessTermination::Exit { exit_code: 0 }
        );
        assert!(
            String::from_utf8_lossy(&outcome.stdout).contains("literal stdin"),
            "fixture output should contain its stdin"
        );
        assert!(
            String::from_utf8_lossy(&outcome.stderr).contains("fixture-stderr"),
            "stderr must be drained independently"
        );
    }

    #[test]
    fn timeout_terminates_the_owned_child() {
        let outcome = fixture("sleep")
            .run_supervised(
                None,
                limits(64 * 1024, Duration::from_millis(30)),
                CancellationToken::default(),
            )
            .unwrap();
        assert_eq!(outcome.termination, SupervisedTermination::TimedOut);
    }

    #[test]
    // TC-ACC-HOST-CONTROL-002: progress arrives while the command is still running.
    fn stderr_observer_is_live_and_preserves_captured_output() {
        let cancellation = CancellationToken::default();
        let stop = cancellation.clone();
        let outcome = fixture("observe")
            .stderr_observer(Box::new(move |bytes| {
                if bytes
                    .windows(b"fixture-progress".len())
                    .any(|part| part == b"fixture-progress")
                {
                    stop.cancel();
                }
            }))
            .run_supervised(
                None,
                limits(64 * 1024, Duration::from_secs(5)),
                cancellation,
            )
            .unwrap();
        assert_eq!(outcome.termination, SupervisedTermination::Cancelled);
        assert!(
            outcome
                .stderr
                .windows(b"fixture-progress".len())
                .any(|part| part == b"fixture-progress")
        );
    }

    #[test]
    fn stderr_observer_preserves_plain_and_secret_stdin_execution() {
        for secret_input in [false, true] {
            let seen = Arc::new(std::sync::Mutex::new(Vec::new()));
            let capture = seen.clone();
            let command = fixture("echo").stderr_observer(Box::new(move |bytes| {
                capture.lock().unwrap().extend_from_slice(bytes);
            }));
            let stderr = if secret_input {
                let outcome = command
                    .run_supervised_secret(
                        zeroize::Zeroizing::new(b"input-fixture".to_vec()),
                        limits(64 * 1024, Duration::from_secs(5)),
                        CancellationToken::default(),
                    )
                    .unwrap();
                assert_eq!(outcome.termination, SupervisedTermination::Natural);
                assert!(
                    outcome
                        .stdout
                        .windows(b"input-fixture".len())
                        .any(|part| part == b"input-fixture")
                );
                outcome.stderr
            } else {
                let outcome = command.run().unwrap();
                assert_eq!(outcome.exit_code, Some(0));
                outcome.stderr
            };
            assert_eq!(stderr, b"fixture-stderr");
            assert_eq!(*seen.lock().unwrap(), stderr);
        }
    }

    #[test]
    fn explicit_cancellation_is_not_reported_as_timeout() {
        let cancellation = CancellationToken::default();
        let trigger = cancellation.clone();
        let canceller = thread::spawn(move || {
            thread::sleep(Duration::from_millis(20));
            trigger.cancel();
        });
        let outcome = fixture("sleep")
            .run_supervised(
                None,
                limits(64 * 1024, Duration::from_secs(5)),
                cancellation,
            )
            .unwrap();
        canceller.join().unwrap();
        assert_eq!(outcome.termination, SupervisedTermination::Cancelled);
    }

    #[test]
    fn output_capacity_is_bounded_and_classified() {
        let outcome = fixture("output")
            .run_supervised(
                None,
                SupervisionLimits::new(1024, 2048, Duration::from_secs(5)).unwrap(),
                CancellationToken::default(),
            )
            .unwrap();
        assert_eq!(
            outcome.termination,
            SupervisedTermination::Backpressure(OutputCapacityReason::BufferCapacityExhausted)
        );
        assert_eq!(outcome.retained_bytes, 1024);
        assert_eq!(outcome.buffer_high_water_bytes, 1024);
        assert!(outcome.stdout.len() <= 1024);
        assert!(outcome.stderr.len() <= 1024);
    }
}
