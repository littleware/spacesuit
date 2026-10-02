//! Optional, one-shot image preparation. No Controller or lifecycle dependency.
use crate::{DockerHostArchitecture, codex_update::MAXIMUM_PACKAGE_BYTES};
use serde::{Deserialize, Serialize};
use spacesuit_core::{
    configuration::Digest,
    host_control::HostControlError,
    process::{
        CancellationToken, NativeCommand, NativeProcessTermination, SupervisedTermination,
        SupervisionLimits,
    },
};
use std::{
    io::{Read, Write},
    time::Duration,
};

const MAX_JOB_BYTES: usize = MAXIMUM_PACKAGE_BYTES + 64 * 1024;
const LABEL: &str = "io.github.littleware.spacesuit.codex-image-input";
const PROVENANCE_LABEL: &str = "io.github.littleware.spacesuit.codex-image-provenance";

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CodexImageJob {
    pub parent: Digest,
    pub release: String,
    pub architecture: DockerHostArchitecture,
    pub package_digest: Digest,
    pub recipe_version: u8,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CodexImageResult {
    pub input: CodexImageJob,
    pub image: Digest,
}

impl CodexImageJob {
    pub fn validate(&self) -> Result<(), HostControlError> {
        if self.recipe_version != 1
            || self.release.len() > 64
            || self.release.split('.').count() != 3
            || self.release.split('.').any(|part| {
                part.is_empty()
                    || !part.bytes().all(|b| b.is_ascii_digit())
                    || part.parse::<u64>().is_err()
            })
        {
            return Err(invalid());
        }
        Ok(())
    }

    pub(crate) fn identity(&self) -> Result<Digest, HostControlError> {
        self.validate()?;
        Digest::of_json(&serde_json::to_value(self).map_err(|_| invalid())?).map_err(|_| invalid())
    }

    fn architecture_name(&self) -> &'static str {
        match self.architecture {
            DockerHostArchitecture::Amd64 => "amd64",
            DockerHostArchitecture::Arm64 => "arm64",
        }
    }
}

/// Read exactly two regular tar members without extracting paths or following links.
pub fn read_input(reader: impl Read) -> Result<(CodexImageJob, Vec<u8>), HostControlError> {
    let mut bytes = Vec::new();
    reader
        .take(MAX_JOB_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| invalid())?;
    if bytes.len() > MAX_JOB_BYTES {
        return Err(invalid());
    }
    let mut archive = tar::Archive::new(bytes.as_slice());
    let mut request = None;
    let mut package = None;
    for entry in archive.entries().map_err(|_| invalid())? {
        let entry = entry.map_err(|_| invalid())?;
        if !entry.header().entry_type().is_file() {
            return Err(invalid());
        }
        let name = entry.path_bytes().into_owned();
        let maximum = match name.as_slice() {
            b"request.json" if request.is_none() => 16 * 1024,
            b"package.tar.gz" if package.is_none() => MAXIMUM_PACKAGE_BYTES,
            _ => return Err(invalid()),
        };
        if entry.size() > maximum as u64 {
            return Err(invalid());
        }
        let mut value = Vec::new();
        entry
            .take(maximum as u64 + 1)
            .read_to_end(&mut value)
            .map_err(|_| invalid())?;
        if value.len() > maximum {
            return Err(invalid());
        }
        if name == b"request.json" {
            request = Some(value);
        } else {
            package = Some(value);
        }
    }
    let request: CodexImageJob =
        serde_json::from_slice(&request.ok_or_else(invalid)?).map_err(|_| invalid())?;
    request.validate()?;
    let package = package.ok_or_else(invalid)?;
    if package.is_empty() || Digest::of_bytes(&package) != request.package_digest {
        return Err(invalid());
    }
    Ok((request, package))
}

pub(crate) fn input_tar(
    request: &CodexImageJob,
    package: &[u8],
) -> Result<Vec<u8>, HostControlError> {
    request.validate()?;
    if package.is_empty()
        || package.len() > MAXIMUM_PACKAGE_BYTES
        || Digest::of_bytes(package) != request.package_digest
    {
        return Err(invalid());
    }
    let mut tar = tar::Builder::new(Vec::new());
    append(
        &mut tar,
        "request.json",
        &serde_json::to_vec(request).map_err(|_| invalid())?,
    )?;
    append(&mut tar, "package.tar.gz", package)?;
    tar.into_inner().map_err(|_| invalid())
}

fn append(
    tar: &mut tar::Builder<Vec<u8>>,
    name: &str,
    bytes: &[u8],
) -> Result<(), HostControlError> {
    let mut header = tar::Header::new_gnu();
    header.set_mode(0o444);
    header.set_size(bytes.len() as u64);
    header.set_cksum();
    tar.append_data(&mut header, name, bytes)
        .map_err(|_| invalid())
}

fn inspect(image: &str) -> Result<serde_json::Value, HostControlError> {
    let bytes = docker(&["image", "inspect", image], None)?;
    let mut values: Vec<serde_json::Value> =
        serde_json::from_slice(&bytes).map_err(|_| invalid())?;
    if values.len() != 1 {
        return Err(invalid());
    }
    Ok(values.remove(0))
}

/// The separate container receives only the engine socket and the closed tar.
/// It is a trusted engine client; it has no Controller or workspace mount.
pub(crate) fn run_container(
    builder: &crate::ContainerImage,
    request: CodexImageJob,
    package: Vec<u8>,
) -> Result<CodexImageResult, HostControlError> {
    let identity = request.identity()?;
    let name = format!("spacesuit-codex-image-job-{}", &identity.as_str()[7..31]);
    let label = format!("{LABEL}={identity}");
    let result = docker(
        &[
            "run",
            "--rm",
            "--interactive",
            "--pull=never",
            "--network=none",
            "--read-only",
            "--cap-drop=ALL",
            "--security-opt=no-new-privileges",
            "--name",
            &name,
            "--label",
            &label,
            "--mount",
            "type=bind,source=/var/run/docker.sock,target=/var/run/docker.sock",
            builder.as_str(),
        ],
        Some(input_tar(&request, &package)?),
    );
    cleanup_job(&request)?;
    let result: CodexImageResult = serde_json::from_slice(&result?).map_err(|_| invalid())?;
    if result.input != request {
        return Err(invalid());
    }
    let parent = inspect(request.parent.as_str())?;
    verified_result(request, &parent, inspect(result.image.as_str())?, &identity)
}

pub(crate) fn cleanup_job(request: &CodexImageJob) -> Result<(), HostControlError> {
    let identity = request.identity()?;
    let name = format!("spacesuit-codex-image-job-{}", &identity.as_str()[7..31]);
    let bytes = docker(
        &[
            "container",
            "ls",
            "--all",
            "--quiet",
            "--no-trunc",
            "--filter",
            &format!("name=^/{name}$"),
        ],
        None,
    )?;
    if bytes.is_empty() {
        return Ok(());
    }
    let id = std::str::from_utf8(&bytes).map_err(|_| invalid())?.trim();
    if id.len() != 64 || !id.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(invalid());
    }
    let bytes = docker(&["container", "inspect", id], None)?;
    let inspected: Vec<serde_json::Value> =
        serde_json::from_slice(&bytes).map_err(|_| invalid())?;
    if inspected.len() != 1
        || inspected[0]["Name"] != format!("/{name}")
        || inspected[0]["Config"]["Labels"][LABEL] != identity.as_str()
    {
        return Err(invalid());
    }
    docker(&["container", "rm", "--force", id], None)?;
    Ok(())
}

/// Recover the deterministic output after a lost response without losing its
/// ownership record. An unavailable engine leaves the durable job pending.
pub(crate) fn recover_job(
    request: &CodexImageJob,
) -> Result<Option<CodexImageResult>, HostControlError> {
    cleanup_job(request)?;
    let identity = request.identity()?;
    let tag = format!("spacesuit-codex-image:{}", &identity.as_str()[7..]);
    let ids = docker(
        &[
            "image",
            "ls",
            "--quiet",
            "--no-trunc",
            "--filter",
            &format!("reference={tag}"),
        ],
        None,
    )?;
    if ids.is_empty() {
        return Ok(None);
    }
    let parent = inspect(request.parent.as_str())?;
    verified_result(request.clone(), &parent, inspect(&tag)?, &identity).map(Some)
}

/// A fixed multistage recipe preserves the original image configuration, including
/// USER, ENV, CMD, entrypoint and healthcheck. Only the package layer is copied.
pub fn build(
    request: CodexImageJob,
    package: Vec<u8>,
) -> Result<CodexImageResult, HostControlError> {
    request.validate()?;
    if package.is_empty()
        || package.len() > MAXIMUM_PACKAGE_BYTES
        || Digest::of_bytes(&package) != request.package_digest
    {
        return Err(invalid());
    }
    let parent = inspect(request.parent.as_str())?;
    if parent["Id"] != request.parent.as_str()
        || parent["Os"] != "linux"
        || parent["Architecture"] != request.architecture_name()
        || parent["Config"]["OnBuild"]
            .as_array()
            .is_some_and(|v| !v.is_empty())
        || parent["Config"]["Volumes"]
            .as_object()
            .is_some_and(|v| !v.is_empty())
        || parent["Config"]["Labels"]["io.github.littleware.spacesuit.contract"] != "1"
    {
        return Err(invalid());
    }
    let identity = request.identity()?;
    let tag = format!("spacesuit-codex-image:{}", &identity.as_str()[7..]);
    if let Ok(existing) = inspect(&tag) {
        return verified_result(request, &parent, existing, &identity);
    }
    // Dockerfile FROM resolves names rather than local config IDs. Bind an
    // updater-owned alias to the exact inspected ID and verify layer ancestry
    // after building. Never move the owner's original reference.
    let parent_tag = format!("spacesuit-codex-parent:{}", &request.parent.as_str()[7..]);
    match inspect(&parent_tag) {
        Ok(existing) if existing["Id"] != request.parent.as_str() => return Err(invalid()),
        Ok(_) => {}
        Err(_) => {
            docker(
                &["image", "tag", request.parent.as_str(), &parent_tag],
                None,
            )?;
        }
    }
    let digest = &request.package_digest.as_str()[7..];
    let name = format!("codex-package-runtime-{}", &digest[..24]);
    let triple = match request.architecture {
        DockerHostArchitecture::Amd64 => "x86_64-unknown-linux-musl",
        DockerHostArchitecture::Arm64 => "aarch64-unknown-linux-musl",
    };
    let script = [
        crate::provider::CODEX_PACKAGE_INSPECTION_SCRIPT,
        crate::provider::CODEX_UPDATE_SCRIPT,
    ]
    .concat();
    let prepare = format!(
        r#"set -eu
test ! -L /opt/spacesuit/image-contract.json
jq -e --arg architecture '{arch}' '.kind == "spacesuit-image-contract" and .contractVersion == 1 and .environmentPlatform == "linux" and .architecture == $architecture and (.features | index("app-server")) != null and (.features | index("ssh")) != null and (.features | index("network-control")) != null and (.features | index("radio-session")) != null' /opt/spacesuit/image-contract.json >/dev/null
previous_release=$(jq -er .release /opt/spacesuit/codex-package/.spacesuit-runtime.json)
previous_digest=$(jq -er .packageDigest /opt/spacesuit/codex-package/.spacesuit-runtime.json)
test "$(printf '%s\n' "$previous_release" '{release}' | sort -V | tail -n 1)" = '{release}'
/bin/sh /tmp/spacesuit-image-job/update.sh '{release}' '{triple}' '{arch}' '{digest}' '{name}' image-job true "$previous_release" "$previous_digest" < /tmp/spacesuit-image-job/package.tar.gz
mkdir -p /layer/opt/spacesuit
mkdir /layer/opt/spacesuit/{name}
cp -a /opt/spacesuit/codex-package/. /layer/opt/spacesuit/{name}/
ln -s '{name}' /layer/opt/spacesuit/codex-package
jq --arg release '{release}' '.release = $release' /opt/spacesuit/image-contract.json > /layer/opt/spacesuit/image-contract.json
chmod 0444 /layer/opt/spacesuit/image-contract.json
"#,
        arch = request.architecture_name(),
        release = request.release
    );
    let verify = format!(
        "{}\ninspect_active_codex '{}' '{}' '{}' '{}'",
        crate::provider::CODEX_PACKAGE_INSPECTION_SCRIPT,
        request.release,
        request.architecture_name(),
        request.package_digest.as_str(),
        triple
    );
    let mut dockerfile = format!(
        "FROM {} AS preparation\nUSER 0:0\nCOPY update.sh prepare.sh package.tar.gz /tmp/spacesuit-image-job/\nRUN {}\nFROM {}\nCOPY --from=preparation /layer/ /\nRUN {}\nLABEL {}=\"{}\"\n",
        &parent_tag,
        serde_json::to_string(&["/bin/sh", "/tmp/spacesuit-image-job/prepare.sh"])
            .map_err(|_| invalid())?,
        &parent_tag,
        serde_json::to_string(&["/bin/sh", "-c", &verify]).map_err(|_| invalid())?,
        LABEL,
        identity.as_str()
    );
    dockerfile.push_str(&format!(
        "LABEL {PROVENANCE_LABEL}={}\n",
        serde_json::to_string(&serde_json::to_string(&request).map_err(|_| invalid())?)
            .map_err(|_| invalid())?
    ));
    let mut context = tar::Builder::new(Vec::new());
    append(&mut context, "Dockerfile", dockerfile.as_bytes())?;
    append(&mut context, "update.sh", script.as_bytes())?;
    append(&mut context, "prepare.sh", prepare.as_bytes())?;
    append(&mut context, "package.tar.gz", &package)?;
    docker(
        &[
            "build",
            "--pull=false",
            "--network=none",
            "--tag",
            &tag,
            "-",
        ],
        Some(context.into_inner().map_err(|_| invalid())?),
    )?;
    verified_result(request, &parent, inspect(&tag)?, &identity)
}

fn verified_result(
    request: CodexImageJob,
    parent: &serde_json::Value,
    result: serde_json::Value,
    identity: &Digest,
) -> Result<CodexImageResult, HostControlError> {
    let image: Digest = serde_json::from_value(result["Id"].clone()).map_err(|_| invalid())?;
    if result["Config"]["Labels"][LABEL] != identity.as_str()
        || result["Config"]["Labels"][PROVENANCE_LABEL]
            != serde_json::to_string(&request).map_err(|_| invalid())?
        || result["Os"] != parent["Os"]
        || result["Architecture"] != parent["Architecture"]
    {
        return Err(invalid());
    }
    let parent_layers = parent["RootFS"]["Layers"].as_array().ok_or_else(invalid)?;
    if !result["RootFS"]["Layers"]
        .as_array()
        .ok_or_else(invalid)?
        .starts_with(parent_layers)
    {
        return Err(invalid());
    }
    let mut expected = parent["Config"].clone();
    let mut actual = result["Config"].clone();
    expected
        .as_object_mut()
        .ok_or_else(invalid)?
        .remove("Labels");
    actual.as_object_mut().ok_or_else(invalid)?.remove("Labels");
    if expected != actual {
        return Err(invalid());
    }
    // Inherited labels are preserved; the two owned labels bind the inputs.
    if parent["Config"]["Labels"]
        .as_object()
        .ok_or_else(invalid)?
        .iter()
        .any(|(key, value)| {
            key != LABEL && key != PROVENANCE_LABEL && result["Config"]["Labels"][key] != *value
        })
    {
        return Err(invalid());
    }
    Ok(CodexImageResult {
        input: request,
        image,
    })
}

/// The owner reserves this exact immutable artifact against new registration
/// before dispatch. Docker's normal in-use checks still protect all containers.
pub(crate) fn remove_unused(result: &CodexImageResult) -> Result<(), HostControlError> {
    let ids = docker(&["image", "ls", "--all", "--quiet", "--no-trunc"], None)?;
    let ids = std::str::from_utf8(&ids).map_err(|_| invalid())?;
    let present = |image: &str| ids.lines().any(|id| id == image);
    let parent_tag = format!(
        "spacesuit-codex-parent:{}",
        &result.input.parent.as_str()[7..]
    );
    let parent_alias = if present(result.input.parent.as_str()) {
        let parent = inspect(result.input.parent.as_str())?;
        let tags = parent["RepoTags"].as_array().ok_or_else(invalid)?;
        let contains = tags.iter().any(|tag| tag == &parent_tag);
        // Removing the only tag would also remove an input image we do not own.
        if contains && tags.len() == 1 {
            return Err(invalid());
        }
        contains
    } else {
        false
    };
    if present(result.image.as_str()) {
        let image = inspect(result.image.as_str())?;
        if image["Id"] != result.image.as_str()
            || image["Config"]["Labels"][LABEL] != result.input.identity()?.as_str()
            || image["Config"]["Labels"][PROVENANCE_LABEL]
                != serde_json::to_string(&result.input).map_err(|_| invalid())?
        {
            return Err(invalid());
        }
        docker(&["image", "rm", "--no-prune", result.image.as_str()], None)?;
    }
    if parent_alias {
        docker(&["image", "rm", "--no-prune", &parent_tag], None)?;
    }
    Ok(())
}

pub(crate) fn docker(
    arguments: &[&str],
    input: Option<Vec<u8>>,
) -> Result<Vec<u8>, HostControlError> {
    let mut command = NativeCommand::new("docker")?.args(arguments.iter().copied());
    for name in [
        "PATH",
        "PATHEXT",
        "SystemRoot",
        "USERPROFILE",
        "HOME",
        "DOCKER_CONFIG",
    ] {
        if let Some(value) = std::env::var_os(name) {
            command = command.env(name, value);
        }
    }
    let output = command.run_supervised(
        input,
        SupervisionLimits::new(1024 * 1024, 1024 * 1024, Duration::from_secs(30 * 60))?,
        CancellationToken::default(),
    )?;
    if output.termination != SupervisedTermination::Natural
        || output.process != (NativeProcessTermination::Exit { exit_code: 0 })
    {
        return Err(HostControlError::backend_rejected(
            "Codex image preparation failed; verify the parent, engine and available build storage",
        ));
    }
    Ok(output.stdout)
}

fn invalid() -> HostControlError {
    HostControlError::invalid("Codex image input or result is invalid or unsupported")
}

/// Machine-readable success is the only stdout output; diagnostics are bounded.
pub fn run(reader: impl Read, mut output: impl Write) -> Result<(), HostControlError> {
    let (request, package) = read_input(reader)?;
    let result = build(request, package)?;
    serde_json::to_writer(&mut output, &result).map_err(|_| invalid())?;
    output.write_all(b"\n").map_err(|_| invalid())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn request() -> CodexImageJob {
        CodexImageJob {
            parent: Digest::of_text("parent"),
            release: "1.2.3".to_owned(),
            architecture: DockerHostArchitecture::Amd64,
            package_digest: Digest::of_bytes(b"package"),
            recipe_version: 1,
        }
    }
    #[test]
    fn closed_job_checks_digest_and_rejects_duplicate_or_unexpected_members() {
        let bytes = input_tar(&request(), b"package").unwrap();
        assert_eq!(read_input(bytes.as_slice()).unwrap().0, request());
        assert!(input_tar(&request(), b"tampered").is_err());
        for name in ["request.json", "../package.tar.gz", "Dockerfile"] {
            let mut tar = tar::Builder::new(Vec::new());
            append(
                &mut tar,
                "request.json",
                &serde_json::to_vec(&request()).unwrap(),
            )
            .unwrap();
            // Raw header permits testing an untrusted traversal member.
            let mut header = tar::Header::new_gnu();
            header.as_mut_bytes()[..name.len()].copy_from_slice(name.as_bytes());
            header.set_mode(0o444);
            header.set_size(7);
            header.set_cksum();
            tar.append(&header, b"package".as_slice()).unwrap();
            assert!(read_input(tar.into_inner().unwrap().as_slice()).is_err());
        }
    }
}
