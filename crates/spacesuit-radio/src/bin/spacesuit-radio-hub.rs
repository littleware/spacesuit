use std::{
    io::{self, Read as _},
    path::PathBuf,
    process::ExitCode,
};

use clap::{Args, Parser, Subcommand};
use spacesuit_radio::{
    HubAdminResult, HubConfig, MAX_HUB_ADMIN_BODY_BYTES, invoke_hub_admin, invoke_hub_admin_once,
    run_hub,
};
use zeroize::Zeroizing;

const DEFAULT_STATE_ROOT: &str = "/var/lib/spacesuit/state";
const DEFAULT_SECRETS_ROOT: &str = "/var/lib/spacesuit/secrets";
const DEFAULT_SOCKET: &str = "/run/spacesuit-radio-hub.sock";

#[derive(Parser)]
#[command(
    name = "spacesuit-radio-hub",
    about = "Spacesuit installation Radio Hub"
)]
struct Cli {
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    /// Run the single foreground Hub process.
    Run(RunArgs),
    /// Verify the private Hub socket and durable state are ready.
    Health(HealthArgs),
    /// Execute one local administrative operation; request bodies come from stdin.
    Admin(AdminArgs),
    /// Execute one operation directly against retained state, then exit.
    AdminOnce(AdminOnceArgs),
}

#[derive(Args)]
struct RunArgs {
    #[arg(long, default_value = DEFAULT_STATE_ROOT)]
    state_root: PathBuf,
    #[arg(long, default_value = DEFAULT_SECRETS_ROOT)]
    secrets_root: PathBuf,
    #[arg(long, default_value = DEFAULT_SOCKET)]
    socket: PathBuf,
    #[command(flatten)]
    controller: ControllerArgs,
    #[arg(long, requires = "controller_address")]
    control_address: Option<std::net::SocketAddr>,
}

#[derive(Args, Default)]
struct ControllerArgs {
    #[arg(long, requires_all = ["controller_installation", "controller_tls_directory"])]
    controller_address: Option<std::net::SocketAddr>,
    #[arg(long, requires = "controller_address")]
    controller_installation: Option<String>,
    #[arg(long, requires = "controller_address")]
    controller_tls_directory: Option<PathBuf>,
}

#[derive(Args)]
struct HealthArgs {
    #[arg(long, default_value = DEFAULT_SOCKET)]
    socket: PathBuf,
    /// Also verify the Hub's authenticated private Controller connection.
    #[command(flatten)]
    controller: ControllerArgs,
}

struct ControllerEndpoint {
    address: std::net::SocketAddr,
    installation: spacesuit_core::configuration::Digest,
    directory: PathBuf,
}

impl ControllerArgs {
    fn resolve(self) -> Result<Option<ControllerEndpoint>, Box<dyn std::error::Error>> {
        let (Some(address), Some(installation), Some(directory)) = (
            self.controller_address,
            self.controller_installation,
            self.controller_tls_directory,
        ) else {
            return Ok(None);
        };
        Ok(Some(ControllerEndpoint {
            address,
            installation: spacesuit_core::configuration::Digest::try_from(installation)?,
            directory,
        }))
    }
}

#[derive(Args)]
struct AdminArgs {
    #[arg(long, default_value = DEFAULT_SOCKET)]
    socket: PathBuf,
    /// status, enable, disable, panic, shutdown, or a registered routing action.
    action: String,
}

#[derive(Args)]
struct AdminOnceArgs {
    #[arg(long, default_value = DEFAULT_STATE_ROOT)]
    state_root: PathBuf,
    #[arg(long, default_value = DEFAULT_SECRETS_ROOT)]
    secrets_root: PathBuf,
    /// status, enable, disable, panic, shutdown, or a registered routing action.
    action: String,
}

fn main() -> ExitCode {
    match execute(Cli::parse()) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

fn execute(cli: Cli) -> Result<bool, Box<dyn std::error::Error>> {
    match cli.command.unwrap_or(Command::Run(RunArgs {
        state_root: DEFAULT_STATE_ROOT.into(),
        secrets_root: DEFAULT_SECRETS_ROOT.into(),
        socket: DEFAULT_SOCKET.into(),
        controller: ControllerArgs::default(),
        control_address: None,
    })) {
        Command::Run(args) => {
            let mut config = HubConfig::new(args.state_root, args.secrets_root, args.socket)?;
            if let Some(ControllerEndpoint {
                address,
                installation,
                directory,
            }) = args.controller.resolve()?
            {
                config.private_control =
                    args.control_address
                        .map(|address| spacesuit_radio::HubControlConfig {
                            address,
                            installation: installation.clone(),
                            tls_directory: directory.clone(),
                        });
                config.runtime_controller = spacesuit_radio::RuntimeControllerClient::private_tls(
                    address,
                    &installation,
                    directory,
                )?;
            }
            run_hub(config)?;
            Ok(true)
        }
        Command::Health(args) => {
            let response = invoke_hub_admin(&args.socket, "status", &[])?;
            let ready = matches!(
                response.result,
                Some(HubAdminResult::Status { ref status }) if status.ready
            );
            #[cfg(unix)]
            if let Some(ControllerEndpoint {
                address,
                installation,
                directory,
            }) = args.controller.resolve()?
            {
                spacesuit_radio::RuntimeControllerClient::private_tls(
                    address,
                    &installation,
                    directory,
                )?
                .health()?;
            }
            println!("{}", serde_json::to_string(&response)?);
            Ok(response.ok && ready)
        }
        Command::Admin(args) => {
            let body = read_admin_body()?;
            let response = invoke_hub_admin(&args.socket, &args.action, &body)?;
            println!("{}", serde_json::to_string(&response)?);
            Ok(response.ok)
        }
        Command::AdminOnce(args) => {
            let body = read_admin_body()?;
            let config = HubConfig::new(args.state_root, args.secrets_root, DEFAULT_SOCKET)?;
            let response = invoke_hub_admin_once(&config, &args.action, &body)?;
            println!("{}", serde_json::to_string(&response)?);
            Ok(response.ok)
        }
    }
}

fn read_admin_body() -> Result<Zeroizing<Vec<u8>>, Box<dyn std::error::Error>> {
    let mut body = Zeroizing::new(Vec::new());
    io::stdin()
        .take((MAX_HUB_ADMIN_BODY_BYTES + 1) as u64)
        .read_to_end(&mut body)?;
    if body.len() > MAX_HUB_ADMIN_BODY_BYTES {
        return Err("Hub admin stdin exceeds its bound".into());
    }
    Ok(body)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn private_health_requires_complete_controller_binding_and_preserves_local_health() {
        assert!(Cli::try_parse_from(["spacesuit-radio-hub", "health"]).is_ok());
        let installation = spacesuit_core::configuration::Digest::of_text("health fixture");
        for command in ["run", "health"] {
            assert!(
                Cli::try_parse_from([
                    "spacesuit-radio-hub",
                    command,
                    "--controller-address",
                    "127.0.0.1:9443",
                ])
                .is_err()
            );
            assert!(
                Cli::try_parse_from([
                    "spacesuit-radio-hub",
                    command,
                    "--controller-installation",
                    installation.as_str(),
                ])
                .is_err()
            );
            assert!(
                Cli::try_parse_from([
                    "spacesuit-radio-hub",
                    command,
                    "--controller-address",
                    "127.0.0.1:9443",
                    "--controller-installation",
                    installation.as_str(),
                    "--controller-tls-directory",
                    "/etc/spacesuit/control-tls",
                ])
                .is_ok()
            );
        }
    }
}
