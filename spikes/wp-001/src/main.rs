use anyhow::{Context, Result};
use clap::{Args, Parser, Subcommand, ValueEnum};
use serde::Serialize;
use sha2::{Digest, Sha256};
use spacesuit_wp001_probe::{
    JsonOutputReservation, OneShotRawTunnel, ProbeEvidence, ProbeIdentity, ProbeStatus,
    TransportKind, TunnelLoopbackFamily, command_digest, prove_evidence_excludes_secret,
    request_cancellation, reserve_json_output, run_stdio_probe, run_tunneled_websocket_probe,
    run_websocket_probe, schema_tree_digest, validate_token_environment_name, write_json_atomic,
};
use std::ffi::OsString;
use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

#[derive(Debug, Parser)]
#[command(name = "wp001-codex-probe")]
#[command(about = "Disposable native Rust probe for the official Codex app-server")]
#[command(version)]
struct Cli {
    #[command(subcommand)]
    command: ProbeCommand,
}

#[derive(Debug, Subcommand)]
enum ProbeCommand {
    /// Start an app-server command and perform the documented JSONL initialize handshake.
    Stdio(StdioArgs),
    /// Connect directly to an authenticated literal-loopback app-server WebSocket.
    Websocket(WebsocketArgs),
    /// Reach an in-environment app-server through a raw backend exec/attach connector.
    TunneledWebsocket(TunneledWebsocketArgs),
    /// Expose one bounded protocol-opaque loopback tunnel for an official Codex client.
    RawTunnel(RawTunnelArgs),
    /// Fingerprint a generated app-server JSON Schema tree deterministically.
    SchemaFingerprint(SchemaFingerprintArgs),
    #[cfg(windows)]
    #[command(name = "__windows-job-trampoline", hide = true)]
    WindowsJobTrampoline,
}

#[derive(Clone, Debug, Args)]
struct IdentityArgs {
    #[arg(long)]
    probe_id: String,
    #[arg(long)]
    cell: String,
    #[arg(long)]
    candidate_digest: String,
    #[arg(long)]
    collected_at: String,
    #[arg(long)]
    process_location: String,
    #[arg(long)]
    runtime_version: String,
    #[arg(long)]
    runtime_asset_digest: String,
    #[arg(long)]
    runtime_binary_digest: String,
    #[arg(long)]
    generated_schema_digest: String,
}

impl From<IdentityArgs> for ProbeIdentity {
    fn from(args: IdentityArgs) -> Self {
        Self {
            probe_id: args.probe_id,
            cell_id: args.cell,
            candidate_digest: args.candidate_digest,
            collected_at: args.collected_at,
            process_location: args.process_location,
            runtime_version: args.runtime_version,
            runtime_asset_digest: args.runtime_asset_digest,
            runtime_binary_digest: args.runtime_binary_digest,
            generated_schema_digest: args.generated_schema_digest,
        }
    }
}

#[derive(Debug, Args)]
struct StdioArgs {
    #[command(flatten)]
    identity: IdentityArgs,
    #[arg(long)]
    output: PathBuf,
    #[arg(long, default_value_t = 15, value_parser = clap::value_parser!(u64).range(1..=120))]
    timeout_seconds: u64,
    #[arg(required = true, trailing_var_arg = true, allow_hyphen_values = true)]
    command: Vec<OsString>,
}

#[derive(Debug, Args)]
struct WebsocketArgs {
    #[command(flatten)]
    identity: IdentityArgs,
    #[arg(long)]
    output: PathBuf,
    #[arg(long)]
    url: String,
    /// Name of the environment variable holding the bearer token. The value is never printed.
    #[arg(long)]
    token_env: String,
    #[arg(long, default_value_t = 15, value_parser = clap::value_parser!(u64).range(1..=120))]
    timeout_seconds: u64,
}

#[derive(Debug, Args)]
struct TunneledWebsocketArgs {
    #[command(flatten)]
    identity: IdentityArgs,
    #[arg(long)]
    output: PathBuf,
    /// Name of the environment variable holding the bearer token. The value is never printed.
    #[arg(long)]
    token_env: String,
    #[arg(long, default_value_t = 15, value_parser = clap::value_parser!(u64).range(1..=120))]
    timeout_seconds: u64,
    #[arg(long, value_enum, default_value_t = LoopbackFamilyArg::Ipv4)]
    loopback_family: LoopbackFamilyArg,
    #[arg(required = true, trailing_var_arg = true, allow_hyphen_values = true)]
    connector_command: Vec<OsString>,
}

#[derive(Clone, Copy, Debug, ValueEnum)]
enum LoopbackFamilyArg {
    Ipv4,
    Ipv6,
}

impl From<LoopbackFamilyArg> for TunnelLoopbackFamily {
    fn from(value: LoopbackFamilyArg) -> Self {
        match value {
            LoopbackFamilyArg::Ipv4 => Self::Ipv4,
            LoopbackFamilyArg::Ipv6 => Self::Ipv6,
        }
    }
}

#[derive(Debug, Args)]
struct RawTunnelArgs {
    #[arg(long)]
    output: PathBuf,
    #[arg(long, value_enum, default_value_t = LoopbackFamilyArg::Ipv4)]
    loopback_family: LoopbackFamilyArg,
    #[arg(long, default_value_t = 15, value_parser = clap::value_parser!(u64).range(1..=120))]
    startup_timeout_seconds: u64,
    #[arg(long, default_value_t = 1800, value_parser = clap::value_parser!(u64).range(1..=86400))]
    session_timeout_seconds: u64,
    #[arg(required = true, trailing_var_arg = true, allow_hyphen_values = true)]
    connector_command: Vec<OsString>,
}

#[derive(Debug, Args)]
struct SchemaFingerprintArgs {
    #[arg(long)]
    directory: PathBuf,
    #[arg(long)]
    output: Option<PathBuf>,
}

fn sha256_literal(value: &[u8]) -> String {
    format!("sha256:{}", hex::encode(Sha256::digest(value)))
}

fn failed_evidence(
    identity: ProbeIdentity,
    transport: TransportKind,
    command_digest: String,
    code: &str,
) -> ProbeEvidence {
    ProbeEvidence {
        schema: spacesuit_wp001_probe::PROBE_SCHEMA.to_owned(),
        probe_id: identity.probe_id,
        cell_id: identity.cell_id,
        candidate_digest: identity.candidate_digest,
        collected_at: identity.collected_at,
        status: ProbeStatus::Failed,
        transport,
        command_digest,
        executable: None,
        process_location: identity.process_location,
        runtime_version: identity.runtime_version,
        runtime_asset_digest: identity.runtime_asset_digest,
        runtime_binary_digest: identity.runtime_binary_digest,
        generated_schema_digest: identity.generated_schema_digest,
        handshake: None,
        stderr: None,
        raw_protocol_persisted: false,
        secret_value_persisted: true,
        failure_code: Some(code.to_owned()),
    }
}

fn publish<T: Serialize>(reservation: JsonOutputReservation, value: &T) -> Result<()> {
    reservation.publish(value)?;
    let mut stdout = std::io::stdout().lock();
    serde_json::to_writer(&mut stdout, value).context("serialize stdout JSON")?;
    writeln!(&mut stdout).context("terminate stdout JSON record")?;
    stdout.flush().context("flush stdout JSON record")?;
    Ok(())
}

fn publish_evidence(
    reservation: JsonOutputReservation,
    mut evidence: ProbeEvidence,
    bearer_token: Option<&str>,
) -> Result<()> {
    prove_evidence_excludes_secret(&mut evidence, bearer_token)?;
    publish(reservation, &evidence)
}

fn run_stdio(args: StdioArgs) -> Result<bool> {
    let identity: ProbeIdentity = args.identity.into();
    identity.validate()?;
    let reservation = reserve_json_output(&args.output)?;
    let digest = command_digest(&args.command);
    match run_stdio_probe(
        &args.command,
        &identity,
        Duration::from_secs(args.timeout_seconds),
    ) {
        Ok(evidence) => {
            let passed = evidence.status == ProbeStatus::Passed;
            publish_evidence(reservation, evidence, None)?;
            Ok(passed)
        }
        Err(_) => {
            let evidence = failed_evidence(
                identity,
                TransportKind::Stdio,
                digest,
                "WP001_STDIO_PROBE_FAILED",
            );
            publish_evidence(reservation, evidence, None)?;
            eprintln!("[wp001] stdio probe failed; see failureCode in the evidence record");
            Ok(false)
        }
    }
}

fn run_websocket(args: WebsocketArgs) -> Result<bool> {
    let identity: ProbeIdentity = args.identity.into();
    identity.validate()?;
    let reservation = reserve_json_output(&args.output)?;
    let token = read_token(&args.token_env)?;
    match run_websocket_probe(
        &args.url,
        &token,
        &identity,
        Duration::from_secs(args.timeout_seconds),
    ) {
        Ok(evidence) => {
            let passed = evidence.status == ProbeStatus::Passed;
            publish_evidence(reservation, evidence, Some(&token))?;
            Ok(passed)
        }
        Err(_) => {
            let evidence = failed_evidence(
                identity,
                TransportKind::Websocket,
                sha256_literal(b"authenticated-loopback-websocket-v2"),
                "WP001_WEBSOCKET_PROBE_FAILED",
            );
            publish_evidence(reservation, evidence, Some(&token))?;
            eprintln!("[wp001] WebSocket probe failed; see failureCode in the evidence record");
            Ok(false)
        }
    }
}

fn read_token(environment_name: &str) -> Result<String> {
    validate_token_environment_name(environment_name)?;
    std::env::var_os(environment_name)
        .ok_or_else(|| anyhow::anyhow!("token environment variable is not set"))?
        .into_string()
        .map_err(|_| anyhow::anyhow!("token environment value is not Unicode"))
}

fn run_tunneled_websocket(args: TunneledWebsocketArgs) -> Result<bool> {
    let identity: ProbeIdentity = args.identity.into();
    identity.validate()?;
    let reservation = reserve_json_output(&args.output)?;
    let token = read_token(&args.token_env)?;
    let digest = command_digest(&args.connector_command);
    match run_tunneled_websocket_probe(
        &args.connector_command,
        &token,
        &args.token_env,
        &identity,
        args.loopback_family.into(),
        Duration::from_secs(args.timeout_seconds),
    ) {
        Ok(evidence) => {
            let passed = evidence.status == ProbeStatus::Passed;
            publish_evidence(reservation, evidence, Some(&token))?;
            Ok(passed)
        }
        Err(_) => {
            let evidence = failed_evidence(
                identity,
                TransportKind::Websocket,
                digest,
                "WP001_RAW_TUNNEL_PROBE_FAILED",
            );
            publish_evidence(reservation, evidence, Some(&token))?;
            eprintln!("[wp001] raw-tunnel probe failed; see failureCode in the evidence record");
            Ok(false)
        }
    }
}

fn run_raw_tunnel(args: RawTunnelArgs) -> Result<bool> {
    let reservation = reserve_json_output(&args.output)?;
    let tunnel = OneShotRawTunnel::bind(
        &args.connector_command,
        args.loopback_family.into(),
        Duration::from_secs(args.startup_timeout_seconds),
        Duration::from_secs(args.session_timeout_seconds),
    )?;
    publish(reservation, tunnel.receipt())?;
    match tunnel.run() {
        Ok(_) => Ok(true),
        Err(_) => {
            eprintln!("[wp001] one-shot raw tunnel failed after endpoint publication");
            Ok(false)
        }
    }
}

fn run_schema_fingerprint(args: SchemaFingerprintArgs) -> Result<bool> {
    let digest = schema_tree_digest(&args.directory)?;
    if let Some(output) = args.output {
        write_json_atomic(&output, &digest)?;
    }
    serde_json::to_writer(std::io::stdout().lock(), &digest)
        .context("serialize schema digest JSON")?;
    println!();
    Ok(true)
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    #[cfg(windows)]
    if let ProbeCommand::WindowsJobTrampoline = &cli.command {
        return match spacesuit_wp001_probe::run_windows_job_trampoline() {
            Ok(true) => ExitCode::SUCCESS,
            Ok(false) | Err(_) => ExitCode::from(2),
        };
    }
    // Catchable console and termination signals request supervised cleanup. SIGKILL and
    // TerminateProcess are host actions that no in-process guard can intercept.
    if ctrlc::set_handler(request_cancellation).is_err() {
        eprintln!("[wp001] probe setup failed before evidence publication");
        return ExitCode::from(2);
    }
    let result = match cli.command {
        ProbeCommand::Stdio(args) => run_stdio(args),
        ProbeCommand::Websocket(args) => run_websocket(args),
        ProbeCommand::TunneledWebsocket(args) => run_tunneled_websocket(args),
        ProbeCommand::RawTunnel(args) => run_raw_tunnel(args),
        ProbeCommand::SchemaFingerprint(args) => run_schema_fingerprint(args),
        #[cfg(windows)]
        ProbeCommand::WindowsJobTrampoline => unreachable!("handled before signal setup"),
    };
    match result {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::from(2),
        Err(_) => {
            eprintln!("[wp001] probe setup failed before evidence publication");
            ExitCode::from(2)
        }
    }
}
