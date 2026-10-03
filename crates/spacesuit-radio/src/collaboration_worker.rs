//! Bounded private child transport. The default Hub contains no room policy.
use spacesuit_collaboration_protocol::{
    self as wire, Correlation, Error, Evaluate, Proposal,
    payload::{Descriptor, WORKER_NAME},
};
use std::{
    fs,
    io::Read,
    path::Path,
    process::{Child, Command, Stdio},
    sync::mpsc::{self, Receiver, SyncSender, TryRecvError},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

const DEADLINE: Duration = Duration::from_secs(2);
const REAP_GRACE: Duration = Duration::from_secs(1);

pub(crate) struct Worker {
    child: Child,
    requests: Option<SyncSender<Evaluate>>,
    replies: Receiver<Result<Proposal, Error>>,
    reader: Option<JoinHandle<()>>,
    pending: Option<(Correlation, Instant)>,
    stopping: bool,
}

impl Worker {
    pub(crate) fn start(root: &Path, descriptor: &Descriptor) -> Result<Self, Error> {
        descriptor.validate()?;
        if descriptor.target.architecture != wire::payload::Architecture::current()? {
            return Err(Error::Unavailable);
        }
        let directory = root.join("collaboration").join(&descriptor.release);
        let executable = directory.join(WORKER_NAME);
        verify_worker(root, &directory, &executable, descriptor)?;
        let mut child = Command::new(&executable)
            .env_clear()
            .current_dir(root)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| Error::Unavailable)?;
        let input = child.stdin.take().ok_or(Error::Unavailable);
        let output = child.stdout.take().ok_or(Error::Unavailable);
        let (Ok(mut input), Ok(mut output)) = (input, output) else {
            let _ = child.kill();
            let _ = child.wait();
            return Err(Error::Unavailable);
        };
        let (requests, incoming) = mpsc::sync_channel::<Evaluate>(1);
        let (outgoing, replies) = mpsc::sync_channel(1);
        let reader = match thread::Builder::new()
            .name("spacesuit-collaboration-pipe".into())
            .spawn(move || {
                while let Ok(request) = incoming.recv() {
                    let result = wire::write_frame(&mut input, &request)
                        .map_err(|_| Error::Unavailable)
                        .and_then(|()| {
                            wire::read_frame::<Proposal>(&mut output)
                                .map_err(|_| Error::Invalid)?
                                .ok_or(Error::Unavailable)
                        });
                    let failed = result.is_err();
                    if outgoing.send(result).is_err() || failed {
                        break;
                    }
                }
            }) {
            Ok(reader) => reader,
            Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(Error::Unavailable);
            }
        };
        Ok(Self {
            child,
            requests: Some(requests),
            replies,
            reader: Some(reader),
            pending: None,
            stopping: false,
        })
    }

    pub(crate) fn submit(&mut self, request: Evaluate) -> Result<(), Error> {
        if self.stopping || self.pending.is_some() {
            return Err(Error::Unavailable);
        }
        if wire::canonical(&request)?.len() > wire::MAX_FRAME {
            return Err(Error::Limit);
        }
        // Unsolicited/extra output can never be accepted as another proposal.
        if !matches!(self.replies.try_recv(), Err(TryRecvError::Empty)) {
            return Err(Error::Invalid);
        }
        let correlation = request.correlation.clone();
        self.requests
            .as_ref()
            .ok_or(Error::Unavailable)?
            .try_send(request)
            .map_err(|_| Error::Unavailable)?;
        self.pending = Some((correlation, Instant::now() + DEADLINE));
        Ok(())
    }

    pub(crate) fn poll(&mut self) -> Result<Option<Proposal>, Error> {
        if self
            .child
            .try_wait()
            .map_err(|_| Error::Unavailable)?
            .is_some()
        {
            return Err(Error::Unavailable);
        }
        let Some((expected, deadline)) = self.pending.as_ref() else {
            return Ok(None);
        };
        match self.replies.try_recv() {
            Ok(Ok(proposal)) => {
                if &proposal.correlation != expected
                    || proposal.state.version != wire::WORKER_VERSION
                    || !(expected.state_revision..=expected.state_revision.saturating_add(1))
                        .contains(&proposal.state.revision)
                    || proposal.actions.len() > 1
                    || proposal.state.validate_bounds().is_err()
                {
                    return Err(Error::Invalid);
                }
                self.pending = None;
                Ok(Some(proposal))
            }
            Ok(Err(error)) => Err(error),
            Err(TryRecvError::Disconnected) => Err(Error::Unavailable),
            Err(TryRecvError::Empty) if Instant::now() >= *deadline => Err(Error::Unavailable),
            Err(TryRecvError::Empty) => Ok(None),
        }
    }

    pub(crate) fn busy(&self) -> bool {
        self.pending.is_some()
    }

    /// Called from the existing live loop; killing/reaping never waits on child I/O.
    pub(crate) fn stop(&mut self) -> bool {
        self.stopping = true;
        self.requests.take();
        self.pending = None;
        let _ = self.child.kill();
        if self.child.try_wait().ok().flatten().is_some() {
            if self
                .reader
                .as_ref()
                .is_some_and(|reader| !reader.is_finished())
            {
                return false;
            }
            if self.reader.as_ref().is_some_and(JoinHandle::is_finished)
                && let Some(reader) = self.reader.take()
            {
                let _ = reader.join();
            }
            true
        } else {
            false
        }
    }
}
impl Drop for Worker {
    fn drop(&mut self) {
        let deadline = Instant::now() + REAP_GRACE;
        while !self.stop() && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(5));
        }
    }
}

fn verify_worker(
    root: &Path,
    directory: &Path,
    executable: &Path,
    descriptor: &Descriptor,
) -> Result<(), Error> {
    let root_meta = fs::symlink_metadata(root).map_err(|_| Error::Unavailable)?;
    for path in [
        root.to_path_buf(),
        root.join("collaboration"),
        directory.to_path_buf(),
    ] {
        let metadata = fs::symlink_metadata(path).map_err(|_| Error::Unavailable)?;
        if !metadata.is_dir() || metadata.file_type().is_symlink() {
            return Err(Error::Invalid);
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            if metadata.uid() != root_meta.uid() || metadata.mode() & 0o077 != 0 {
                return Err(Error::Invalid);
            }
        }
    }
    #[cfg(not(unix))]
    let _ = root_meta;
    let before = fs::symlink_metadata(executable).map_err(|_| Error::Unavailable)?;
    let artifact = descriptor.target.artifact(WORKER_NAME)?;
    if !before.is_file() || before.file_type().is_symlink() || before.len() != artifact.bytes {
        return Err(Error::Invalid);
    }
    let file = fs::File::open(executable).map_err(|_| Error::Unavailable)?;
    let opened = file.metadata().map_err(|_| Error::Unavailable)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if before.uid() != root_meta.uid()
            || before.nlink() != 1
            || before.mode() & 0o777 != artifact.mode
            || before.dev() != opened.dev()
            || before.ino() != opened.ino()
        {
            return Err(Error::Invalid);
        }
    }
    if opened.len() != artifact.bytes {
        return Err(Error::Invalid);
    }
    let mut bytes = Vec::new();
    file.take(artifact.bytes + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| Error::Unavailable)?;
    if bytes.len() as u64 != artifact.bytes || wire::digest(&bytes) != artifact.sha256 {
        return Err(Error::Conflict);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        fmt::Write as _,
        os::unix::fs::{PermissionsExt, symlink},
        path::PathBuf,
        sync::atomic::{AtomicU64, Ordering},
    };
    use wire::payload::{Architecture, Artifact, COMMAND_NAME, SKILL_NAME, Target};

    // TC-CON-RADIO-004 / TC-SEC-RADIO-005: exercise the real private child
    // transport with bounded faulty peers, without a release build dependency.
    struct Fixture {
        root: PathBuf,
        descriptor: Descriptor,
    }
    impl Fixture {
        fn new(output: &[u8], ending: &str) -> Self {
            static SEQUENCE: AtomicU64 = AtomicU64::new(0);
            let root = std::env::temp_dir().join(format!(
                "spacesuit-worker-test-{}-{}",
                std::process::id(),
                SEQUENCE.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&root).unwrap();
            let mut script = String::from("#!/bin/sh\nprintf '");
            for byte in output {
                write!(script, "\\{byte:03o}").unwrap();
            }
            writeln!(script, "'\n{ending}").unwrap();
            let descriptor = Descriptor {
                version: wire::VERSION,
                release: wire::digest(script.as_bytes()),
                target: Target {
                    architecture: Architecture::current().unwrap(),
                    artifacts: [
                        (WORKER_NAME, 0o500, script.as_bytes()),
                        (COMMAND_NAME, 0o555, b"helper".as_slice()),
                        (SKILL_NAME, 0o444, b"skill".as_slice()),
                    ]
                    .into_iter()
                    .map(|(name, mode, bytes)| Artifact {
                        name: name.into(),
                        sha256: wire::digest(bytes),
                        bytes: bytes.len() as u64,
                        mode,
                    })
                    .collect(),
                },
            };
            let directory = root.join("collaboration").join(&descriptor.release);
            fs::create_dir_all(&directory).unwrap();
            for path in [&root, &root.join("collaboration"), &directory] {
                fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
            }
            let executable = directory.join(WORKER_NAME);
            fs::write(&executable, script).unwrap();
            fs::set_permissions(executable, fs::Permissions::from_mode(0o500)).unwrap();
            Self { root, descriptor }
        }

        fn start(&self) -> Worker {
            Worker::start(&self.root, &self.descriptor).unwrap()
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.root).unwrap();
        }
    }

    fn request() -> Evaluate {
        Evaluate {
            correlation: Correlation {
                version: wire::WORKER_VERSION,
                release: "a".repeat(64),
                worker_generation: 1,
                request_sequence: 1,
                configuration_generation: 1,
                state_revision: 0,
            },
            state: wire::State::default(),
            facts: wire::Facts {
                project: "project".into(),
                configuration: wire::Configuration {
                    enabled: true,
                    ..Default::default()
                },
                configuration_generation: 1,
                participants: Vec::new(),
                mirror_ready: false,
                now: 1000,
            },
            event: wire::Event::Drive,
        }
    }

    fn proposal() -> Proposal {
        Proposal {
            correlation: request().correlation,
            state: wire::State {
                revision: 1,
                ..Default::default()
            },
            actions: Vec::new(),
            deadline: None,
            failure: None,
        }
    }

    fn poll(worker: &mut Worker) -> Result<Proposal, Error> {
        let deadline = Instant::now() + DEADLINE + REAP_GRACE;
        loop {
            if let Some(proposal) = worker.poll()? {
                return Ok(proposal);
            }
            assert!(Instant::now() < deadline);
            thread::sleep(Duration::from_millis(5));
        }
    }

    fn reap(worker: &mut Worker) {
        let deadline = Instant::now() + REAP_GRACE;
        while !worker.stop() {
            assert!(Instant::now() < deadline);
            thread::sleep(Duration::from_millis(5));
        }
        assert!(worker.child.try_wait().unwrap().is_some());
        assert!(worker.reader.is_none());
    }

    #[test]
    fn one_outstanding_request_and_exact_reply_then_reap() {
        let expected = proposal();
        let mut output = Vec::new();
        wire::write_frame(&mut output, &expected).unwrap();
        let fixture = Fixture::new(&output, "IFS= read -r pending");
        let mut worker = fixture.start();
        worker.submit(request()).unwrap();
        assert_eq!(worker.submit(request()), Err(Error::Unavailable));
        assert_eq!(poll(&mut worker).unwrap(), expected);
        assert!(!worker.busy());
        reap(&mut worker);
        assert_eq!(worker.submit(request()), Err(Error::Unavailable));
    }

    #[test]
    fn malformed_oversize_closed_pipe_and_exited_child_are_reaped() {
        for (output, ending) in [
            (vec![0, 0, 0, 1, b'{'], "IFS= read -r pending"),
            (
                ((wire::MAX_FRAME + 1) as u32).to_be_bytes().to_vec(),
                "IFS= read -r pending",
            ),
            (Vec::new(), "exec 1>&-; IFS= read -r pending"),
            (Vec::new(), "exit 0"),
        ] {
            let fixture = Fixture::new(&output, ending);
            let mut worker = fixture.start();
            worker.submit(request()).unwrap();
            assert!(poll(&mut worker).is_err());
            reap(&mut worker);
        }
    }

    #[test]
    fn stale_generation_sequence_and_state_cannot_be_committed() {
        for mutate in [
            |p: &mut Proposal| p.correlation.worker_generation += 1,
            |p: &mut Proposal| p.correlation.request_sequence += 1,
            |p: &mut Proposal| p.correlation.configuration_generation += 1,
            |p: &mut Proposal| p.correlation.release = "b".repeat(64),
            |p: &mut Proposal| p.state.revision += 1,
            |p: &mut Proposal| p.state.version += 1,
        ] {
            let mut invalid = proposal();
            mutate(&mut invalid);
            let mut output = Vec::new();
            wire::write_frame(&mut output, &invalid).unwrap();
            let fixture = Fixture::new(&output, "IFS= read -r pending");
            let mut worker = fixture.start();
            worker.submit(request()).unwrap();
            assert_eq!(poll(&mut worker), Err(Error::Invalid));
            reap(&mut worker);
        }
    }

    #[test]
    fn hung_child_times_out_and_transport_thread_is_reaped() {
        let fixture = Fixture::new(&[], "IFS= read -r pending");
        let mut worker = fixture.start();
        let started = Instant::now();
        worker.submit(request()).unwrap();
        assert_eq!(poll(&mut worker), Err(Error::Unavailable));
        assert!(started.elapsed() >= DEADLINE);
        reap(&mut worker);
    }

    #[test]
    fn changed_or_linked_payload_never_starts() {
        let fixture = Fixture::new(&[], "exit 0");
        let executable = fixture
            .root
            .join("collaboration")
            .join(&fixture.descriptor.release)
            .join(WORKER_NAME);
        fs::set_permissions(&executable, fs::Permissions::from_mode(0o700)).unwrap();
        assert!(Worker::start(&fixture.root, &fixture.descriptor).is_err());
        fs::set_permissions(&executable, fs::Permissions::from_mode(0o500)).unwrap();
        let link = fixture.root.join("linked-worker");
        fs::hard_link(&executable, &link).unwrap();
        assert!(Worker::start(&fixture.root, &fixture.descriptor).is_err());
        fs::remove_file(&link).unwrap();
        fs::rename(&executable, &link).unwrap();
        symlink(&link, &executable).unwrap();
        assert!(Worker::start(&fixture.root, &fixture.descriptor).is_err());
        fs::remove_file(&executable).unwrap();
        fs::rename(&link, &executable).unwrap();
        let mut descriptor = fixture.descriptor.clone();
        descriptor.target.artifacts[0].sha256 = "b".repeat(64);
        assert!(matches!(
            Worker::start(&fixture.root, &descriptor),
            Err(Error::Conflict)
        ));
    }
}
