use std::ffi::OsString;

use clap::Args;
use spacesuit_core::host_control::HostControlError;

#[derive(Clone, Debug, Default, Eq, PartialEq, Args)]
pub struct OpenCommand {
    /// Arguments passed unchanged to the official Codex client once the
    /// interactive-session package activates the launch path.
    #[arg(last = true, allow_hyphen_values = true)]
    codex_arguments: Vec<OsString>,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct OpenRequest {
    pub codex_arguments: Vec<OsString>,
}

impl OpenCommand {
    #[must_use]
    pub fn normalize(self) -> OpenRequest {
        OpenRequest {
            codex_arguments: self.codex_arguments,
        }
    }

    pub fn run(self) -> Result<(), HostControlError> {
        let _request = self.normalize();
        Err(HostControlError::provider_unavailable())
    }
}
