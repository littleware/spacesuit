//! Bounded private request/result transport for the optional provider worker.
use spacesuit_collaboration_protocol::{
    self as protocol, Error,
    communication::{self as wire, WorkerCall, WorkerResult},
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

const DEADLINE: Duration = Duration::from_secs(30);
const REAP_GRACE: Duration = Duration::from_secs(1);

pub(crate) struct Worker {
    child: Child,
    requests: Option<SyncSender<WorkerCall>>,
    replies: Receiver<Result<WorkerResult, Error>>,
    reader: Option<JoinHandle<()>>,
    pending: Option<(WorkerCall, Instant)>,
    stopping: bool,
}

impl Worker {
    pub(crate) fn start(
        root: &Path,
        secrets_root: &Path,
        descriptor: &Descriptor,
    ) -> Result<Self, Error> {
        descriptor.validate()?;
        if descriptor.target.architecture != protocol::payload::Architecture::current()? {
            return Err(Error::Unavailable);
        }
        let directory = root.join("collaboration").join(&descriptor.release);
        let executable = directory.join(WORKER_NAME);
        verify_worker(root, &directory, &executable, descriptor)?;
        let mut child = Command::new(&executable)
            .env_clear()
            .arg("--secrets-root")
            .arg(secrets_root)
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
        let (requests, incoming) = mpsc::sync_channel::<WorkerCall>(1);
        let (outgoing, replies) = mpsc::sync_channel(1);
        let reader = match thread::Builder::new()
            .name("spacesuit-collaboration-pipe".into())
            .spawn(move || {
                while let Ok(request) = incoming.recv() {
                    let result = wire::write_frame(&mut input, &request)
                        .map_err(|_| Error::Unavailable)
                        .and_then(|()| {
                            wire::read_frame::<WorkerResult>(&mut output)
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

    pub(crate) fn submit(&mut self, request: WorkerCall, deadline: Instant) -> Result<(), Error> {
        if self.stopping || self.pending.is_some() || deadline <= Instant::now() {
            return Err(Error::Unavailable);
        }
        request.validate()?;
        if !matches!(self.replies.try_recv(), Err(TryRecvError::Empty)) {
            return Err(Error::Invalid);
        }
        self.requests
            .as_ref()
            .ok_or(Error::Unavailable)?
            .try_send(request.clone())
            .map_err(|_| Error::Unavailable)?;
        self.pending = Some((request, deadline.min(Instant::now() + DEADLINE)));
        Ok(())
    }

    pub(crate) fn poll(&mut self) -> Result<Option<WorkerResult>, Error> {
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
            Ok(Ok(result)) => {
                result.validate_for(expected).map_err(|_| Error::Invalid)?;
                self.pending = None;
                Ok(Some(result))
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
    if bytes.len() as u64 != artifact.bytes || protocol::digest(&bytes) != artifact.sha256 {
        return Err(Error::Conflict);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use protocol::payload::{Architecture, Artifact, COMMAND_NAME, SKILL_NAME, Target};
    use std::{
        fmt::Write as _,
        os::unix::fs::{PermissionsExt, symlink},
        path::PathBuf,
        sync::atomic::{AtomicU64, Ordering},
    };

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
            let mut script = String::from("#!/bin/sh\n: > worker-ready\nprintf '");
            for byte in output {
                write!(script, "\\{byte:03o}").unwrap();
            }
            writeln!(script, "'\n{ending}").unwrap();
            let descriptor = Descriptor {
                version: protocol::payload::VERSION,
                release: protocol::digest(script.as_bytes()),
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
                        sha256: protocol::digest(bytes),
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
            let worker = Worker::start(&self.root, &self.root, &self.descriptor).unwrap();
            // These tests measure request/reply behavior, not native shell
            // startup. Mac executable verification can exceed the 250 ms
            // request deadline before the fixture has run its first line.
            let deadline = Instant::now() + Duration::from_secs(5);
            while !self.root.join("worker-ready").is_file() {
                assert!(Instant::now() < deadline, "worker fixture did not start");
                thread::sleep(Duration::from_millis(5));
            }
            worker
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.root).unwrap();
        }
    }

    fn request() -> WorkerCall {
        WorkerCall {
            kind: wire::RecordKind::Call,
            version: wire::VERSION,
            call_id: "c".repeat(32),
            release: "a".repeat(64),
            worker_generation: 1,
            binding: wire::Binding {
                project_id: "project".into(),
                provider_kind: "fixture".into(),
                provider_installation_id: "installation".into(),
                tenant_id: "tenant".into(),
                space_id: "space".into(),
                application_id: "app".into(),
                credential_ref: "credential".into(),
                configuration_generation: 1,
                lobby_id: "lobby".into(),
                owner_id: "owner".into(),
            },
            caller: None,
            caller_locator: None,
            request: None,
            catalog: None,
            maintenance: Some(wire::Maintenance::InspectRetirement { cursor: None }),
        }
    }
    fn proposal() -> WorkerResult {
        request().response(
            wire::WorkerOutcome::Maintenance(wire::MaintenanceResult::RetirementPage {
                entries: Vec::new(),
                next_cursor: None,
            }),
            None,
        )
    }
    fn submit(worker: &mut Worker) -> Result<(), Error> {
        worker.submit(request(), Instant::now() + Duration::from_millis(250))
    }
    fn poll(worker: &mut Worker) -> Result<WorkerResult, Error> {
        let deadline = Instant::now() + REAP_GRACE;
        loop {
            if let Some(result) = worker.poll()? {
                return Ok(result);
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
        submit(&mut worker).unwrap();
        assert_eq!(submit(&mut worker), Err(Error::Unavailable));
        assert_eq!(poll(&mut worker).unwrap(), expected);
        assert!(!worker.busy());
        reap(&mut worker);
        assert_eq!(submit(&mut worker), Err(Error::Unavailable));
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
            submit(&mut worker).unwrap();
            assert!(poll(&mut worker).is_err());
            reap(&mut worker);
        }
    }

    #[test]
    fn crossed_call_release_or_generation_never_returns_a_result() {
        for mutate in [
            |p: &mut WorkerResult| p.worker_generation += 1,
            |p: &mut WorkerResult| p.call_id = "e".repeat(32),
            |p: &mut WorkerResult| p.configuration_generation += 1,
            |p: &mut WorkerResult| p.release = "b".repeat(64),
            |p: &mut WorkerResult| p.version += 1,
        ] {
            let mut invalid = proposal();
            mutate(&mut invalid);
            let mut output = Vec::new();
            wire::write_frame(&mut output, &invalid).unwrap();
            let fixture = Fixture::new(&output, "IFS= read -r pending");
            let mut worker = fixture.start();
            submit(&mut worker).unwrap();
            assert_eq!(poll(&mut worker), Err(Error::Invalid));
            reap(&mut worker);
        }
    }

    #[test]
    fn hung_child_times_out_and_transport_thread_is_reaped() {
        let fixture = Fixture::new(&[], "IFS= read -r pending");
        let mut worker = fixture.start();
        let started = Instant::now();
        submit(&mut worker).unwrap();
        assert_eq!(poll(&mut worker), Err(Error::Unavailable));
        assert!(started.elapsed() >= Duration::from_millis(250));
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
        assert!(Worker::start(&fixture.root, &fixture.root, &fixture.descriptor).is_err());
        fs::set_permissions(&executable, fs::Permissions::from_mode(0o500)).unwrap();
        let link = fixture.root.join("linked-worker");
        fs::hard_link(&executable, &link).unwrap();
        assert!(Worker::start(&fixture.root, &fixture.root, &fixture.descriptor).is_err());
        fs::remove_file(&link).unwrap();
        fs::rename(&executable, &link).unwrap();
        symlink(&link, &executable).unwrap();
        assert!(Worker::start(&fixture.root, &fixture.root, &fixture.descriptor).is_err());
        fs::remove_file(&executable).unwrap();
        fs::rename(&link, &executable).unwrap();
        let mut descriptor = fixture.descriptor.clone();
        descriptor.target.artifacts[0].sha256 = "b".repeat(64);
        assert!(matches!(
            Worker::start(&fixture.root, &fixture.root, &descriptor),
            Err(Error::Conflict)
        ));
    }
}
