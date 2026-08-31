use std::{
    io::{self, Read as _},
    path::PathBuf,
    process::ExitCode,
};

use clap::{Args, Parser, Subcommand};
use spacesuit_radio::{
    HubAdminResult, HubConfig, MAX_HUB_ADMIN_BODY_BYTES, invoke_hub_admin, run_hub,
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
    Health(SocketArgs),
    /// Execute one local administrative operation; request bodies come from stdin.
    Admin(AdminArgs),
}

#[derive(Args)]
struct RunArgs {
    #[arg(long, default_value = DEFAULT_STATE_ROOT)]
    state_root: PathBuf,
    #[arg(long, default_value = DEFAULT_SECRETS_ROOT)]
    secrets_root: PathBuf,
    #[arg(long, default_value = DEFAULT_SOCKET)]
    socket: PathBuf,
}

#[derive(Args)]
struct SocketArgs {
    #[arg(long, default_value = DEFAULT_SOCKET)]
    socket: PathBuf,
}

#[derive(Args)]
struct AdminArgs {
    #[arg(long, default_value = DEFAULT_SOCKET)]
    socket: PathBuf,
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
    })) {
        Command::Run(args) => {
            run_hub(HubConfig::new(
                args.state_root,
                args.secrets_root,
                args.socket,
            )?)?;
            Ok(true)
        }
        Command::Health(args) => {
            let response = invoke_hub_admin(&args.socket, "status", &[])?;
            let ready = matches!(
                response.result,
                Some(HubAdminResult::Status { ref status }) if status.ready
            );
            println!("{}", serde_json::to_string(&response)?);
            Ok(response.ok && ready)
        }
        Command::Admin(args) => {
            let mut body = Zeroizing::new(Vec::new());
            io::stdin()
                .take((MAX_HUB_ADMIN_BODY_BYTES + 1) as u64)
                .read_to_end(&mut body)?;
            if body.len() > MAX_HUB_ADMIN_BODY_BYTES {
                return Err("Hub admin stdin exceeds its bound".into());
            }
            let response = invoke_hub_admin(&args.socket, &args.action, &body)?;
            println!("{}", serde_json::to_string(&response)?);
            Ok(response.ok)
        }
    }
}
