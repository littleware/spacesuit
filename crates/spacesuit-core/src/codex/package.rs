//! Shared physical Codex package inspection and publication commands.
use super::image::{
    CODEX_RUNTIME_CONTRACT_PATH, CodexPackageManifest, CodexRuntimeContract, IMAGE_CONTRACT_PATH,
    ImageContract,
};
use crate::operations::TargetArchitecture;

pub const CODEX_PACKAGE_PATH: &str = "/opt/spacesuit/codex-package";
pub const CODEX_IMAGE_PACKAGE_NAME: &str = "codex-package-image";
pub const CODEX_RUNTIME_PACKAGE_PREFIX: &str = "codex-package-runtime-";
pub const CODEX_INSTALL_PATH: &str = "/opt/spacesuit/codex-package/bin/codex";
pub const CODEX_PACKAGE_MANIFEST_PATH: &str = "/opt/spacesuit/codex-package/codex-package.json";

const ROOT_PATHS: [(&str, &str); 13] = [
    (CODEX_PACKAGE_PATH, "0:555"),
    ("/opt/spacesuit/codex-package/bin", "0:555"),
    ("/opt/spacesuit/codex-package/codex-path", "0:555"),
    ("/opt/spacesuit/codex-package/codex-resources", "0:555"),
    (CODEX_INSTALL_PATH, "0:555"),
    (
        "/opt/spacesuit/codex-package/bin/codex-code-mode-host",
        "0:555",
    ),
    ("/opt/spacesuit/codex-package/codex-path/rg", "0:555"),
    (
        "/opt/spacesuit/codex-package/codex-resources/bwrap",
        "0:555",
    ),
    (
        "/opt/spacesuit/codex-package/codex-resources/zsh/bin/zsh",
        "0:555",
    ),
    (CODEX_PACKAGE_MANIFEST_PATH, "0:444"),
    (CODEX_RUNTIME_CONTRACT_PATH, "0:444"),
    (IMAGE_CONTRACT_PATH, "0:444"),
    ("/usr/local/bin/spacesuit-agent-session", "0:555"),
];

pub fn runtime_facts_command() -> Vec<String> {
    [
        "/bin/sh",
        "-c",
        CODEX_RUNTIME_FACTS_SCRIPT,
        "spacesuit-runtime-inspection",
        IMAGE_CONTRACT_PATH,
        CODEX_RUNTIME_CONTRACT_PATH,
        CODEX_PACKAGE_PATH,
        CODEX_PACKAGE_MANIFEST_PATH,
    ]
    .into_iter()
    .chain(ROOT_PATHS.iter().map(|(path, _)| *path))
    .map(str::to_owned)
    .collect()
}

/// Protected path structure and modes, without reading compatibility manifests
/// or executing Codex. Root-owned packages use the same path protections as
/// full runtime inspection.
pub fn protection_check_command() -> Vec<String> {
    [
        "/bin/sh",
        "-c",
        CODEX_PROTECTION_CHECK_SCRIPT,
        "spacesuit-protection-inspection",
        CODEX_PACKAGE_PATH,
    ]
    .into_iter()
    .chain(ROOT_PATHS.iter().map(|(path, _)| *path))
    .chain(["/run/spacesuit/radio/inbox", "/run/spacesuit/radio/outbox"])
    .map(str::to_owned)
    .collect()
}

pub fn valid_root_protection_check(checks: &[u8]) -> bool {
    let Some((target, modes)) = std::str::from_utf8(checks)
        .ok()
        .and_then(|value| value.split_once('\0'))
    else {
        return false;
    };
    let target_matches = target.trim() == CODEX_IMAGE_PACKAGE_NAME
        || target
            .trim()
            .strip_prefix(CODEX_RUNTIME_PACKAGE_PREFIX)
            .is_some_and(|digest| {
                digest.len() == 24 && digest.bytes().all(|byte| byte.is_ascii_hexdigit())
            });
    target_matches
        && modes.lines().eq(ROOT_PATHS
            .iter()
            .map(|(_, mode)| *mode)
            .chain(["1000:700", "1000:700"]))
}

const CODEX_PROTECTION_CHECK_SCRIPT: &str = r#"set -eu
auxiliary="$1/codex-resources/zsh/bin/zsh"
if test ! -e "$1/codex-resources/zsh" && test ! -L "$1/codex-resources/zsh"; then
    auxiliary="$1/codex-resources/voice/bin/codex-voice-host"
fi
for path in "$1/codex-resources" "$(dirname "$(dirname "$auxiliary")")" "$(dirname "$auxiliary")" "$auxiliary"; do
    test ! -L "$path"
done
test -f "$auxiliary"
readlink -- "$1"
printf '\0'
shift
stat --dereference --format=%u:%a -- "$1" "$2" "$3" "$4" "$5" "$6" "$7" "$8" \
    "$auxiliary" "${10}" "${11}" "${12}" "${13}" "${14}" "${15}"
"#;

/// The command returns fixed NUL framing; these are observations from a
/// provider-selected running environment, never launch admission evidence.
pub fn parse_runtime_facts(
    facts: &[u8],
    architecture: TargetArchitecture,
) -> Option<CodexRuntimeContract> {
    parse_runtime_facts_with_owner(facts, architecture, 0)
}

pub fn parse_runtime_facts_with_owner(
    facts: &[u8],
    architecture: TargetArchitecture,
    runtime_owner: u32,
) -> Option<CodexRuntimeContract> {
    let fields = facts.split(|byte| *byte == 0).take(6).collect::<Vec<_>>();
    let [image, runtime, target, manifest, modes] = fields.as_slice() else {
        return None;
    };
    if image.len() > 64 * 1024 || runtime.len() > 4096 || manifest.len() > 4096 {
        return None;
    }
    let image = ImageContract::parse(image, architecture).ok()?;
    let runtime = CodexRuntimeContract::parse(runtime, architecture).ok()?;
    let manifest: CodexPackageManifest = serde_json::from_slice(manifest).ok()?;
    let active_target = std::str::from_utf8(target).ok()?.trim();
    let modes = std::str::from_utf8(modes).ok()?;
    let target_matches = if active_target == CODEX_IMAGE_PACKAGE_NAME {
        runtime.release == image.release
    } else {
        active_target
            .strip_prefix(CODEX_RUNTIME_PACKAGE_PREFIX)
            .is_some_and(|suffix| {
                suffix == &runtime.package_digest.as_str()[7..31]
                    || runtime_owner == 1000
                        && suffix.split_once('-').is_some_and(|(digest, boot)| {
                            digest == &runtime.package_digest.as_str()[7..31]
                                && boot.len() == 24
                                && boot.bytes().all(|byte| byte.is_ascii_hexdigit())
                        })
            })
    };
    let package_owner = if active_target == CODEX_IMAGE_PACKAGE_NAME {
        0
    } else {
        runtime_owner
    };
    let expected_modes = ROOT_PATHS.iter().map(|(path, mode)| {
        if path.starts_with(CODEX_PACKAGE_PATH) {
            format!(
                "{package_owner}:{}",
                mode.split_once(':').expect("fixed mode").1
            )
        } else {
            (*mode).to_owned()
        }
    });
    (target_matches && modes.lines().eq(expected_modes) && manifest.matches_runtime(&runtime))
        .then_some(runtime)
}

pub fn runtime_user_check_command() -> Vec<String> {
    [
        "/bin/sh",
        "-c",
        CODEX_RUNTIME_USER_CHECK_SCRIPT,
        "spacesuit-runtime-user-inspection",
        "/run/spacesuit/radio/inbox",
        "/run/spacesuit/radio/outbox",
        CODEX_INSTALL_PATH,
    ]
    .map(str::to_owned)
    .into()
}

pub fn valid_runtime_user_check(checks: &[u8], release: &str) -> bool {
    std::str::from_utf8(checks)
        .ok()
        .and_then(|value| value.split_once('\0'))
        .is_some_and(|(modes, version)| {
            modes.lines().eq(["1000:700", "1000:700"])
                && version.trim() == format!("codex-cli {release}")
        })
}

// Process names remain observable across UIDs without ptrace capabilities.
// A live official Codex/helper name vetoes updates; it grants no authority.
pub const CODEX_QUIESCENCE_SCRIPT: &str = r#"set -eu
processes=$(ps --no-headers -eo stat,comm)
test -n "$processes"
while read -r state command; do
    case "$state" in Z*|X*) continue ;; esac
    case "$command" in
        codex|codex-*) exit 75 ;;
    esac
done <<PROCESSES
$processes
PROCESSES
exit 0
"#;
pub const CODEX_RUNTIME_FACTS_SCRIPT: &str = r#"set -eu
auxiliary="$3/codex-resources/zsh/bin/zsh"
if test ! -e "$3/codex-resources/zsh" && test ! -L "$3/codex-resources/zsh"; then
    auxiliary="$3/codex-resources/voice/bin/codex-voice-host"
fi
for path in "$3/codex-resources" "$(dirname "$(dirname "$auxiliary")")" "$(dirname "$auxiliary")" "$auxiliary"; do
    test ! -L "$path"
done
test -f "$auxiliary"
cat -- "$1"
printf '\0'
cat -- "$2"
printf '\0'
readlink -- "$3"
printf '\0'
cat -- "$4"
printf '\0'
shift 4
stat --dereference --format=%u:%a -- "$1" "$2" "$3" "$4" "$5" "$6" "$7" "$8" \
    "$auxiliary" "${10}" "${11}" "${12}" "${13}"
"#;

pub const CODEX_RUNTIME_USER_CHECK_SCRIPT: &str = r#"set -eu
stat --dereference --format=%u:%a -- "$1" "$2"
printf '\0'
exec "$3" --version
"#;

// Both publication and interrupted-update confirmation use this inspection
// while holding the same package lock. No unprivileged process can rewrite it.
pub const CODEX_PACKAGE_INSPECTION_SCRIPT: &str = r#"
inspect_active_codex() {
    inspect_release=$1
    inspect_arch=$2
    inspect_digest=$3
    inspect_target=$4
    active=/opt/spacesuit/codex-package
    inspect_link=$(readlink "$active") || return 1
    case "$inspect_link" in
        codex-package-image) ;;
        codex-package-runtime-*)
            test "$inspect_link" = "codex-package-runtime-$(printf '%s' "$inspect_digest" | cut -c8-31)" || return 1 ;;
        *) return 1 ;;
    esac
    inspect_codex_package "$active" "$inspect_release" "$inspect_arch" "$inspect_digest" "$inspect_target"
}
inspect_codex_package() {
    active=$1
    inspect_release=$2
    inspect_arch=$3
    inspect_digest=$4
    inspect_target=$5
    jq -e --arg release "$inspect_release" --arg architecture "$inspect_arch" --arg digest "$inspect_digest" \
        '.kind == "spacesuit-codex-runtime" and .contractVersion == 1 and .release == $release and .architecture == $architecture and .packageDigest == $digest' \
        "$active/.spacesuit-runtime.json" >/dev/null || return 1
    jq -e --arg release "$inspect_release" --arg target "$inspect_target" \
        '.layoutVersion == 1 and .version == $release and .target == $target and .variant == "codex" and .entrypoint == "bin/codex" and .resourcesDir == "codex-resources" and .pathDir == "codex-path"' \
        "$active/codex-package.json" >/dev/null || return 1
    auxiliary="$active/codex-resources/zsh/bin/zsh"
    if test ! -e "$active/codex-resources/zsh" && test ! -L "$active/codex-resources/zsh"; then
        auxiliary="$active/codex-resources/voice/bin/codex-voice-host"
    fi
    for path in "$active/codex-resources" "$(dirname "$(dirname "$auxiliary")")" "$(dirname "$auxiliary")" "$auxiliary"; do
        test ! -L "$path" || return 1
    done
    test -f "$auxiliary" || return 1
    for path in "$active" "$active/bin" "$active/codex-path" "$active/codex-resources" \
        "$active/bin/codex" "$active/bin/codex-code-mode-host" "$active/codex-path/rg" \
        "$active/codex-resources/bwrap" "$auxiliary"; do
        test "$(stat -Lc '%u:%a' "$path")" = 0:555 || return 1
    done
    for path in "$active/.spacesuit-runtime.json" "$active/codex-package.json"; do
        test "$(stat -Lc '%u:%a' "$path")" = 0:444 || return 1
    done
    test "$("$active/bin/codex" --version)" = "codex-cli $inspect_release"
}
"#;
pub const CODEX_UPDATE_SCRIPT: &str = r#"set -eu
release=$1
target_triple=$2
architecture=$3
expected_digest=$4
target_name=$5
suffix=$6
quiescence=$7
previous_release=$8
previous_digest=$9
mode=${10:-install}
case "$mode" in install|stage|publish) ;; *) exit 76 ;; esac
root=/opt/spacesuit
active=$root/codex-package
target=$root/$target_name
stage=$root/.codex-update-$suffix
archive=$root/.codex-archive-$suffix.tar.gz
link=$root/.codex-link-$suffix

umask 077
test ! -L "$root/.codex-update.lock"
exec 9>"$root/.codex-update.lock"
if ! flock -n 9; then cat >/dev/null; exit 75; fi
# A retry of an already published exact package is an observation, not a write.
if inspect_active_codex "$release" "$architecture" "sha256:$expected_digest" "$target_triple"; then
    cat >/dev/null
    exit 0
fi
if ! inspect_active_codex "$previous_release" "$architecture" "$previous_digest" "$target_triple"; then cat >/dev/null; exit 76; fi
# The inspection helper uses shell variables; restore the publication path.
active=$root/codex-package
previous_target=$(readlink "$active")
if test "$mode" != stage && ! /bin/sh -c "$quiescence"; then cat >/dev/null; exit 75; fi

publish_codex() {
    inspect_codex_package "$target" "$release" "$architecture" "sha256:$expected_digest" "$target_triple"
    active=$root/codex-package
    /bin/sh -c "$quiescence"
    ln -s -- "$target_name" "$link"
    mv -Tf -- "$link" "$active"
    sync -f "$root"
}
if test "$mode" = publish; then
    cat >/dev/null
    publish_codex
    exit 0
fi
# An already verified inactive candidate needs no transfer or extraction.
if test ! -L "$target" && inspect_codex_package "$target" "$release" "$architecture" "sha256:$expected_digest" "$target_triple"; then
    cat >/dev/null
    active=$root/codex-package
    if test "$mode" = install; then publish_codex; fi
    exit 0
fi
active=$root/codex-package

publication_started=false
cleanup() {
    result=$?
    trap - EXIT HUP INT TERM
    if test -d "$stage"; then chmod -R u+w -- "$stage"; fi
    rm -rf -- "$stage" "$archive" "$link"
    if test "$result" -ne 0; then
        if test "$publication_started" = false; then
            if test "$result" -eq 75; then exit 75; fi
            exit 76
        fi
        exit 1
    fi
}
trap cleanup EXIT
trap 'exit 1' HUP INT TERM

# Only updater-owned, root-controlled paths are eligible for cleanup. Keep the
# active package while preparing one candidate. A crashed extraction
# cannot accumulate a new directory on each attempt.
for old in "$root"/codex-package-runtime-* "$root"/.codex-update-*; do
    test "$old" = "$root/$previous_target" && continue
    test ! -L "$old"
    test -d "$old" || continue
    chmod -R u+w -- "$old"
    rm -rf -- "$old"
done
for old in "$root"/.codex-archive-*.tar.gz; do
    test ! -L "$old"
    test -f "$old" || continue
    test "$(stat -c %u -- "$old")" = 0
    rm -f -- "$old"
done
umask 077
cat > "$archive"
printf '%s  %s\n' "$expected_digest" "$archive" | sha256sum --check --strict
package_members=$(tar --list --gzip --file "$archive")
package_members=$(printf '%s\n' "$package_members" | LC_ALL=C sort)
core_members=$(printf '%s\n' \
    'bin/' \
    'bin/codex' \
    'bin/codex-code-mode-host' \
    'codex-package.json' \
    'codex-path/' \
    'codex-path/rg' \
    'codex-resources/' \
    'codex-resources/bwrap' | LC_ALL=C sort)
zsh_members=$(printf '%s\n' \
    'codex-resources/zsh/' \
    'codex-resources/zsh/bin/' \
    'codex-resources/zsh/bin/zsh' | LC_ALL=C sort)
voice_members=$(printf '%s\n' \
    'codex-resources/voice/' \
    'codex-resources/voice/NOTICE.md' \
    'codex-resources/voice/bin/' \
    'codex-resources/voice/bin/codex-voice-host' \
    'codex-resources/voice/lib/' \
    'codex-resources/voice/lib/gstreamer-1.0/' \
    'codex-resources/voice/lib/gstreamer-1.0/libgstapp.so' \
    'codex-resources/voice/lib/gstreamer-1.0/libgstaudioconvert.so' \
    'codex-resources/voice/lib/gstreamer-1.0/libgstaudioresample.so' \
    'codex-resources/voice/lib/gstreamer-1.0/libgstcoreelements.so' \
    'codex-resources/voice/lib/gstreamer-1.0/libgstopus.so' \
    'codex-resources/voice/lib/gstreamer-1.0/libgstrtp.so' \
    'codex-resources/voice/lib/gstreamer-1.0/libgstrtpmanager.so' \
    'codex-resources/voice/lib/libffi.so.8' \
    'codex-resources/voice/lib/libgio-2.0.so.0' \
    'codex-resources/voice/lib/libglib-2.0.so.0' \
    'codex-resources/voice/lib/libgmodule-2.0.so.0' \
    'codex-resources/voice/lib/libgobject-2.0.so.0' \
    'codex-resources/voice/lib/libgstallocators-1.0.so.0' \
    'codex-resources/voice/lib/libgstapp-1.0.so.0' \
    'codex-resources/voice/lib/libgstaudio-1.0.so.0' \
    'codex-resources/voice/lib/libgstbase-1.0.so.0' \
    'codex-resources/voice/lib/libgstnet-1.0.so.0' \
    'codex-resources/voice/lib/libgstpbutils-1.0.so.0' \
    'codex-resources/voice/lib/libgstreamer-1.0.so.0' \
    'codex-resources/voice/lib/libgstrtp-1.0.so.0' \
    'codex-resources/voice/lib/libgsttag-1.0.so.0' \
    'codex-resources/voice/lib/libgstvideo-1.0.so.0' \
    'codex-resources/voice/lib/libintl.so.8' \
    'codex-resources/voice/lib/libopus.so.0' \
    'codex-resources/voice/lib/libpcre2-8.so.0' \
    'codex-resources/voice/lib/libz.so.1' \
    'codex-resources/voice/licenses/' \
    'codex-resources/voice/licenses/LGPL-2.1.txt' \
    'codex-resources/voice/licenses/Opus.txt' \
    'codex-resources/voice/licenses/PCRE2.md' \
    'codex-resources/voice/licenses/libffi.txt' \
    'codex-resources/voice/licenses/proxy-libintl.txt' \
    'codex-resources/voice/licenses/sljit.txt' \
    'codex-resources/voice/licenses/zlib.txt' \
    'codex-resources/voice/manifest.json' \
    'codex-resources/voice/runtime.json' \
    'codex-resources/voice/sources.json')
legacy_members=$(printf '%s\n' "$core_members" "$zsh_members" | LC_ALL=C sort)
test "$package_members" = "$legacy_members" \
    || test "$package_members" = "$(printf '%s\n' "$legacy_members" "$voice_members" | LC_ALL=C sort)" \
    || test "$package_members" = "$(printf '%s\n' "$core_members" "$voice_members" | LC_ALL=C sort)"
package_listing=$(tar --list --verbose --gzip --file "$archive")
test "$(printf '%s\n' "$package_listing" | cut -c1 | LC_ALL=C sort -u)" = "$(printf '%s\n' - d)"
mkdir --mode 0700 -- "$stage"
tar --extract --gzip --file "$archive" --directory "$stage" \
    --no-same-owner --no-same-permissions
jq -e \
    --arg version "$release" \
    --arg target "$target_triple" \
    '.layoutVersion == 1 and .version == $version and .target == $target and .variant == "codex" and .entrypoint == "bin/codex" and .resourcesDir == "codex-resources" and .pathDir == "codex-path"' \
    "$stage/codex-package.json" >/dev/null
test "$("$stage/bin/codex" --version)" = "codex-cli $release"
jq -n \
    --arg release "$release" \
    --arg architecture "$architecture" \
    --arg package_digest "sha256:$expected_digest" \
    '{kind: "spacesuit-codex-runtime", contractVersion: 1, release: $release, architecture: $architecture, packageDigest: $package_digest}' \
    > "$stage/.spacesuit-runtime.json"
chown -R root:root -- "$stage"
find "$stage" -type d -exec chmod 0555 '{}' +
find "$stage" -type f -exec chmod 0444 '{}' +
chmod 0555 \
    "$stage/bin/codex" \
    "$stage/bin/codex-code-mode-host" \
    "$stage/codex-path/rg" \
    "$stage/codex-resources/bwrap"
if test -f "$stage/codex-resources/zsh/bin/zsh"; then
    chmod 0555 "$stage/codex-resources/zsh/bin/zsh"
fi
if test -f "$stage/codex-resources/voice/bin/codex-voice-host"; then
    chmod 0555 "$stage/codex-resources/voice/bin/codex-voice-host"
fi

if test "$mode" != stage; then /bin/sh -c "$quiescence"; fi
publication_started=true
if test -e "$target" || test -L "$target"; then
    test ! -L "$target"
    test -d "$target"
    test "$(readlink "$active")" != "$target_name"
    chmod -R u+w -- "$target"
    rm -rf -- "$target"
fi
mv -T -- "$stage" "$target"
sync -f "$root"
if test "$mode" != stage; then publish_codex; fi

"#;

#[cfg(test)]
mod protection_tests {
    use super::*;

    const IMAGE: &str = "codex-package-image\n\0\
0:555\n0:555\n0:555\n0:555\n0:555\n0:555\n0:555\n0:555\n0:555\n\
0:444\n0:444\n0:444\n0:555\n1000:700\n1000:700\n";

    #[test]
    fn protection_checks_require_complete_expected_structure_owners_and_modes() {
        assert!(valid_root_protection_check(IMAGE.as_bytes()));
        let published = IMAGE.replace(
            "codex-package-image",
            "codex-package-runtime-0123456789abcdef01234567",
        );
        assert!(valid_root_protection_check(published.as_bytes()));
        for invalid in [
            IMAGE.replacen("0:555", "1000:555", 1),
            IMAGE.replacen("0:555", "0:755", 1),
            IMAGE.replacen("0:444", "0:644", 1),
            IMAGE.replacen("1000:700", "0:700", 1),
            IMAGE.replacen("1000:700", "1000:777", 1),
            IMAGE.replace("codex-package-image", "../outside-package"),
            IMAGE.replace("codex-package-image", "codex-package-runtime-invalid"),
            IMAGE.replacen("0:555\n", "", 1),
            format!("{IMAGE}0:555\n"),
        ] {
            assert!(!valid_root_protection_check(invalid.as_bytes()));
        }
    }
}
