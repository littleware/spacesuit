//! Disposable Linux test helper, never included in a product image.
//! Build with rustc and select via SPACESUIT_WP024_HOLD_DOCKER for the live test.
use std::{
    fs,
    io::Write,
    path::Path,
    process::Command,
    time::{Duration, Instant},
};

const CLI: &str = "/usr/local/bin/docker";
const REAL: &str = "/usr/local/bin/docker.wp024-real";
const ENTERED: &str = "/tmp/wp024-docker-entered";
const RELEASE: &str = "/tmp/wp024-docker-release";
const STEP: &str = "/tmp/wp024-docker-step";
const CALLS: &str = "/tmp/wp024-stop-calls";
const COMMAND: &str = "/tmp/wp024-docker-command";

// Release all Docker commands belonging to one inspection worker, not just
// its first command. The next worker remains held without a product test hook.
fn calling_thread() -> Result<String, Box<dyn std::error::Error>> {
    let status = fs::read_to_string("/proc/self/status")?;
    let parent: u32 = status
        .lines()
        .find_map(|line| line.strip_prefix("PPid:"))
        .ok_or("parent process missing")?
        .trim()
        .parse()?;
    let pid = std::process::id().to_string();
    for entry in fs::read_dir(format!("/proc/{parent}/task"))? {
        let entry = entry?;
        if fs::read_to_string(entry.path().join("children"))
            .is_ok_and(|children| children.split_whitespace().any(|child| child == pid))
        {
            return entry
                .file_name()
                .into_string()
                .map_err(|_| "invalid thread ID".into());
        }
    }
    Err("calling thread missing".into())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if args.first().is_some_and(|arg| arg == "--fixture") {
        let id = args
            .get(1)
            .and_then(|id| id.to_str())
            .ok_or("fixture ID required")?;
        let suffix = id.strip_prefix("wp024-test-").ok_or("not a fixture")?;
        if suffix.len() != 32
            || !suffix.bytes().all(|b| b.is_ascii_hexdigit())
            || !fs::read("/proc/1/cmdline")?
                .split(|b| *b == 0)
                .any(|arg| arg == id.as_bytes())
        {
            return Err("not the selected fixture Controller".into());
        }
        match args.get(2).and_then(|arg| arg.to_str()) {
            Some("install") => {
                if Path::new(REAL).exists() {
                    return Err("helper already installed".into());
                }
                let command = args
                    .get(3)
                    .and_then(|arg| arg.to_str())
                    .ok_or("hold command required")?;
                if !matches!(
                    command,
                    "stop" | "inspect" | "ls" | "primary-start" | "service-start" | "clone"
                ) {
                    return Err("unsupported hold command".into());
                }
                fs::write(COMMAND, command)?;
                fs::write(CALLS, b"")?;
                fs::rename(CLI, REAL)?;
                fs::copy(std::env::current_exe()?, CLI)?;
            }
            Some("entered") => {
                if !Path::new(ENTERED).exists() {
                    std::process::exit(1);
                }
            }
            Some("release") => fs::write(RELEASE, b"")?,
            Some("hold-clone") => fs::write(COMMAND, b"clone")?,
            Some("step") => {
                fs::write(STEP, fs::read(ENTERED)?)?;
                fs::remove_file(ENTERED)?;
            }
            Some("calls") => std::io::stdout().write_all(&fs::read(CALLS)?)?,
            Some("restore") => {
                fs::rename(REAL, CLI)?;
                for path in [ENTERED, RELEASE, CALLS, COMMAND] {
                    fs::remove_file(path)?;
                }
                if Path::new(STEP).exists() {
                    fs::remove_file(STEP)?;
                }
                fs::remove_file(std::env::current_exe()?)?;
            }
            _ => return Err("unknown fixture operation".into()),
        }
        return Ok(());
    }
    if args.iter().any(|arg| arg == "stop") {
        fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(CALLS)?
            .write_all(b"s")?;
    }
    let command = fs::read_to_string(COMMAND)?;
    let mut completed_start = false;
    if command == "primary-start" && args.windows(2).any(|pair| pair == ["container", "start"]) {
        let kind = Command::new(REAL)
            .args(args.iter().take(2))
            .args([
                "container",
                "inspect",
                "--format",
                "{{index .Config.Labels \"dev.spacesuit.resource-kind\"}}",
            ])
            .arg(args.last().ok_or("start target missing")?)
            .output()?;
        if kind.status.success() && kind.stdout == b"primary-container\n" {
            let status = Command::new(REAL).args(&args).status()?;
            if !status.success() {
                std::process::exit(status.code().unwrap_or(1));
            }
            completed_start = true;
        }
    }
    if command == "service-start"
        && args.windows(2).any(|pair| pair == ["app-server", "--listen"])
    {
        let status = Command::new(REAL).args(&args).status()?;
        if !status.success() {
            std::process::exit(status.code().unwrap_or(1));
        }
        completed_start = true;
    }
    if completed_start || args.iter().any(|arg| arg == command.as_str()) {
        let caller = calling_thread()?;
        let stepped = || fs::read_to_string(STEP).is_ok_and(|allowed| allowed == caller);
        if !stepped() {
            fs::write(ENTERED, caller.as_bytes())?;
        }
        let deadline = Instant::now() + Duration::from_secs(15);
        while !Path::new(RELEASE).exists() && !stepped() {
            if Instant::now() >= deadline {
                return Err("fixture hold expired".into());
            }
            std::thread::sleep(Duration::from_millis(25));
        }
    }
    if completed_start {
        return Ok(());
    }
    std::process::exit(Command::new(REAL).args(args).status()?.code().unwrap_or(1));
}
