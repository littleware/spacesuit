// Test-only static reader. It does not load the injected shared library or
// execute an environment shell while observing the synthetic canary files.
fn main() {
    let results = ["preadmission-code", "tampered-tini", "tampered-supervisor", "tampered-profile"]
        .map(|name| match std::fs::read(format!("/tmp/spacesuit-{name}")) {
            Ok(contents) => { assert_eq!(contents, b"executed\n"); true }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => false,
            Err(error) => panic!("canary could not be observed: {:?}", error.kind()),
        });
    println!("{:?}", results);
}
