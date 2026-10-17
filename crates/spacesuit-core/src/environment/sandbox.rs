//! Resolve the common Docker filter into an unconditional OCI node profile.
//! SPEC-BACKEND-KUBERNETES-001-HOSTING section 3.
use crate::{host_control::HostControlError, operations::TargetArchitecture};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::BTreeSet;

pub const DEVELOPMENT_SECCOMP_PROFILE: &str =
    include_str!("../../../spacesuit-provider-docker/policies/development-seccomp.json");

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Conditions {
    #[serde(default)]
    arches: Vec<String>,
    #[serde(default)]
    caps: Vec<String>,
    min_kernel: Option<String>,
}

/// This only resolves conditions; it adds no syscall or argument permission.
/// `bounding_capabilities` is the exact Pod capability set, with or without the
/// conventional CAP_ prefix. Kernel patch/distro suffixes do not affect the
/// source definition's major/minor conditions.
pub fn render_development_seccomp(
    architecture: TargetArchitecture,
    kernel_release: &str,
    bounding_capabilities: &[&str],
) -> Result<Value, HostControlError> {
    let (native_arch, seccomp_arch) = match architecture {
        TargetArchitecture::Amd64 => ("amd64", "SCMP_ARCH_X86_64"),
        TargetArchitecture::Arm64 => ("arm64", "SCMP_ARCH_AARCH64"),
    };
    let kernel = kernel_version(kernel_release)?;
    let capabilities: BTreeSet<_> = bounding_capabilities
        .iter()
        .map(|capability| capability.strip_prefix("CAP_").unwrap_or(capability))
        .collect();
    let mut profile: Value =
        serde_json::from_str(DEVELOPMENT_SECCOMP_PROFILE).map_err(|_| invalid_profile())?;
    let object = profile.as_object_mut().ok_or_else(invalid_profile)?;
    let arch_map = object.remove("archMap").ok_or_else(invalid_profile)?;
    let arch = arch_map
        .as_array()
        .ok_or_else(invalid_profile)?
        .iter()
        .find(|mapping| mapping["architecture"] == seccomp_arch)
        .ok_or_else(invalid_profile)?;
    let mut architectures = vec![json!(seccomp_arch)];
    if let Some(sub_arches) = arch["subArchitectures"].as_array() {
        architectures.extend_from_slice(sub_arches);
    }
    object.insert("architectures".into(), json!(architectures));
    let calls = object.remove("syscalls").ok_or_else(invalid_profile)?;
    let mut resolved = Vec::new();
    for call in calls.as_array().ok_or_else(invalid_profile)? {
        let mut call = call.as_object().ok_or_else(invalid_profile)?.clone();
        let includes: Conditions = call
            .remove("includes")
            .map(serde_json::from_value)
            .transpose()
            .map_err(|_| invalid_profile())?
            .unwrap_or_default();
        let excludes: Conditions = call
            .remove("excludes")
            .map(serde_json::from_value)
            .transpose()
            .map_err(|_| invalid_profile())?
            .unwrap_or_default();
        let include_kernel = includes
            .min_kernel
            .as_deref()
            .map(kernel_version)
            .transpose()?;
        let exclude_kernel = excludes
            .min_kernel
            .as_deref()
            .map(kernel_version)
            .transpose()?;
        let included = (includes.arches.is_empty()
            || includes.arches.iter().any(|arch| arch == native_arch))
            && includes
                .caps
                .iter()
                .all(|cap| capabilities.contains(cap.strip_prefix("CAP_").unwrap_or(cap)))
            && include_kernel.is_none_or(|minimum| kernel >= minimum);
        let excluded = excludes.arches.iter().any(|arch| arch == native_arch)
            || excludes
                .caps
                .iter()
                .any(|cap| capabilities.contains(cap.strip_prefix("CAP_").unwrap_or(cap)))
            || exclude_kernel.is_some_and(|minimum| kernel >= minimum);
        if included && !excluded {
            call.remove("comment");
            resolved.push(Value::Object(call));
        }
    }
    object.insert("syscalls".into(), Value::Array(resolved));
    Ok(profile)
}

fn kernel_version(release: &str) -> Result<(u32, u32), HostControlError> {
    let mut parts = release.split(['.', '-']);
    let major = parts.next().and_then(|part| part.parse().ok());
    let minor = parts.next().and_then(|part| part.parse().ok());
    match (major, minor) {
        (Some(major), Some(minor)) if major != 0 => Ok((major, minor)),
        _ => Err(HostControlError::invalid(
            "kernel version cannot resolve the sandbox filter",
        )),
    }
}

fn invalid_profile() -> HostControlError {
    HostControlError::invalid("the embedded sandbox filter cannot be resolved exactly")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rules<'a>(profile: &'a Value, syscall: &str) -> Vec<&'a Value> {
        profile["syscalls"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|rule| {
                rule["names"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|name| name == syscall)
            })
            .collect()
    }

    #[test]
    fn node_profile_preserves_conditions_arguments_and_the_sandbox_exception() {
        // TC-CON-BACKEND-KUBERNETES-001 / TC-SEC-BACKEND-KUBERNETES-001.
        let profile = render_development_seccomp(
            TargetArchitecture::Amd64,
            "6.18.40.1-test",
            &["SYS_CHROOT"],
        )
        .unwrap();
        assert_eq!(profile["defaultAction"], "SCMP_ACT_ERRNO");
        assert_eq!(
            profile["architectures"],
            json!(["SCMP_ARCH_X86_64", "SCMP_ARCH_X86", "SCMP_ARCH_X32"])
        );
        assert!(profile.get("archMap").is_none());
        assert!(
            profile["syscalls"]
                .as_array()
                .unwrap()
                .iter()
                .all(|rule| rule.get("includes").is_none() && rule.get("excludes").is_none())
        );
        assert_eq!(rules(&profile, "chroot")[0]["action"], "SCMP_ACT_ALLOW");
        for syscall in [
            "bpf",
            "open_by_handle_at",
            "setns",
            "reboot",
            "arm_fadvise64_64",
        ] {
            assert!(rules(&profile, syscall).is_empty(), "{syscall}");
        }
        assert_eq!(rules(&profile, "clone3")[0]["errnoRet"], 38);
        assert_eq!(rules(&profile, "clone")[0]["args"][0]["index"], 0);
        // Codex's existing namespace/mount exception remains unchanged.
        for syscall in ["clone", "unshare", "mount", "umount2", "pivot_root"] {
            assert!(
                rules(&profile, syscall)
                    .iter()
                    .any(|rule| rule["action"] == "SCMP_ACT_ALLOW" && rule.get("args").is_none())
            );
        }
        let no_chroot = render_development_seccomp(TargetArchitecture::Amd64, "6.18", &[]).unwrap();
        assert!(rules(&no_chroot, "chroot").is_empty());
        let with_admin =
            render_development_seccomp(TargetArchitecture::Amd64, "6.18", &["CAP_SYS_ADMIN"])
                .unwrap();
        assert_eq!(rules(&with_admin, "clone3")[0]["action"], "SCMP_ACT_ALLOW");
        assert_eq!(rules(&with_admin, "setns")[0]["action"], "SCMP_ACT_ALLOW");
    }

    #[test]
    fn node_profile_resolves_kernel_boundary_and_architecture() {
        for (kernel, expected) in [("4.7", false), ("4.8", true), ("4.9", true)] {
            let profile =
                render_development_seccomp(TargetArchitecture::Amd64, kernel, &[]).unwrap();
            assert_eq!(!rules(&profile, "ptrace").is_empty(), expected);
        }
        let arm = render_development_seccomp(TargetArchitecture::Arm64, "6.18", &[]).unwrap();
        assert_eq!(
            arm["architectures"],
            json!(["SCMP_ARCH_AARCH64", "SCMP_ARCH_ARM"])
        );
        assert!(rules(&arm, "arch_prctl").is_empty());
        assert!(!rules(&arm, "arm_fadvise64_64").is_empty());
        assert!(render_development_seccomp(TargetArchitecture::Amd64, "unknown", &[]).is_err());
    }
}
