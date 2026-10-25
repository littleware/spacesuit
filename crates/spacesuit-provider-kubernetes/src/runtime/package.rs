//! Mutable package work is allowed only after fresh physical admission. The
//! inspection and atomic publication commands are shared with Docker.
use super::*;
use crate::transport::{IMAGE_METADATA_LIMIT, PACKAGE_METADATA_LIMIT, ReadObservation};
use spacesuit_admission_supervisor::ImageRuntimeFiles;
use spacesuit_core::{
    backend::RuntimeTransportAccess,
    codex::{
        CodexRuntimeIdentity, MAXIMUM_PACKAGE_BYTES, PreparedPackage, image::CodexRuntimeContract,
        package,
    },
    operations::TargetArchitecture,
};
use zeroize::{Zeroize, Zeroizing};

fn invalid_package() -> KubernetesError {
    failure(
        KubernetesReason::StateIncompatible,
        "active or prepared Codex package does not match",
    )
}

fn invalid_image() -> KubernetesError {
    failure(
        KubernetesReason::AdmissionFailed,
        "current boot protection or primary observation is incomplete",
    )
}

fn metadata_parts(bytes: &[u8]) -> Option<(&[u8], &[u8])> {
    let boundary = bytes.iter().position(|byte| *byte == 0)?;
    Some((&bytes[..boundary], &bytes[boundary + 1..]))
}

fn parse_metadata(
    resources: &KubernetesResourceSet,
    architecture: TargetArchitecture,
    exit_code: Option<i32>,
    stdout: &[u8],
    stderr: &[u8],
) -> Result<CodexRuntimeContract, KubernetesError> {
    // JSON has no raw NUL; only the first separator belongs to this wrapper.
    // The facts parser still owns every subsequent NUL and metadata check.
    let (image, facts) = metadata_parts(stdout).ok_or_else(invalid_image)?;
    let (image_error, facts_error) = metadata_parts(stderr).ok_or_else(invalid_image)?;
    if image.len() > IMAGE_METADATA_LIMIT || !image_error.is_empty() {
        return Err(invalid_image());
    }
    let files: ImageRuntimeFiles = serde_json::from_slice(image).map_err(|_| invalid_image())?;
    let image = boot::parse_image_runtime(resources, architecture, files)?;
    if exit_code != Some(0) || facts.len() > PACKAGE_METADATA_LIMIT || !facts_error.is_empty() {
        return Err(invalid_package());
    }
    package::parse_runtime_facts_with_owner(
        facts,
        image.architecture,
        if resources.mode() == PrivilegeMode::Strong {
            1000
        } else {
            0
        },
    )
    .ok_or_else(invalid_package)
}

impl KubernetesRuntimeProvider {
    pub(super) fn package_command(
        &self,
        selected: &PodSelection,
        mut argv: Vec<String>,
        root: bool,
        input: Zeroizing<Vec<u8>>,
        timeout: Duration,
    ) -> Result<spacesuit_core::backend::CapturedExecResult, KubernetesError> {
        if root {
            argv.splice(0..0, ["/usr/bin/sudo".into(), "-n".into(), "--".into()]);
        }
        self.captured(selected, &argv, input, PACKAGE_METADATA_LIMIT, timeout)
    }

    pub(super) fn active_runtime(
        &self,
        resources: &KubernetesResourceSet,
        selected: &PodSelection,
    ) -> Result<CodexRuntimeIdentity, KubernetesError> {
        self.check_target(resources)?;
        let observation = ReadObservation::new(&self.client, &self.deployment)?;
        let runtime = self.active_runtime_in(resources, selected, &observation)?;
        observation.finish()?;
        Ok(runtime)
    }

    pub(super) fn active_runtime_in(
        &self,
        resources: &KubernetesResourceSet,
        selected: &PodSelection,
        observation: &ReadObservation<'_>,
    ) -> Result<CodexRuntimeIdentity, KubernetesError> {
        let metadata = observation.runtime_metadata(selected, resources.mode())?;
        let stdout = Zeroizing::new(metadata.stdout);
        let stderr = Zeroizing::new(metadata.stderr);
        let runtime = parse_metadata(
            resources,
            self.deployment.architecture(),
            metadata.exit_code,
            &stdout,
            &stderr,
        )?;
        drop((stdout, stderr));
        let mut user = observation.runtime_user_check_after_selection(selected)?;
        let valid = user.exit_code == Some(0)
            && user.stderr.is_empty()
            && package::valid_runtime_user_check(&user.stdout, &runtime.release);
        user.stdout.zeroize();
        user.stderr.zeroize();
        if !valid {
            return Err(invalid_package());
        }
        Ok(CodexRuntimeIdentity {
            primary_container_id: resources.primary_ownership().resource_id.clone(),
            installed_path: package::CODEX_INSTALL_PATH.into(),
            release: runtime.release,
            architecture: runtime.architecture,
            runtime_digest: runtime.package_digest,
        })
    }

    pub fn codex_runtime_is_quiescent(
        &self,
        resources: &KubernetesResourceSet,
    ) -> Result<bool, KubernetesError> {
        let (selected, _, _) = self.current_primary(resources, RuntimeTransportAccess::New)?;
        let mut outcome = self.package_command(
            &selected,
            ["/bin/sh", "-c", package::CODEX_QUIESCENCE_SCRIPT]
                .map(str::to_owned)
                .into(),
            resources.mode() != PrivilegeMode::Strong,
            Zeroizing::default(),
            Duration::from_secs(5),
        )?;
        outcome.stdout.zeroize();
        outcome.stderr.zeroize();
        match outcome.exit_code {
            Some(0) => Ok(true),
            Some(75) => Ok(false),
            _ => Err(invalid_package()),
        }
    }

    pub fn prepare_codex_package(
        &self,
        resources: &KubernetesResourceSet,
        package: &PreparedPackage,
        archive: Vec<u8>,
    ) -> Result<(), KubernetesError> {
        let archive = Zeroizing::new(archive);
        if archive.is_empty()
            || archive.len() > MAXIMUM_PACKAGE_BYTES
            || Digest::of_bytes(&archive) != package.release.package_digest
        {
            return Err(invalid_package());
        }
        self.execute_codex_package(resources, package, archive, false)
    }

    pub fn publish_codex_package(
        &self,
        resources: &KubernetesResourceSet,
        package: &PreparedPackage,
    ) -> Result<CodexRuntimeIdentity, KubernetesError> {
        self.execute_codex_package(resources, package, Zeroizing::default(), true)?;
        Ok(package.requested())
    }

    fn execute_codex_package(
        &self,
        resources: &KubernetesResourceSet,
        candidate: &PreparedPackage,
        archive: Zeroizing<Vec<u8>>,
        publish: bool,
    ) -> Result<(), KubernetesError> {
        if !candidate.release.valid()
            || candidate.current.primary_container_id != resources.primary_ownership().resource_id
            || candidate.current.architecture != candidate.release.architecture
        {
            return Err(invalid_package());
        }
        let (selected, _, _) = self.current_primary(resources, RuntimeTransportAccess::New)?;
        let current = self.active_runtime(resources, &selected)?;
        if current == candidate.requested() {
            return Ok(());
        }
        if current != candidate.current
            || (publish && !self.codex_runtime_is_quiescent(resources)?)
        {
            return Err(invalid_package());
        }
        if resources.mode() == PrivilegeMode::Strong {
            if publish {
                return Err(failure(
                    KubernetesReason::StateIncompatible,
                    "strong Codex activation requires the next closed start",
                ));
            }
            let outcome = self.package_command(
                &selected,
                vec![
                    spacesuit_admission_supervisor::EXECUTABLE.into(),
                    "stage-package".into(),
                    candidate.release.package_digest.to_string(),
                ],
                false,
                archive,
                Duration::from_secs(120),
            )?;
            if outcome.exit_code != Some(0)
                || !outcome.stdout.is_empty()
                || !outcome.stderr.is_empty()
            {
                return Err(after_mutation(invalid_package()));
            }
            return Ok(());
        }
        let mut nonce = [0u8; 16];
        getrandom::getrandom(&mut nonce).map_err(|_| invalid_package())?;
        let suffix = &Digest::of_bytes(&nonce).to_string()[7..39];
        let digest = &candidate.release.package_digest.as_str()[7..];
        let name = format!("{}{:.24}", package::CODEX_RUNTIME_PACKAGE_PREFIX, digest);
        let (target, architecture) = match candidate.release.architecture {
            spacesuit_core::operations::TargetArchitecture::Amd64 => {
                ("x86_64-unknown-linux-musl", "amd64")
            }
            spacesuit_core::operations::TargetArchitecture::Arm64 => {
                ("aarch64-unknown-linux-musl", "arm64")
            }
        };
        let script = [
            package::CODEX_PACKAGE_INSPECTION_SCRIPT,
            package::CODEX_UPDATE_SCRIPT,
        ]
        .concat();
        let argv = [
            "/bin/sh",
            "-c",
            &script,
            "spacesuit-codex-updater",
            &candidate.release.release,
            target,
            architecture,
            digest,
            &name,
            suffix,
            package::CODEX_QUIESCENCE_SCRIPT,
            &candidate.current.release,
            candidate.current.runtime_digest.as_str(),
            if publish { "publish" } else { "stage" },
        ]
        .map(str::to_owned)
        .into();
        let mut outcome =
            self.package_command(&selected, argv, true, archive, Duration::from_secs(120))?;
        outcome.stdout.zeroize();
        outcome.stderr.zeroize();
        let expected = if publish {
            candidate.requested()
        } else {
            candidate.current.clone()
        };
        if outcome.exit_code != Some(0)
            || self
                .active_runtime(resources, &selected)
                .map_err(after_mutation)?
                != expected
        {
            return Err(after_mutation(invalid_package()));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn metadata_fixture(
        architecture: TargetArchitecture,
        target_padding: usize,
    ) -> (Vec<u8>, Vec<u8>) {
        let image = json!({
            "kind":"spacesuit-image-contract", "contractVersion":1,
            "release":"0.153.2", "environmentPlatform":"linux", "architecture":architecture,
            "features":["app-server", "network-control", "radio-session", "ssh"]
        })
        .to_string();
        let runtime = |release| {
            json!({
            "kind":"spacesuit-codex-runtime", "contractVersion":1,
            "release":release, "architecture":architecture, "packageDigest":format!("sha256:{}", "a".repeat(64))
        }).to_string()
        };
        let manifest = |release| {
            json!({
            "layoutVersion":1, "version":release, "target":match architecture {
                TargetArchitecture::Arm64 => "aarch64-unknown-linux-musl",
                TargetArchitecture::Amd64 => "x86_64-unknown-linux-musl",
            },
            "variant":"codex", "entrypoint":"bin/codex", "resourcesDir":"codex-resources", "pathDir":"codex-path"
        }).to_string()
        };
        let snapshot = serde_json::to_vec(&ImageRuntimeFiles {
            image: image.clone(),
            runtime: runtime("0.153.2"),
            manifest: manifest("0.153.2"),
        })
        .unwrap();
        let fields = [
            image,
            runtime("0.154.0"),
            format!(
                "codex-package-runtime-{}{}\n",
                "a".repeat(24),
                " ".repeat(target_padding)
            ),
            manifest("0.154.0"),
            format!("{}{}0:555\n", "0:555\n".repeat(9), "0:444\n".repeat(3)),
        ];
        (snapshot, fields.join("\0").into_bytes())
    }

    fn framed(image: &[u8], facts: &[u8]) -> Vec<u8> {
        [image, b"\0", facts].concat()
    }

    // TC-CON-BACKEND-KUBERNETES-001: immutable image metadata and an
    // updated Codex package must both match the frozen backend architecture.
    #[test]
    fn native_image_and_updated_package_must_match_the_deployment() {
        let resources = boot::admission_tests::admitted_resources();
        for (architecture, other) in [
            (TargetArchitecture::Arm64, TargetArchitecture::Amd64),
            (TargetArchitecture::Amd64, TargetArchitecture::Arm64),
        ] {
            let (image, facts) = metadata_fixture(architecture, 0);
            let parsed = parse_metadata(
                &resources,
                architecture,
                Some(0),
                &framed(&image, &facts),
                b"\0",
            )
            .unwrap();
            assert_eq!(parsed.architecture, architecture);
            assert!(
                parse_metadata(&resources, other, Some(0), &framed(&image, &facts), b"\0").is_err()
            );
            let (other_image, other_facts) = metadata_fixture(other, 0);
            assert!(
                parse_metadata(
                    &resources,
                    architecture,
                    Some(0),
                    &framed(&image, &other_facts),
                    b"\0"
                )
                .is_err()
            );
            assert!(
                parse_metadata(
                    &resources,
                    architecture,
                    Some(0),
                    &framed(&other_image, &facts),
                    b"\0"
                )
                .is_err()
            );
        }
    }

    // TC-ACC-BACKEND-KUBERNETES-002 / K25: each existing metadata allowance is retained.
    #[test]
    fn metadata_retains_independent_image_and_package_bounds() {
        let resources = boot::admission_tests::admitted_resources();
        let (image, facts) = metadata_fixture(TargetArchitecture::Amd64, 0);
        let base_facts_length = facts.len();
        for limit in [
            IMAGE_METADATA_LIMIT - 1,
            IMAGE_METADATA_LIMIT,
            IMAGE_METADATA_LIMIT + 1,
        ] {
            let mut padded = image.clone();
            padded.resize(limit, b' ');
            let parsed = parse_metadata(
                &resources,
                TargetArchitecture::Amd64,
                Some(0),
                &framed(&padded, &facts),
                b"\0",
            );
            if limit <= IMAGE_METADATA_LIMIT {
                assert_eq!(parsed.unwrap().release, "0.154.0");
            } else {
                assert_eq!(
                    parsed.unwrap_err().reason,
                    KubernetesReason::AdmissionFailed
                );
            }
        }
        for limit in [
            PACKAGE_METADATA_LIMIT - 1,
            PACKAGE_METADATA_LIMIT,
            PACKAGE_METADATA_LIMIT + 1,
        ] {
            let (mut image, facts) =
                metadata_fixture(TargetArchitecture::Amd64, limit - base_facts_length);
            image.resize(IMAGE_METADATA_LIMIT, b' ');
            assert_eq!(facts.len(), limit);
            let parsed = parse_metadata(
                &resources,
                TargetArchitecture::Amd64,
                Some(0),
                &framed(&image, &facts),
                b"\0",
            );
            if limit <= PACKAGE_METADATA_LIMIT {
                assert_eq!(parsed.unwrap().release, "0.154.0");
            } else {
                assert_eq!(
                    parsed.unwrap_err().reason,
                    KubernetesReason::StateIncompatible
                );
            }
        }
    }

    // TC-SEC-BACKEND-KUBERNETES-001: malformed metadata fails before runtime acceptance.
    #[test]
    fn metadata_rejects_failed_commands_and_broken_frames() {
        let resources = boot::admission_tests::admitted_resources();
        let (image, facts) = metadata_fixture(TargetArchitecture::Amd64, 0);
        let output = framed(&image, &facts);
        let rejected = |exit, stdout: &[u8], stderr: &[u8]| {
            parse_metadata(&resources, TargetArchitecture::Amd64, exit, stdout, stderr)
                .unwrap_err()
                .reason
        };
        for (stdout, stderr) in [
            (image.clone(), b"\0".to_vec()),
            (framed(b"{}", &facts), b"\0".to_vec()),
            (output.clone(), Vec::new()),
            (output.clone(), b"image error\0".to_vec()),
        ] {
            assert_eq!(
                rejected(Some(0), &stdout, &stderr),
                KubernetesReason::AdmissionFailed
            );
        }
        for (stdout, stderr, exit) in [
            (output.clone(), b"\0facts error".to_vec(), Some(0)),
            (output.clone(), b"\0".to_vec(), Some(1)),
            (output.clone(), b"\0".to_vec(), None),
            (
                framed(&image, &[facts.as_slice(), b"\0"].concat()),
                b"\0".to_vec(),
                Some(0),
            ),
        ] {
            assert_eq!(
                rejected(exit, &stdout, &stderr),
                KubernetesReason::StateIncompatible
            );
        }
        let mut snapshot: ImageRuntimeFiles = serde_json::from_slice(&image).unwrap();
        snapshot.runtime = snapshot.runtime.replace("0.153.2", "9.9.9");
        let image = serde_json::to_vec(&snapshot).unwrap();
        assert_eq!(
            parse_metadata(
                &resources,
                TargetArchitecture::Amd64,
                Some(0),
                &framed(&image, &facts),
                b"\0"
            )
            .unwrap_err()
            .reason,
            KubernetesReason::AdmissionFailed,
        );
    }
}
