use std::{env, ffi::OsString};

use clap::Args;
use spacesuit_core::{codex::protect_remote_arguments, host_control::HostControlError};
use spacesuit_provider_docker::{DockerFoundationProvider, RemoteTunnel};

use crate::commands::{CommandError, runtime};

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

    pub fn run(self) -> Result<(), CommandError> {
        let request = self.normalize();
        let arguments = protect_remote_arguments(&request.codex_arguments)?;
        let mut active = runtime::activate()?;
        let installed = active.install_codex()?;
        let process = active.start_app_server(installed.runtime_digest.clone())?;
        let host_workspace = env::current_dir()
            .map_err(|_| HostControlError::invalid("the native host workspace is unavailable"))?;
        let tunnel = RemoteTunnel::start(
            DockerFoundationProvider::new(active.provider.target().clone()),
            active.resources,
            process,
            host_workspace,
        )?;
        let exit = tunnel.run_native_client(
            &installed.cache_root,
            &installed.native_client_path,
            &installed.native_digest,
            &arguments,
        )?;
        if exit.exit_code == Some(0) {
            Ok(())
        } else {
            Err(HostControlError::process_exit().into())
        }
    }
}
