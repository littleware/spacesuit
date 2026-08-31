use std::{
    fs::{self, File, OpenOptions},
    io::{self, BufRead, Write},
    path::Path,
    sync::mpsc::{self, Receiver, RecvTimeoutError},
    thread,
    time::{Duration, Instant},
};

const POLICY_RESOLVER: &str = "198.19.0.53";
const STATUS_DIRECTORY: &str = "/run/spacesuit";
const STATUS_PATH: &str = "/run/spacesuit/admission-supervisor";
const MAX_COMMAND_BYTES: usize = 160;
const LEASE_TIMEOUT: Duration = Duration::from_secs(3);

enum Input {
    Line(String),
    Closed,
}

fn main() {
    if let Err(error) = run() {
        eprintln!("Spacesuit admission supervisor failed: {error}");
        std::process::exit(70);
    }
}

fn run() -> io::Result<()> {
    write_synced(
        Path::new("/etc/resolv.conf"),
        format!("nameserver {POLICY_RESOLVER}\noptions attempts:1 timeout:1\n").as_bytes(),
    )?;
    fs::create_dir_all(STATUS_DIRECTORY)?;
    write_status("closed", None)?;

    let receiver = read_controller_input();
    let epoch = loop {
        match receiver.recv() {
            Ok(Input::Line(line)) => match parse_command(&line) {
                Some(("open", epoch)) => break epoch.to_owned(),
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
        }
    };
    write_status("open", Some(&epoch))?;

    let mut deadline = Instant::now() + LEASE_TIMEOUT;
    loop {
        match receiver.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
            Ok(Input::Line(line)) => match parse_command(&line) {
                Some(("heartbeat", observed)) if observed == epoch => {
                    deadline = Instant::now() + LEASE_TIMEOUT;
                }
                Some(("close", observed)) if observed == epoch => return Ok(()),
                _ => {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        "stale or invalid admission command",
                    ));
                }
            },
            Ok(Input::Closed) | Err(RecvTimeoutError::Disconnected) => {
                return Err(io::Error::new(
                    io::ErrorKind::BrokenPipe,
                    "controller input closed",
                ));
            }
            Err(RecvTimeoutError::Timeout) => {
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "admission lease expired",
                ));
            }
        }
    }
}

fn read_controller_input() -> Receiver<Input> {
    let (sender, receiver) = mpsc::sync_channel(8);
    thread::spawn(move || {
        let stdin = io::stdin();
        let mut input = stdin.lock();
        loop {
            let mut line = Vec::new();
            match input.read_until(b'\n', &mut line) {
                Ok(0) | Err(_) => {
                    let _ = sender.send(Input::Closed);
                    break;
                }
                Ok(_) if line.len() > MAX_COMMAND_BYTES => {
                    let _ = sender.send(Input::Closed);
                    break;
                }
                Ok(_) => {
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
    let mut contents = format!("version=1\nresolver={POLICY_RESOLVER}\nstate={state}\n");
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
