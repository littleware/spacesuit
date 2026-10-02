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
                    || proposal.state.version != wire::VERSION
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
            if self.reader.as_ref().is_some_and(JoinHandle::is_finished) {
                if let Some(reader) = self.reader.take() {
                    let _ = reader.join();
                }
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
