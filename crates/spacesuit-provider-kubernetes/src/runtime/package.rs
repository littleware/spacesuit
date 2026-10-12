//! Mutable package work is allowed only after fresh physical admission. The
//! inspection and atomic publication commands are shared with Docker.
use super::*;
use spacesuit_core::{
    backend::RuntimeTransportAccess,
    codex::{CodexRuntimeIdentity, MAXIMUM_PACKAGE_BYTES, PreparedPackage, package},
};
use zeroize::{Zeroize, Zeroizing};

fn invalid_package() -> KubernetesError {
    failure(
        KubernetesReason::StateIncompatible,
        "active or prepared Codex package does not match",
    )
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
        self.captured(selected, &argv, input, 96 * 1024, timeout)
    }

    pub(super) fn active_runtime(
        &self,
        resources: &KubernetesResourceSet,
        selected: &PodSelection,
    ) -> Result<CodexRuntimeIdentity, KubernetesError> {
        let architecture = self.image_runtime(resources, selected)?.architecture;
        let mut facts = self.package_command(
            selected,
            package::runtime_facts_command(),
            resources.mode() != PrivilegeMode::Strong,
            Zeroizing::default(),
            Duration::from_secs(5),
        )?;
        let runtime = (facts.exit_code == Some(0) && facts.stderr.is_empty())
            .then(|| {
                package::parse_runtime_facts_with_owner(
                    &facts.stdout,
                    architecture,
                    if resources.mode() == PrivilegeMode::Strong {
                        1000
                    } else {
                        0
                    },
                )
            })
            .flatten();
        facts.stdout.zeroize();
        facts.stderr.zeroize();
        let runtime = runtime.ok_or_else(invalid_package)?;
        let mut user = self.package_command(
            selected,
            package::runtime_user_check_command(),
            false,
            Zeroizing::default(),
            Duration::from_secs(5),
        )?;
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
