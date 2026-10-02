use spacesuit_collaboration_protocol::{Evaluate, read_frame, write_frame};
use std::io;

fn main() {
    if run().is_err() {
        std::process::exit(1);
    }
}
fn run() -> Result<(), Box<dyn std::error::Error>> {
    let mut input = io::stdin().lock();
    let mut output = io::stdout().lock();
    while let Some(request) = read_frame::<Evaluate>(&mut input)? {
        let proposal =
            spacesuit_collaboration::evaluate(request.clone()).unwrap_or_else(|failure| {
                spacesuit_collaboration_protocol::Proposal {
                    correlation: request.correlation,
                    state: request.state,
                    actions: Vec::new(),
                    deadline: None,
                    failure: Some(failure),
                }
            });
        write_frame(&mut output, &proposal)?;
    }
    Ok(())
}
