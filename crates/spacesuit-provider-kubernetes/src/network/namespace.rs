//! Namespace selection is by bound kernel identity, never by a caller's path.
//! Only dedicated engine workers enter namespaces; the descriptor remains held
//! across compilation, install, read-back and subsequent drift observations.
use super::{
    contract::mismatch,
    inventory::{PrimaryNetworkFacts, namespace_digest},
};
use crate::{KubernetesError, KubernetesReason};
use rustix::thread::{LinkNameSpaceType, move_into_link_name_space};
use serde_json::Value;
use spacesuit_core::{
    configuration::Digest,
    network_control::{
        KernelNetworkProgram, KubernetesNetworkTarget, observed_kernel_program_digest,
    },
    process::{
        CancellationToken, NativeCommand, NativeProcessTermination, SupervisedTermination,
        SupervisionLimits,
    },
};
use std::{
    fs::{self, File, OpenOptions},
    os::{
        fd::AsFd,
        unix::fs::{MetadataExt, OpenOptionsExt},
    },
    path::Path,
    time::Duration,
};

const NAMESPACE_DIRECTORY: &str = "/run/netns";
const MAX_NAMESPACE_ENTRIES: usize = 4096;
const MAX_COMMAND_OUTPUT_BYTES: u64 = 1024 * 1024;

pub(super) struct Namespace {
    file: File,
    device: u64,
    inode: u64,
}

pub(super) struct KernelObservation {
    pub program: Option<Digest>,
    pub owned_table: bool,
}

impl Namespace {
    pub fn find(target: &KubernetesNetworkTarget) -> Result<Option<Self>, KubernetesError> {
        let mut selected = None;
        for (index, entry) in fs::read_dir(NAMESPACE_DIRECTORY)
            .map_err(|_| unavailable())?
            .enumerate()
        {
            if index >= MAX_NAMESPACE_ENTRIES {
                return Err(unavailable());
            }
            let path = entry.map_err(|_| unavailable())?.path();
            let file = match OpenOptions::new()
                .read(true)
                .custom_flags(rustix::fs::OFlags::NOFOLLOW.bits() as i32)
                .open(path)
            {
                Ok(file) => file,
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
                Err(_) => return Err(unavailable()),
            };
            let metadata = file.metadata().map_err(|_| unavailable())?;
            if namespace_digest(&target.node_name, metadata.dev(), metadata.ino())?
                != target.network_namespace_identity_digest
            {
                continue;
            }
            if selected.is_some() {
                return Err(mismatch("mounted namespace identity is ambiguous"));
            }
            selected = Some(Self {
                file,
                device: metadata.dev(),
                inode: metadata.ino(),
            });
        }
        Ok(selected)
    }

    pub fn within<T>(
        &self,
        action: impl FnOnce() -> Result<T, KubernetesError>,
    ) -> Result<T, KubernetesError> {
        let original = File::open("/proc/thread-self/ns/net").map_err(|_| unavailable())?;
        move_into_link_name_space(self.file.as_fd(), Some(LinkNameSpaceType::Network))
            .map_err(|_| unavailable())?;
        // A failed restore cannot leave a worker running future jobs in the
        // wrong namespace. This guard also restores during panic unwinding.
        struct Restore(File);
        impl Drop for Restore {
            fn drop(&mut self) {
                if move_into_link_name_space(self.0.as_fd(), Some(LinkNameSpaceType::Network))
                    .is_err()
                {
                    std::process::abort();
                }
            }
        }
        let _restore = Restore(original);
        action()
    }

    /// Called inside the held namespace, before mutation and during inspection.
    pub fn check_interfaces(
        &self,
        target: &KubernetesNetworkTarget,
    ) -> Result<(), KubernetesError> {
        let value = json_command("/usr/bin/ip", &["-json", "address", "show"], None)?;
        let mut routes = Vec::new();
        if value.as_array().is_some_and(|links| links.len() > 2) {
            for family in ["-4", "-6"] {
                let observed = json_command(
                    "/usr/bin/ip",
                    &["-json", family, "route", "show", "table", "all"],
                    None,
                )?;
                routes.extend(observed.as_array().ok_or_else(unavailable)?.iter().cloned());
            }
        }
        let facts =
            PrimaryNetworkFacts::from_kernel(self.device, self.inode, value, &routes, target)?;
        let (namespace, interfaces) = facts.bind(&target.node_name, &target.pod_addresses)?;
        if namespace != target.network_namespace_identity_digest
            || interfaces != target.interface_inventory_digest
        {
            return Err(mismatch(
                "current namespace interfaces differ from the admitted binding",
            ));
        }
        Ok(())
    }

    pub fn observe(&self) -> Result<KernelObservation, KubernetesError> {
        let value = json_command("/usr/bin/nft", &["--json", "list", "ruleset"], None)?;
        let entries = value
            .get("nftables")
            .and_then(Value::as_array)
            .ok_or_else(unavailable)?;
        let owned_table = entries.iter().any(|entry| {
            entry.get("table").is_some_and(|table| {
                table.get("family").and_then(Value::as_str) == Some("inet")
                    && table.get("name").and_then(Value::as_str) == Some("spacesuit")
            })
        });
        Ok(KernelObservation {
            owned_table,
            program: owned_table
                .then(|| observed_kernel_program_digest(&value).ok())
                .flatten(),
        })
    }

    pub fn install(&self, program: &KernelNetworkProgram) -> Result<Digest, KubernetesError> {
        let before = self.observe()?;
        let input = program
            .installation(before.owned_table)
            .map_err(|_| mismatch("kernel program is invalid"))?;
        command(
            "/usr/bin/nft",
            &["--json", "--file", "-"],
            Some(input),
            true,
        )?;
        let observed = self.observe().map_err(mutated)?;
        if observed.program.as_ref() != Some(program.digest()) {
            return Err(mutated(mismatch(
                "installed kernel program did not read back exactly",
            )));
        }
        Ok(program.digest().clone())
    }

    pub fn remove(&self) -> Result<bool, KubernetesError> {
        if !self.observe()?.owned_table {
            return Ok(false);
        }
        command(
            "/usr/bin/nft",
            &["delete", "table", "inet", "spacesuit"],
            None,
            true,
        )?;
        if self.observe().map_err(mutated)?.owned_table {
            return Err(mutated(mismatch("owned program remains after removal")));
        }
        Ok(true)
    }
}

fn json_command(
    program: &str,
    args: &[&str],
    input: Option<Vec<u8>>,
) -> Result<Value, KubernetesError> {
    serde_json::from_slice(&command(program, args, input, false)?).map_err(|_| unavailable())
}

fn command(
    program: &str,
    args: &[&str],
    input: Option<Vec<u8>>,
    mutation: bool,
) -> Result<Vec<u8>, KubernetesError> {
    let limits = SupervisionLimits::new(
        MAX_COMMAND_OUTPUT_BYTES,
        MAX_COMMAND_OUTPUT_BYTES,
        Duration::from_secs(2),
    )
    .map_err(|_| unavailable())?;
    let result = NativeCommand::new(Path::new(program))
        .map_err(|_| unavailable())?
        .args(args.iter().copied())
        .run_supervised(input, limits, CancellationToken::default());
    let result = result.map_err(|_| {
        if mutation {
            mutated(unavailable())
        } else {
            unavailable()
        }
    })?;
    if result.termination != SupervisedTermination::Natural
        || result.process != (NativeProcessTermination::Exit { exit_code: 0 })
    {
        return Err(if mutation {
            mutated(unavailable())
        } else {
            unavailable()
        });
    }
    Ok(result.stdout)
}

fn mutated(mut error: KubernetesError) -> KubernetesError {
    error.may_have_mutated = true;
    error
}
fn unavailable() -> KubernetesError {
    KubernetesError::new(
        KubernetesReason::AdmissionFailed,
        "namespace kernel observation is unavailable",
    )
}
