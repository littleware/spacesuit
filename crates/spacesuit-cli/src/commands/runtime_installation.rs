use clap::{Args, Subcommand};
use spacesuit_core::{
    host_control::{HostControlError, Id},
    operations::OperationsStore,
};
use spacesuit_runtime::installation::{self, RuntimeAdd, SetupProgress};
use std::path::PathBuf;

use super::{CommandError, extensions::operations::VersionFormat};

#[derive(Debug, Args)]
pub struct RuntimeCommand {
    #[command(subcommand)]
    command: RuntimeAction,
}

#[derive(Debug, Subcommand)]
enum RuntimeAction {
    /// Prepare or reconcile an existing Kubernetes cluster and save its connection.
    Add(AddCommand),
}

#[derive(Debug, Args)]
struct AddCommand {
    /// Name used by project runtime selection.
    name: String,
    /// Select a context from the native kubeconfig for this setup operation.
    #[arg(long)]
    context: Option<String>,
    /// Provision the optional Radio Hub with its own retained state.
    #[arg(long)]
    radio: bool,
    #[arg(long, value_enum, default_value_t = VersionFormat::Human)]
    format: VersionFormat,
}

impl RuntimeCommand {
    pub fn run(self) -> Result<(), CommandError> {
        match self.command {
            RuntimeAction::Add(command) => command.run(),
        }
    }
}

impl AddCommand {
    fn run(self) -> Result<(), CommandError> {
        let name = Id::new(self.name)?;
        let request = RuntimeAdd {
            name: name.clone(),
            kubeconfig: kubeconfig()?,
            context: self.context,
            radio: self.radio,
            controller_image: image(
                "SPACESUIT_RUNTIME_CONTROLLER_IMAGE",
                "ghcr.io/spacesuitdev/spacesuit-runtime-controller:latest",
            )?,
            engine_image: image(
                "SPACESUIT_NETWORK_ENGINE_IMAGE",
                "ghcr.io/spacesuitdev/spacesuit-network-engine:latest",
            )?,
            hub_image: image(
                "SPACESUIT_RADIO_HUB_IMAGE",
                "ghcr.io/spacesuitdev/spacesuit-radio-hub:latest",
            )?,
            qualification_image: image(
                "SPACESUIT_BASE_IMAGE",
                "ghcr.io/spacesuitdev/spacesuit:latest",
            )?,
        };
        let store = OperationsStore::for_current_user()?;
        let installation = installation::add(&store, request, |step| {
            if matches!(self.format, VersionFormat::Human) {
                let detail = match step {
                    SetupProgress::Connecting => "Connecting to the selected cluster",
                    SetupProgress::Discovering => "Checking cluster and storage prerequisites",
                    SetupProgress::Images => "Verifying public image pins",
                    SetupProgress::Namespaces => "Binding installation namespaces",
                    SetupProgress::Storage => "Preparing storage and shared inputs",
                    SetupProgress::Authority => "Preparing scoped service authority",
                    SetupProgress::NodeEngine => "Installing the network engine and node profile",
                    SetupProgress::Qualification => "Checking storage, sandbox and packet behavior",
                    SetupProgress::Controller => "Starting the Runtime Controller",
                    SetupProgress::Hub => "Preparing the Radio Hub",
                    SetupProgress::Readiness => "Checking installed service readiness",
                };
                eprintln!("{detail}…");
            }
        })?;
        let deployment = installation.deployment()?;
        match self.format {
            VersionFormat::Human => println!("Runtime {name} is ready."),
            VersionFormat::Json => println!(
                "{}",
                serde_json::json!({
                    "name": name, "runtimeId": deployment.runtime_id,
                    "provider": "kubernetes", "ready": true,
                    "deployment": deployment,
                })
            ),
        }
        Ok(())
    }
}

fn image(variable: &str, default: &str) -> Result<String, HostControlError> {
    match std::env::var(variable) {
        Ok(value) if !value.is_empty() => Ok(value),
        Ok(_) | Err(std::env::VarError::NotUnicode(_)) => Err(HostControlError::invalid(
            "configured runtime image is empty or not Unicode",
        )),
        Err(std::env::VarError::NotPresent) => Ok(default.into()),
    }
}

fn kubeconfig() -> Result<PathBuf, HostControlError> {
    let path = match std::env::var_os("KUBECONFIG") {
        Some(value) => {
            let paths: Vec<_> = std::env::split_paths(&value).collect();
            if paths.len() != 1 || paths[0].as_os_str().is_empty() {
                return Err(HostControlError::invalid(
                    "runtime setup requires one kubeconfig file in KUBECONFIG",
                ));
            }
            paths.into_iter().next().unwrap()
        }
        None => dirs::home_dir()
            .ok_or_else(|| HostControlError::invalid("native home directory is unavailable"))?
            .join(".kube")
            .join("config"),
    };
    if path.is_absolute() {
        Ok(path)
    } else {
        std::env::current_dir()
            .map(|directory| directory.join(path))
            .map_err(|_| HostControlError::invalid("native working directory is unavailable"))
    }
}
