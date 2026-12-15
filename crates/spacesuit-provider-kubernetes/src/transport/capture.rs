use super::*;
use spacesuit_core::{
    backend::CapturedExecResult, configuration::Digest, process::CancellationToken,
};
use std::{future::Future, sync::atomic::AtomicUsize, time::Duration};
use tokio::task::JoinSet;
use zeroize::Zeroizing;

fn incomplete(detail: &'static str) -> KubernetesError {
    KubernetesError {
        reason: KubernetesReason::ApiUnavailable,
        detail,
        may_have_mutated: true,
    }
}

/// Async SDK pipes share one output allowance. No request creates an executor
/// or blocking reader threads, and an error aborts every sibling I/O task.
#[allow(
    deprecated,
    reason = "Atomic try_update is unstable on the Rust 1.94 minimum"
)]
async fn read_output(
    mut stream: impl AsyncRead + Unpin,
    remaining: Arc<AtomicUsize>,
) -> Result<Vec<u8>, KubernetesError> {
    let mut bytes = Vec::new();
    let mut buffer = [0; 8192];
    loop {
        let read = stream
            .read(&mut buffer)
            .await
            .map_err(|_| incomplete("captured exec output I/O failed"))?;
        if read == 0 {
            return Ok(bytes);
        }
        remaining
            .fetch_update(Ordering::AcqRel, Ordering::Acquire, |left| {
                left.checked_sub(read)
            })
            .map_err(|_| incomplete("captured exec output exceeded its bound"))?;
        bytes.extend_from_slice(&buffer[..read]);
    }
}

enum Completed {
    Input,
    Output(Vec<u8>),
    Error(Vec<u8>),
    Status(RuntimeExit),
}

#[derive(Default)]
struct CaptureProgress {
    entered: Option<Instant>,
    input: bool,
    stdout: bool,
    stderr: bool,
    status: bool,
}

fn live(
    deadline: Instant,
    cancellation: &CancellationToken,
    deadline_detail: &'static str,
) -> Result<(), KubernetesError> {
    if cancellation.is_cancelled() {
        Err(incomplete("captured exec was cancelled"))
    } else if Instant::now() >= deadline {
        Err(incomplete(deadline_detail))
    } else {
        Ok(())
    }
}

#[allow(clippy::too_many_arguments)] // One finite exchange over the four SDK channels.
async fn capture(
    mut input: impl AsyncWrite + Unpin + Send + 'static,
    output: impl AsyncRead + Unpin + Send + 'static,
    error: impl AsyncRead + Unpin + Send + 'static,
    status: impl Future<Output = Option<Status>> + Send + 'static,
    bytes: Zeroizing<Vec<u8>>,
    maximum: usize,
    deadline: Instant,
    cancellation: CancellationToken,
    progress: &mut CaptureProgress,
) -> Result<CapturedExecResult, KubernetesError> {
    progress.entered = Some(Instant::now());
    live(
        deadline,
        &cancellation,
        "captured exec deadline expired before capture began",
    )?;
    let remaining = Arc::new(AtomicUsize::new(maximum));
    let mut jobs = JoinSet::new();
    jobs.spawn(async move {
        input
            .write_all(&bytes)
            .await
            .map_err(|_| incomplete("captured exec input I/O failed"))?;
        input
            .shutdown()
            .await
            .map_err(|_| incomplete("captured exec input I/O failed"))?;
        Ok(Completed::Input)
    });
    let allowance = remaining.clone();
    jobs.spawn(async move { read_output(output, allowance).await.map(Completed::Output) });
    jobs.spawn(async move { read_output(error, remaining).await.map(Completed::Error) });
    jobs.spawn(async move { Ok(Completed::Status(exit_status(status.await))) });
    let cancellation_watch = cancellation.clone();
    jobs.spawn(async move {
        loop {
            live(
                deadline,
                &cancellation_watch,
                "captured exec deadline expired during capture",
            )?;
            tokio::time::sleep(
                Duration::from_millis(10).min(deadline.saturating_duration_since(Instant::now())),
            )
            .await;
        }
    });
    let result = async {
        let mut stdout = Vec::new();
        let mut stderr = Vec::new();
        let mut exit_code = None;
        for _ in 0..4 {
            match jobs
                .join_next()
                .await
                .ok_or_else(|| incomplete("captured exec worker is unavailable"))?
                .map_err(|_| incomplete("captured exec worker failed"))??
            {
                Completed::Input => progress.input = true,
                Completed::Output(bytes) => {
                    progress.stdout = true;
                    stdout = bytes;
                }
                Completed::Error(bytes) => {
                    progress.stderr = true;
                    stderr = bytes;
                }
                Completed::Status(exit) => {
                    progress.status = true;
                    exit_code = exit.exit_code;
                }
            }
        }
        live(
            deadline,
            &cancellation,
            "captured exec deadline expired during capture",
        )?;
        Ok(CapturedExecResult {
            exit_code,
            stdout_digest: Digest::of_bytes(&stdout),
            stderr_digest: Digest::of_bytes(&stderr),
            stdout,
            stderr,
        })
    }
    .await;
    // Completion and every failure close and join all owned stream tasks.
    jobs.shutdown().await;
    result
}

impl KubernetesClient {
    /// Capture a finite command through the same exact Pod selection as live
    /// streams. The shared caller fixes limits and owns uncertain-effect retry.
    #[allow(clippy::too_many_arguments)]
    pub fn exec_captured(
        &self,
        deployment: &Deployment,
        selected: &PodSelection,
        argv: &[String],
        input: Zeroizing<Vec<u8>>,
        maximum_output: usize,
        timeout: Duration,
        cancellation: CancellationToken,
    ) -> Result<CapturedExecResult, KubernetesError> {
        let result = self.capture_selected(
            selected,
            input,
            maximum_output,
            timeout,
            cancellation,
            || self.open_exec(deployment, selected, argv, true, false),
        )?;
        self.check_pod(deployment, selected).map_err(|mut error| {
            error.may_have_mutated = true;
            error
        })?;
        Ok(result)
    }

    /// The owner already selected the exact workload and checks it again when
    /// accepting the reply. Always fence namespaces and the Pod after upgrade,
    /// before capture can write any private request bytes.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn exec_captured_owner_exchange(
        &self,
        deployment: &Deployment,
        selected: &PodSelection,
        argv: &[String],
        input: Zeroizing<Vec<u8>>,
        maximum_output: usize,
        timeout: Duration,
        cancellation: CancellationToken,
    ) -> Result<CapturedExecResult, KubernetesError> {
        let mut timing = spacesuit_core::backend::RuntimePhaseTiming::new(
            &deployment.runtime_id,
            "native.owner-exec-open",
        );
        self.capture_selected(
            selected,
            input,
            maximum_output,
            timeout,
            cancellation,
            || {
                let process =
                    self.open_exec_after_selection(deployment, selected, argv, true, false)?;
                timing.next("native.owner-exec-completion");
                Ok(process)
            },
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn capture_selected(
        &self,
        selected: &PodSelection,
        input: Zeroizing<Vec<u8>>,
        maximum_output: usize,
        timeout: Duration,
        cancellation: CancellationToken,
        open: impl FnOnce() -> Result<AttachedProcess, KubernetesError>,
    ) -> Result<CapturedExecResult, KubernetesError> {
        if maximum_output == 0 || timeout.is_zero() || cancellation.is_cancelled() {
            return Err(KubernetesError::new(
                KubernetesReason::UnsupportedCapability,
                "exec requires a live request with positive bounds",
            ));
        }
        let started = Instant::now();
        let deadline = started.checked_add(timeout).ok_or_else(|| {
            KubernetesError::new(
                KubernetesReason::UnsupportedCapability,
                "exec deadline is invalid",
            )
        })?;
        let mut process = open()?;
        let mut progress = CaptureProgress::default();
        let result = executor()?.block_on(capture(
            process.stdin().expect("captured exec has stdin"),
            process.stdout().expect("captured exec has stdout"),
            process.stderr().expect("captured exec has stderr"),
            process.take_status().expect("captured exec has status"),
            input,
            maximum_output,
            deadline,
            cancellation,
            &mut progress,
        ));
        let finished = Instant::now();
        process.abort();
        if let Err(error) = &result {
            let entered = progress.entered.expect("capture recorded its entry");
            let _ = writeln!(
                io::stderr(),
                "spacesuit-diagnostic scope=captured-exec budget_ms={} setup_ms={} remaining_ms={} capture_ms={} input_observed={} stdout_observed={} stderr_observed={} status_observed={} reason={} uncertain={} pod={} container={}",
                timeout.as_millis(),
                entered.duration_since(started).as_millis(),
                deadline.saturating_duration_since(entered).as_millis(),
                finished.duration_since(entered).as_millis(),
                progress.input,
                progress.stdout,
                progress.stderr,
                progress.status,
                error.reason.as_str(),
                error.may_have_mutated,
                Digest::of_text(selected.uid.as_str()),
                Digest::of_text(&selected.container_id),
            );
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        pin::Pin,
        task::{Context, Poll},
    };

    #[test]
    fn binary_capture_delivers_stdin_eof_while_reading_both_outputs() {
        // TC-CON-BACKEND-KUBERNETES-001: bounded binary IO and exact exit status.
        executor().unwrap().block_on(async {
            let (input, mut stdin) = tokio::io::duplex(32);
            let (mut stdout, output) = tokio::io::duplex(32);
            let (mut stderr, error) = tokio::io::duplex(32);
            let sent: Vec<u8> = (0..=255).cycle().take(4096).collect();
            let expected = sent.clone();
            let peer = tokio::spawn(async move {
                // More than a pipeful of output before reading input proves
                // the request cannot wait for all stdin before draining output.
                stdout.write_all(&expected).await.unwrap();
                stderr.write_all(&[255; 256]).await.unwrap();
                let mut received = Vec::new();
                stdin.read_to_end(&mut received).await.unwrap();
                assert_eq!(received, expected);
            });
            let mut progress = CaptureProgress::default();
            let output = capture(input, output, error, async { Some(serde_json::from_value(serde_json::json!({"status":"Failure", "details":{"causes":[{"reason":"ExitCode", "message":"7"}]}})).unwrap()) }, Zeroizing::new(sent.clone()), 4352, Instant::now() + Duration::from_secs(2), CancellationToken::default(), &mut progress).await.unwrap();
            peer.await.unwrap();
            assert!(progress.input && progress.stdout && progress.stderr && progress.status);
            assert_eq!(output.exit_code, Some(7));
            assert_eq!(output.stdout, sent);
            assert_eq!(output.stderr, vec![255; 256]);
        });
    }

    #[test]
    fn status_completion_is_observed_without_inventing_an_exit_code() {
        executor().unwrap().block_on(async {
            for status_ready in [true, false] {
                let mut progress = CaptureProgress::default();
                let result = capture(
                    tokio::io::sink(),
                    tokio::io::empty(),
                    tokio::io::empty(),
                    async move {
                        if status_ready {
                            None
                        } else {
                            std::future::pending().await
                        }
                    },
                    Zeroizing::new(Vec::new()),
                    16,
                    Instant::now() + Duration::from_secs(2),
                    CancellationToken::default(),
                    &mut progress,
                )
                .await;
                assert!(progress.input && progress.stdout && progress.stderr);
                assert_eq!(progress.status, status_ready);
                if status_ready {
                    assert_eq!(result.unwrap().exit_code, None);
                } else {
                    let error = result.unwrap_err();
                    assert_eq!(error.reason, KubernetesReason::ApiUnavailable);
                    assert!(error.may_have_mutated);
                    assert_eq!(
                        error.detail,
                        "captured exec deadline expired during capture"
                    );
                }
            }
        });
    }

    #[test]
    fn output_allowance_is_shared_and_overflow_is_an_error() {
        executor().unwrap().block_on(async {
            let remaining = Arc::new(AtomicUsize::new(7));
            assert_eq!(
                read_output(&b"1234"[..], remaining.clone()).await.unwrap(),
                b"1234"
            );
            let error = read_output(&b"5678"[..], remaining.clone())
                .await
                .unwrap_err();
            assert_eq!(error.detail, "captured exec output exceeded its bound");
            assert_eq!(error.reason, KubernetesReason::ApiUnavailable);
            assert!(error.may_have_mutated);
            assert_eq!(remaining.load(Ordering::Acquire), 3);
        });
    }

    #[test]
    fn deadline_and_cancellation_close_all_pending_pipes() {
        executor().unwrap().block_on(async {
            for (cancelled, timeout, detail) in [
                (
                    false,
                    Duration::ZERO,
                    "captured exec deadline expired before capture began",
                ),
                (
                    false,
                    Duration::from_millis(25),
                    "captured exec deadline expired during capture",
                ),
                (true, Duration::ZERO, "captured exec was cancelled"),
            ] {
                let (input, mut stdin) = tokio::io::duplex(8);
                let (mut stdout, output) = tokio::io::duplex(8);
                let (mut stderr, error) = tokio::io::duplex(8);
                let cancellation = CancellationToken::default();
                if cancelled {
                    cancellation.cancel();
                }
                let error = capture(
                    input,
                    output,
                    error,
                    std::future::pending(),
                    Zeroizing::new(vec![0; 32]),
                    16,
                    Instant::now() + timeout,
                    cancellation,
                    &mut CaptureProgress::default(),
                )
                .await
                .unwrap_err();
                assert_eq!(error.detail, detail);
                assert_eq!(error.reason, KubernetesReason::ApiUnavailable);
                assert!(error.may_have_mutated);
                // Returning from capture already closed every pending stream.
                let mut bytes = Vec::new();
                tokio::time::timeout(Duration::from_secs(1), stdin.read_to_end(&mut bytes))
                    .await
                    .unwrap()
                    .unwrap();
                assert!(stdout.write_all(b"closed reader").await.is_err());
                assert!(stderr.write_all(b"closed reader").await.is_err());
            }
        });
    }

    #[test]
    fn output_io_failure_is_redacted_and_distinct_from_output_overflow() {
        struct FailingOutput;

        impl AsyncRead for FailingOutput {
            fn poll_read(
                self: Pin<&mut Self>,
                _context: &mut Context<'_>,
                _buffer: &mut tokio::io::ReadBuf<'_>,
            ) -> Poll<io::Result<()>> {
                Poll::Ready(Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "private stream detail",
                )))
            }
        }

        let error = executor()
            .unwrap()
            .block_on(capture(
                tokio::io::sink(),
                FailingOutput,
                tokio::io::empty(),
                async { None },
                Zeroizing::new(Vec::new()),
                16,
                Instant::now() + Duration::from_secs(2),
                CancellationToken::default(),
                &mut CaptureProgress::default(),
            ))
            .unwrap_err();
        assert_eq!(error.detail, "captured exec output I/O failed");
        assert_eq!(error.reason, KubernetesReason::ApiUnavailable);
        assert!(error.may_have_mutated);
    }

    #[test]
    fn worker_failure_retains_only_authored_diagnostic() {
        let error = executor()
            .unwrap()
            .block_on(capture(
                tokio::io::sink(),
                tokio::io::empty(),
                tokio::io::empty(),
                async { panic!("private worker detail") },
                Zeroizing::new(Vec::new()),
                16,
                Instant::now() + Duration::from_secs(2),
                CancellationToken::default(),
                &mut CaptureProgress::default(),
            ))
            .unwrap_err();
        assert_eq!(error.detail, "captured exec worker failed");
        assert_eq!(error.reason, KubernetesReason::ApiUnavailable);
        assert!(error.may_have_mutated);
    }
}
