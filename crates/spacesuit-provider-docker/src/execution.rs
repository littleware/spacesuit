//! Supervision of a Docker exec transport, distinct from its remote command.
use std::{
    io::{self, Read, Write},
    process::Child,
};

use spacesuit_core::process::{NativeProcessTermination, SupervisedIo, SupervisedTermination};

/// A natural Docker exec result can carry the command's numeric exit. Killing
/// this host transport cannot establish whether the container command stopped.
pub struct DockerExecution {
    child: Child,
}

impl DockerExecution {
    pub(crate) fn new(child: Child) -> Self {
        Self { child }
    }

    fn release_transport(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn unknown_completion() -> io::Error {
    io::Error::other("Docker command completion is unknown")
}

impl SupervisedIo for DockerExecution {
    fn take_stdin(&mut self) -> Option<Box<dyn Write + Send>> {
        self.child.stdin.take().map(|pipe| Box::new(pipe) as _)
    }

    fn take_stdout(&mut self) -> Option<Box<dyn Read + Send>> {
        self.child.stdout.take().map(|pipe| Box::new(pipe) as _)
    }

    fn take_stderr(&mut self) -> Option<Box<dyn Read + Send>> {
        self.child.stderr.take().map(|pipe| Box::new(pipe) as _)
    }

    fn poll_exit(&mut self) -> io::Result<Option<NativeProcessTermination>> {
        match SupervisedIo::poll_exit(&mut self.child)? {
            // A host signal is a transport result, not a remote process signal.
            Some(status @ NativeProcessTermination::Exit { .. }) => Ok(Some(status)),
            Some(_) => Err(unknown_completion()),
            None => Ok(None),
        }
    }

    fn abort(&mut self) -> io::Result<NativeProcessTermination> {
        let observed = self.poll_exit();
        self.release_transport();
        observed?.ok_or_else(unknown_completion)
    }

    fn cancel(&mut self) -> io::Result<(SupervisedTermination, NativeProcessTermination)> {
        let observed = self.poll_exit();
        self.release_transport();
        observed?
            .map(|status| (SupervisedTermination::Natural, status))
            .ok_or_else(unknown_completion)
    }
}

impl Drop for DockerExecution {
    fn drop(&mut self) {
        self.release_transport();
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use spacesuit_core::process::{
        CancellationToken, NativeCommand, SupervisionLimits, supervise_process,
    };
    use std::{thread, time::Duration};

    fn transport(script: &str) -> DockerExecution {
        DockerExecution::new(
            NativeCommand::new("/bin/sh")
                .unwrap()
                .args(["-c", script])
                .spawn_piped()
                .unwrap(),
        )
    }

    #[test]
    fn natural_numeric_results_and_streams_are_preserved() {
        let outcome = supervise_process(
            transport("printf output; printf error >&2; exit 137"),
            None,
            SupervisionLimits::new(1024, 1024, Duration::from_secs(5)).unwrap(),
            CancellationToken::default(),
        )
        .unwrap();
        assert_eq!(outcome.termination, SupervisedTermination::Natural);
        assert_eq!(
            outcome.process,
            NativeProcessTermination::Exit { exit_code: 137 }
        );
        assert_eq!(outcome.stdout, b"output");
        assert_eq!(outcome.stderr, b"error");
    }

    #[test]
    fn abort_and_cancel_reap_transport_without_inventing_remote_completion() {
        for cancel in [false, true] {
            let mut execution = transport("exec sleep 30");
            let result = if cancel {
                execution.cancel().map(|(_, status)| status)
            } else {
                execution.abort()
            };
            assert!(result.is_err());
            assert!(execution.child.try_wait().unwrap().is_some());
        }
    }

    #[test]
    fn natural_exit_wins_a_cancellation_race() {
        let mut execution = transport("exit 7");
        while execution.child.try_wait().unwrap().is_none() {
            thread::sleep(Duration::from_millis(1));
        }
        assert_eq!(
            execution.cancel().unwrap(),
            (
                SupervisedTermination::Natural,
                NativeProcessTermination::Exit { exit_code: 7 }
            )
        );
    }

    #[test]
    fn host_signal_cannot_become_a_remote_signal() {
        let mut execution = transport("kill -TERM $$");
        while execution.child.try_wait().unwrap().is_none() {
            thread::sleep(Duration::from_millis(1));
        }
        assert!(execution.poll_exit().is_err());
    }
}
