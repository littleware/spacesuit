use std::{path::PathBuf, process::Command};

fn main() {
    println!("cargo::rerun-if-env-changed=SPACESUIT_SOURCE_REVISION");
    println!("cargo::rerun-if-env-changed=SPACESUIT_BUILD_ID");
    for path in [
        PathBuf::from("build.rs"),
        PathBuf::from("src"),
        PathBuf::from("../spacesuit-cli/src"),
        PathBuf::from("../spacesuit-runtime/src"),
        PathBuf::from("../spacesuit-provider-docker/src"),
        PathBuf::from("../../Cargo.toml"),
        PathBuf::from("../../Cargo.lock"),
    ]
    .into_iter()
    .chain(git_watch_paths())
    {
        println!("cargo::rerun-if-changed={}", path.display());
    }

    let revision = std::env::var("SPACESUIT_SOURCE_REVISION")
        .ok()
        .filter(|value| valid_revision(value))
        .or_else(git_revision)
        .unwrap_or_else(|| "0000000000000000000000000000000000000000".to_owned());
    println!("cargo::rustc-env=SPACESUIT_SOURCE_REVISION={revision}");

    if std::env::var_os("SPACESUIT_BUILD_ID").is_none() {
        let version = std::env::var("CARGO_PKG_VERSION").expect("Cargo supplies package version");
        let target = std::env::var("TARGET").expect("Cargo supplies the build target");
        let dirty = if git_is_dirty() { "-dirty" } else { "" };
        println!(
            "cargo::rustc-env=SPACESUIT_BUILD_ID=dev-{version}-{}-{target}{dirty}",
            &revision[..12],
        );
    }
}

fn git_watch_paths() -> impl Iterator<Item = PathBuf> {
    [
        git_path("HEAD"),
        git_symbolic_ref().and_then(|name| git_path(&name)),
    ]
    .into_iter()
    .flatten()
}

fn git_path(name: &str) -> Option<PathBuf> {
    git_output(["rev-parse", "--git-path", name]).map(PathBuf::from)
}

fn git_symbolic_ref() -> Option<String> {
    git_output(["symbolic-ref", "-q", "HEAD"])
}

fn git_revision() -> Option<String> {
    let value = git_output(["rev-parse", "--verify", "HEAD"])?;
    valid_revision(&value).then_some(value)
}

fn git_is_dirty() -> bool {
    !git_success(["diff", "--quiet", "--ignore-submodules", "--"])
        || !git_success(["diff", "--cached", "--quiet", "--ignore-submodules", "--"])
        || git_output(["ls-files", "--others", "--exclude-standard"])
            .is_some_and(|value| !value.is_empty())
}

fn git_output<const N: usize>(arguments: [&str; N]) -> Option<String> {
    let output = Command::new("git").args(arguments).output().ok()?;
    if !output.status.success() {
        return None;
    }
    String::from_utf8(output.stdout)
        .ok()
        .map(|value| value.trim().to_owned())
}

fn git_success<const N: usize>(arguments: [&str; N]) -> bool {
    Command::new("git")
        .args(arguments)
        .status()
        .is_ok_and(|status| status.success())
}

fn valid_revision(value: &str) -> bool {
    matches!(value.len(), 40 | 64)
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}
