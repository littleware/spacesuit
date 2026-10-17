use std::{
    fs::{self, File, OpenOptions},
    io::{self, BufRead, Write},
    path::Path,
    sync::mpsc::{self, Receiver},
    thread,
    time::Duration,
};

const POLICY_RESOLVER: &str = "198.19.0.53";
const STATUS_DIRECTORY: &str = "/run/spacesuit";
const STATUS_PATH: &str = "/run/spacesuit/admission-supervisor";
const MAX_COMMAND_BYTES: usize = 160;

enum Input {
    Line(String),
    Closed,
}

pub(crate) fn run() -> io::Result<()> {
    write_synced(
        Path::new("/etc/resolv.conf"),
        format!("nameserver {POLICY_RESOLVER}\noptions attempts:1 timeout:1\n").as_bytes(),
    )?;
    fs::create_dir_all(STATUS_DIRECTORY)?;
    write_status("closed", None)?;

    let receiver = read_controller_input();
    let epoch = match receiver.recv() {
        Ok(Input::Line(line)) => match parse_command(&line) {
            Some(("open", epoch)) => epoch.to_owned(),
            Some(("close", _)) => return Ok(()),
            _ => {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "invalid admission command",
                ));
            }
        },
        Ok(Input::Closed) | Err(_) => {
            return Err(io::Error::new(
                io::ErrorKind::BrokenPipe,
                "controller input closed",
            ));
        }
    };
    write_status("open", Some(&epoch))?;
    supervise_admitted(receiver, &epoch)
}

/// Fixed read-only API-exec entrypoint. The Controller binds these kernel facts
/// to the exact API-selected Pod; no caller-supplied path or command is accepted.
#[cfg(target_os = "linux")]
pub(crate) fn observe_network() -> io::Result<()> {
    println!("{}", spacesuit_admission_supervisor::network_facts()?);
    Ok(())
}

#[cfg(not(target_os = "linux"))]
pub(crate) fn observe_network() -> io::Result<()> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "network namespaces require Linux",
    ))
}

fn supervise_admitted(receiver: Receiver<Input>, epoch: &str) -> io::Result<()> {
    loop {
        match receiver.recv() {
            Ok(Input::Line(line)) if parse_command(&line) == Some(("close", epoch)) => {
                return Ok(());
            }
            // Observation and its channel do not own an admitted boot's
            // lifetime. Only an explicit command for this boot may close it;
            // stale commands cannot stop a replacement boot either.
            Ok(_) => {}
            Err(_) => loop {
                thread::park();
            },
        }
    }
}

fn read_controller_input() -> Receiver<Input> {
    let (sender, receiver) = mpsc::sync_channel(8);
    thread::spawn(move || {
        let stdin = io::stdin();
        let mut input = stdin.lock();
        let mut disconnected = false;
        loop {
            let mut line = Vec::new();
            match input.read_until(b'\n', &mut line) {
                Ok(0) | Err(_) => {
                    if !disconnected && sender.send(Input::Closed).is_err() {
                        break;
                    }
                    disconnected = true;
                    // Docker may attach a new writer to its persistent stdin.
                    // An EOF must not permanently discard the existing route.
                    thread::sleep(Duration::from_millis(100));
                }
                Ok(_) if line.len() > MAX_COMMAND_BYTES => {
                    let _ = sender.send(Input::Closed);
                    break;
                }
                Ok(_) => {
                    disconnected = false;
                    let Ok(line) = String::from_utf8(line) else {
                        break;
                    };
                    if sender.send(Input::Line(line)).is_err() {
                        break;
                    }
                }
            }
        }
    });
    receiver
}

fn parse_command(line: &str) -> Option<(&str, &str)> {
    let mut parts = line.split_ascii_whitespace();
    let command = parts.next()?;
    let epoch = parts.next()?;
    let valid_epoch = epoch.len() == 71
        && epoch.starts_with("sha256:")
        && epoch[7..].bytes().all(|byte| byte.is_ascii_hexdigit());
    (parts.next().is_none() && valid_epoch).then_some((command, epoch))
}

fn write_status(state: &str, epoch: Option<&str>) -> io::Result<()> {
    let mut contents = format!("version=2\nresolver={POLICY_RESOLVER}\nstate={state}\n");
    if let Some(epoch) = epoch {
        contents.push_str("epoch=");
        contents.push_str(epoch);
        contents.push('\n');
    }
    write_synced(Path::new(STATUS_PATH), contents.as_bytes())
}

fn write_synced(path: &Path, contents: &[u8]) -> io::Result<()> {
    let mut file = OpenOptions::new()
        .write(true)
        .truncate(true)
        .open(path)
        .or_else(|error| {
            if error.kind() == io::ErrorKind::NotFound {
                File::create(path)
            } else {
                Err(error)
            }
        })?;
    file.write_all(contents)?;
    file.flush()
}

#[cfg(test)]
mod tests {
    use super::*;

    // ADR-013: lost observation retains admitted execution; a later exact
    // close still works, while a crossed boot cannot close this supervisor.
    #[test]
    fn admitted_boot_survives_disconnection_until_its_exact_close() {
        let epoch = format!("sha256:{}", "a".repeat(64));
        let (input, receiver) = mpsc::sync_channel(8);
        let (completed, completion) = mpsc::channel();
        let admitted = epoch.clone();
        let supervisor = thread::spawn(move || {
            completed
                .send(supervise_admitted(receiver, &admitted))
                .unwrap();
        });
        input.send(Input::Closed).unwrap();
        input
            .send(Input::Line(format!("close sha256:{}", "b".repeat(64))))
            .unwrap();
        input
            .send(Input::Line(format!("heartbeat {epoch}")))
            .unwrap();
        assert!(matches!(
            completion.recv_timeout(Duration::from_millis(100)),
            Err(mpsc::RecvTimeoutError::Timeout)
        ));
        input.send(Input::Line(format!("close {epoch}"))).unwrap();
        completion
            .recv_timeout(Duration::from_secs(1))
            .unwrap()
            .unwrap();
        supervisor.join().unwrap();
    }
}
