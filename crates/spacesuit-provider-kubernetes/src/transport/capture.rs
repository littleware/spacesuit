use super::*;
use spacesuit_core::{
    backend::CapturedExecResult, configuration::Digest, process::CancellationToken,
};
use std::{future::Future, sync::atomic::AtomicUsize, time::Duration};
use tokio::task::JoinSet;
use zeroize::Zeroizing;

fn incomplete() -> KubernetesError {
    KubernetesError {
        reason: KubernetesReason::ApiUnavailable,
        detail: "captured exec did not complete within its time and output bounds",
        may_have_mutated: true,
    }
}

/// Async SDK pipes share one output allowance. No request creates an executor
/// or blocking reader threads, and an error aborts every sibling I/O task.
async fn read_output(
    mut stream: impl AsyncRead + Unpin,
    remaining: Arc<AtomicUsize>,
) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    let mut buffer = [0; 8192];
    loop {
        let read = stream.read(&mut buffer).await?;
        if read == 0 {
            return Ok(bytes);
        }
        remaining
            .fetch_update(Ordering::AcqRel, Ordering::Acquire, |left| {
                left.checked_sub(read)
            })
            .map_err(|_| {
                io::Error::new(io::ErrorKind::InvalidData, "exec output exceeds its bound")
            })?;
        bytes.extend_from_slice(&buffer[..read]);
    }
}

enum Completed {
    Input,
    Output(Vec<u8>),
    Error(Vec<u8>),
    Status(RuntimeExit),
}

fn live(deadline: Instant, cancellation: &CancellationToken) -> io::Result<()> {
    if cancellation.is_cancelled() {
        Err(io::Error::new(
            io::ErrorKind::Interrupted,
            "exec was cancelled",
        ))
    } else if Instant::now() >= deadline {
        Err(io::Error::new(
            io::ErrorKind::TimedOut,
            "exec deadline expired",
        ))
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
) -> io::Result<CapturedExecResult> {
    live(deadline, &cancellation)?;
    let remaining = Arc::new(AtomicUsize::new(maximum));
    let mut jobs = JoinSet::new();
    jobs.spawn(async move {
        input.write_all(&bytes).await?;
        input.shutdown().await?;
        Ok(Completed::Input)
    });
    let allowance = remaining.clone();
    jobs.spawn(async move { read_output(output, allowance).await.map(Completed::Output) });
    jobs.spawn(async move { read_output(error, remaining).await.map(Completed::Error) });
    jobs.spawn(async move { Ok(Completed::Status(exit_status(status.await))) });
    let cancellation_watch = cancellation.clone();
    jobs.spawn(async move {
        loop {
            live(deadline, &cancellation_watch)?;
            tokio::time::sleep(
                Duration::from_millis(10).min(deadline.saturating_duration_since(Instant::now())),
            )
            .await;
        }
    });
    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    let mut exit_code = None;
    for _ in 0..4 {
        match jobs
            .join_next()
            .await
            .ok_or_else(|| io::Error::other("exec reader is unavailable"))?
            .map_err(|_| io::Error::other("exec reader failed"))??
        {
            Completed::Input => {}
            Completed::Output(bytes) => stdout = bytes,
            Completed::Error(bytes) => stderr = bytes,
            Completed::Status(exit) => exit_code = exit.exit_code,
        }
    }
    jobs.abort_all();
    while jobs.join_next().await.is_some() {}
    live(deadline, &cancellation)?;
    Ok(CapturedExecResult {
        exit_code,
        stdout_digest: Digest::of_bytes(&stdout),
        stderr_digest: Digest::of_bytes(&stderr),
        stdout,
        stderr,
    })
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
        if maximum_output == 0 || timeout.is_zero() || cancellation.is_cancelled() {
            return Err(KubernetesError::new(
                KubernetesReason::UnsupportedCapability,
                "exec requires a live request with positive bounds",
            ));
        }
        let deadline = Instant::now().checked_add(timeout).ok_or_else(|| {
            KubernetesError::new(
                KubernetesReason::UnsupportedCapability,
                "exec deadline is invalid",
            )
        })?;
        let mut process = self.open_exec(deployment, selected, argv, true, false)?;
        let result = executor()?
            .block_on(capture(
                process.stdin().expect("captured exec has stdin"),
                process.stdout().expect("captured exec has stdout"),
                process.stderr().expect("captured exec has stderr"),
                process.take_status().expect("captured exec has status"),
                input,
                maximum_output,
                deadline,
                cancellation,
            ))
            .map_err(|_| incomplete());
        process.abort();
        let result = result?;
        self.check_pod(deployment, selected).map_err(|mut error| {
            error.may_have_mutated = true;
            error
        })?;
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
            let output = capture(input, output, error, async { Some(serde_json::from_value(serde_json::json!({"status":"Failure", "details":{"causes":[{"reason":"ExitCode", "message":"7"}]}})).unwrap()) }, Zeroizing::new(sent.clone()), 4352, Instant::now() + Duration::from_secs(2), CancellationToken::default()).await.unwrap();
            peer.await.unwrap();
            assert_eq!(output.exit_code, Some(7));
            assert_eq!(output.stdout, sent);
            assert_eq!(output.stderr, vec![255; 256]);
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
            assert!(read_output(&b"5678"[..], remaining.clone()).await.is_err());
            assert_eq!(remaining.load(Ordering::Acquire), 3);
        });
    }

    #[test]
    fn deadline_and_cancellation_close_all_pending_pipes() {
        executor().unwrap().block_on(async {
            for cancelled in [false, true] {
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
                    Instant::now() + Duration::from_millis(25),
                    cancellation,
                )
                .await
                .unwrap_err();
                assert_eq!(
                    error.kind(),
                    if cancelled {
                        io::ErrorKind::Interrupted
                    } else {
                        io::ErrorKind::TimedOut
                    }
                );
                // JoinSet aborts pending tasks on error; wait for their drops.
                tokio::task::yield_now().await;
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
}
