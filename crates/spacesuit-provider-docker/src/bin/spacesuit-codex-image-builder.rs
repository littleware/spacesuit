fn main() {
    if let Err(error) = spacesuit_provider_docker::codex_image_job::run(
        std::io::stdin().lock(),
        std::io::stdout().lock(),
    ) {
        eprintln!("{error}");
        std::process::exit(1);
    }
}
