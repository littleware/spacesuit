//! One protected PID 1, entered directly from the immutable image. All disk
//! executables, including sshd and Codex, are deferred until the current open.
#[cfg(test)]
mod drain_tests;
mod package;
mod procfs;
pub(super) use package::stage_package;

use rustix::{
    event::{PollFd, PollFlags, Timespec, poll},
    net::sockopt::socket_peercred,
    process::{
        DumpableBehavior, Pid, PidfdFlags, Signal, WaitOptions, pidfd_open, pidfd_send_signal,
        set_dumpable_behavior, wait,
    },
};
use spacesuit_admission_supervisor::{
    APP_SERVER_ROOT, AdmissionState, CODEX_EXECUTABLE, CloseRequest, EXECUTABLE, Inspection,
    MAX_REQUEST_BYTES, MAX_RESPONSE_BYTES, OpenRequest, Request, Response, RuntimeStartRequest,
    RuntimeStopRequest, SSH_CONFIGURATION, app_server_socket, digest, invalid, read_json,
    valid_digest, write_json,
};
use std::{
    fs,
    io::{self, Read, Write},
    os::{
        linux::net::SocketAddrExt,
        unix::{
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

struct Boot {
    nonce: String,
    identity: String,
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
        let runtime = self.runtime.as_ref().ok_or_else(invalid)?;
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
        if self.admitted.is_none()
            || request.admission_nonce_digest != self.nonce
            || !valid_digest(&request.runtime_artifact_digest)
            || self.stopping_runtime
        {
            return Ok(Response::Refused {});
        }
        let runtime = self.runtime.as_ref().ok_or_else(invalid)?;
        if runtime.running {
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
        if request.process_generation <= self.process_generation {
            return Ok(Response::Refused {});
        }
        self.spawn_runtime(request.runtime_artifact_digest, request.process_generation)?;
        Ok(Response::Accepted {})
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
        if let Some(package) = &request.staged_package {
            let security = procfs::security(Path::new("/proc/self"))?;
            if !security.no_new_privileges
                || security.effective_capabilities != 0
                || security.permitted_capabilities != 0
                || security.bounding_capabilities != 0
            {
                return Ok(Response::Refused {});
            }
            // Only immutable supervisor code reads or publishes this package
            // while closed. No archive member is executed during verification.
            if package::activate(package, &self.nonce).is_err() {
                eprintln!("Spacesuit admission supervisor: staged package activation refused");
                return Ok(Response::Refused {});
            }
        }
        // The exact boot has now been admitted by its Controller. Nothing
        // below this point executes while the supervisor is closed.
        self.admitted = Some(request.clone());
        self.spawn_runtime(request.runtime_artifact_digest, request.process_generation)?;
        let ssh = Command::new("/usr/sbin/sshd")
            .args(["-D", "-e", "-f", SSH_CONFIGURATION])
            .current_dir("/")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;
        self.ssh_pid = Some(ssh.id());
        // PID 1 also reaps orphaned descendants. One blocking waiter reports
        // child exits as events; the supervisor never polls child readiness.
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
    let mut boot = Boot {
        nonce,
        identity,
        admitted: None,
        runtime: None,
        runtime_pidfd: None,
        process_generation: 0,
        stopping_runtime: false,
        ssh_pid: None,
        child_events: None,
    };
    loop {
        let mut events = vec![PollFd::new(&listener, PollFlags::IN)];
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
            .get(1)
            .is_some_and(|event| !event.revents().is_empty());
        let called = !events[0].revents().is_empty();
        drop(events);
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

pub(super) fn image_runtime() -> io::Result<()> {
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
    serde_json::to_writer(
        io::stdout(),
        &spacesuit_admission_supervisor::ImageRuntimeFiles {
            image: read("image-contract.json")?,
            runtime: read("runtime.json")?,
            manifest: read("manifest.json")?,
        },
    )
    .map_err(|_| invalid())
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
        if matches!(&request, Request::Open(open) if open.staged_package.is_some()) {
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
        Response::Accepted {} if command != "inspect-primary" => Ok(()),
        _ => Err(invalid()),
    }
}

fn check_exec_boot(response: Response, nonce: &str, require_open: bool) -> io::Result<()> {
    match response {
        Response::Inspection(inspection)
            if inspection.admission_nonce_digest == nonce
                && (!require_open
                    || (inspection.state == AdmissionState::Open && inspection.complete)) =>
        {
            Ok(())
        }
        _ => Err(invalid()),
    }
}

pub(super) fn exec_start(nonce: &str, argv: &[String]) -> io::Result<()> {
    check_exec_boot(exchange_request(Request::Inspect {})?, nonce, true)?;
    let (executable, arguments) = argv.split_first().ok_or_else(invalid)?;
    let pid = std::process::id();
    let start = procfs::process_start(Path::new("/proc"), pid)?;
    let mut output = io::stdout().lock();
    output.write_all(&pid.to_be_bytes())?;
    output.write_all(&start.to_be_bytes())?;
    output.flush()?;
    drop(output);
    Err(Command::new(executable)
        .args(arguments)
        .current_dir("/workspace")
        .exec())
}

pub(super) fn kill_one(nonce: &str, pid: u32, start: u64) -> io::Result<()> {
    check_exec_boot(exchange_request(Request::Inspect {})?, nonce, false)?;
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
    fn launch_requires_an_open_complete_boot_but_stop_only_requires_its_nonce() {
        let nonce = digest(b"this boot");
        let mut inspection = Inspection {
            admission_nonce_digest: nonce.clone(),
            supervisor_identity_digest: digest(b"supervisor"),
            state: AdmissionState::Closed,
            complete: true,
            app_server_processes: vec![],
            process_generation: 0,
            security: procfs::security(Path::new("/proc/self")).unwrap(),
        };
        let check = |inspection: &Inspection, expected: &str, launch| {
            check_exec_boot(Response::Inspection(inspection.clone()), expected, launch)
        };
        assert!(check(&inspection, &nonce, false).is_ok());
        assert!(check(&inspection, &nonce, true).is_err());
        inspection.state = AdmissionState::Open;
        assert!(check(&inspection, &nonce, true).is_ok());
        inspection.complete = false;
        assert!(check(&inspection, &nonce, true).is_err());
        assert!(check(&inspection, &nonce, false).is_ok());
        inspection.complete = true;
        for launch in [false, true] {
            assert!(check(&inspection, &digest(b"other boot"), launch).is_err());
        }
    }

    // TC-SEC-BACKEND-KUBERNETES-001: a crossed boot or changed artifact never
    // dispatches a child; an exact repeated open cannot start a second child.
    #[test]
    fn opening_requires_this_boot_and_cannot_expand_an_admitted_request() {
        let mut boot = Boot {
            nonce: digest(b"this boot"),
            identity: digest(b"supervisor"),
            admitted: None,
            runtime: None,
            runtime_pidfd: None,
            process_generation: 0,
            stopping_runtime: false,
            ssh_pid: None,
            child_events: None,
        };
        let mut request = OpenRequest {
            admission_nonce_digest: digest(b"other boot"),
            runtime_artifact_digest: digest(b"runtime"),
            process_generation: 1,
            staged_package: None,
        };
        assert!(matches!(
            boot.open(request.clone()).unwrap(),
            Response::Refused {}
        ));
        assert!(boot.admitted.is_none());
        request.admission_nonce_digest = boot.nonce.clone();
        boot.admitted = Some(request.clone());
        assert!(matches!(
            boot.open(request.clone()).unwrap(),
            Response::Accepted {}
        ));
        request.runtime_artifact_digest = digest(b"changed runtime");
        assert!(matches!(boot.open(request).unwrap(), Response::Refused {}));
        assert!(boot.runtime.is_none());
        assert!(boot.child_events.is_none());
    }
}
