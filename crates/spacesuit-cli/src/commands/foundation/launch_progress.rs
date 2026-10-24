//! Foreground launch activity and transient, measured clone progress.
use spacesuit_core::backend::{ClonePhase, CloneProgress, CloneProgressObserver};
use std::{
    io::{self, IsTerminal as _, Write as _},
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
        mpsc::{self, Sender},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

const REFRESH: Duration = Duration::from_millis(250);
const SAMPLE_FRESHNESS: Duration = Duration::from_secs(3);

#[derive(Default)]
struct CloneEstimate {
    generation: u64,
    latest: Option<(CloneProgress, Instant, Option<Duration>)>,
}

impl CloneEstimate {
    fn observe(&mut self, progress: Option<CloneProgress>, now: Instant, generation: u64) {
        self.generation = generation;
        let Some(progress) = progress.filter(|progress| progress.is_valid()) else {
            self.latest = None;
            return;
        };
        let remaining = self.latest.and_then(|(previous, observed, _)| {
            if previous.phase != progress.phase
                || previous.total != progress.total
                || previous.completed >= progress.completed
            {
                return None;
            }
            let elapsed = now.saturating_duration_since(observed).as_secs_f64();
            if elapsed == 0.0 {
                return None;
            }
            let seconds = (progress.total - progress.completed) as f64 * elapsed
                / (progress.completed - previous.completed) as f64;
            Duration::try_from_secs_f64(seconds).ok()
        });
        self.latest = Some((progress, now, remaining));
    }

    fn detail(&self, now: Instant, generation: u64) -> Option<String> {
        if self.generation != generation {
            return None;
        }
        let (progress, observed, remaining) = self.latest?;
        let phase = match progress.phase {
            ClonePhase::Receiving => "recv",
            ClonePhase::Resolving => "resv",
        };
        let percent = u128::from(progress.completed) * 100 / u128::from(progress.total);
        let remaining = remaining
            .filter(|_| now.saturating_duration_since(observed) < SAMPLE_FRESHNESS)
            .map_or_else(
                || "ETA unknown".to_owned(),
                |remaining| {
                    let seconds = remaining.as_secs_f64().ceil() as u64;
                    if seconds < 3600 {
                        format!("~{:02}:{:02}", seconds / 60, seconds % 60)
                    } else if seconds <= 356_400 {
                        format!("~{}h", seconds.div_ceil(3600))
                    } else {
                        "~>99h".to_owned()
                    }
                },
            );
        Some(format!("clone {phase} {percent:3}% {remaining}"))
    }
}

pub(super) struct LaunchProgress {
    started: Instant,
    enabled: bool,
    clone_estimate: Arc<Mutex<CloneEstimate>>,
    clone_generation: Arc<AtomicU64>,
    worker: Option<(Sender<()>, JoinHandle<()>)>,
}

impl LaunchProgress {
    pub(super) fn start(human_output: bool) -> Self {
        Self::with_output(
            human_output,
            io::stdout().is_terminal(),
            io::stderr().is_terminal(),
            |frame| {
                let mut output = io::stderr().lock();
                output.write_all(frame.as_bytes())?;
                output.flush()
            },
        )
    }

    fn with_output(
        human_output: bool,
        stdout_terminal: bool,
        stderr_terminal: bool,
        render: impl FnMut(&str) -> io::Result<()> + Send + 'static,
    ) -> Self {
        let mut progress = Self {
            started: Instant::now(),
            enabled: human_output && stdout_terminal && stderr_terminal,
            clone_estimate: Arc::new(Mutex::new(CloneEstimate::default())),
            clone_generation: Arc::new(AtomicU64::new(0)),
            worker: None,
        };
        progress.resume_with_output(render);
        progress
    }

    pub(super) fn observer(&self) -> Option<CloneProgressObserver> {
        self.enabled.then(|| {
            let estimate = Arc::clone(&self.clone_estimate);
            let generation = Arc::clone(&self.clone_generation);
            Arc::new(move |progress| {
                // Even a dropped clear invalidates the last visible sample.
                let generation = generation.fetch_add(1, Ordering::Relaxed).wrapping_add(1);
                if let Ok(mut estimate) = estimate.try_lock() {
                    if estimate.generation.wrapping_add(1) != generation {
                        estimate.latest = None;
                    }
                    estimate.observe(progress, Instant::now(), generation);
                }
            }) as CloneProgressObserver
        })
    }

    pub(super) fn resume(&mut self) {
        self.resume_with_output(|frame| {
            let mut output = io::stderr().lock();
            output.write_all(frame.as_bytes())?;
            output.flush()
        });
    }

    fn resume_with_output(
        &mut self,
        mut render: impl FnMut(&str) -> io::Result<()> + Send + 'static,
    ) {
        if !self.enabled || self.worker.is_some() {
            return;
        }
        let started = self.started;
        let estimate = Arc::clone(&self.clone_estimate);
        let generation = Arc::clone(&self.clone_generation);
        let (stop, stopped) = mpsc::channel();
        self.worker = thread::Builder::new()
            .name("launch-progress".to_owned())
            .spawn(move || {
                let frames = ['|', '/', '-', '\\'];
                let mut tick = 0;
                let mut width = 0;
                loop {
                    let now = Instant::now();
                    let elapsed = now.duration_since(started).as_secs();
                    let detail = estimate
                        .try_lock()
                        .ok()
                        .and_then(|estimate| {
                            estimate.detail(now, generation.load(Ordering::Relaxed))
                        })
                        .unwrap_or_else(|| "ETA unknown".to_owned());
                    let line = format!(
                        "{} {:02}:{:02} {detail}",
                        frames[tick],
                        elapsed / 60,
                        elapsed % 60
                    );
                    width = width.max(line.len());
                    // Return to column zero so complete diagnostic lines replace
                    // the compact display. Never move up over completed output.
                    if render(&format!("\r{line:width$}\r")).is_err() {
                        break;
                    }
                    match stopped.recv_timeout(REFRESH) {
                        Err(mpsc::RecvTimeoutError::Timeout) => tick = (tick + 1) % frames.len(),
                        _ => break,
                    }
                }
                let _ = render(&format!("\r{:width$}\r", ""));
            })
            .ok()
            .map(|worker| (stop, worker));
    }

    pub(super) fn stop(&mut self) {
        if let Some((stop, worker)) = self.worker.take() {
            let _ = stop.send(());
            let _ = worker.join();
        }
    }
}

impl Drop for LaunchProgress {
    fn drop(&mut self) {
        self.stop();
    }
}

// TC-ACC-HOST-CONTROL-002 / FR-HOST-CONTROL-010-RUNTIME-LAUNCH.
#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex, mpsc::Receiver};

    #[derive(Clone, Default)]
    struct Output(Arc<Mutex<Vec<u8>>>);

    impl Output {
        fn write(&self, text: &str) {
            self.0.lock().unwrap().extend_from_slice(text.as_bytes());
        }

        fn lines(&self) -> Vec<String> {
            let mut lines = vec![Vec::new()];
            let mut column = 0;
            for byte in self.0.lock().unwrap().iter().copied() {
                match byte {
                    b'\r' => column = 0,
                    b'\n' => {
                        lines.push(Vec::new());
                        column = 0;
                    }
                    _ => {
                        let line = lines.last_mut().unwrap();
                        if column == line.len() {
                            line.push(byte);
                        } else {
                            line[column] = byte;
                        }
                        column += 1;
                    }
                }
            }
            lines
                .into_iter()
                .map(|line| String::from_utf8(line).unwrap().trim_end().to_owned())
                .filter(|line| !line.is_empty())
                .collect()
        }
    }

    fn active_display() -> (LaunchProgress, Output, Receiver<String>) {
        let output = Output::default();
        let capture = output.clone();
        let (sent, received) = mpsc::channel();
        let progress = LaunchProgress::with_output(true, true, true, move |frame| {
            capture.write(frame);
            let _ = sent.send(frame.to_owned());
            Ok(())
        });
        (progress, output, received)
    }

    fn receiving(completed: u64, total: u64) -> CloneProgress {
        CloneProgress {
            phase: ClonePhase::Receiving,
            completed,
            total,
        }
    }

    #[test]
    fn clone_estimate_requires_advancing_samples_and_expires_without_progress() {
        let now = Instant::now();
        let mut estimate = CloneEstimate::default();
        estimate.observe(Some(receiving(10, 100)), now, 0);
        assert_eq!(
            estimate.detail(now, 0).unwrap(),
            "clone recv  10% ETA unknown"
        );
        let advanced = now + Duration::from_secs(1);
        estimate.observe(Some(receiving(30, 100)), advanced, 0);
        assert_eq!(
            estimate.detail(advanced, 0).unwrap(),
            "clone recv  30% ~00:04"
        );
        assert!(
            estimate
                .detail(advanced + SAMPLE_FRESHNESS - Duration::from_nanos(1), 0)
                .unwrap()
                .contains("~00:04")
        );
        assert!(
            estimate
                .detail(advanced + SAMPLE_FRESHNESS, 0)
                .unwrap()
                .ends_with("ETA unknown")
        );
        estimate.observe(Some(receiving(30, 100)), advanced + SAMPLE_FRESHNESS, 0);
        assert!(
            estimate
                .detail(advanced + SAMPLE_FRESHNESS, 0)
                .unwrap()
                .ends_with("ETA unknown")
        );
    }

    #[test]
    fn changed_or_unusable_clone_samples_reset_the_estimate() {
        let now = Instant::now();
        for sample in [
            CloneProgress {
                phase: ClonePhase::Resolving,
                completed: 40,
                total: 100,
            },
            receiving(40, 200),
            receiving(20, 100),
        ] {
            let mut estimate = CloneEstimate::default();
            estimate.observe(Some(receiving(10, 100)), now, 0);
            estimate.observe(Some(receiving(30, 100)), now + Duration::from_secs(1), 0);
            estimate.observe(Some(sample), now + Duration::from_secs(2), 0);
            assert!(
                estimate
                    .detail(now + Duration::from_secs(2), 0)
                    .unwrap()
                    .ends_with("ETA unknown")
            );
            estimate.observe(None, now, 0);
            assert!(estimate.detail(now, 0).is_none());
        }
        let mut estimate = CloneEstimate::default();
        for sample in [receiving(0, 0), receiving(2, 1)] {
            estimate.observe(Some(sample), now, 0);
            assert!(estimate.detail(now, 0).is_none());
        }
    }

    #[test]
    fn dropped_clear_invalidates_the_visible_clone_sample() {
        let (mut progress, _, _) = active_display();
        progress.stop();
        let observer = progress.observer().unwrap();
        observer(Some(receiving(30, 100)));
        let estimate = progress.clone_estimate.lock().unwrap();
        assert!(
            estimate
                .detail(
                    Instant::now(),
                    progress.clone_generation.load(Ordering::Relaxed)
                )
                .is_some()
        );
        observer(None);
        assert!(
            estimate
                .detail(
                    Instant::now(),
                    progress.clone_generation.load(Ordering::Relaxed)
                )
                .is_none()
        );
        drop(estimate);
        observer(Some(receiving(50, 100)));
        let estimate = progress.clone_estimate.lock().unwrap();
        assert!(
            estimate
                .detail(
                    Instant::now(),
                    progress.clone_generation.load(Ordering::Relaxed)
                )
                .unwrap()
                .ends_with("ETA unknown")
        );
    }

    #[test]
    fn clone_frames_stay_shorter_than_active_launch_diagnostics() {
        let now = Instant::now();
        let mut estimate = CloneEstimate::default();
        for total in [100, u64::MAX] {
            estimate.observe(Some(receiving(1, total)), now, 0);
            for seconds in [0, 60, 3600, 86_400] {
                let detail = estimate.detail(now, 0).unwrap();
                let line = format!("| {:02}:{:02} {detail}", seconds / 60, seconds % 60);
                assert!(line.len() < "Spacesuit registration cleanup deferred: ".len());
            }
            estimate.observe(Some(receiving(2, total)), now + Duration::from_secs(1), 0);
            assert!(
                estimate
                    .detail(now + Duration::from_secs(1), 0)
                    .unwrap()
                    .len()
                    < 30
            );
        }
    }

    #[test]
    fn clone_completion_erases_the_longer_frame() {
        let (mut progress, output, frames) = active_display();
        let observer = progress.observer().unwrap();
        observer(Some(receiving(30, 100)));
        let deadline = Instant::now() + Duration::from_secs(3);
        loop {
            if frames
                .recv_timeout(deadline.saturating_duration_since(Instant::now()))
                .unwrap()
                .contains("clone recv")
            {
                break;
            }
            observer(Some(receiving(30, 100)));
        }
        observer(None);
        loop {
            if !frames
                .recv_timeout(deadline.saturating_duration_since(Instant::now()))
                .unwrap()
                .contains("clone")
            {
                break;
            }
        }
        assert!(!output.lines()[0].contains('%'));
        progress.stop();
        output.write("Spacesuit workspace is ready; client services are starting.\n");
        assert_eq!(
            output.lines(),
            ["Spacesuit workspace is ready; client services are starting."]
        );
    }

    #[test]
    fn blocked_launch_shows_activity_and_advancing_elapsed_time() {
        let (mut progress, output, frames) = active_display();
        let first = frames.recv_timeout(Duration::from_secs(3)).unwrap();
        assert!(first.contains("ETA unknown"));
        let initial_elapsed = first.split_whitespace().nth(1).unwrap();
        let deadline = Instant::now() + Duration::from_secs(3);
        loop {
            let frame = frames
                .recv_timeout(deadline.saturating_duration_since(Instant::now()))
                .expect("display must update while the foreground launch is blocked");
            if frame.split_whitespace().nth(1) != Some(initial_elapsed) {
                break;
            }
        }
        progress.stop();
        output.write("Spacesuit workspace is ready; client services are starting.\n");
        assert_eq!(
            output.lines(),
            ["Spacesuit workspace is ready; client services are starting."]
        );
    }

    #[test]
    fn completed_diagnostics_survive_refresh_and_cleanup() {
        let (mut progress, output, frames) = active_display();
        frames.recv_timeout(Duration::from_secs(3)).unwrap();
        let diagnostic = "spacesuit-phase operation=sha256:example phase=native.launch-request start_us=100 duration_us=200";
        output.write(&format!("{diagnostic}\n"));
        while frames.try_recv().is_ok() {}
        frames.recv_timeout(Duration::from_secs(3)).unwrap();
        progress.stop();
        assert_eq!(output.lines(), [diagnostic]);
    }

    #[test]
    fn stop_joins_before_terminal_handoff() {
        let (mut progress, output, frames) = active_display();
        frames.recv_timeout(Duration::from_secs(3)).unwrap();
        progress.stop();
        let prompt = "Pair a phone for Codex Remote now? [y/N] ";
        output.write(prompt);
        while frames.try_recv().is_ok() {}
        assert_eq!(frames.try_recv(), Err(mpsc::TryRecvError::Disconnected));
        assert_eq!(output.lines(), [prompt.trim_end()]);
    }

    #[test]
    fn accepted_offer_resumes_with_original_elapsed_time() {
        let (mut progress, output, frames) = active_display();
        frames.recv_timeout(Duration::from_secs(3)).unwrap();
        progress.stop();
        progress.started = Instant::now() - Duration::from_secs(65);
        output.write("Pair a phone for Codex Remote now? [y/N] yes\n");
        let capture = output.clone();
        let (sent, resumed) = mpsc::channel();
        progress.resume_with_output(move |frame| {
            capture.write(frame);
            let _ = sent.send(frame.to_owned());
            Ok(())
        });
        let frame = resumed.recv_timeout(Duration::from_secs(3)).unwrap();
        assert!(frame.split_whitespace().nth(1).unwrap().starts_with("01:"));
        progress.stop();
        output.write("Spacesuit environment is ready.\n");
        assert_eq!(
            output.lines(),
            [
                "Pair a phone for Codex Remote now? [y/N] yes",
                "Spacesuit environment is ready.",
            ]
        );
    }

    #[test]
    fn error_return_clears_display_before_diagnostic_rendering() {
        let output = Output::default();
        let capture = output.clone();
        let result = {
            let _progress = LaunchProgress::with_output(true, true, true, move |frame| {
                capture.write(frame);
                Ok(())
            });
            Err::<(), _>("OPS_BACKEND_FAILURE: synthetic launch failure")
        };
        output.write(&format!("{}\n", result.unwrap_err()));
        assert_eq!(
            output.lines(),
            ["OPS_BACKEND_FAILURE: synthetic launch failure"]
        );
    }

    #[test]
    fn json_and_redirected_streams_do_not_start_a_display() {
        for (human, stdout, stderr) in [
            (false, true, true),
            (true, false, true),
            (true, true, false),
            (true, false, false),
        ] {
            let output = Output::default();
            let capture = output.clone();
            let progress = LaunchProgress::with_output(human, stdout, stderr, move |frame| {
                capture.write(frame);
                Ok(())
            });
            assert!(progress.observer().is_none());
            drop(progress);
            assert!(output.0.lock().unwrap().is_empty());
        }
    }

    #[test]
    fn failed_display_stops_redrawing_without_affecting_foreground_work() {
        let (attempted, attempts) = mpsc::channel();
        let mut progress = LaunchProgress::with_output(true, true, true, move |_| {
            attempted.send(()).unwrap();
            Err(io::Error::from(io::ErrorKind::BrokenPipe))
        });
        let deadline = Instant::now() + Duration::from_secs(3);
        attempts.recv_timeout(Duration::from_secs(3)).unwrap();
        loop {
            match attempts.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
                Ok(()) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    panic!("a failed display must stop without a foreground stop request");
                }
            }
        }
        progress.stop();
    }
}
