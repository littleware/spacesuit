//! Named launch steps, elapsed activity and transient, measured clone progress.
use spacesuit_core::backend::{
    ClonePhase, CloneProgress, LaunchProgressEvent, LaunchProgressObserver, LaunchStage,
};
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
struct DisplayState {
    generation: u64,
    stage: LaunchStage,
    clone: Option<CloneProgress>,
}

impl Default for DisplayState {
    fn default() -> Self {
        Self {
            generation: 0,
            stage: LaunchStage::ReadingConfiguration,
            clone: None,
        }
    }
}

impl DisplayState {
    fn observe(&mut self, event: Option<LaunchProgressEvent>, generation: u64) {
        self.generation = generation;
        self.clone = None;
        match event.filter(|event| event.is_valid()) {
            Some(LaunchProgressEvent::Stage(stage)) => self.stage = stage,
            Some(LaunchProgressEvent::Clone(progress)) => {
                self.stage = LaunchStage::CloningRepository;
                self.clone = Some(progress);
            }
            None if self.stage == LaunchStage::CloningRepository => {
                self.stage = LaunchStage::PreparingWorkspace;
            }
            None => {}
        }
    }

    fn detail(&self, generation: u64) -> String {
        if self.generation == generation
            && let Some(progress) = self.clone
        {
            let phase = match progress.phase {
                ClonePhase::Receiving => "Receiving objects",
                ClonePhase::Resolving => "Resolving deltas",
            };
            let percent = u128::from(progress.completed) * 100 / u128::from(progress.total);
            return format!("{phase} {percent:3}%");
        }
        match self.stage {
            LaunchStage::ReadingConfiguration => "Reading configuration",
            LaunchStage::PreparingClient => "Preparing client connection",
            LaunchStage::CheckingRuntime => "Connecting to Controller",
            LaunchStage::ComparingInputs => "Comparing project inputs",
            LaunchStage::PreparingImage => "Preparing project image",
            LaunchStage::PreparingInputs => "Preparing project inputs",
            LaunchStage::RegisteringProject => "Registering project",
            LaunchStage::CheckingHub => "Checking Radio Hub",
            LaunchStage::PreparingWorkspace => "Preparing workspace",
            LaunchStage::CloningRepository => "Cloning repository",
            LaunchStage::CheckingOutWorkspace => "Preparing workspace checkout",
            LaunchStage::StartingEnvironment => "Starting environment",
            LaunchStage::CheckingCodex => "Checking Codex",
            LaunchStage::UpdatingCodex => "Updating Codex",
            LaunchStage::PreparingAuthentication => "Preparing authentication",
            LaunchStage::StartingCodex => "Starting Codex",
            LaunchStage::RegisteringRemoteProject => "Registering remote project",
            LaunchStage::StartingSsh => "Starting SSH",
            LaunchStage::ConfiguringCollaboration => "Configuring collaboration",
            LaunchStage::RegisteringClients => "Registering client connections",
            LaunchStage::WaitingForServices => "Waiting for client services",
        }
        .to_owned()
    }
}

pub(super) struct LaunchProgress {
    started: Instant,
    enabled: bool,
    display: Arc<Mutex<DisplayState>>,
    generation: Arc<AtomicU64>,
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
            display: Arc::new(Mutex::new(DisplayState::default())),
            generation: Arc::new(AtomicU64::new(0)),
            worker: None,
        };
        progress.resume_with_output(render);
        progress
    }

    pub(super) fn observer(&self) -> Option<LaunchProgressObserver> {
        self.enabled.then(|| {
            let display = Arc::clone(&self.display);
            let generation = Arc::clone(&self.generation);
            Arc::new(move |progress| {
                // Even a dropped clear invalidates the last visible sample.
                let generation = generation.fetch_add(1, Ordering::Relaxed).wrapping_add(1);
                if let Ok(mut display) = display.try_lock() {
                    display.observe(progress, generation);
                }
            }) as LaunchProgressObserver
        })
    }

    pub(super) fn stage(&self, stage: LaunchStage) {
        stage.report(self.observer().as_ref());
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
        let display = Arc::clone(&self.display);
        let generation = Arc::clone(&self.generation);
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
                    let detail = display
                        .try_lock()
                        .ok()
                        .map(|display| display.detail(generation.load(Ordering::Relaxed)))
                        .unwrap_or_else(|| "Preparing launch".to_owned());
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
    fn stages_are_descriptive_before_counters_and_replace_them_after_clone() {
        let mut display = DisplayState::default();
        assert_eq!(display.detail(0), "Reading configuration");
        for (stage, expected) in [
            (LaunchStage::PreparingImage, "Preparing project image"),
            (LaunchStage::CloningRepository, "Cloning repository"),
        ] {
            display.observe(Some(LaunchProgressEvent::Stage(stage)), 1);
            assert_eq!(display.detail(1), expected);
        }
        display.observe(Some(LaunchProgressEvent::Clone(receiving(30, 100))), 2);
        assert_eq!(display.detail(2), "Receiving objects  30%");
        display.observe(
            Some(LaunchProgressEvent::Clone(CloneProgress {
                phase: ClonePhase::Resolving,
                completed: 7,
                total: 10,
            })),
            3,
        );
        assert_eq!(display.detail(3), "Resolving deltas  70%");
        display.observe(None, 4);
        assert_eq!(display.detail(4), "Preparing workspace");
        for (stage, expected) in [
            (LaunchStage::StartingCodex, "Starting Codex"),
            (LaunchStage::StartingSsh, "Starting SSH"),
            (
                LaunchStage::RegisteringClients,
                "Registering client connections",
            ),
        ] {
            display.observe(Some(LaunchProgressEvent::Stage(stage)), 5);
            assert_eq!(display.detail(5), expected);
        }
    }

    #[test]
    fn invalid_and_dropped_counters_leave_a_description() {
        let (mut progress, _, _) = active_display();
        progress.stop();
        let observer = progress.observer().unwrap();
        observer(Some(LaunchProgressEvent::Clone(receiving(30, 100))));
        let display = progress.display.lock().unwrap();
        assert!(
            display
                .detail(progress.generation.load(Ordering::Relaxed))
                .contains("30%")
        );
        observer(None);
        assert_eq!(
            display.detail(progress.generation.load(Ordering::Relaxed)),
            "Cloning repository"
        );
        drop(display);
        observer(Some(LaunchProgressEvent::Clone(receiving(2, 1))));
        assert_eq!(
            progress
                .display
                .lock()
                .unwrap()
                .detail(progress.generation.load(Ordering::Relaxed)),
            "Preparing workspace"
        );
    }

    #[test]
    fn clone_completion_erases_the_longer_frame() {
        let (mut progress, output, frames) = active_display();
        let observer = progress.observer().unwrap();
        observer(Some(LaunchProgressEvent::Clone(receiving(30, 100))));
        let deadline = Instant::now() + Duration::from_secs(3);
        loop {
            if frames
                .recv_timeout(deadline.saturating_duration_since(Instant::now()))
                .unwrap()
                .contains("Receiving objects")
            {
                break;
            }
            observer(Some(LaunchProgressEvent::Clone(receiving(30, 100))));
        }
        observer(None);
        loop {
            if !frames
                .recv_timeout(deadline.saturating_duration_since(Instant::now()))
                .unwrap()
                .contains("Receiving objects")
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
        assert!(first.contains("Reading configuration"));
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
