//! One protected PID 1, entered directly from the immutable image. All disk
//! executables, including sshd and Codex, are deferred until the current open.
#[cfg(test)]
mod drain_tests;
mod package;
mod procfs;
pub(super) use package::stage_package;

use rustix::{
    event::{PollFd, PollFlags, poll},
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
        unix::net::{SocketAddr, UnixListener, UnixStream},
    },
    path::Path,
    process::{Command, Stdio},
    thread,
    time::Duration,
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

pub(super) fn exchange(command: &str) -> io::Result<()> {
    let request = match command {
        "inspect-primary" => Request::Inspect {},
        "open" => Request::Open(input::<OpenRequest>()?),
        "close" => Request::Close(input::<CloseRequest>()?),
        "start-runtime" => Request::StartRuntime(input::<RuntimeStartRequest>()?),
        "stop-runtime" => Request::StopRuntime(input::<RuntimeStopRequest>()?),
        _ => return Err(invalid()),
    };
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
    let response: Response = read_json(&mut connection, MAX_RESPONSE_BYTES)?;
    match response {
        Response::Inspection(inspection) if command == "inspect-primary" => {
            serde_json::to_writer(io::stdout().lock(), &inspection).map_err(|_| invalid())?;
            Ok(())
        }
        Response::Accepted {} if command != "inspect-primary" => Ok(()),
        _ => Err(invalid()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
