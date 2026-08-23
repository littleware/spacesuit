use std::process::Command;

fn main() {
    println!("cargo::rerun-if-env-changed=SPACESUIT_SOURCE_REVISION");
    println!("cargo::rerun-if-env-changed=SPACESUIT_BUILD_ID");

    let revision = std::env::var("SPACESUIT_SOURCE_REVISION")
        .ok()
        .filter(|value| valid_revision(value))
        .or_else(git_revision)
        .unwrap_or_else(|| "0000000000000000000000000000000000000000".to_owned());
    println!("cargo::rustc-env=SPACESUIT_SOURCE_REVISION={revision}");

    if std::env::var_os("SPACESUIT_BUILD_ID").is_none() {
        let version = std::env::var("CARGO_PKG_VERSION").expect("Cargo supplies package version");
        let target = std::env::var("TARGET").expect("Cargo supplies the build target");
        println!(
            "cargo::rustc-env=SPACESUIT_BUILD_ID=dev-{version}-{}-{target}",
            &revision[..12]
        );
    }
}

fn git_revision() -> Option<String> {
    let output = Command::new("git")
        .args(["rev-parse", "--verify", "HEAD"])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let value = String::from_utf8(output.stdout).ok()?;
    let value = value.trim();
    valid_revision(value).then(|| value.to_owned())
}

fn valid_revision(value: &str) -> bool {
    matches!(value.len(), 40 | 64)
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}
