use std::process::ExitCode;

use spacesuit_wp001_loopback_helper::{
    USAGE, args_without_program, connect_and_relay, parse_endpoint_args,
};

fn main() -> ExitCode {
    let endpoint = match parse_endpoint_args(args_without_program()) {
        Ok(endpoint) => endpoint,
        Err(error) => {
            eprintln!("loopback-helper: {error}");
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
    };

    match connect_and_relay(endpoint) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("loopback-helper: connector failed: {error}");
            ExitCode::FAILURE
        }
    }
}
