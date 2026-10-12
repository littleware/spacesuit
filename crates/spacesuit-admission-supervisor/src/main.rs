mod docker;
#[cfg(target_os = "linux")]
mod protected;

fn main() {
    if let Err(error) = run() {
        // Raw OS errors can contain environment paths or request data.
        eprintln!("Spacesuit admission supervisor failed ({:?})", error.kind());
        std::process::exit(70);
    }
}

fn run() -> std::io::Result<()> {
    let arguments = std::env::args().skip(1).collect::<Vec<_>>();
    match arguments.as_slice() {
        [] => docker::run(),
        [command] if command == "observe-network" => docker::observe_network(),
        #[cfg(target_os = "linux")]
        [command] if command == "serve" => protected::serve(),
        #[cfg(target_os = "linux")]
        [command] if command == "image-runtime" => protected::image_runtime(),
        #[cfg(target_os = "linux")]
        [command, digest] if command == "stage-package" => protected::stage_package(digest),
        #[cfg(target_os = "linux")]
        [command]
            if matches!(
                command.as_str(),
                "inspect-primary" | "open" | "close" | "start-runtime" | "stop-runtime"
            ) =>
        {
            protected::exchange(command)
        }
        _ => Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "unknown or unsupported supervisor command",
        )),
    }
}
