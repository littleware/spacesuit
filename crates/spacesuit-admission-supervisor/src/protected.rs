//! One protected PID 1, entered directly from the immutable image. Codex and
//! sshd start only when the admitted boot receives StartRuntime.
#[cfg(test)]
mod drain_tests;
mod package;
mod procfs;
pub(super) use package::stage_package;

use rustix::{
    event::{PollFd, PollFlags, Timespec, poll},
    fs::{Access, AtFlags, CWD, accessat},
    net::sockopt::socket_peercred,
    process::{
        DumpableBehavior, Pid, PidfdFlags, Signal, WaitOptions, pidfd_open, pidfd_send_signal,
        set_dumpable_behavior, wait,
    },
};
use spacesuit_admission_supervisor::{
    ADMISSION_MAXIMUM_AGE, APP_SERVER_ROOT, AdmissionState, CODEX_EXECUTABLE, CloseRequest,
    EXECUTABLE, Inspection, MAX_REQUEST_BYTES, MAX_RESPONSE_BYTES, OpenRequest, PrepareOpenRequest,
    PreparedOpen, Request, Response, RuntimeStartRequest, RuntimeStopRequest, SSH_CONFIGURATION,
    StagedPackage, app_server_socket, digest, invalid, read_json, valid_digest, write_json,
};
use std::{
    fs,
    io::{self, Read, Write},
    net::{Shutdown, TcpStream},
    os::{
        linux::net::SocketAddrExt,
        unix::{
            fs::MetadataExt,
            net::{SocketAddr, UnixListener, UnixStream},
            process::CommandExt,
        },
    },
    path::Path,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

const CONTROL_NAME: &[u8] = b"spacesuit.admission.v1";
const CALL_TIMEOUT: Duration = Duration::from_secs(2);
const MAX_REQUIREMENTS_BYTES: usize = 64 * 1024;

struct Preparation {
    request: PrepareOpenRequest,
    reply: PreparedOpen,
    completed: Instant,
}

impl Preparation {
    fn permits(&self, request: &OpenRequest, elapsed: Duration) -> bool {
        request.admission_nonce_digest == self.request.admission_nonce_digest
            && request.runtime_artifact_digest == self.request.runtime_artifact_digest
            && request.process_generation == self.request.process_generation
            && request.admission_attempt_token == self.reply.admission_attempt_token
            && elapsed <= ADMISSION_MAXIMUM_AGE
    }
}

struct Boot {
    nonce: String,
    identity: String,
    prepared: Option<Preparation>,
    admitted: Option<OpenRequest>,
    runtime: Option<procfs::RuntimeProcess>,
    runtime_pidfd: Option<std::os::fd::OwnedFd>,
    process_generation: u64,
    stopping_runtime: bool,
    ssh_pid: Option<u32>,
    child_events: Option<UnixStream>,
}

impl Boot {
    fn inspect(&self) -> io::Result<Inspection> {
        let (complete, processes) = procfs::inspect(Path::new("/proc"), self.runtime.as_ref());
        Ok(Inspection {
            admission_nonce_digest: self.nonce.clone(),
            supervisor_identity_digest: self.identity.clone(),
            state: if self.admitted.is_some() {
                AdmissionState::Open
            } else {
                AdmissionState::Closed
            },
            complete,
            app_server_processes: processes,
            process_generation: self.process_generation,
            security: procfs::security(Path::new("/proc/self"))?,
        })
    }

    fn spawn_runtime(&mut self, artifact: String, generation: u64) -> io::Result<()> {
        fs::create_dir_all(APP_SERVER_ROOT)?;
        let socket = app_server_socket(&self.nonce)?;
        match fs::remove_file(&socket) {
            Ok(()) => (),
            Err(error) if error.kind() == io::ErrorKind::NotFound => (),
            Err(error) => return Err(error),
        }
        let runtime = procfs::Executable::read(Path::new(CODEX_EXECUTABLE))?;
        let codex = Command::new(CODEX_EXECUTABLE)
            .args(["app-server", "--listen", &format!("unix://{socket}")])
            .current_dir("/workspace")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;
        self.runtime_pidfd = Some(pidfd_open(
            Pid::from_raw(codex.id() as i32).ok_or_else(invalid)?,
            PidfdFlags::empty(),
        )?);
        self.runtime = Some(procfs::RuntimeProcess {
            pid: codex.id(),
            start_time_ticks: procfs::process_start(Path::new("/proc"), codex.id())?,
            executable: runtime,
            artifact,
            running: true,
        });
        self.process_generation = generation;
        Ok(())
    }

    fn stop_runtime(&mut self, request: RuntimeStopRequest) -> io::Result<Response> {
        if self.admitted.is_none()
            || request.admission_nonce_digest != self.nonce
            || request.process_generation != self.process_generation
        {
            return Ok(Response::Refused {});
        }
        let Some(runtime) = self.runtime.as_ref() else {
            return Ok(Response::Refused {});
        };
        if runtime.running && !self.stopping_runtime {
            // The descriptor addresses this child lifetime, even if a PID is
            // recycled while a concurrent child-exit event is being delivered.
            pidfd_send_signal(
                self.runtime_pidfd.as_ref().ok_or_else(invalid)?,
                Signal::HUP,
            )?;
            self.stopping_runtime = true;
        }
        Ok(Response::Accepted {})
    }

    fn start_runtime(&mut self, request: RuntimeStartRequest) -> io::Result<Response> {
        let Some(admitted) = &self.admitted else {
            return Ok(Response::Refused {});
        };
        if request.admission_nonce_digest != self.nonce
            || !valid_digest(&request.runtime_artifact_digest)
            || self.stopping_runtime
        {
            return Ok(Response::Refused {});
        }
        let first_start = self.runtime.is_none();
        if let Some(runtime) = &self.runtime
            && runtime.running
        {
            return Ok(
                if request.process_generation == self.process_generation
                    && request.runtime_artifact_digest == runtime.artifact
                {
                    Response::Accepted {}
                } else {
                    Response::Refused {}
                },
            );
        }
        if request.process_generation <= self.process_generation
            || first_start && request.process_generation != admitted.process_generation
        {
            return Ok(Response::Refused {});
        }
        self.spawn_runtime(request.runtime_artifact_digest, request.process_generation)?;
        if first_start {
            let ssh = Command::new("/usr/sbin/sshd")
                .args(["-D", "-e", "-f", SSH_CONFIGURATION])
                .current_dir("/")
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()?;
            self.ssh_pid = Some(ssh.id());
            // Begin reaping only after children exist. A childless Open must not
            // lose its waiter to ECHILD before shared initialization finishes.
            let (reader, mut writer) = UnixStream::pair()?;
            thread::spawn(move || {
                loop {
                    match wait(WaitOptions::empty()) {
                        Ok(Some((pid, _))) => {
                            if writer
                                .write_all(&pid.as_raw_nonzero().get().to_be_bytes())
                                .is_err()
                            {
                                return;
                            }
                        }
                        Err(rustix::io::Errno::INTR) => continue,
                        _ => return,
                    }
                }
            });
            self.child_events = Some(reader);
        }
        Ok(Response::Accepted {})
    }

    fn prepare_open(&mut self, request: PrepareOpenRequest) -> io::Result<Response> {
        self.prepare_open_with(request, |package, nonce| {
            let security = procfs::security(Path::new("/proc/self"))?;
            if !security.no_new_privileges
                || security.effective_capabilities != 0
                || security.permitted_capabilities != 0
                || security.bounding_capabilities != 0
            {
                return Err(invalid());
            }
            // Only immutable supervisor code reads or publishes this package
            // while closed. No archive member is executed during verification.
            package::activate(package, nonce)
        })
    }

    fn prepare_open_with(
        &mut self,
        request: PrepareOpenRequest,
        activate: impl FnOnce(&StagedPackage, &str) -> io::Result<()>,
    ) -> io::Result<Response> {
        if request.validate().is_err()
            || request.admission_nonce_digest != self.nonce
            || self.admitted.is_some()
            || self
                .prepared
                .as_ref()
                .is_some_and(|prepared| prepared.request != request)
        {
            return Ok(Response::Refused {});
        }
        // Obtain entropy before activation; only a completed activation may
        // publish an attempt or supply its monotonic starting instant.
        let mut token = [0; 32];
        getrandom::getrandom(&mut token).map_err(|_| invalid())?;
        if self.prepared.is_none()
            && let Some(package) = &request.staged_package
            && activate(package, &self.nonce).is_err()
        {
            eprintln!("Spacesuit admission supervisor: staged package activation refused");
            return Ok(Response::Refused {});
        }
        let reply = PreparedOpen {
            admission_attempt_token: digest(&token),
        };
        self.prepared = Some(Preparation {
            request,
            reply: reply.clone(),
            completed: Instant::now(),
        });
        Ok(Response::PreparedOpen(reply))
    }

    fn open(&mut self, request: OpenRequest) -> io::Result<Response> {
        if request.validate().is_err() || request.admission_nonce_digest != self.nonce {
            return Ok(Response::Refused {});
        }
        if let Some(admitted) = &self.admitted {
            return Ok(if admitted == &request {
                Response::Accepted {}
            } else {
                Response::Refused {}
            });
        }
        if !self
            .prepared
            .as_ref()
            .is_some_and(|prepared| prepared.permits(&request, prepared.completed.elapsed()))
        {
            return Ok(Response::Refused {});
        }
        // Shared initialization and initial credential publication precede the
        // first StartRuntime. Admission itself starts no disk executable.
        self.admitted = Some(request);
        Ok(Response::Accepted {})
    }
}

pub(super) fn serve() -> io::Result<()> {
    if std::process::id() != 1 || rustix::process::getuid().as_raw() != 1000 {
        return Err(invalid());
    }
    let executable = procfs::Executable::read(Path::new("/proc/self/exe"))?;
    if executable != procfs::Executable::read(Path::new(EXECUTABLE))? {
        return Err(invalid());
    }
    set_dumpable_behavior(DumpableBehavior::NotDumpable)?;
    let mut nonce = [0; 32];
    getrandom::getrandom(&mut nonce).map_err(|_| invalid())?;
    let nonce = digest(&nonce);
    let identity = digest(
        format!(
            "{}:{}:{}:{}",
            executable.device,
            executable.inode,
            procfs::process_start(Path::new("/proc"), 1)?,
            nonce
        )
        .as_bytes(),
    );
    let address = SocketAddr::from_abstract_name(CONTROL_NAME)?;
    let listener = UnixListener::bind_addr(&address)?;
    let (termination, signal_writer) = UnixStream::pair()?;
    signal_hook::low_level::pipe::register(signal_hook::consts::SIGTERM, signal_writer)?;
    let mut boot = Boot {
        nonce,
        identity,
        prepared: None,
        admitted: None,
        runtime: None,
        runtime_pidfd: None,
        process_generation: 0,
        stopping_runtime: false,
        ssh_pid: None,
        child_events: None,
    };
    loop {
        let mut events = vec![
            PollFd::new(&listener, PollFlags::IN),
            PollFd::new(&termination, PollFlags::IN),
        ];
        if let Some(children) = &boot.child_events {
            events.push(PollFd::new(children, PollFlags::IN));
        }
        match poll(&mut events, None) {
            Err(rustix::io::Errno::INTR) => continue,
            result => {
                result?;
            }
        }
        let exited = events
            .get(2)
            .is_some_and(|event| !event.revents().is_empty());
        let called = !events[0].revents().is_empty();
        let terminated = !events[1].revents().is_empty();
        drop(events);
        if terminated {
            // Like Close, TERM ends this boot. Handle it before another request;
            // runtime-only HUP draining continues to use StopRuntime unchanged.
            return Ok(());
        }
        if exited {
            let mut pid = [0; 4];
            boot.child_events
                .as_mut()
                .ok_or_else(invalid)?
                .read_exact(&mut pid)?;
            let pid = u32::from_be_bytes(pid);
            if boot.ssh_pid == Some(pid) {
                eprintln!("Spacesuit admission supervisor: SSH service exited");
                return Err(io::Error::other("supervised service exited"));
            }
            if let Some(runtime) = boot.runtime.as_mut()
                && runtime.running
                && runtime.pid == pid
            {
                if !boot.stopping_runtime {
                    eprintln!("Spacesuit admission supervisor: Codex service exited");
                    return Err(io::Error::other("supervised service exited"));
                }
                runtime.running = false;
                boot.stopping_runtime = false;
                boot.runtime_pidfd = None;
            }
        }
        if !called {
            continue;
        }
        let (mut connection, _) = listener.accept()?;
        connection.set_read_timeout(Some(CALL_TIMEOUT))?;
        connection.set_write_timeout(Some(CALL_TIMEOUT))?;
        let request: Request = match read_json(&mut connection, MAX_REQUEST_BYTES) {
            Ok(request) => request,
            Err(_) => continue,
        };
        let (response, stop) = match request {
            Request::Inspect {} => (Response::Inspection(boot.inspect()?), false),
            Request::PrepareOpen(request) => (boot.prepare_open(request)?, false),
            Request::Open(request) => (boot.open(request)?, false),
            Request::StartRuntime(request) => (boot.start_runtime(request)?, false),
            Request::StopRuntime(request) => (boot.stop_runtime(request)?, false),
            Request::Close(request) if request.admission_nonce_digest == boot.nonce => {
                (Response::Accepted {}, true)
            }
            Request::Close(_) => (Response::Refused {}, false),
        };
        // A lost reply cannot revoke an already admitted boot (ADR-013).
        let _ = write_json(&mut connection, &response, MAX_RESPONSE_BYTES);
        if stop {
            return Ok(());
        }
    }
}

fn image_runtime_files() -> io::Result<spacesuit_admission_supervisor::ImageRuntimeFiles> {
    let read = |name: &str| -> io::Result<String> {
        let mut text = String::new();
        fs::File::open(Path::new("/spacesuit/image").join(name))?
            .take(4097)
            .read_to_string(&mut text)?;
        if text.is_empty() || text.len() > 4096 {
            return Err(invalid());
        }
        Ok(text)
    };
    Ok(spacesuit_admission_supervisor::ImageRuntimeFiles {
        image: read("image-contract.json")?,
        runtime: read("runtime.json")?,
        manifest: read("manifest.json")?,
    })
}

pub(super) fn image_runtime() -> io::Result<()> {
    serde_json::to_writer(io::stdout(), &image_runtime_files()?).map_err(|_| invalid())
}

pub(super) fn inspect_boot() -> io::Result<()> {
    fn record(value: &impl serde::Serialize) -> io::Result<Vec<u8>> {
        let bytes = serde_json::to_vec(value).map_err(|_| invalid())?;
        if bytes.len() > MAX_RESPONSE_BYTES {
            return Err(invalid());
        }
        Ok(bytes)
    }
    let Response::Inspection(primary) = exchange_request(Request::Inspect {})? else {
        return Err(invalid());
    };
    let records = [
        record(&primary)?,
        record(&image_runtime_files()?)?,
        record(&spacesuit_admission_supervisor::network_facts()?)?,
    ];
    let mut output = io::stdout().lock();
    for (index, record) in records.iter().enumerate() {
        if index != 0 {
            output.write_all(b"\0")?;
        }
        output.write_all(record)?;
    }
    Ok(())
}

fn verify_requirements_contents(input: impl Read, expected: &str) -> io::Result<()> {
    let mut contents = Vec::new();
    input
        .take(MAX_REQUIREMENTS_BYTES as u64 + 1)
        .read_to_end(&mut contents)?;
    if contents.len() > MAX_REQUIREMENTS_BYTES || digest(&contents) != expected {
        return Err(invalid());
    }
    Ok(())
}

pub(super) fn verify_requirements(expected: &str) -> io::Result<()> {
    if !valid_digest(expected) {
        return Err(invalid());
    }
    let target = "/etc/codex/requirements.toml";
    for (path, directory) in [("/etc", true), ("/etc/codex", true), (target, false)] {
        let metadata = fs::symlink_metadata(path)?;
        let valid_type = if directory {
            metadata.is_dir()
        } else {
            metadata.is_file() && metadata.mode() & 0o7777 == 0o444
        };
        if !valid_type || metadata.uid() != 0 {
            return Err(invalid());
        }
        match accessat(CWD, path, Access::WRITE_OK, AtFlags::EACCESS) {
            Err(rustix::io::Errno::ACCESS | rustix::io::Errno::ROFS) => {}
            Err(error) => return Err(error.into()),
            Ok(()) => return Err(invalid()),
        }
    }
    verify_requirements_contents(fs::File::open(target)?, expected)
}

fn input<T: serde::de::DeserializeOwned>() -> io::Result<T> {
    let mut bytes = Vec::new();
    io::stdin()
        .take(MAX_REQUEST_BYTES as u64 + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() > MAX_REQUEST_BYTES {
        return Err(invalid());
    }
    serde_json::from_slice(&bytes).map_err(|_| invalid())
}

fn exchange_request(request: Request) -> io::Result<Response> {
    let address = SocketAddr::from_abstract_name(CONTROL_NAME)?;
    let mut connection = UnixStream::connect_addr(&address)?;
    // Kernel credentials bind the fixed local endpoint to the container's
    // actual PID 1. A process on writable storage cannot impersonate it.
    let peer = socket_peercred(&connection)?;
    if peer.pid.as_raw_nonzero().get() != 1 || peer.uid.as_raw() != 1000 {
        return Err(invalid());
    }
    connection.set_read_timeout(Some(
        if matches!(&request, Request::PrepareOpen(prepare) if prepare.staged_package.is_some()) {
            Duration::from_secs(120)
        } else {
            CALL_TIMEOUT
        },
    ))?;
    connection.set_write_timeout(Some(CALL_TIMEOUT))?;
    write_json(&mut connection, &request, MAX_REQUEST_BYTES)?;
    read_json(&mut connection, MAX_RESPONSE_BYTES)
}

pub(super) fn exchange(command: &str) -> io::Result<()> {
    let request = match command {
        "inspect-primary" => Request::Inspect {},
        "prepare-open" => Request::PrepareOpen(input::<PrepareOpenRequest>()?),
        "open" => Request::Open(input::<OpenRequest>()?),
        "close" => Request::Close(input::<CloseRequest>()?),
        "start-runtime" => Request::StartRuntime(input::<RuntimeStartRequest>()?),
        "stop-runtime" => Request::StopRuntime(input::<RuntimeStopRequest>()?),
        _ => return Err(invalid()),
    };
    match exchange_request(request)? {
        Response::Inspection(inspection) if command == "inspect-primary" => {
            serde_json::to_writer(io::stdout().lock(), &inspection).map_err(|_| invalid())?;
            Ok(())
        }
        Response::PreparedOpen(prepared) if command == "prepare-open" => {
            serde_json::to_writer(io::stdout().lock(), &prepared).map_err(|_| invalid())?;
            Ok(())
        }
        Response::Accepted {} if !matches!(command, "inspect-primary" | "prepare-open") => Ok(()),
        _ => Err(invalid()),
    }
}

fn check_exec_boot(
    response: Response,
    nonce: &str,
    supervisor: Option<&str>,
    expected_process: Option<(u64, &str)>,
) -> io::Result<bool> {
    let Response::Inspection(inspection) = response else {
        return Err(invalid());
    };
    if inspection.admission_nonce_digest != nonce {
        return Err(invalid());
    }
    if let Some(supervisor) = supervisor {
        inspection.validate_protected_primary()?;
        if inspection.supervisor_identity_digest != supervisor
            || inspection.state != AdmissionState::Open
            || !inspection.complete
            || inspection.process_generation == 0
        {
            return Err(invalid());
        }
    }
    if let Some((generation, runtime)) = expected_process {
        if generation == 0 || !valid_digest(runtime) || inspection.process_generation != generation
        {
            return Err(invalid());
        }
        return match inspection.app_server_processes.as_slice() {
            [] => Ok(false),
            [process] if process.runtime_artifact_digest == runtime => Ok(true),
            _ => Err(invalid()),
        };
    }
    Ok(true)
}

pub(super) fn exec_start(nonce: &str, supervisor: &str, argv: &[String]) -> io::Result<()> {
    exec_start_expected(nonce, supervisor, None, argv)
}

pub(super) fn ssh_relay() -> io::Result<()> {
    let mut socket =
        TcpStream::connect_timeout(&([127, 0, 0, 1], 2222).into(), Duration::from_secs(2))?;
    let mut input = socket.try_clone()?;
    // This finite process owns the pump. Remote EOF must not wait for stdin.
    thread::Builder::new().spawn(move || {
        let copied = io::copy(&mut io::stdin().lock(), &mut input);
        let _ = input.shutdown(if copied.is_ok() {
            Shutdown::Write
        } else {
            Shutdown::Both
        });
    })?;
    let stdout = io::stdout();
    let mut output = stdout.lock();
    let mut buffer = [0; 16 * 1024];
    loop {
        // A lost API stream must wake an idle relay even if sshd sends no data.
        let mut events = [
            PollFd::new(&socket, PollFlags::IN),
            PollFd::new(&stdout, PollFlags::empty()),
        ];
        match poll(&mut events, None) {
            Err(rustix::io::Errno::INTR) => continue,
            result => {
                result?;
            }
        }
        if events[1]
            .revents()
            .intersects(PollFlags::ERR | PollFlags::HUP | PollFlags::NVAL)
        {
            let _ = socket.shutdown(Shutdown::Both);
            return Err(io::ErrorKind::BrokenPipe.into());
        }
        let count = match socket.read(&mut buffer) {
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            result => result?,
        };
        if count == 0 {
            return Ok(());
        }
        output.write_all(&buffer[..count])?;
        // SSH binary frames need not contain a newline before the peer waits.
        output.flush()?;
    }
}

pub(super) fn exec_start_configured(
    nonce: &str,
    supervisor: &str,
    generation: u64,
    runtime: &str,
    argv: &[String],
) -> io::Result<()> {
    exec_start_expected(nonce, supervisor, Some((generation, runtime)), argv)
}

fn write_exec_identity(output: &mut impl Write, pid: u32, start: u64) -> io::Result<()> {
    output.write_all(&pid.to_be_bytes())?;
    output.write_all(&start.to_be_bytes())?;
    output.flush()
}

fn exec_start_expected(
    nonce: &str,
    supervisor: &str,
    expected_process: Option<(u64, &str)>,
    argv: &[String],
) -> io::Result<()> {
    let (executable, arguments) = argv.split_first().ok_or_else(invalid)?;
    let ready = check_exec_boot(
        exchange_request(Request::Inspect {})?,
        nonce,
        Some(supervisor),
        expected_process,
    )?;
    if !ready {
        return write_exec_identity(&mut io::stdout().lock(), 0, 0);
    }
    let pid = std::process::id();
    let start = procfs::process_start(Path::new("/proc"), pid)?;
    let mut output = io::stdout().lock();
    write_exec_identity(&mut output, pid, start)?;
    drop(output);
    Err(Command::new(executable)
        .args(arguments)
        .current_dir("/workspace")
        .exec())
}

pub(super) fn kill_one(nonce: &str, pid: u32, start: u64) -> io::Result<()> {
    check_exec_boot(exchange_request(Request::Inspect {})?, nonce, None, None)?;
    kill_lifetime(pid, start)
}

fn kill_lifetime(pid: u32, start: u64) -> io::Result<()> {
    if pid <= 1 {
        return Err(invalid());
    }
    let target = Pid::from_raw(i32::try_from(pid).map_err(|_| invalid())?).ok_or_else(invalid)?;
    // Pin before reading procfs; a later PID reuse cannot redirect the signal.
    let pinned = pidfd_open(target, PidfdFlags::empty())?;
    if procfs::process_start(Path::new("/proc"), pid)? != start {
        return Err(invalid());
    }
    pidfd_send_signal(&pinned, Signal::KILL)?;
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut events = [PollFd::new(&pinned, PollFlags::IN)];
    loop {
        let timeout = Timespec::try_from(deadline.saturating_duration_since(Instant::now()))
            .map_err(|_| invalid())?;
        match poll(&mut events, Some(&timeout)) {
            Err(rustix::io::Errno::INTR) if Instant::now() < deadline => continue,
            Err(error) => return Err(error.into()),
            Ok(_) if events[0].revents().contains(PollFlags::IN) => return Ok(()),
            Ok(_) => return Err(io::ErrorKind::TimedOut.into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requirements_content_preserves_the_managed_limit_and_bounded_read() {
        for size in [
            MAX_REQUIREMENTS_BYTES - 1,
            MAX_REQUIREMENTS_BYTES,
            MAX_REQUIREMENTS_BYTES + 1,
        ] {
            let contents = vec![b'x'; size];
            assert_eq!(
                verify_requirements_contents(contents.as_slice(), &digest(&contents)).is_ok(),
                size <= MAX_REQUIREMENTS_BYTES
            );
        }
        let contents = vec![b'x'; 2 * MAX_REQUIREMENTS_BYTES];
        let expected = digest(&contents);
        let mut input = io::Cursor::new(contents);
        assert!(verify_requirements_contents(&mut input, &expected).is_err());
        assert_eq!(input.position(), MAX_REQUIREMENTS_BYTES as u64 + 1);
    }

    struct TestChild(std::process::Child);

    impl TestChild {
        fn waiting() -> Self {
            Self(
                Command::new("/bin/sh")
                    .args(["-c", "read -r value"])
                    .stdin(Stdio::piped())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn()
                    .unwrap(),
            )
        }
    }

    impl Drop for TestChild {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    #[test]
    fn process_stop_rejects_a_changed_lifetime_and_preserves_other_children() {
        use std::os::unix::process::ExitStatusExt;

        let mut target = TestChild::waiting();
        let mut sibling = TestChild::waiting();
        let pid = target.0.id();
        let start = procfs::process_start(Path::new("/proc"), pid).unwrap();
        assert!(kill_lifetime(pid, start + 1).is_err());
        assert!(target.0.try_wait().unwrap().is_none());
        kill_lifetime(pid, start).unwrap();
        assert_eq!(target.0.wait().unwrap().signal(), Some(9));
        assert!(sibling.0.try_wait().unwrap().is_none());
        assert!(kill_lifetime(1, start).is_err());
    }

    #[test]
    fn launch_requires_a_verified_started_boot_but_stop_only_requires_its_nonce() {
        let nonce = digest(b"this boot");
        let supervisor = digest(b"supervisor");
        let mut inspection = Inspection {
            admission_nonce_digest: nonce.clone(),
            supervisor_identity_digest: supervisor.clone(),
            state: AdmissionState::Closed,
            complete: true,
            app_server_processes: vec![],
            process_generation: 0,
            security: spacesuit_admission_supervisor::SecurityFacts {
                uid: 1000,
                gid: 1000,
                root_is_mapped: true,
                no_new_privileges: false,
                seccomp_mode: 2,
                effective_capabilities: 0,
                permitted_capabilities: 0,
                bounding_capabilities: 1,
            },
        };
        let check = |inspection: &Inspection, expected: &str, supervisor: Option<&str>| {
            check_exec_boot(
                Response::Inspection(inspection.clone()),
                expected,
                supervisor,
                None,
            )
        };
        assert!(check(&inspection, &nonce, None).is_ok());
        assert!(check(&inspection, &nonce, Some(&supervisor)).is_err());
        inspection.state = AdmissionState::Open;
        assert!(check(&inspection, &nonce, Some(&supervisor)).is_err());
        inspection.process_generation = 1;
        // A deliberately drained same-boot child does not revoke retained exec.
        assert!(check(&inspection, &nonce, Some(&supervisor)).is_ok());
        assert!(check(&inspection, &nonce, Some(&digest(b"other supervisor"))).is_err());
        inspection.complete = false;
        assert!(check(&inspection, &nonce, Some(&supervisor)).is_err());
        assert!(check(&inspection, &nonce, None).is_ok());
        inspection.complete = true;
        for expected_supervisor in [None, Some(supervisor.as_str())] {
            assert!(check(&inspection, &digest(b"other boot"), expected_supervisor).is_err());
        }
        inspection.security.uid = 0;
        assert!(check(&inspection, &nonce, Some(&supervisor)).is_err());
        assert!(check(&inspection, &nonce, None).is_ok());
    }

    #[test]
    fn configured_exec_requires_the_expected_child_or_definite_same_generation_absence() {
        // TC-CON-BACKEND-KUBERNETES-001: configured absence alone permits startup.
        let nonce = digest(b"this boot");
        let supervisor = digest(b"supervisor");
        let runtime = digest(b"accepted runtime");
        let inspection = Inspection {
            admission_nonce_digest: nonce.clone(),
            supervisor_identity_digest: supervisor.clone(),
            state: AdmissionState::Open,
            complete: true,
            app_server_processes: vec![spacesuit_admission_supervisor::ProcessObservation {
                pid: 123,
                start_time_ticks: 456,
                runtime_artifact_digest: runtime.clone(),
            }],
            process_generation: 7,
            security: spacesuit_admission_supervisor::SecurityFacts {
                uid: 1000,
                gid: 1000,
                root_is_mapped: true,
                no_new_privileges: false,
                seccomp_mode: 2,
                effective_capabilities: 0,
                permitted_capabilities: 0,
                bounding_capabilities: 1,
            },
        };
        let check = |inspection: Inspection, generation, runtime: &str| {
            check_exec_boot(
                Response::Inspection(inspection),
                &nonce,
                Some(&supervisor),
                Some((generation, runtime)),
            )
        };
        assert!(check(inspection.clone(), 7, &runtime).unwrap());
        let mut current_child = inspection.clone();
        current_child.app_server_processes[0].pid = 789;
        current_child.app_server_processes[0].start_time_ticks = 987;
        assert!(check(current_child, 7, &runtime).unwrap());
        for absent in [false, true] {
            let mut current = inspection.clone();
            if absent {
                current.app_server_processes.clear();
            }
            assert_eq!(check(current.clone(), 7, &runtime).unwrap(), !absent);
            assert!(check(current.clone(), 0, &runtime).is_err());
            assert!(check(current.clone(), 8, &runtime).is_err());
            assert!(check(current.clone(), 7, "invalid").is_err());
            for fault in ["nonce", "supervisor", "closed", "incomplete", "security"] {
                let mut changed = current.clone();
                match fault {
                    "nonce" => changed.admission_nonce_digest = digest(b"another boot"),
                    "supervisor" => {
                        changed.supervisor_identity_digest = digest(b"another supervisor")
                    }
                    "closed" => changed.state = AdmissionState::Closed,
                    "incomplete" => changed.complete = false,
                    "security" => changed.security.uid = 0,
                    _ => unreachable!(),
                }
                assert!(
                    check(changed, 7, &runtime).is_err(),
                    "{fault}, absent={absent}"
                );
            }
        }
        assert!(check(inspection.clone(), 7, &digest(b"another runtime")).is_err());
        let mut multiple = inspection;
        multiple
            .app_server_processes
            .push(multiple.app_server_processes[0].clone());
        assert!(check(multiple, 7, &runtime).is_err());
    }

    #[test]
    fn exec_identity_keeps_the_fixed_big_endian_prefix_and_definite_absence_marker() {
        // TC-CON-BACKEND-KUBERNETES-001: no extra framing or command output.
        let mut absent = Vec::new();
        write_exec_identity(&mut absent, 0, 0).unwrap();
        assert_eq!(absent, [0; 12]);
        let mut started = Vec::new();
        write_exec_identity(&mut started, 258, 0x01020304).unwrap();
        assert_eq!(started, [0, 0, 1, 2, 0, 0, 0, 0, 1, 2, 3, 4]);
    }

    fn closed_boot() -> Boot {
        Boot {
            nonce: digest(b"this boot"),
            identity: digest(b"supervisor"),
            prepared: None,
            admitted: None,
            runtime: None,
            runtime_pidfd: None,
            process_generation: 0,
            stopping_runtime: false,
            ssh_pid: None,
            child_events: None,
        }
    }

    fn preparation_request(boot: &Boot) -> PrepareOpenRequest {
        PrepareOpenRequest {
            admission_nonce_digest: boot.nonce.clone(),
            runtime_artifact_digest: digest(b"runtime"),
            process_generation: 1,
            staged_package: None,
        }
    }

    // TC-CON-BACKEND-KUBERNETES-001: only completed protected activation can
    // publish an attempt; retrying that exact successful request does not repeat it.
    #[test]
    fn preparation_requires_success_and_refreshes_only_an_identical_request() {
        let mut boot = closed_boot();
        let mut request = preparation_request(&boot);
        request.staged_package = Some(StagedPackage {
            digest: request.runtime_artifact_digest.clone(),
            release: "1.2.3".to_owned(),
            architecture: spacesuit_admission_supervisor::PackageArchitecture::Amd64,
        });
        let mut selections = 0;
        for _ in 0..2 {
            assert!(matches!(
                boot.prepare_open_with(request.clone(), |_, _| {
                    // A failure after package selection still cannot publish success.
                    selections += 1;
                    Err(invalid())
                })
                .unwrap(),
                Response::Refused {}
            ));
            assert!(boot.prepared.is_none());
            assert!(boot.admitted.is_none());
            assert!(boot.runtime.is_none() && boot.child_events.is_none());
        }
        assert_eq!(selections, 2);
        let mut activated = None;
        let Response::PreparedOpen(first) = boot
            .prepare_open_with(request.clone(), |_, _| {
                activated = Some(Instant::now());
                Ok(())
            })
            .unwrap()
        else {
            panic!("preparation was refused")
        };
        assert!(boot.prepared.as_ref().unwrap().completed >= activated.unwrap());
        assert!(valid_digest(&first.admission_attempt_token));
        let Response::PreparedOpen(second) = boot
            .prepare_open_with(request.clone(), |_, _| {
                panic!("an identical successful preparation must not activate again")
            })
            .unwrap()
        else {
            panic!("identical preparation was refused")
        };
        assert!(first.admission_attempt_token != second.admission_attempt_token);
        assert_eq!(boot.prepared.as_ref().unwrap().request, request);
        request.staged_package.as_mut().unwrap().release = "1.2.4".to_owned();
        assert!(matches!(
            boot.prepare_open_with(request, |_, _| panic!("changed request activated"))
                .unwrap(),
            Response::Refused {}
        ));
        assert!(boot.prepared.as_ref().unwrap().reply == second);
        assert!(boot.admitted.is_none());
        assert!(boot.runtime.is_none() && boot.ssh_pid.is_none() && boot.child_events.is_none());
    }

    // TC-SEC-BACKEND-KUBERNETES-001: expiry and crossed preparation identities
    // refuse before children, while exact committed replay preserves running work.
    #[test]
    fn opening_requires_current_preparation_and_preserves_committed_replay() {
        let mut boot = closed_boot();
        let prepare = preparation_request(&boot);
        let mut request = OpenRequest {
            admission_nonce_digest: boot.nonce.clone(),
            runtime_artifact_digest: prepare.runtime_artifact_digest.clone(),
            process_generation: prepare.process_generation,
            admission_attempt_token: digest(b"missing attempt"),
        };
        assert!(matches!(
            boot.open(request.clone()).unwrap(),
            Response::Refused {}
        ));
        assert!(boot.admitted.is_none());
        let Response::PreparedOpen(first) = boot.prepare_open(prepare.clone()).unwrap() else {
            panic!("preparation was refused")
        };
        request.admission_attempt_token = first.admission_attempt_token;
        for field in 0..4 {
            let mut changed = request.clone();
            match field {
                0 => changed.admission_nonce_digest = digest(b"other boot"),
                1 => changed.runtime_artifact_digest = digest(b"other runtime"),
                2 => changed.process_generation += 1,
                _ => changed.admission_attempt_token = digest(b"other attempt"),
            }
            assert!(matches!(boot.open(changed).unwrap(), Response::Refused {}));
        }
        let Response::PreparedOpen(second) = boot.prepare_open(prepare.clone()).unwrap() else {
            panic!("identical preparation was refused")
        };
        assert!(matches!(
            boot.open(request.clone()).unwrap(),
            Response::Refused {}
        ));
        request.admission_attempt_token = second.admission_attempt_token;
        let prepared = boot.prepared.as_mut().unwrap();
        let tick = Duration::from_nanos(1);
        for (elapsed, permitted) in [
            (ADMISSION_MAXIMUM_AGE - tick, true),
            (ADMISSION_MAXIMUM_AGE, true),
            (ADMISSION_MAXIMUM_AGE + tick, false),
        ] {
            assert_eq!(prepared.permits(&request, elapsed), permitted);
        }
        prepared.completed = Instant::now() - (ADMISSION_MAXIMUM_AGE + tick);
        assert!(matches!(
            boot.open(request.clone()).unwrap(),
            Response::Refused {}
        ));
        assert!(boot.admitted.is_none());
        assert!(boot.runtime.is_none() && boot.ssh_pid.is_none() && boot.child_events.is_none());
        let Response::PreparedOpen(current) = boot.prepare_open(prepare.clone()).unwrap() else {
            panic!("identical preparation was refused")
        };
        request.admission_attempt_token = current.admission_attempt_token;
        assert!(matches!(
            boot.open(request.clone()).unwrap(),
            Response::Accepted {}
        ));
        let admitted = boot.inspect().unwrap();
        assert_eq!(admitted.state, AdmissionState::Open);
        assert!(admitted.complete && admitted.app_server_processes.is_empty());
        assert_eq!(admitted.process_generation, 0);
        assert!(boot.ssh_pid.is_none() && boot.child_events.is_none());
        assert!(matches!(
            boot.stop_runtime(RuntimeStopRequest {
                admission_nonce_digest: boot.nonce.clone(),
                process_generation: 0,
            })
            .unwrap(),
            Response::Refused {}
        ));
        for field in 0..4 {
            let mut start = RuntimeStartRequest {
                admission_nonce_digest: boot.nonce.clone(),
                process_generation: request.process_generation,
                runtime_artifact_digest: request.runtime_artifact_digest.clone(),
            };
            match field {
                0 => start.admission_nonce_digest = digest(b"another boot"),
                1 => start.process_generation = 0,
                2 => start.process_generation += 1,
                _ => start.runtime_artifact_digest = "invalid".into(),
            }
            assert!(matches!(
                boot.start_runtime(start).unwrap(),
                Response::Refused {}
            ));
        }
        assert_eq!(boot.inspect().unwrap(), admitted);
        boot.process_generation = request.process_generation + 1;
        assert!(matches!(
            boot.open(request.clone()).unwrap(),
            Response::Accepted {}
        ));
        let mut changed = request.clone();
        changed.runtime_artifact_digest = digest(b"changed runtime");
        assert!(matches!(boot.open(changed).unwrap(), Response::Refused {}));
        assert!(boot.admitted.as_ref() == Some(&request));
        assert_eq!(boot.process_generation, request.process_generation + 1);
        assert!(matches!(
            boot.prepare_open(prepare).unwrap(),
            Response::Refused {}
        ));
        assert!(boot.runtime.is_none());
        assert!(boot.child_events.is_none());
    }
}
