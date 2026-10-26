//! Typed, shell-free host subprocess execution.

mod supervised;

use std::{
    ffi::OsString,
    io::{self, Read},
    path::PathBuf,
    process::{Child, Command, Stdio},
    thread,
};

use crate::host_control::HostControlError;
use zeroize::Zeroizing;

pub use supervised::{
    CancellationToken, NativeProcessTermination, OutputCapacityReason, SupervisedIo,
    SupervisedProcessOutcome, SupervisedTermination, SupervisionLimits, supervise_child,
    supervise_process,
};

const MAX_CAPTURE_BYTES: usize = 16 * 1024 * 1024;

/// A bounded, nonblocking observer called by the existing stderr reader.
/// Observation does not replace or change the captured subprocess output.
pub type StderrObserver = Box<dyn FnMut(&[u8]) + Send>;

/// A subprocess assembled only as an executable plus literal argv entries.
/// The child environment is empty unless the trusted caller adds an entry.
pub struct NativeCommand {
    program: OsString,
    arguments: Vec<OsString>,
    environment: Vec<(OsString, OsString)>,
    current_directory: Option<PathBuf>,
    stderr_observer: Option<StderrObserver>,
}

impl NativeCommand {
    pub fn new(program: impl Into<OsString>) -> Result<Self, HostControlError> {
        let program = program.into();
        if program.is_empty() {
            return Err(HostControlError::invalid(
                "native subprocess executable is empty",
            ));
        }
        Ok(Self {
            program,
            arguments: Vec::new(),
            environment: Vec::new(),
            current_directory: None,
            stderr_observer: None,
        })
    }

    #[must_use]
    pub fn arg(mut self, value: impl Into<OsString>) -> Self {
        self.arguments.push(value.into());
        self
    }

    #[must_use]
    pub fn args<I, S>(mut self, values: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<OsString>,
    {
        self.arguments.extend(values.into_iter().map(Into::into));
        self
    }

    #[must_use]
    pub fn env(mut self, name: impl Into<OsString>, value: impl Into<OsString>) -> Self {
        self.environment.push((name.into(), value.into()));
        self
    }

    #[must_use]
    pub fn current_dir(mut self, path: impl Into<PathBuf>) -> Self {
        self.current_directory = Some(path.into());
        self
    }

    #[must_use]
    pub fn stderr_observer(mut self, observer: StderrObserver) -> Self {
        self.stderr_observer = Some(observer);
        self
    }

    /// Execute without a shell and capture each output stream to a fixed cap.
    pub fn run(mut self) -> Result<NativeProcessOutcome, HostControlError> {
        let mut command = self.as_std_command();
        hide_captured_subprocess_window(&mut command);
        command
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = command
            .spawn()
            .map_err(|error| HostControlError::io("native subprocess spawn", &error))?;

        let stdout = child
            .stdout
            .take()
            .expect("stdout is piped before the child is spawned");
        let stderr = child
            .stderr
            .take()
            .expect("stderr is piped before the child is spawned");
        let observer = self.stderr_observer.take();
        let stdout_reader = thread::spawn(move || read_bounded(stdout, None));
        let stderr_reader = thread::spawn(move || read_bounded(stderr, observer));

        let status = child
            .wait()
            .map_err(|error| HostControlError::io("native subprocess wait", &error))?;
        let (stdout, stdout_truncated) = join_reader(stdout_reader)?;
        let (stderr, stderr_truncated) = join_reader(stderr_reader)?;

        Ok(NativeProcessOutcome {
            exit_code: status.code(),
            stdout,
            stderr,
            stdout_truncated,
            stderr_truncated,
        })
    }

    /// Spawn without a shell with all three standard streams piped. The
    /// trusted caller owns the returned child and must drain both outputs.
    pub fn spawn_piped(self) -> Result<Child, HostControlError> {
        let mut command = self.as_std_command();
        hide_captured_subprocess_window(&mut command);
        command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|error| HostControlError::io("native subprocess spawn", &error))
    }

    /// Run one shell-free child under bounded synchronous supervision.
    pub fn run_supervised(
        mut self,
        stdin: Option<Vec<u8>>,
        limits: SupervisionLimits,
        cancellation: CancellationToken,
    ) -> Result<SupervisedProcessOutcome, HostControlError> {
        let observer = self.stderr_observer.take();
        supervised::supervise_child_zeroizing(
            self.spawn_piped()?,
            stdin.map(Zeroizing::new),
            limits,
            cancellation,
            observer,
        )
    }

    /// Run with a secret stdin value whose only controller-owned buffer is
    /// zeroed after the pipe writer exits, including on unwind.
    pub fn run_supervised_secret(
        mut self,
        stdin: Zeroizing<Vec<u8>>,
        limits: SupervisionLimits,
        cancellation: CancellationToken,
    ) -> Result<SupervisedProcessOutcome, HostControlError> {
        let observer = self.stderr_observer.take();
        supervised::supervise_child_zeroizing(
            self.spawn_piped()?,
            Some(stdin),
            limits,
            cancellation,
            observer,
        )
    }

    /// Run an interactive native process with the owner's terminal inherited.
    pub fn run_inherited(self) -> Result<Option<i32>, HostControlError> {
        self.as_std_command()
            .stdin(Stdio::inherit())
            .stdout(Stdio::inherit())
            .stderr(Stdio::inherit())
            .status()
            .map(|status| status.code())
            .map_err(|error| HostControlError::io("interactive native subprocess", &error))
    }

    fn as_std_command(&self) -> Command {
        let mut command = Command::new(&self.program);
        command.args(&self.arguments).env_clear();
        for (name, value) in &self.environment {
            command.env(name, value);
        }
        if let Some(path) = &self.current_directory {
            command.current_dir(path);
        }
        command
    }

    #[cfg(test)]
    fn program(&self) -> &std::ffi::OsStr {
        &self.program
    }

    #[cfg(test)]
    fn arguments(&self) -> &[OsString] {
        &self.arguments
    }
}

#[cfg(target_os = "windows")]
fn hide_captured_subprocess_window(command: &mut Command) {
    use std::os::windows::process::CommandExt as _;

    // Spacesuit is frequently launched from a GUI process. Captured helpers
    // such as docker.exe must remain invisible; interactive children use
    // `run_inherited` and deliberately do not receive this flag.
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    command.creation_flags(CREATE_NO_WINDOW);
}

#[cfg(not(target_os = "windows"))]
fn hide_captured_subprocess_window(_command: &mut Command) {}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NativeProcessOutcome {
    pub exit_code: Option<i32>,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
    pub stdout_truncated: bool,
    pub stderr_truncated: bool,
}

fn read_bounded(
    mut reader: impl Read,
    mut observer: Option<StderrObserver>,
) -> io::Result<(Vec<u8>, bool)> {
    let mut kept = Vec::new();
    let mut truncated = false;
    let mut buffer = [0_u8; 8192];
    loop {
        let count = reader.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        if let Some(observer) = &mut observer {
            observer(&buffer[..count]);
        }
        let remaining = MAX_CAPTURE_BYTES.saturating_sub(kept.len());
        let retained = remaining.min(count);
        kept.extend_from_slice(&buffer[..retained]);
        truncated |= retained != count;
    }
    Ok((kept, truncated))
}

fn join_reader(
    reader: thread::JoinHandle<io::Result<(Vec<u8>, bool)>>,
) -> Result<(Vec<u8>, bool), HostControlError> {
    reader
        .join()
        .map_err(|_| HostControlError::invalid("native subprocess reader terminated"))?
        .map_err(|error| HostControlError::io("native subprocess output read", &error))
}

#[cfg(test)]
mod tests {
    use std::ffi::{OsStr, OsString};

    use super::NativeCommand;

    #[test]
    fn shell_metacharacters_remain_one_literal_argument() {
        let command = NativeCommand::new("trusted-tool")
            .unwrap()
            .arg("value && untrusted-tool")
            .arg("$(untrusted-tool)");
        assert_eq!(command.program(), OsStr::new("trusted-tool"));
        assert_eq!(
            command.arguments(),
            &[
                OsString::from("value && untrusted-tool"),
                OsString::from("$(untrusted-tool)")
            ]
        );
    }

    #[test]
    fn a_real_child_runs_with_bounded_capture() {
        let rustc = std::env::var_os("RUSTC").unwrap_or_else(|| OsString::from("rustc"));
        let mut command = NativeCommand::new(rustc).unwrap().arg("--version");
        if let Some(path) = std::env::var_os("PATH") {
            command = command.env("PATH", path);
        }
        let outcome = command.run().unwrap();
        assert_eq!(outcome.exit_code, Some(0));
        assert!(outcome.stdout.starts_with(b"rustc "));
        assert!(!outcome.stdout_truncated);
        assert!(!outcome.stderr_truncated);
    }
}
