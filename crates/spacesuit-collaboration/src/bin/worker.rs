#[cfg(unix)]
use spacesuit_collaboration_protocol::communication::*;
use std::io;

fn main() {
    if run().is_err() {
        std::process::exit(1);
    }
}
#[cfg(unix)]
fn run() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args_os().skip(1).take(3).collect();
    let [option, root] = args.as_slice() else {
        return Err("invalid worker invocation".into());
    };
    if option != "--secrets-root" {
        return Err("invalid worker invocation".into());
    }
    let root = std::path::Path::new(root);
    let state_root = std::env::current_dir()?;
    let mut input = io::stdin().lock();
    let mut output = io::stdout().lock();
    while let Some(call) = read_frame::<WorkerCall>(&mut input)? {
        call.validate()?;
        let result = match spacesuit_radio::load_collaboration_credentials(
            root,
            &call.binding.credential_ref,
        ) {
            Ok(credentials) => match spacesuit_radio::SlackCollaborationProvider::new(
                credentials,
                call.binding.clone(),
            ) {
                Ok(mut provider) => {
                    provider.use_hub_reply_quota(&state_root);
                    spacesuit_collaboration::execute(&call, &mut provider)
                }
                Err(error) => call.response(WorkerOutcome::Agent(Outcome::Error(error)), None),
            },
            Err(_) => call.response(
                WorkerOutcome::Agent(Outcome::error(ErrorCode::Unauthorized)),
                None,
            ),
        };
        result.validate_for(&call)?;
        write_frame(&mut output, &result)?;
    }
    Ok(())
}
#[cfg(not(unix))]
fn run() -> Result<(), io::Error> {
    Err(io::Error::other("the collaboration worker requires Linux"))
}
