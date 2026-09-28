use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write as _,
    fs::{self, File, OpenOptions},
    io::{self, Cursor, Read, Write},
    path::{Path, PathBuf},
    process::{Child, ChildStderr, ChildStdin, ChildStdout, ExitStatus},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use base64::{Engine as _, engine::general_purpose};
use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use serde_json::{Map as JsonMap, Value as JsonValue, json};
use sha2::{Digest as _, Sha256};
use spacesuit_core::{
    backend::{Provider, ProviderFailure, ProviderRequest, ProviderResponse, ProviderStatus},
    configuration::{Digest, StorageConfiguration, StorageMode},
    environment::{EnvironmentInstanceId, ResourceLimits},
    host_control::{
        AdmissionDisposition, AdmissionEvidence, AdmissionGateState, AdmissionPermit,
        AdmissionSupervisor, CurrentAdmissionContext, HostControlError, Id, InstallerDisposition,
        Journal, NamespaceChangeDisposition, NetworkAdmissionDecision,
        NetworkNamespaceAdmissionBinding, OwnershipProof, WorkloadNetworkAuthority,
        require_exact_ownership,
    },
    network_control::{
        ContainmentDisposition, DataPlaneFailureMode, Destination, DirectUpstreamRouting, DnsName,
        EnforcementPlacement, GatewayTransport, HostPolicyServiceHealth, HostnameRouting,
        IpAddress, NetworkId, NetworkPolicyPlan, NetworkProvider, NetworkReceipt, NetworkRoute,
        NetworkVerification, NetworkVerificationVerdict, PolicyServicePlanPlacement,
        PrivateControlIdentityBinding, PrivateControlIngress, PrivateControlPeer,
        PublicationProtocol, RealizedPrivateControlIngress, RealizedPublication,
        RequestedPublication, TlsHandling,
    },
    operations::{ExportExecutor, ExportPreview, ExportReceipt, current_timestamp},
    process::{
        CancellationToken, NativeCommand, NativeProcessOutcome, NativeProcessTermination,
        SupervisedTermination, SupervisionLimits, supervise_child,
    },
    projections::{
        AuthenticationMaterialization, AuthenticationSnapshot, ContextInjectionFile,
        MaterializationReceipt, OpaqueHandle, PreparedManagedCodexRequirements,
        ProjectionEnvironment, ProjectionFile, ProjectionMount, RefreshDecision, SecretBytes,
        SourceVersion,
    },
    runtime_control::{PreparedProjectDefinition, ProjectUnavailableReason},
    workspace::{
        ExportDestinationKind, GitRemoteKind, PreparedWorkspace, RefSource, RemoteRefResolution,
        RemoteWorkspaceIntent, RepositoryIdentity, ResolvedWorkspaceCreation, WorkspaceContract,
        WorkspaceExport, WorkspacePlan, WorkspaceRef, WorkspaceRefKind,
    },
};
use zeroize::{Zeroize, Zeroizing};

use crate::{
    AppServerProcess, AppServerRequest, CapturedExecRequest, CapturedExecResult,
    CodexRuntimeIdentity, CodexUpdateRequest, ContainerImage, DevContainerAttachIdentity,
    DockerCleanupReceipt, DockerCleanupScope, DockerDaemonMode, DockerDesktopSshEndpoint,
    DockerDesktopSshReady, DockerDiscovery, DockerFoundationRequest, DockerFoundationResponse,
    DockerGpuIntent, DockerHostArchitecture, DockerHostEngineAccess, DockerHostNamespace,
    DockerHostOperatingSystem, DockerNetworkAccess, DockerNetworkedWorkspace,
    DockerPrivateEngineAccess, DockerPrivateEnginePlan, DockerPrivateEngineResources,
    DockerProduct, DockerProjectionEnvironmentRecord, DockerProjectionFileRecord,
    DockerProjectionMountRecord, DockerRadioSshEndpoint, DockerResourceSet, DockerRuntimeIdentity,
    DockerRuntimeSecurityIntent, DockerSeccompIntent, DockerTarget, DockerUserNamespaceIntent,
    EnsureNetworkedWorkspaceRequest, EnsureWorkspaceRequest, FoundationRejection,
    FoundationRejectionCode, RemoveWorkspaceRequest, UncredentialedNetworkProbe,
    codex_image::{
        CODEX_RUNTIME_CONTRACT_PATH, CodexPackageManifest, CodexRuntimeContract,
        IMAGE_CONTRACT_PATH, ImageContract,
    },
    radio_system::{
        RADIO_HUB_COMMAND, RADIO_HUB_COMPOSE_IMAGE_LABEL, RADIO_HUB_COMPOSE_PROJECT_LABEL,
        RADIO_HUB_COMPOSE_SERVICE, RADIO_HUB_COMPOSE_SERVICE_LABEL, RADIO_HUB_CONTAINER,
        RADIO_HUB_CONTRACT, RADIO_HUB_CONTRACT_LABEL, RADIO_HUB_ENTRYPOINT, RADIO_HUB_HEALTHCHECK,
        RADIO_HUB_HEALTHCHECK_SOCKET, RADIO_HUB_RESTART_POLICY, RADIO_HUB_ROLE,
        RADIO_HUB_ROLE_LABEL, RADIO_HUB_RUNTIME_USER, RADIO_HUB_SECRETS_DIRECTORY,
        RADIO_HUB_SECRETS_VOLUME, RADIO_HUB_STATE_DIRECTORY, RADIO_HUB_STATE_VOLUME,
        RADIO_HUB_SYSTEM_NETWORK, RADIO_HUB_TMPFS_OPTIONS, RUNTIME_CONTROLLER_CONTROL_DIRECTORY,
        RUNTIME_CONTROLLER_CONTROL_VOLUME,
    },
};

const WORKSPACE_PATH: &str = "/workspace";
const CODEX_PACKAGE_PATH: &str = "/opt/spacesuit/codex-package";
const CODEX_IMAGE_PACKAGE_NAME: &str = "codex-package-image";
const CODEX_RUNTIME_PACKAGE_PREFIX: &str = "codex-package-runtime-";
const CODEX_INSTALL_PATH: &str = "/opt/spacesuit/codex-package/bin/codex";
const CODEX_PACKAGE_MANIFEST_PATH: &str = "/opt/spacesuit/codex-package/codex-package.json";
const APP_SERVER_ROOT: &str = "/tmp/spacesuit-app-server";
const DESKTOP_SSH_DIRECTORY_NAME: &str = "spacesuit-ssh";
const APP_SERVER_READY_TIMEOUT: Duration = Duration::from_secs(8);
const DESKTOP_SSH_READY_TIMEOUT: Duration = Duration::from_secs(8);
const LIFECYCLE_OBSERVATION_ATTEMPTS: usize = 5;
const LIFECYCLE_OBSERVATION_INTERVAL: Duration = Duration::from_millis(50);
const LABEL_PREFIX: &str = "dev.spacesuit.";
const LABEL_OWNER: &str = "dev.spacesuit.owner";
const LABEL_ENVIRONMENT: &str = "dev.spacesuit.environment";
const LABEL_WORKSPACE: &str = "dev.spacesuit.workspace";
const LABEL_NONCE: &str = "dev.spacesuit.creation-nonce";
const LABEL_TARGET: &str = "dev.spacesuit.target";
const LABEL_IMAGE: &str = "dev.spacesuit.image";
const LABEL_RUNTIME_USER: &str = "dev.spacesuit.runtime-user";
const LABEL_PLAN: &str = "dev.spacesuit.workspace-plan";
const LABEL_INTENT: &str = "dev.spacesuit.intent";
const LABEL_OPERATION: &str = "dev.spacesuit.creation-operation";
const LABEL_IDEMPOTENCY: &str = "dev.spacesuit.creation-idempotency";
const LABEL_RESOURCE_KIND: &str = "dev.spacesuit.resource-kind";
const LABEL_NETWORK_POLICY: &str = "dev.spacesuit.network-policy";
const LABEL_ENGINE_AUTHORITY: &str = "dev.spacesuit.engine-authority";
const LABEL_PRIVATE_ENGINE_PLAN: &str = "dev.spacesuit.private-engine-plan";
const LABEL_RUNTIME_SECURITY: &str = "dev.spacesuit.runtime-security";
const LABEL_GPUS: &str = "dev.spacesuit.gpus";
const LABEL_REMOTE_REF: &str = "dev.spacesuit.remote-ref";
const LABEL_REMOTE_COMMIT: &str = "dev.spacesuit.remote-commit";
const LABEL_ACQUISITION: &str = "dev.spacesuit.acquisition";
const LABEL_DEVCONTAINER_ATTACH: &str = "dev.spacesuit.devcontainer-attach";
const LABEL_PROJECTION_MOUNTS: &str = "dev.spacesuit.projection-mounts";
const LABEL_PROJECTION_ENVIRONMENT: &str = "dev.spacesuit.projection-environment";
const DEVCONTAINER_LOCAL_FOLDER_LABEL: &str = "devcontainer.local_folder";
const DEVCONTAINER_CONFIG_FILE_LABEL: &str = "devcontainer.config_file";
const DEVCONTAINER_COMPOSE_FILE: &str = "spacesuit.compose.yaml";
const DEVCONTAINER_COMPOSE_ENV_FILE: &str = ".env";
const DEVCONTAINER_COMPOSE_SERVICE: &str = "spacesuit";
const DEVCONTAINER_COMPOSE_ENV_MARKER: &str =
    "# Generated by Spacesuit for this managed environment. Do not edit.\n";
const ENVIRONMENT_CONTAINER_SUFFIX_MIN: usize = 6;
const DOCKER_DNS_LABEL_MAX: usize = 63;
const HOST_GATEWAY_NAME: &str = "host.docker.internal";
const HOST_ENGINE_SOURCE: &str = "/var/run/docker.sock";
const HOST_ENGINE_DESTINATION: &str = "/run/spacesuit/host-engine/docker.sock";
const HOST_ENGINE_ENVIRONMENT: &str = "DOCKER_HOST=unix:///run/spacesuit/host-engine/docker.sock";
const RADIO_ATTACHMENT_ROOT: &str = "/run/spacesuit/radio/inbox/";
const RADIO_RESULT_ROOT: &str = "/run/spacesuit/radio/outbox/";
const PRIVATE_ENGINE_STATE_DIRECTORY: &str = "/home/rootless/.local/share/docker";
const PRIVATE_ENGINE_UNUSED_ROOTFUL_DIRECTORY: &str = "/var/lib/docker";
const PRIVATE_ENGINE_RUNTIME_DIRECTORY: &str = "/run/user/1000";
const PRIVATE_ENGINE_PRIMARY_DIRECTORY: &str = "/run/spacesuit/private-engine";
const PRIVATE_ENGINE_SOCKET: &str = "/run/spacesuit/private-engine/docker.sock";
const PRIVATE_ENGINE_DAEMON_SOCKET: &str = "unix:///run/user/1000/docker.sock";
const PRIVATE_ENGINE_ENVIRONMENT: &str =
    "DOCKER_HOST=unix:///run/spacesuit/private-engine/docker.sock";
const POLICY_RESOLVER_ADDRESS: &str = "198.19.0.53";
const OWNED_NETWORK_SUBNET_ATTEMPTS: u16 = 64;
const ADMISSION_SUPERVISOR_PATH: &str = "/usr/local/bin/spacesuit-admission-supervisor";
const AGENT_SESSION_PATH: &str = "/usr/local/bin/spacesuit-agent-session";
const CONTEXT_INJECTOR_PATH: &str = "/usr/local/bin/spacesuit-context-injector";
const CODEX_MANAGED_REQUIREMENTS_PATH: &str = "/etc/codex/requirements.toml";
const CODEX_MANAGED_REQUIREMENTS_STATE: &str = "/var/lib/spacesuit/codex-requirements.sha256";
const MAX_CODEX_MANAGED_REQUIREMENTS_BYTES: usize = 64 * 1024;
const ADMISSION_SUPERVISOR_STATUS: &str = "/run/spacesuit/admission-supervisor";
const ADMISSION_HEARTBEAT: Duration = Duration::from_millis(500);
const ADMISSION_INSPECTION_INTERVAL: Duration = Duration::from_secs(30);
const ADMISSION_OPEN_TIMEOUT: Duration = Duration::from_secs(3);

fn bounded_lifecycle_observation<T, E>(
    mut observe: impl FnMut() -> Result<Option<T>, E>,
    mut wait: impl FnMut(),
) -> Result<Option<T>, E> {
    for attempt in 0..LIFECYCLE_OBSERVATION_ATTEMPTS {
        if let Some(observed) = observe()? {
            return Ok(Some(observed));
        }
        if attempt + 1 < LIFECYCLE_OBSERVATION_ATTEMPTS {
            wait();
        }
    }
    Ok(None)
}
const MAX_PROJECTION_BATCH_FILES: usize = 128;
const MAX_PROJECTION_BATCH_CONTENT_BYTES: usize = 8 * 1024 * 1024;
const CODEX_MANAGED_REQUIREMENTS_SCRIPT: &str = r#"set -eu
action=$1
expected=$2
suffix=$3
target=$4
state=$5
test "$target" = /etc/codex/requirements.toml
test "$state" = /var/lib/spacesuit/codex-requirements.sha256

exists() {
    test -e "$1" || test -L "$1"
}

root_regular() {
    test -f "$1" && test ! -L "$1" && test "$(stat -c %u:%g -- "$1")" = 0:0
}

valid_digest() {
    test "${#1}" -eq 64
    case "$1" in *[!0-9a-f]*) return 1 ;; esac
}

case "$action" in
inspect)
    for parent in /etc /etc/codex /var /var/lib /var/lib/spacesuit; do
        test ! -L "$parent"
        if exists "$parent"; then test -d "$parent"; fi
    done
    if test "$expected" = -; then
        ! exists "$state"
        exit
    fi
    valid_digest "$expected"
    root_regular "$target"
    root_regular "$state"
    test "$(stat -c %a -- "$target")" = 444
    test "$(stat -c %a -- "$state")" = 400
    test "$(wc -c < "$state")" -le 65
    test "$(cat -- "$state")" = "$expected"
    current=$(sha256sum -- "$target")
    test "${current%% *}" = "$expected"
    ;;
present)
    valid_digest "$expected"
    test -d /etc
    test ! -L /etc
    if exists /etc/codex; then
        test -d /etc/codex
        test ! -L /etc/codex
        test "$(stat -c %u:%g -- /etc/codex)" = 0:0
    else
        mkdir -m 0755 -- /etc/codex
    fi
    if exists /var/lib/spacesuit; then
        test -d /var/lib/spacesuit
        test ! -L /var/lib/spacesuit
        test "$(stat -c %u:%g -- /var/lib/spacesuit)" = 0:0
    else
        mkdir -m 0700 -- /var/lib/spacesuit
    fi

    target_exists=0
    state_exists=0
    exists "$target" && target_exists=1
    exists "$state" && state_exists=1
    test "$target_exists" -eq "$state_exists"
    if test "$target_exists" -eq 1; then
        root_regular "$target"
        root_regular "$state"
        stored=$(cat -- "$state")
        valid_digest "$stored"
        current=$(sha256sum -- "$target")
        current=${current%% *}
        test "$current" = "$stored"
    fi

    target_stage=/etc/codex/.requirements.toml.spacesuit-stage-$suffix
    state_stage=/var/lib/spacesuit/.codex-requirements.spacesuit-stage-$suffix
    target_backup=/etc/codex/.requirements.toml.spacesuit-backup-$suffix
    state_backup=/var/lib/spacesuit/.codex-requirements.spacesuit-backup-$suffix
    for path in "$target_stage" "$state_stage" "$target_backup" "$state_backup"; do
        ! exists "$path"
    done
    target_replaced=0
    state_replaced=0
    cleanup_present() {
        code=$?
        trap - EXIT HUP INT TERM
        rm -f -- "$target_stage" "$state_stage"
        if test "$code" -ne 0; then
            if test "$target_replaced" -eq 1; then
                if test "$target_exists" -eq 1; then
                    mv -fT -- "$target_backup" "$target" || true
                else
                    rm -f -- "$target"
                fi
            fi
            if test "$state_replaced" -eq 1; then
                if test "$state_exists" -eq 1; then
                    mv -fT -- "$state_backup" "$state" || true
                else
                    rm -f -- "$state"
                fi
            fi
        fi
        rm -f -- "$target_backup" "$state_backup"
        exit "$code"
    }
    trap cleanup_present EXIT HUP INT TERM
    if test "$target_exists" -eq 1; then
        cp --preserve=mode,ownership -- "$target" "$target_backup"
        cp --preserve=mode,ownership -- "$state" "$state_backup"
    fi
    umask 077
    cat > "$target_stage"
    test "$(wc -c < "$target_stage")" -le 65536
    stage_digest=$(sha256sum -- "$target_stage")
    stage_digest=${stage_digest%% *}
    test "$stage_digest" = "$expected"
    chown 0:0 -- "$target_stage"
    chmod 0444 -- "$target_stage"
    printf '%s\n' "$expected" > "$state_stage"
    chown 0:0 -- "$state_stage"
    chmod 0400 -- "$state_stage"
    mv -fT -- "$target_stage" "$target"
    target_replaced=1
    mv -fT -- "$state_stage" "$state"
    state_replaced=1
    ;;
absent)
    if ! exists "$state"; then
        exit 0
    fi
    root_regular "$state"
    root_regular "$target"
    stored=$(cat -- "$state")
    valid_digest "$stored"
    current=$(sha256sum -- "$target")
    current=${current%% *}
    test "$current" = "$stored"
    target_removed=/etc/codex/.requirements.toml.spacesuit-remove-$suffix
    state_removed=/var/lib/spacesuit/.codex-requirements.spacesuit-remove-$suffix
    ! exists "$target_removed"
    ! exists "$state_removed"
    mv -T -- "$target" "$target_removed"
    if ! mv -T -- "$state" "$state_removed"; then
        mv -T -- "$target_removed" "$target" || true
        exit 1
    fi
    rm -f -- "$target_removed" "$state_removed"
    ;;
*)
    exit 64
    ;;
esac
"#;
const DESKTOP_SSH_HOST_KEY_PROBE_SCRIPT: &str = r#"set -eu
directory=$1
private=$2
public=$3
ancestor=$directory
while [ "$ancestor" != / ] && [ -n "$ancestor" ]; do
  [ ! -L "$ancestor" ] || exit 41
  ancestor=${ancestor%/*}
done
[ ! -e "$directory" ] || [ -d "$directory" ] || exit 41
for key in "$private" "$public"; do
  [ ! -L "$key" ] || exit 41
  [ ! -e "$key" ] || [ -f "$key" ] || exit 41
done
[ -x /usr/bin/ssh-keygen ] || exit 43
[ -f "$private" ] || exit 42
if key=$(/usr/bin/ssh-keygen -y -P '' -f "$private" 2>/dev/null); then
  case "$key" in 'ssh-ed25519 '*) printf '%s\n' "$key";; *) exit 42;; esac
else
  exit 42
fi
"#;

const DESKTOP_SSH_FILE_PUBLISH_SCRIPT: &str = r#"set -eu
target=$1
mode=$2
parent=${target%/*}
stage=$target.spacesuit-staging
test "$parent" != "$target"
test ! -L "$parent"
mkdir -p -m 0700 -- "$parent"
test -d "$parent"
test ! -L "$target"
rm -f -- "$stage"
umask 077
cat > "$stage"
chmod "$mode" -- "$stage"
mv -fT -- "$stage" "$target"
"#;
const APP_SERVER_PROXY_SCRIPT: &str = r#"set -eu
runtime=$1
expected_pid=$2
socket=$3
test "$runtime" = /opt/spacesuit/codex-package/bin/codex
case "$expected_pid" in *[!0-9]*|'') exit 1 ;; esac
test -S "$socket"
expected="$runtime app-server --listen unix://$socket"
ps --no-headers -p "$expected_pid" -o args | grep --fixed-strings --line-regexp --quiet -- "$expected"
test "$(ps --no-headers -eo args | grep --fixed-strings --line-regexp --count -- "$expected")" -eq 1
exec "$runtime" app-server proxy --sock "$socket"
"#;
// Process names remain observable across UIDs without ptrace capabilities.
// A live official Codex/helper name vetoes updates; it grants no authority.
const CODEX_QUIESCENCE_SCRIPT: &str = r#"set -eu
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
const CODEX_UPDATE_SCRIPT: &str = r#"set -eu
release=$1
target_triple=$2
architecture=$3
expected_digest=$4
target_name=$5
suffix=$6
quiescence=$7
root=/opt/spacesuit
active=$root/codex-package
target=$root/$target_name
stage=$root/.codex-update-$suffix
archive=/tmp/spacesuit-codex-update-$suffix.tar.gz
link=$root/.codex-link-$suffix

/bin/sh -c "$quiescence"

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
    'codex-resources/bwrap' \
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
test "$package_members" = "$core_members" \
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
    "$stage/codex-resources/bwrap" \
    "$stage/codex-resources/zsh/bin/zsh"
if test -f "$stage/codex-resources/voice/bin/codex-voice-host"; then
    chmod 0555 "$stage/codex-resources/voice/bin/codex-voice-host"
fi

/bin/sh -c "$quiescence"
publication_started=true
if test -e "$target" || test -L "$target"; then
    test ! -L "$target"
    test -d "$target"
    test "$(readlink "$active")" != "$target_name"
    chmod -R u+w -- "$target"
    rm -rf -- "$target"
fi
mv -T -- "$stage" "$target"
ln -s -- "$target_name" "$link"
mv -Tf -- "$link" "$active"

for old in "$root"/codex-package-runtime-*; do
    test "$old" = "$target" && continue
    test ! -L "$old"
    test -d "$old" || continue
    chmod -R u+w -- "$old"
    rm -rf -- "$old"
done
"#;
const PROJECTION_PUBLISH_SCRIPT: &str = r#"set -eu
target=$1
staging=$2
parent=$3
mode=$4
expected=$5
shift 5
cleanup() { rm -f -- "$staging"; }
trap cleanup EXIT HUP INT TERM
for ancestor do
    test ! -L "$ancestor"
done
mkdir -p -- "$parent"
for ancestor do
    test ! -L "$ancestor"
    test -d "$ancestor"
done
umask 077
dd "of=$staging" bs=65536 status=none conv=fsync,excl oflag=nofollow
test ! -L "$staging"
test -f "$staging"
chmod "$mode" "$staging"
actual=$(sha256sum -- "$staging")
actual=${actual%% *}
test "$actual" = "$expected"
test "$(stat -c %a -- "$staging")" = "$mode"
mv --force --no-target-directory -- "$staging" "$target"
trap - EXIT HUP INT TERM
"#;
const AUTHENTICATION_COMPARE_SCRIPT: &str = r#"set -eu
target=$1
shift
for ancestor do
    test ! -L "$ancestor"
    if ! test -e "$ancestor"; then
        cat > /dev/null
        printf 'different\n'
        exit 0
    fi
    test -d "$ancestor"
done
test ! -L "$target"
if ! test -e "$target"; then
    cat > /dev/null
    printf 'different\n'
    exit 0
fi
test -f "$target"
test "$(stat -c %u:%a -- "$target")" = "$(id -u):600"
before=$(stat -c '%d:%i:%s:%y:%z:%f:%u:%g' -- "$target")
result=0
cmp -s -- "$target" - || result=$?
cat > /dev/null
test "$result" -le 1
test "$before" = "$(stat -c '%d:%i:%s:%y:%z:%f:%u:%g' -- "$target")"
for ancestor do
    test ! -L "$ancestor"
    test -d "$ancestor"
done
if test "$result" -eq 0; then
    printf 'same\n'
else
    printf 'different\n'
fi
"#;
const AUTHENTICATION_PUBLISH_SCRIPT: &str = r#"set -eu
target=$1
staging=$2
parent=$3
expected=$4
shift 4
cleanup() { rm -f -- "$staging"; }
trap cleanup EXIT HUP INT TERM
for ancestor do
    test ! -L "$ancestor"
done
mkdir -p -- "$parent"
for ancestor do
    test ! -L "$ancestor"
    test -d "$ancestor"
done
chmod 0700 -- "$parent"
umask 077
dd "of=$staging" bs=65536 status=none conv=fsync,excl oflag=nofollow
test ! -L "$staging"
test -f "$staging"
chmod 0600 -- "$staging"
actual=$(sha256sum -- "$staging")
actual=${actual%% *}
test "$actual" = "$expected"
test "$(stat -c %a -- "$staging")" = 600
mv --force --no-target-directory -- "$staging" "$target"
trap - EXIT HUP INT TERM
"#;
const PROJECTION_BATCH_PUBLISH_SCRIPT: &str = r#"set -eu
batch=$1
count=$2
suffix=$3
shift 3
current_staging=
cleanup() {
    if [ -n "$current_staging" ]; then
        rm -f -- "$current_staging"
    fi
    rm -rf -- "$batch"
}
trap cleanup EXIT HUP INT TERM
mkdir --mode=0700 -- "$batch"
tar --extract --file - --directory "$batch" --no-same-owner --no-same-permissions
test "$(find "$batch" -mindepth 1 -maxdepth 1 | wc -l)" -eq "$count"
index=0
while [ "$index" -lt "$count" ]; do
    target=$1
    mode=$2
    expected=$3
    shift 3
    source=$batch/$index
    test ! -L "$source"
    test -f "$source"
    actual=$(sha256sum -- "$source")
    actual=${actual%% *}
    test "$actual" = "$expected"
    parent=${target%/*}
    if [ -z "$parent" ]; then parent=/; fi
    ancestor=$parent
    while [ "$ancestor" != / ]; do
        test ! -L "$ancestor"
        ancestor=${ancestor%/*}
        if [ -z "$ancestor" ]; then ancestor=/; fi
    done
    mkdir -p -- "$parent"
    ancestor=$parent
    while [ "$ancestor" != / ]; do
        test ! -L "$ancestor"
        test -d "$ancestor"
        ancestor=${ancestor%/*}
        if [ -z "$ancestor" ]; then ancestor=/; fi
    done
    current_staging=$target.spacesuit-staging-$suffix
    umask 077
    dd "if=$source" "of=$current_staging" bs=65536 status=none conv=fsync,excl oflag=nofollow
    test ! -L "$current_staging"
    test -f "$current_staging"
    chmod "$mode" "$current_staging"
    actual=$(sha256sum -- "$current_staging")
    actual=${actual%% *}
    test "$actual" = "$expected"
    test "$(stat -c %a -- "$current_staging")" = "$mode"
    mv --force --no-target-directory -- "$current_staging" "$target"
    current_staging=
    index=$((index + 1))
done
test "$#" -eq 0
rm -rf -- "$batch"
trap - EXIT HUP INT TERM
"#;

#[derive(Clone, Debug, Eq, PartialEq)]
struct CommandOutput {
    exit_code: Option<i32>,
    stdout: Vec<u8>,
    stderr: Vec<u8>,
}

/// One bounded, stable direct child read from a fixed Radio result drop. User
/// bytes are intentionally not debug-printable.
pub struct DockerResultFile {
    pub display_name: String,
    pub bytes: Vec<u8>,
    pub content_digest: Digest,
}

struct SensitiveArchive(Zeroizing<Vec<u8>>);

impl SensitiveArchive {
    fn with_capacity(capacity: usize) -> Self {
        Self(Zeroizing::new(Vec::with_capacity(capacity)))
    }

    fn into_inner(self) -> Zeroizing<Vec<u8>> {
        self.0
    }
}

impl Write for SensitiveArchive {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0.write(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.0.flush()
    }
}

struct PublishedProjection {
    projection_id: Id,
    target_claim_id_digest: Digest,
    target_path: String,
    source_version: spacesuit_core::projections::SourceVersion,
}

struct PendingContextPublication {
    projection_id: Id,
    source_identity: Digest,
    source_version: spacesuit_core::projections::SourceVersion,
}

struct ContextAssignment {
    source_identity: Digest,
    target: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct DockerResultFileStat {
    byte_length: u64,
    device: u64,
    inode: u64,
    links: u64,
    uid: u64,
    gid: u64,
    mode: u32,
    modified: String,
    changed: String,
}

trait CommandRunner: Send {
    fn run(&mut self, arguments: &[String]) -> Result<CommandOutput, ()>;

    fn transfer_archive(&mut self, _source: &[String], _destination: &[String]) -> Result<(), ()> {
        Err(())
    }

    fn run_with_input(
        &mut self,
        _arguments: &[String],
        _input: Vec<u8>,
    ) -> Result<CommandOutput, ()> {
        Err(())
    }

    fn run_with_secret(
        &mut self,
        _arguments: &[String],
        _input: SecretBytes,
    ) -> Result<CommandOutput, ()> {
        Err(())
    }

    fn run_with_environment(
        &mut self,
        _arguments: &[String],
        _environment: &[ProjectionEnvironment],
    ) -> Result<CommandOutput, ()> {
        Err(())
    }

    fn run_with_input_and_environment(
        &mut self,
        _arguments: &[String],
        _input: Vec<u8>,
        _environment: &[ProjectionEnvironment],
    ) -> Result<CommandOutput, ()> {
        Err(())
    }

    fn run_with_secret_environment(
        &mut self,
        _arguments: &[String],
        _name: &str,
        _value: &SecretBytes,
    ) -> Result<CommandOutput, ()> {
        Err(())
    }
}

struct NativeDockerRunner;

pub struct DockerProxyConnection {
    child: Child,
}

impl DockerProxyConnection {
    pub(crate) fn from_child(child: Child) -> Self {
        Self { child }
    }

    pub fn take_stdin(&mut self) -> Option<ChildStdin> {
        self.child.stdin.take()
    }

    pub fn take_stdout(&mut self) -> Option<ChildStdout> {
        self.child.stdout.take()
    }

    pub fn take_stderr(&mut self) -> Option<ChildStderr> {
        self.child.stderr.take()
    }

    pub fn try_wait(&mut self) -> std::io::Result<Option<ExitStatus>> {
        self.child.try_wait()
    }

    pub fn terminate(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Drop for DockerProxyConnection {
    fn drop(&mut self) {
        self.terminate();
    }
}

impl CommandRunner for NativeDockerRunner {
    fn transfer_archive(&mut self, source: &[String], destination: &[String]) -> Result<(), ()> {
        let mut source = DockerProxyConnection {
            child: native_docker_command(source)?
                .spawn_piped()
                .map_err(|_| ())?,
        };
        let mut destination = DockerProxyConnection {
            child: native_docker_command(destination)?
                .spawn_piped()
                .map_err(|_| ())?,
        };
        drop(source.take_stdin());
        let mut input = source.take_stdout().ok_or(())?;
        let mut output = destination.take_stdin().ok_or(())?;
        let source_errors = drain_admission_output(source.take_stderr().ok_or(())?);
        let destination_errors = drain_admission_output(destination.take_stderr().ok_or(())?);
        let destination_output = drain_admission_output(destination.take_stdout().ok_or(())?);
        let copied = thread::spawn(move || {
            let mut buffer = Zeroizing::new([0_u8; 64 * 1024]);
            loop {
                let count = input.read(&mut buffer[..])?;
                if count == 0 {
                    return Ok::<_, io::Error>(());
                }
                output.write_all(&buffer[..count])?;
            }
        });
        let deadline = Instant::now() + Duration::from_secs(30 * 60);
        let succeeded = loop {
            match (source.try_wait(), destination.try_wait()) {
                (Ok(Some(left)), Ok(Some(right))) => break left.success() && right.success(),
                (Err(_), _) | (_, Err(_)) => break false,
                (Ok(Some(status)), _) | (_, Ok(Some(status))) if !status.success() => break false,
                _ if Instant::now() >= deadline => break false,
                _ => thread::sleep(Duration::from_millis(20)),
            }
        };
        if !succeeded {
            source.terminate();
            destination.terminate();
        }
        let copied = copied.join().is_ok_and(|result| result.is_ok());
        let drained = [
            source_errors.join(),
            destination_errors.join(),
            destination_output.join(),
        ]
        .into_iter()
        .all(|result| result.is_ok());
        if succeeded && copied && drained {
            Ok(())
        } else {
            Err(())
        }
    }

    fn run(&mut self, arguments: &[String]) -> Result<CommandOutput, ()> {
        // Resource inspection must terminate even when the engine stalls.
        // Reuse the supervised, bounded capture used by the input probes.
        if arguments.get(2..4).is_some_and(|command| {
            matches!(command[0].as_str(), "container" | "volume" | "network")
                && matches!(command[1].as_str(), "ls" | "inspect")
        }) {
            return self.run_with_input(arguments, Vec::new());
        }
        let outcome = native_docker_command(arguments)?.run().map_err(|_| ())?;
        if outcome.stdout_truncated || outcome.stderr_truncated {
            return Err(());
        }
        Ok(command_output(outcome))
    }

    fn run_with_secret(
        &mut self,
        arguments: &[String],
        input: SecretBytes,
    ) -> Result<CommandOutput, ()> {
        let limits = SupervisionLimits::new(64 * 1024, 64 * 1024, Duration::from_secs(30))
            .map_err(|_| ())?;
        let outcome = native_docker_command(arguments)?
            .run_supervised_secret(input.into_zeroizing(), limits, CancellationToken::default())
            .map_err(|_| ())?;
        if outcome.termination != SupervisedTermination::Natural {
            return Err(());
        }
        let exit_code = match outcome.process {
            NativeProcessTermination::Exit { exit_code } => i32::try_from(exit_code).ok(),
            NativeProcessTermination::Signal { .. } => None,
        };
        Ok(CommandOutput {
            exit_code,
            stdout: outcome.stdout,
            stderr: outcome.stderr,
        })
    }

    fn run_with_input(
        &mut self,
        arguments: &[String],
        input: Vec<u8>,
    ) -> Result<CommandOutput, ()> {
        let limits = SupervisionLimits::new(1024 * 1024, 1024 * 1024, Duration::from_secs(30))
            .map_err(|_| ())?;
        let outcome = native_docker_command(arguments)?
            .run_supervised(Some(input), limits, CancellationToken::default())
            .map_err(|_| ())?;
        if outcome.termination != SupervisedTermination::Natural {
            return Err(());
        }
        let exit_code = match outcome.process {
            NativeProcessTermination::Exit { exit_code } => i32::try_from(exit_code).ok(),
            NativeProcessTermination::Signal { .. } => None,
        };
        Ok(CommandOutput {
            exit_code,
            stdout: outcome.stdout,
            stderr: outcome.stderr,
        })
    }

    fn run_with_environment(
        &mut self,
        arguments: &[String],
        environment: &[ProjectionEnvironment],
    ) -> Result<CommandOutput, ()> {
        let mut command = native_docker_command(arguments)?;
        for binding in environment {
            command = binding.expose(|value| command.env(binding.name(), value));
        }
        let outcome = command.run().map_err(|_| ())?;
        if outcome.stdout_truncated || outcome.stderr_truncated {
            return Err(());
        }
        Ok(command_output(outcome))
    }

    fn run_with_input_and_environment(
        &mut self,
        arguments: &[String],
        input: Vec<u8>,
        environment: &[ProjectionEnvironment],
    ) -> Result<CommandOutput, ()> {
        let mut command = native_docker_command(arguments)?;
        for binding in environment {
            command = binding.expose(|value| command.env(binding.name(), value));
        }
        let limits = SupervisionLimits::new(1024 * 1024, 1024 * 1024, Duration::from_secs(30))
            .map_err(|_| ())?;
        let outcome = command
            .run_supervised(Some(input), limits, CancellationToken::default())
            .map_err(|_| ())?;
        if outcome.termination != SupervisedTermination::Natural {
            return Err(());
        }
        let exit_code = match outcome.process {
            NativeProcessTermination::Exit { exit_code } => i32::try_from(exit_code).ok(),
            NativeProcessTermination::Signal { .. } => None,
        };
        Ok(CommandOutput {
            exit_code,
            stdout: outcome.stdout,
            stderr: outcome.stderr,
        })
    }

    fn run_with_secret_environment(
        &mut self,
        arguments: &[String],
        name: &str,
        value: &SecretBytes,
    ) -> Result<CommandOutput, ()> {
        let command = native_docker_command(arguments)?;
        let command = value.expose(|bytes| {
            let value = std::str::from_utf8(bytes).map_err(|_| ())?;
            Ok::<_, ()>(command.env(name, value))
        })?;
        let outcome = command.run().map_err(|_| ())?;
        if outcome.stdout_truncated || outcome.stderr_truncated {
            return Err(());
        }
        Ok(command_output(outcome))
    }
}

fn native_docker_command(arguments: &[String]) -> Result<NativeCommand, ()> {
    let mut command = NativeCommand::new("docker")
        .map_err(|_| ())?
        .args(arguments.iter().map(String::as_str));
    for name in [
        "PATH",
        "PATHEXT",
        "SystemRoot",
        "WINDIR",
        "USERPROFILE",
        "HOME",
        "TEMP",
        "TMP",
        "ProgramData",
        "ProgramFiles",
        "ProgramFiles(x86)",
        "ProgramW6432",
        "LOCALAPPDATA",
        "APPDATA",
        "DOCKER_CONFIG",
        "DOCKER_CLI_PLUGIN_EXTRA_DIRS",
    ] {
        if let Some(value) = std::env::var_os(name) {
            command = command.env(name, value);
        }
    }
    Ok(command)
}

fn docker_host_path_argument(path: &Path) -> Option<String> {
    let value = path.to_str()?;
    // A Linux Controller can consume a binding published by a Windows client.
    // Normalize the source's syntax, independent of this process's host OS.
    if let Some(unc) = value.strip_prefix("\\\\?\\UNC\\") {
        return Some(format!("\\\\{unc}"));
    }
    if let Some(local) = value.strip_prefix("\\\\?\\") {
        return Some(local.to_owned());
    }
    Some(value.to_owned())
}

fn command_output(outcome: NativeProcessOutcome) -> CommandOutput {
    CommandOutput {
        exit_code: outcome.exit_code,
        stdout: outcome.stdout,
        stderr: outcome.stderr,
    }
}

/// The bounded Docker lifecycle implemented by WP-005. It always invokes the
/// native Docker CLI with an explicit context and never accepts a socket,
/// host path, build context, or ambient provider selection.
pub struct DockerFoundationProvider {
    target: DockerTarget,
    execution_context: Id,
    mounted_engine: bool,
    runner: Box<dyn CommandRunner>,
    nvidia_gpu_support: Option<bool>,
    workspace_https_credential: Option<WorkspaceHttpsCredential>,
    workspace_ssh_credential: Option<WorkspaceSshCredential>,
    workspace_checkpoint: Option<WorkspacePlan>,
    pending_network_admissions: BTreeMap<String, PendingNetworkAdmission>,
    active_network_admissions: BTreeMap<String, ActiveNetworkAdmission>,
    borrowed_network_admissions: BTreeMap<String, Digest>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum DockerRadioHubAttachmentRestoreOutcome {
    Complete,
    Stale,
}

/// One local archive export for a single already-inspected Docker workspace.
/// The destination path remains in this host adapter and never enters the
/// host-control contract.
pub struct DockerWorkspaceExporter {
    provider: DockerFoundationProvider,
    resources: DockerResourceSet,
    destination: PathBuf,
}

impl DockerWorkspaceExporter {
    pub fn new(
        target: DockerTarget,
        resources: DockerResourceSet,
        destination: impl Into<PathBuf>,
    ) -> Result<Self, HostControlError> {
        let destination = destination.into();
        if target.fingerprint() != &resources.target_fingerprint || !destination.is_absolute() {
            return Err(HostControlError::invalid(
                "Docker export requires matching resources and an absolute destination",
            ));
        }
        let file_name = destination.file_name().ok_or_else(|| {
            HostControlError::invalid("Docker export destination must name one archive file")
        })?;
        let parent = destination.parent().ok_or_else(|| {
            HostControlError::invalid("Docker export destination has no parent directory")
        })?;
        let parent = fs::canonicalize(parent).map_err(|_| {
            HostControlError::invalid("Docker export destination parent is unavailable")
        })?;
        if !parent.is_dir() {
            return Err(HostControlError::invalid(
                "Docker export destination parent is not a directory",
            ));
        }
        let destination = parent.join(file_name);
        if destination.exists() {
            return Err(HostControlError::invalid(
                "Docker export destination already exists",
            ));
        }
        Ok(Self {
            provider: DockerFoundationProvider::new(target),
            resources,
            destination,
        })
    }

    fn archive(&self) -> Result<Digest, HostControlError> {
        let file_name = self
            .destination
            .file_name()
            .ok_or_else(|| HostControlError::invalid("Docker export destination is invalid"))?;
        let mut stage_name = file_name.to_os_string();
        stage_name.push(format!(".spacesuit-partial-{}", std::process::id()));
        let stage = self.destination.with_file_name(stage_name);
        let mut file = OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&stage)
            .map_err(|_| HostControlError::invalid("Docker export staging file is unavailable"))?;
        let arguments = vec![
            "--context".to_owned(),
            self.provider.target.context().to_owned(),
            "container".to_owned(),
            "cp".to_owned(),
            format!("{}:/workspace/.", self.resources.container_name),
            "-".to_owned(),
        ];
        let mut child = match native_docker_command(&arguments)
            .and_then(|command| command.spawn_piped().map_err(|_| ()))
        {
            Ok(child) => child,
            Err(()) => {
                let _ = fs::remove_file(&stage);
                return Err(HostControlError::provider_unavailable());
            }
        };
        drop(child.stdin.take());
        let mut stdout = child.stdout.take().ok_or_else(|| {
            let _ = fs::remove_file(&stage);
            HostControlError::provider_unavailable()
        })?;
        let stderr = child.stderr.take().ok_or_else(|| {
            let _ = child.kill();
            let _ = child.wait();
            let _ = fs::remove_file(&stage);
            HostControlError::provider_unavailable()
        })?;
        let stderr_worker = drain_admission_output(stderr);
        let mut hasher = Sha256::new();
        let mut buffer = [0_u8; 64 * 1024];
        let copied = (|| -> io::Result<()> {
            loop {
                let length = stdout.read(&mut buffer)?;
                if length == 0 {
                    break;
                }
                file.write_all(&buffer[..length])?;
                hasher.update(&buffer[..length]);
            }
            file.sync_all()
        })();
        if copied.is_err() {
            let _ = child.kill();
        }
        let status = child.wait();
        let _ = stderr_worker.join();
        drop(file);
        if copied.is_err() || status.is_err() || status.is_ok_and(|status| !status.success()) {
            let _ = fs::remove_file(&stage);
            return Err(HostControlError::provider_unavailable());
        }
        if fs::hard_link(&stage, &self.destination).is_err() {
            let _ = fs::remove_file(&stage);
            return Err(HostControlError::invalid(
                "Docker export destination could not be published without overwrite",
            ));
        }
        if fs::remove_file(&stage).is_err() {
            return Err(HostControlError::partial_state());
        }
        let mut value = String::with_capacity(71);
        value.push_str("sha256:");
        for byte in hasher.finalize() {
            write!(&mut value, "{byte:02x}")
                .map_err(|_| HostControlError::provider_contract_mismatch())?;
        }
        Digest::try_from(value).map_err(|_| HostControlError::provider_contract_mismatch())
    }

    fn git_output(&mut self, arguments: &[&str]) -> Option<String> {
        if self.resources.volume_name.is_none() {
            let read = |provider: &mut DockerFoundationProvider, path: &str, limit| {
                provider
                    .read_container_file(&self.resources, path, limit)
                    .ok()
                    .and_then(|bytes| String::from_utf8(bytes).ok())
            };
            let head = read(&mut self.provider, "/workspace/.git/HEAD", 4096)?;
            let head = head.trim();
            let reference = head.strip_prefix("ref: ");
            if arguments == ["symbolic-ref", "--quiet", "--short", "HEAD"] {
                return reference
                    .and_then(|name| name.strip_prefix("refs/heads/"))
                    .map(str::to_owned);
            }
            if arguments != ["rev-parse", "--verify", "HEAD"] {
                return None;
            }
            let Some(reference) = reference else {
                return Some(head.to_owned());
            };
            if !reference.starts_with("refs/")
                || reference
                    .split('/')
                    .any(|part| part.is_empty() || part == "." || part == "..")
                || reference.chars().any(char::is_control)
                || reference.contains('\\')
            {
                return None;
            }
            if let Some(commit) = read(
                &mut self.provider,
                &format!("/workspace/.git/{reference}"),
                4096,
            ) {
                return Some(commit.trim().to_owned());
            }
            return read(
                &mut self.provider,
                "/workspace/.git/packed-refs",
                1024 * 1024,
            )?
            .lines()
            .find_map(|line| {
                line.split_once(' ')
                    .filter(|(_, name)| *name == reference)
                    .map(|(commit, _)| commit.to_owned())
            });
        }
        let mount = format!(
            "type=volume,src={},dst=/workspace,readonly",
            self.resources.volume_name.as_deref()?
        );
        let mut command = vec![
            "--context".to_owned(),
            self.provider.target.context().to_owned(),
            "run".to_owned(),
            "--rm".to_owned(),
            "--network".to_owned(),
            "none".to_owned(),
            "--read-only".to_owned(),
            "--mount".to_owned(),
            mount,
            "--user".to_owned(),
            self.resources.runtime_user.to_string(),
            "--entrypoint".to_owned(),
            "/usr/bin/git".to_owned(),
            self.resources.image.as_str().to_owned(),
            "-c".to_owned(),
            "safe.directory=/workspace".to_owned(),
            "-C".to_owned(),
            "/workspace".to_owned(),
        ];
        command.extend(arguments.iter().map(|argument| (*argument).to_owned()));
        let output = self.provider.runner.run(&command).ok()?;
        if output.exit_code != Some(0) || output.stdout.len() > 4096 {
            return None;
        }
        let value = std::str::from_utf8(&output.stdout).ok()?.trim();
        (!value.is_empty() && !value.chars().any(char::is_control)).then(|| value.to_owned())
    }
}

impl ExportExecutor for DockerWorkspaceExporter {
    fn export_if_owned(
        &mut self,
        preview: &ExportPreview,
    ) -> Result<ExportReceipt, HostControlError> {
        require_exact_ownership(
            self.resources.workspace_ownership(),
            &preview.workspace_ownership,
        )?;
        let observed = self
            .provider
            .observe_recorded(&self.resources)
            .map_err(|_| HostControlError::provider_contract_mismatch())?;
        require_exact_ownership(&preview.workspace_ownership, observed.workspace_ownership())?;
        let head_ref = self
            .git_output(&["symbolic-ref", "--quiet", "--short", "HEAD"])
            .unwrap_or_else(|| "HEAD".to_owned());
        let head_commit = self
            .git_output(&["rev-parse", "--verify", "HEAD"])
            .filter(|value| {
                value.len() == 40 && value.bytes().all(|byte| byte.is_ascii_hexdigit())
            });
        let content_digest = self.archive()?;
        let suffix = &preview.preview_digest.as_str()[7..39];
        Ok(ExportReceipt {
            schema: "spacesuit.export-receipt/v1".to_owned(),
            preview_digest: preview.preview_digest.clone(),
            ownership: preview.workspace_ownership.clone(),
            export: WorkspaceExport {
                export_id: format!("export-{suffix}"),
                workspace_id: preview.workspace_ownership.resource_id.to_string(),
                head_ref,
                unborn: head_commit.is_none(),
                head_commit,
                content_digest,
                created_at: current_timestamp(),
                destination_kind: ExportDestinationKind::Archive,
            },
        })
    }
}

struct WorkspaceHttpsCredential {
    handle: Id,
    host: String,
    authorization_header: SecretBytes,
}

struct WorkspaceSshCredential {
    handle: Id,
    host: String,
    private_key: SecretBytes,
    known_hosts: SecretBytes,
}

#[derive(Clone)]
struct PendingNetworkAdmission {
    request: EnsureNetworkedWorkspaceRequest,
    expected: ExpectedWorkspace,
    workspace: DockerNetworkedWorkspace,
}

struct ActiveNetworkAdmission {
    permit: AdmissionPermit,
    epoch: String,
    healthy: Arc<AtomicBool>,
    stopping: Arc<AtomicBool>,
    worker: Option<thread::JoinHandle<()>>,
}

impl ActiveNetworkAdmission {
    fn is_healthy(&self) -> bool {
        self.permit.is_active() && self.healthy.load(Ordering::Acquire)
    }
}

impl Drop for ActiveNetworkAdmission {
    fn drop(&mut self) {
        self.permit.revoke();
        self.stopping.store(true, Ordering::Release);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

fn pending_timestamp(
    value: &spacesuit_core::network_control::Timestamp,
) -> Result<Timestamp, ProviderFailure> {
    value.as_str().parse().map_err(|_| provider_contract())
}

fn declared_dns_destination(policy: &NetworkPolicyPlan, destination: &DnsName) -> bool {
    policy.input.routes.iter().any(|route| {
        matches!(
            route,
            NetworkRoute::Transport(route)
                if matches!(&route.destination, Destination::DnsName { value } if value == destination)
        )
    }) || policy
        .input
        .codex_egress
        .routes()
        .iter()
        .any(|route| &route.destination_dns_name == destination)
}

fn start_admission_heartbeat(
    target: DockerTarget,
    execution_context: &str,
    pending: PendingNetworkAdmission,
    permit: AdmissionPermit,
    service_health: HostPolicyServiceHealth,
) -> Result<ActiveNetworkAdmission, ProviderFailure> {
    let container_name = &pending.workspace.resources.container_name;
    let epoch = pending.request.admission.admission_nonce_digest.to_string();
    let arguments = strings([
        "--context",
        execution_context,
        "container",
        "attach",
        "--sig-proxy=false",
        container_name.as_str(),
    ]);
    let mut child = native_docker_command(&arguments)
        .map_err(|_| provider_contract())?
        .spawn_piped()
        .map_err(|_| ProviderFailure {
            retryable: true,
            may_have_mutated: false,
        })?;
    let mut stdin = child.stdin.take().ok_or_else(provider_contract)?;
    let stdout = child.stdout.take().ok_or_else(provider_contract)?;
    let stderr = child.stderr.take().ok_or_else(provider_contract)?;
    let healthy = Arc::new(AtomicBool::new(true));
    let stopping = Arc::new(AtomicBool::new(false));
    let worker_healthy = Arc::clone(&healthy);
    let worker_stopping = Arc::clone(&stopping);
    let worker_permit = permit.clone();
    let worker_epoch = epoch.clone();
    let private_engine_name = pending
        .workspace
        .resources
        .private_engine
        .as_ref()
        .map(|engine| engine.container_name.clone());
    let execution_context = execution_context.to_owned();
    let worker = thread::spawn(move || {
        let stdout_reader = drain_admission_output(stdout);
        let stderr_reader = drain_admission_output(stderr);
        // Inspect off the heartbeat thread: Docker latency must not starve the
        // three-second lease. At most one bounded inspection is in flight.
        let mut inspection: Option<thread::JoinHandle<Result<(), ProviderFailure>>> = None;
        let mut inspection_deadline = Instant::now() + ADMISSION_INSPECTION_INTERVAL;
        let mut connected = write_admission_line(&mut stdin, "open", &worker_epoch).is_ok();
        while connected
            && !worker_stopping.load(Ordering::Acquire)
            && worker_permit.is_active()
            && service_health.is_healthy()
        {
            thread::sleep(ADMISSION_HEARTBEAT);
            connected = child.try_wait().is_ok_and(|status| status.is_none())
                && write_admission_line(&mut stdin, "heartbeat", &worker_epoch).is_ok();
            if inspection.as_ref().is_some_and(|job| job.is_finished()) {
                connected &= inspection
                    .take()
                    .unwrap()
                    .join()
                    .is_ok_and(|result| result.is_ok());
                inspection_deadline = Instant::now() + ADMISSION_INSPECTION_INTERVAL;
            } else if Instant::now() >= inspection_deadline {
                if inspection.is_some() {
                    connected = false;
                } else {
                    let mut inspector = DockerFoundationProvider::new(target.clone());
                    inspector.execution_context = Id::new(execution_context.clone()).unwrap();
                    let pending = pending.clone();
                    inspection = Some(thread::spawn(move || {
                        inspector.verify_active_network_inventory(&pending)
                    }));
                    inspection_deadline = Instant::now() + ADMISSION_INSPECTION_INTERVAL;
                }
            }
        }
        if child.try_wait().is_ok_and(|status| status.is_none()) {
            let _ = write_admission_line(&mut stdin, "close", &worker_epoch);
        }
        worker_permit.revoke();
        worker_healthy.store(false, Ordering::Release);
        drop(stdin);
        let deadline = Instant::now() + Duration::from_secs(1);
        while Instant::now() < deadline {
            match child.try_wait() {
                Ok(Some(_)) => break,
                Ok(None) => thread::sleep(Duration::from_millis(20)),
                Err(_) => break,
            }
        }
        if child.try_wait().is_ok_and(|status| status.is_none()) {
            let _ = child.kill();
        }
        let _ = child.wait();
        let _ = stdout_reader.join();
        let _ = stderr_reader.join();
        if let Some(private_engine_name) = private_engine_name {
            let arguments = strings([
                "--context",
                execution_context.as_str(),
                "container",
                "stop",
                "--time",
                "10",
                private_engine_name.as_str(),
            ]);
            if let Ok(command) = native_docker_command(&arguments) {
                let _ = command.run();
            }
        }
        if let Some(inspection) = inspection {
            let _ = inspection.join();
        }
    });
    Ok(ActiveNetworkAdmission {
        permit,
        epoch,
        healthy,
        stopping,
        worker: Some(worker),
    })
}

fn write_admission_line(stdin: &mut ChildStdin, command: &str, epoch: &str) -> io::Result<()> {
    writeln!(stdin, "{command} {epoch}")?;
    stdin.flush()
}

fn drain_admission_output<R: Read + Send + 'static>(mut reader: R) -> thread::JoinHandle<()> {
    thread::spawn(move || {
        let _ = io::copy(&mut reader, &mut io::sink());
    })
}

impl DockerFoundationProvider {
    #[must_use]
    pub fn new(target: DockerTarget) -> Self {
        let execution_context = Id::new(target.context()).expect("Docker target context is an ID");
        Self {
            target,
            execution_context,
            mounted_engine: false,
            runner: Box::new(NativeDockerRunner),
            nvidia_gpu_support: None,
            workspace_https_credential: None,
            workspace_ssh_credential: None,
            workspace_checkpoint: None,
            pending_network_admissions: BTreeMap::new(),
            active_network_admissions: BTreeMap::new(),
            borrowed_network_admissions: BTreeMap::new(),
        }
    }

    /// Use a controller-mounted engine socket while retaining the logical
    /// host target identity embedded in provisioned resources.
    #[must_use]
    pub fn new_for_mounted_engine(target: DockerTarget) -> Self {
        let mut provider = Self::new(target);
        provider.execution_context = Id::new("default").expect("default is a valid context ID");
        provider.mounted_engine = true;
        provider
    }

    #[must_use]
    pub fn target(&self) -> &DockerTarget {
        &self.target
    }

    /// Docker Desktop's Windows aliases can create missing bind sources even
    /// with --mount. Retain the WSL2 engine path instead, so a later launch
    /// checks the source without that host-path creation behavior. Native
    /// preparation and existing environments retain their original host paths.
    pub fn runtime_live_source(&self, source: &str) -> Result<String, HostControlError> {
        let source = docker_host_path_argument(Path::new(source))
            .ok_or_else(|| HostControlError::invalid("runtime live source is invalid"))?;
        let bytes = source.as_bytes();
        if self.target.product() == DockerProduct::DockerDesktop
            && bytes.len() >= 3
            && bytes[0].is_ascii_alphabetic()
            && bytes[1] == b':'
            && matches!(bytes[2], b'/' | b'\\')
        {
            return Ok(format!(
                "/run/desktop/mnt/host/{}/{}",
                char::from(bytes[0].to_ascii_lowercase()),
                source[3..].replace('\\', "/")
            ));
        }
        if !source.starts_with('/') {
            return Err(HostControlError::invalid(
                "runtime live source requires a supported engine binding",
            ));
        }
        Ok(source)
    }

    /// Prepare only bindings supported by the selected engine. Unsupported
    /// host aliases remain explicit so capability checking reports HostDependent;
    /// registration does not remove their existing native launch support.
    pub fn resolve_runtime_live_sources(
        &mut self,
        publication: &mut spacesuit_core::runtime_control::PreparedProjectPublication,
    ) -> Result<(), HostControlError> {
        if publication
            .definition()
            .live_bindings
            .iter()
            .any(|binding| !binding.source().starts_with('/'))
        {
            let output = self
                .runtime_input_command(
                    strings(["info", "--format", "{{json .KernelVersion}}"]),
                    false,
                )
                .map_err(|_| {
                    HostControlError::invalid("runtime engine binding observation failed")
                })?;
            if output.exit_code != Some(0) {
                return Err(HostControlError::invalid(
                    "runtime engine binding observation failed",
                ));
            }
            let kernel: String = serde_json::from_slice(&output.stdout).map_err(|_| {
                HostControlError::invalid("runtime engine binding observation is invalid")
            })?;
            if !kernel
                .to_ascii_lowercase()
                .contains("microsoft-standard-wsl2")
            {
                return Ok(());
            }
        }
        publication.resolve_live_sources(|source| {
            // Preserve an unsupported declared binding, never replace its
            // authority with another path or a copied-input fallback.
            Ok(self
                .runtime_live_source(source)
                .unwrap_or_else(|_| source.to_owned()))
        })
    }

    /// Check prepared inputs on the selected engine, without opening publisher
    /// paths, acquiring an image, writing a live source or starting a workload.
    /// The caller persists this operation identity before these bounded effects.
    pub fn check_runtime_project_inputs(
        &mut self,
        definition: &PreparedProjectDefinition,
        operation: &Id,
    ) -> Result<(), ProjectUnavailableReason> {
        use ProjectUnavailableReason::{
            HostDependent, ImageUnavailable, InputUnavailable, RuntimeUnavailable,
        };
        let configuration = definition
            .configuration
            .clone()
            .into_document()
            .map_err(|_| InputUnavailable)?;
        if configuration.project_id() != definition.project_id.as_str() {
            return Err(InputUnavailable);
        }
        if spacesuit_core::runtime_control::runtime_inputs_require_native_owner(
            &configuration,
            &definition.live_bindings,
        ) || crate::configured_runtime_security(&configuration, self.target()).is_err()
        {
            return Err(HostDependent);
        }
        let runtime_user = Id::new(configuration.runtime_user()).map_err(|_| InputUnavailable)?;
        if runtime_user.as_str().contains(['.', ':']) {
            return Err(InputUnavailable);
        }
        let engine = self
            .runtime_input_command(strings(["info", "--format", "{{json .OSType}}"]), false)
            .map_err(|_| RuntimeUnavailable)?;
        if engine.exit_code != Some(0) || trim_ascii(&engine.stdout) != b"\"linux\"" {
            return Err(RuntimeUnavailable);
        }
        let identity = Digest::of_json(&json!([
            definition.runtime_id,
            definition.project_id,
            operation
        ]))
        .map_err(|_| InputUnavailable)?;
        let helper = format!("spacesuit-input-check-{}", &identity.as_str()[7..31]);
        self.remove_runtime_input_probe(&helper, definition, operation)
            .map_err(|_| RuntimeUnavailable)?;
        let image = self.runtime_input_command(strings([
            "image", "inspect", "--format",
            "[{\"Id\":{{json .Id}},\"Os\":{{json .Os}},\"Architecture\":{{json .Architecture}},\"Config\":{\"Labels\":{\"io.github.littleware.spacesuit.contract\":{{json (index .Config.Labels \"io.github.littleware.spacesuit.contract\")}}}}}]",
            definition.image_identity.as_str(),
        ]), false).map_err(|_| RuntimeUnavailable)?;
        if image.exit_code != Some(0)
            || crate::environment_build::validate_prepared_image(
                &image.stdout,
                definition.image_identity.as_str(),
                definition.platform,
            )
            .is_err()
        {
            return Err(ImageUnavailable);
        }
        if definition.live_bindings.is_empty() {
            return Ok(());
        }
        let mut arguments = strings([
            "container",
            "run",
            "--rm",
            "--name",
            &helper,
            "--pull",
            "never",
            "--network",
            "none",
            "--cap-drop",
            "ALL",
            "--security-opt",
            "no-new-privileges",
            "--read-only",
            "--user",
            runtime_user.as_str(),
        ]);
        for (key, value) in [
            (LABEL_OWNER, definition.project_id.as_str()),
            (LABEL_NONCE, operation.as_str()),
            (LABEL_TARGET, self.target.fingerprint().as_str()),
            (LABEL_RESOURCE_KIND, "runtime-input-probe"),
        ] {
            arguments.extend(["--label".into(), format!("{key}={value}")]);
        }
        let mut checks = Vec::new();
        for (index, binding) in definition.live_bindings.iter().enumerate() {
            binding.validate().map_err(|_| InputUnavailable)?;
            let source =
                docker_host_path_argument(Path::new(binding.source())).ok_or(InputUnavailable)?;
            let target = format!("/run/spacesuit-input-{index}");
            let writable =
                binding.access() == spacesuit_core::configuration::TargetAccess::ReadWrite;
            let mount = format!(
                "type=bind,source={},target={target}{}",
                docker_mount_field(&source),
                if writable { "" } else { ",readonly" }
            );
            arguments.extend(["--mount".into(), mount]);
            let mode = if binding.target() == format!("/home/{runtime_user}/.codex/auth.json") {
                "auth"
            } else if writable {
                "rw"
            } else {
                "ro"
            };
            checks.extend([target, mode.to_owned()]);
        }
        arguments.extend(strings([
            "--entrypoint", "/bin/sh", definition.image_identity.as_str(), "-c",
            "set -eu; while test \"$#\" -gt 0; do test ! -L \"$1\"; test -r \"$1\"; if test -d \"$1\"; then test -x \"$1\"; else test -f \"$1\"; fi; case \"$2\" in rw) test -w \"$1\";; auth) test -f \"$1\"; test -s \"$1\"; test -w \"$1\";; ro) :;; *) exit 1;; esac; shift 2; done; printf 'ready\\n'",
            "spacesuit-runtime-input-probe",
        ]));
        arguments.extend(checks);
        let result = self.runtime_input_command(arguments, true);
        // Even a lost run response must settle the exact task-owned helper.
        self.remove_runtime_input_probe(&helper, definition, operation)
            .map_err(|_| RuntimeUnavailable)?;
        let result = result.map_err(|_| RuntimeUnavailable)?;
        if result.exit_code == Some(0) && result.stdout == b"ready\n" && result.stderr.is_empty() {
            Ok(())
        } else {
            Err(InputUnavailable)
        }
    }

    // Use the existing supervised runner (30 seconds per invocation), including
    // observation and cleanup. Engine loss must not strand this worker forever.
    fn runtime_input_command(
        &mut self,
        arguments: Vec<String>,
        may_have_mutated: bool,
    ) -> Result<CommandOutput, ProviderFailure> {
        let mut exact = vec!["--context".into(), self.execution_context.to_string()];
        exact.extend(arguments);
        self.runner
            .run_with_input(&exact, Vec::new())
            .map_err(|()| ProviderFailure {
                retryable: !may_have_mutated,
                may_have_mutated,
            })
    }

    fn runtime_input_probe_exists(&mut self, helper: &str) -> Result<bool, ProviderFailure> {
        let result = self.runtime_input_command(
            strings([
                "container",
                "ls",
                "--all",
                "--filter",
                &format!("name=^/{helper}$"),
                "--format",
                "{{json .Names}}",
            ]),
            false,
        )?;
        if result.exit_code != Some(0) {
            return Err(provider_contract());
        }
        if trim_ascii(&result.stdout).is_empty() {
            return Ok(false);
        }
        match serde_json::from_slice::<String>(&result.stdout) {
            Ok(name) if name == helper => Ok(true),
            _ => Err(provider_contract()),
        }
    }

    fn remove_runtime_input_probe(
        &mut self,
        helper: &str,
        definition: &PreparedProjectDefinition,
        operation: &Id,
    ) -> Result<(), ProviderFailure> {
        if !self.runtime_input_probe_exists(helper)? {
            return Ok(());
        }
        let observed = self.runtime_input_command(strings([
            "container", "inspect", "--format",
            "{\"id\":{{json .Id}},\"image\":{{json .Config.Image}},\"labels\":{{json .Config.Labels}}}", helper,
        ]), false)?;
        if observed.exit_code != Some(0) {
            return Err(provider_contract());
        }
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Probe {
            id: String,
            image: String,
            labels: BTreeMap<String, String>,
        }
        let observed: Probe =
            serde_json::from_slice(&observed.stdout).map_err(|_| provider_contract())?;
        if !valid_lower_hex(&observed.id, 64)
            || observed.image != definition.image_identity.as_str()
            || [
                (LABEL_OWNER, definition.project_id.as_str()),
                (LABEL_NONCE, operation.as_str()),
                (LABEL_TARGET, self.target.fingerprint().as_str()),
                (LABEL_RESOURCE_KIND, "runtime-input-probe"),
            ]
            .into_iter()
            .any(|(key, value)| observed.labels.get(key).map(String::as_str) != Some(value))
        {
            return Err(provider_contract());
        }
        let removed = self.runtime_input_command(
            strings(["container", "rm", "--force", "--volumes", &observed.id]),
            true,
        )?;
        if removed.exit_code != Some(0) || self.runtime_input_probe_exists(helper)? {
            return Err(uncertain());
        }
        Ok(())
    }

    /// Resolve once before persistent workspace effects, or recover the exact
    /// plan already recorded by this native operation or its owned workspace.
    /// The owner persists the returned plan before invoking ensure.
    pub fn resolve_workspace_checkpoint(
        &mut self,
        request: &ProviderRequest<EnsureWorkspaceRequest>,
        recorded: Option<&WorkspacePlan>,
        networked: bool,
    ) -> Result<WorkspacePlan, ProviderFailure> {
        if let Some(recorded) = recorded {
            if self
                .workspace_checkpoint
                .as_ref()
                .is_some_and(|current| current != recorded)
            {
                return Err(provider_contract());
            }
            self.workspace_checkpoint = Some(recorded.clone());
        }
        let metadata = RequestMetadata {
            operation_id: request.operation_id.clone(),
            idempotency_key: request.idempotency_key.clone(),
            intent_digest: request.intent_digest.clone(),
        };
        let plan =
            match self.prepare_workspace_for_ensure(&metadata, &request.payload, networked)? {
                WorkspacePreparation::Ready { plan, .. } if !plan.creation().is_local_only() => {
                    plan
                }
                retained @ WorkspacePreparation::Retained { .. } => {
                    Self::plan_from_retained_workspace(&request.payload.workspace, retained)?
                }
                _ => return Err(provider_contract()),
            };
        if self
            .workspace_checkpoint
            .as_ref()
            .is_some_and(|recorded| recorded != &plan)
        {
            return Err(provider_contract());
        }
        self.workspace_checkpoint = Some(plan.clone());
        Ok(plan)
    }

    fn plan_from_retained_workspace(
        workspace: &PreparedWorkspace,
        retained: WorkspacePreparation,
    ) -> Result<WorkspacePlan, ProviderFailure> {
        let WorkspacePreparation::Retained {
            workspace_id,
            plan_digest,
            resolution,
        } = retained
        else {
            return Err(provider_contract());
        };
        let plan = match (workspace, resolution) {
            (PreparedWorkspace::Local(plan), None) => plan.clone(),
            (PreparedWorkspace::Remote(intent), Some(resolution)) => {
                let source = if intent.requested_ref().is_some() {
                    RefSource::Authored
                } else {
                    RefSource::AdvertisedDefault
                };
                intent
                    .resolve(
                        RemoteRefResolution::new(
                            resolution.selected().clone(),
                            resolution.commit(),
                            source,
                        )
                        .map_err(|_| provider_contract())?,
                    )
                    .map_err(|_| provider_contract())?
            }
            _ => return Err(provider_contract()),
        };
        if plan.workspace_id() != workspace_id.as_str() || digest_json(&plan)? != plan_digest {
            return Err(provider_contract());
        }
        Ok(plan)
    }

    /// The Controller has already validated this private applied checkpoint.
    /// Ensure will compare it with the requested source and observed ownership
    /// before materializing a workspace; binding it performs no engine I/O.
    pub(crate) fn retain_workspace_checkpoint(&mut self, plan: WorkspacePlan) {
        self.workspace_checkpoint = Some(plan);
    }

    /// Recover resource handles from a launch whose start reply was lost. This
    /// inspects the checkpoint's exact prepared intent without acquisition,
    /// creation, restart-policy repair, or any other provider mutation.
    pub(crate) fn inspect_prepared_runtime_workspace(
        &mut self,
        request: &ProviderRequest<EnsureWorkspaceRequest>,
        workspace: &WorkspacePlan,
    ) -> Result<DockerResourceSet, ProviderFailure> {
        let metadata = RequestMetadata {
            operation_id: request.operation_id.clone(),
            idempotency_key: request.idempotency_key.clone(),
            intent_digest: request.intent_digest.clone(),
        };
        let workspace_id = Id::new(workspace.workspace_id()).map_err(|_| provider_contract())?;
        let plan_digest = digest_json(workspace)?;
        let mut expected = match workspace.creation() {
            ResolvedWorkspaceCreation::Remote {
                resolved_ref,
                ref_source,
                ..
            } => {
                let resolution = RemoteRefResolution::new(
                    resolved_ref.selected().clone(),
                    resolved_ref.commit(),
                    *ref_source,
                )
                .map_err(|_| provider_contract())?;
                ExpectedWorkspace::new_remote(
                    &self.target,
                    &metadata,
                    &request.payload,
                    workspace_id,
                    plan_digest,
                    resolution,
                )?
            }
            ResolvedWorkspaceCreation::LocalOnly { .. } => ExpectedWorkspace::new(
                &self.target,
                &metadata,
                &request.payload,
                workspace_id,
                plan_digest,
            )?,
        };
        if self.select_environment_container_name(&mut expected, None)? != Some(true) {
            return Err(uncertain());
        }
        self.observe_expected(&expected, false)
            .map_err(observation_failure)
    }

    /// Bind one opaque HTTPS token to one exact workspace credential handle
    /// and host. The derived authorization header remains out of argv, logs,
    /// labels, receipts, and the primary environment.
    pub fn configure_workspace_https_credential(
        &mut self,
        handle: Id,
        host: String,
        token: SecretBytes,
    ) -> Result<(), spacesuit_core::host_control::HostControlError> {
        if self.workspace_https_credential.is_some() || !valid_git_credential_host(&host) {
            return Err(spacesuit_core::host_control::HostControlError::invalid(
                "the workspace HTTPS credential binding is invalid",
            ));
        }
        let token = token.into_zeroizing();
        let mut basic = Zeroizing::new(b"x-access-token:".to_vec());
        basic.extend_from_slice(&token);
        let encoded = Zeroizing::new(general_purpose::STANDARD.encode(&basic));
        let mut header = Zeroizing::new(b"Authorization: Basic ".to_vec());
        header.extend_from_slice(encoded.as_bytes());
        let authorization_header = SecretBytes::new(header.to_vec()).map_err(|_| {
            spacesuit_core::host_control::HostControlError::invalid(
                "the workspace HTTPS credential is outside its bounded contract",
            )
        })?;
        self.workspace_https_credential = Some(WorkspaceHttpsCredential {
            handle,
            host,
            authorization_header,
        });
        Ok(())
    }

    /// Bind one selected read-only private key and known-host set to one exact
    /// SSH repository handle and host. Both values remain stdin-only and are
    /// written only into the short-lived resolver's tmpfs.
    pub fn configure_workspace_ssh_credential(
        &mut self,
        handle: Id,
        host: String,
        private_key: SecretBytes,
        known_hosts: SecretBytes,
    ) -> Result<(), spacesuit_core::host_control::HostControlError> {
        if self.workspace_ssh_credential.is_some()
            || !valid_git_credential_host(&host)
            || private_key.is_empty()
            || known_hosts.is_empty()
        {
            return Err(spacesuit_core::host_control::HostControlError::invalid(
                "the workspace SSH credential binding is invalid",
            ));
        }
        self.workspace_ssh_credential = Some(WorkspaceSshCredential {
            handle,
            host,
            private_key,
            known_hosts,
        });
        Ok(())
    }

    /// Consume one verified, namespace-bound admission decision and maintain
    /// its fail-closed controller lease for the lifetime of this provider.
    pub fn open_network_admission(
        &mut self,
        operation_id: Id,
        networked: &DockerNetworkedWorkspace,
        verification: &NetworkVerification,
        service_health: HostPolicyServiceHealth,
        supervisor: &mut AdmissionSupervisor,
        journal: &mut Journal,
    ) -> Result<(), ProviderFailure> {
        let Some(pending) = self
            .pending_network_admissions
            .get(&networked.resources.container_name)
            .cloned()
        else {
            return Err(provider_contract());
        };
        if pending.workspace != *networked
            || self
                .active_network_admissions
                .contains_key(&networked.resources.container_name)
            || !service_health.is_healthy()
        {
            return Err(provider_contract());
        }
        pending
            .request
            .plans
            .policy
            .validate()
            .map_err(|_| provider_contract())?;
        networked
            .receipt
            .validate_for(&pending.request.plans.policy)
            .map_err(|_| provider_contract())?;
        let now = Timestamp::now();
        let valid_until = pending_timestamp(&verification.containment.valid_until)?;
        let exact_verification = verification.verdict == NetworkVerificationVerdict::Verified
            && verification.tls_end_to_end_verified
            && verification.policy_id == networked.receipt.policy_id
            && verification.plan_fingerprint == pending.request.plans.policy.input.plan_fingerprint
            && verification.containment.disposition == ContainmentDisposition::Verified
            && verification.containment.receipt_id == networked.receipt.receipt_id
            && verification.containment.admission_binding_id
                == networked.receipt.admission_binding.binding_id
            && verification.containment.network_namespace_identity_digest
                == networked
                    .receipt
                    .admission_binding
                    .network_namespace_identity_digest
            && verification.containment.gateway_identity_digest
                == pending.request.services.gateway_identity_digest
            && verification.containment.resolver_identity_digest
                == pending.request.services.resolver_identity_digest
            && pending_timestamp(&verification.completed_at)? <= now
            && now < valid_until;
        if !exact_verification {
            return Err(provider_contract());
        }

        let observed = self.verify_pending_network_state(&pending, networked)?;
        self.activate_network_admission(
            operation_id,
            networked,
            observed,
            verification.plan_fingerprint.clone(),
            verification.verification_id.clone(),
            verification.admission_decision.clone(),
            now,
            service_health,
            supervisor,
            journal,
        )
    }

    /// Open the normal runtime gate from fresh provider observations and a
    /// small live allow/deny screen. This deliberately makes no release-level
    /// conformance claim; the exhaustive verification API remains separate.
    pub fn open_operational_network_admission(
        &mut self,
        operation_id: Id,
        networked: &DockerNetworkedWorkspace,
        service_health: HostPolicyServiceHealth,
        supervisor: &mut AdmissionSupervisor,
        journal: &mut Journal,
    ) -> Result<(), ProviderFailure> {
        let Some(pending) = self
            .pending_network_admissions
            .get(&networked.resources.container_name)
            .cloned()
        else {
            return Err(provider_contract());
        };
        if pending.workspace != *networked
            || self
                .active_network_admissions
                .contains_key(&networked.resources.container_name)
            || !service_health.is_healthy()
        {
            return Err(provider_contract());
        }
        pending
            .request
            .plans
            .policy
            .validate()
            .map_err(|_| provider_contract())?;
        networked
            .receipt
            .validate_for(&pending.request.plans.policy)
            .map_err(|_| provider_contract())?;

        let active_routes = pending.request.plans.policy.input.codex_egress.routes();
        if active_routes.is_empty() {
            return Err(provider_contract());
        }
        for route in active_routes {
            let result = self.run_uncredentialed_network_probe(
                networked,
                UncredentialedNetworkProbe::ManagedTlsAt(
                    route.destination_dns_name.clone(),
                    route.port,
                ),
            )?;
            if result.exit_code != Some(0) {
                return Err(provider_contract());
            }
        }

        let denied_name = [
            "denied.spacesuit.invalid",
            "blocked.spacesuit.invalid",
            "unlisted.spacesuit.invalid",
        ]
        .into_iter()
        .map(|value| spacesuit_core::network_control::DnsName::new(value).expect("static DNS name"))
        .find(|candidate| !declared_dns_destination(&pending.request.plans.policy, candidate))
        .ok_or_else(provider_contract)?;
        let denied = self.run_uncredentialed_network_probe(
            networked,
            UncredentialedNetworkProbe::DeniedDns(denied_name),
        )?;
        if denied.exit_code == Some(0) {
            return Err(provider_contract());
        }
        if !pending.request.plans.policy.input.routes.iter().any(|route| {
            matches!(
                route,
                NetworkRoute::Transport(route)
                    if matches!(route.destination, Destination::Ip { .. } | Destination::Cidr { .. })
            )
        }) {
            let denied = self.run_uncredentialed_network_probe(
                networked,
                UncredentialedNetworkProbe::DeniedTlsAddress(
                    IpAddress::parse("ipv4", "1.1.1.1").expect("static IP address"),
                ),
            )?;
            if denied.exit_code == Some(0) {
                return Err(provider_contract());
            }
        }
        if !service_health.is_healthy() {
            return Err(provider_contract());
        }

        let observed = self.verify_pending_network_state(&pending, networked)?;
        let now = Timestamp::now();
        let check_digest = digest_json(&json!({
            "kind": "operational-network-admission",
            "receipt": networked.receipt.receipt_id,
            "binding": networked.receipt.admission_binding.binding_id,
            "observedAt": now.to_string(),
        }))?;
        let verification_id = Id::new(format!(
            "operational-check-{}",
            &check_digest.as_str()[7..39]
        ))
        .map_err(|_| provider_contract())?;
        let binding = &networked.receipt.admission_binding;
        let decision = NetworkAdmissionDecision {
            decision_id: Id::new(format!(
                "operational-decision-{}",
                &check_digest.as_str()[7..39]
            ))
            .map_err(|_| provider_contract())?,
            receipt_id: networked.receipt.receipt_id.clone(),
            binding_id: binding.binding_id.clone(),
            network_namespace_identity_digest: binding.network_namespace_identity_digest.clone(),
            admission_nonce_digest: binding.admission_nonce_digest.clone(),
            verification_id: Some(verification_id.clone()),
            disposition: AdmissionDisposition::Open,
            namespace_change_disposition: NamespaceChangeDisposition::RevokeRegateReinstallReverify,
            decided_at: now.to_string(),
        };
        self.activate_network_admission(
            operation_id,
            networked,
            observed,
            pending.request.plans.policy.input.plan_fingerprint.clone(),
            verification_id,
            decision,
            now,
            service_health,
            supervisor,
            journal,
        )
    }

    fn verify_pending_network_state(
        &mut self,
        pending: &PendingNetworkAdmission,
        networked: &DockerNetworkedWorkspace,
    ) -> Result<DockerResourceSet, ProviderFailure> {
        let mut observed = self
            .observe_expected(&pending.expected, false)
            .map_err(|issue| match issue {
                ObservationIssue::Mismatch => provider_contract(),
                ObservationIssue::Failure(failure) => failure,
            })?;
        // The stopped transfer source is controller bookkeeping, outside the
        // admitted primary's observed resource graph. Its own immutable
        // ownership is checked again before transfer completion removes it.
        observed.pending_storage_predecessor = pending
            .workspace
            .resources
            .pending_storage_predecessor
            .clone();
        if !observed.running || observed != networked.resources {
            return Err(provider_contract());
        }
        self.observe_admission_supervisor(&observed, &pending.request)?;
        let host_gateway = self.observe_host_gateway(&observed)?;
        let bridge_gateway = self.observe_bridge_gateway(&pending.expected)?;
        let radio_hub_attachment = if pending
            .request
            .plans
            .policy
            .private_control_ingress
            .is_empty()
        {
            None
        } else {
            Some(self.verified_radio_hub_attachment(&observed)?)
        };
        let expected_program = compile_nftables_program(
            &pending.request,
            host_gateway,
            bridge_gateway,
            radio_hub_attachment.as_ref(),
        )?;
        let observed_kernel =
            self.inspect_network_program(&pending.expected, &pending.request, &expected_program)?;
        let (namespace, interfaces) =
            self.inspect_network_namespace(&pending.expected, &pending.request)?;
        let binding = &networked.receipt.admission_binding;
        if observed_kernel != binding.kernel_program_digest
            || namespace != binding.network_namespace_identity_digest
            || interfaces != networked.receipt.observed_interface_inventory_digest
        {
            return Err(provider_contract());
        }
        Ok(observed)
    }

    fn verify_active_network_inventory(
        &mut self,
        pending: &PendingNetworkAdmission,
    ) -> Result<(), ProviderFailure> {
        let (namespace, interfaces) =
            self.inspect_network_namespace(&pending.expected, &pending.request)?;
        let receipt = &pending.workspace.receipt;
        if namespace != receipt.admission_binding.network_namespace_identity_digest
            || interfaces != receipt.observed_interface_inventory_digest
        {
            return Err(provider_contract());
        }
        let output = self.run_network_helper(
            &pending.expected,
            &pending.request,
            "inspector",
            true,
            "/usr/sbin/nft",
            &["--json", "list", "ruleset"],
        )?;
        let ruleset: serde_json::Value =
            serde_json::from_slice(&output.stdout).map_err(|_| provider_contract())?;
        if digest_json(&ruleset)? != receipt.admission_binding.kernel_program_digest {
            return Err(provider_contract());
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn activate_network_admission(
        &mut self,
        operation_id: Id,
        networked: &DockerNetworkedWorkspace,
        observed: DockerResourceSet,
        plan_fingerprint: Digest,
        verification_id: Id,
        decision: NetworkAdmissionDecision,
        now: Timestamp,
        service_health: HostPolicyServiceHealth,
        supervisor: &mut AdmissionSupervisor,
        journal: &mut Journal,
    ) -> Result<(), ProviderFailure> {
        let binding = &networked.receipt.admission_binding;
        let primary_container_identity_digest = digest_json(&observed.container_ownership)?;
        let current = CurrentAdmissionContext {
            plan_fingerprint: plan_fingerprint.clone(),
            primary_container_identity_digest: primary_container_identity_digest.clone(),
            network_receipt_id: networked.receipt.receipt_id.clone(),
            installer_receipt_id: binding.installer_receipt_id.clone(),
            verification_id,
            network_namespace_identity_digest: binding.network_namespace_identity_digest.clone(),
            supervisor_identity_digest: binding.supervisor_identity_digest.clone(),
            topology_digest: binding.topology_digest.clone(),
            kernel_program_digest: binding.kernel_program_digest.clone(),
            gateway_identity_digest: binding.gateway_identity_digest.clone(),
            resolver_identity_digest: binding.resolver_identity_digest.clone(),
        };
        let evidence = AdmissionEvidence {
            plan_fingerprint,
            primary_container_identity_digest,
            binding: binding.clone(),
            decision,
        };
        let permit = supervisor
            .open(operation_id, now.to_string(), &current, &evidence, journal)
            .map_err(|_| provider_contract())?;
        let active = start_admission_heartbeat(
            self.target.clone(),
            self.execution_context.as_str(),
            self.pending_network_admissions
                .get(&observed.container_name)
                .cloned()
                .ok_or_else(provider_contract)?,
            permit,
            service_health,
        )?;
        self.active_network_admissions
            .insert(observed.container_name.clone(), active);
        let deadline = Instant::now() + ADMISSION_OPEN_TIMEOUT;
        loop {
            if self.network_admission_status_matches(&observed)? {
                return Ok(());
            }
            if Instant::now() >= deadline
                || !self
                    .active_network_admissions
                    .get(&observed.container_name)
                    .is_some_and(ActiveNetworkAdmission::is_healthy)
            {
                self.active_network_admissions
                    .remove(&observed.container_name);
                supervisor.invalidate();
                return Err(uncertain());
            }
            thread::sleep(Duration::from_millis(20));
        }
    }

    /// Run one closed, uncredentialed network observation before admission.
    /// The ephemeral probe shares only the primary network namespace; it has
    /// no workspace, secret, device, added capability, or writable root.
    pub fn run_uncredentialed_network_probe(
        &mut self,
        networked: &DockerNetworkedWorkspace,
        probe: UncredentialedNetworkProbe,
    ) -> Result<CapturedExecResult, ProviderFailure> {
        let Some(pending) = self
            .pending_network_admissions
            .get(&networked.resources.container_name)
            .cloned()
        else {
            return Err(provider_contract());
        };
        if pending.workspace != *networked
            || self
                .active_network_admissions
                .contains_key(&networked.resources.container_name)
        {
            return Err(provider_contract());
        }
        let mut observed = self
            .observe_expected(&pending.expected, false)
            .map_err(|issue| match issue {
                ObservationIssue::Mismatch => provider_contract(),
                ObservationIssue::Failure(failure) => failure,
            })?;
        observed.pending_storage_predecessor = pending
            .workspace
            .resources
            .pending_storage_predecessor
            .clone();
        if !observed.running || observed != networked.resources {
            return Err(provider_contract());
        }
        self.observe_admission_supervisor(&observed, &pending.request)?;

        let policy = &pending.request.plans.policy;
        let (entrypoint, arguments) = match probe {
            UncredentialedNetworkProbe::ManagedTls(destination) => {
                let port = 443;
                let allowed =
                    policy.input.codex_egress.routes().iter().any(|route| {
                        route.destination_dns_name == destination && route.port == port
                    });
                if !allowed {
                    return Err(provider_contract());
                }
                (
                    "/usr/bin/curl".to_owned(),
                    strings([
                        "--max-time",
                        "20",
                        "--silent",
                        "--show-error",
                        "--output",
                        "/dev/null",
                        &format!("https://{}/", destination.as_str()),
                    ]),
                )
            }
            UncredentialedNetworkProbe::ManagedTlsAt(destination, port) => {
                let allowed =
                    policy.input.codex_egress.routes().iter().any(|route| {
                        route.destination_dns_name == destination && route.port == port
                    });
                if !allowed {
                    return Err(provider_contract());
                }
                (
                    "/usr/bin/curl".to_owned(),
                    strings([
                        "--max-time",
                        "20",
                        "--silent",
                        "--show-error",
                        "--output",
                        "/dev/null",
                        &format!("https://{}:{port}/", destination.as_str()),
                    ]),
                )
            }
            UncredentialedNetworkProbe::DeniedDns(destination) => {
                let declared = policy.input.routes.iter().any(|route| {
                    matches!(
                        route,
                        NetworkRoute::Transport(route)
                            if matches!(&route.destination, Destination::DnsName { value } if value == &destination)
                    )
                }) || policy
                    .input
                    .codex_egress
                    .routes()
                    .iter()
                    .any(|route| route.destination_dns_name == destination);
                if declared {
                    return Err(provider_contract());
                }
                (
                    "/usr/bin/getent".to_owned(),
                    strings(["ahostsv4", destination.as_str()]),
                )
            }
            UncredentialedNetworkProbe::DeniedTlsAddress(destination) => {
                if policy.input.routes.iter().any(|route| {
                    matches!(
                        route,
                        NetworkRoute::Transport(route)
                            if matches!(route.destination, Destination::Ip { .. } | Destination::Cidr { .. })
                    )
                }) {
                    return Err(provider_contract());
                }
                let address = match destination {
                    IpAddress::Ipv4 { address } => address.to_string(),
                    IpAddress::Ipv6 { address } => format!("[{address}]"),
                };
                (
                    "/usr/bin/curl".to_owned(),
                    strings([
                        "--max-time",
                        "3",
                        "--silent",
                        "--show-error",
                        &format!("https://{address}/"),
                    ]),
                )
            }
        };
        self.run_network_probe_process(&pending, &entrypoint, &arguments)
    }

    fn network_admission_status_matches(
        &mut self,
        resources: &DockerResourceSet,
    ) -> Result<bool, ProviderFailure> {
        let Some(active) = self
            .active_network_admissions
            .get(&resources.container_name)
        else {
            return Ok(false);
        };
        if !active.is_healthy() {
            return Ok(false);
        }
        let epoch = active.epoch.clone();
        let primary_identity = active
            .permit
            .context()
            .primary_container_identity_digest
            .clone();
        if digest_json(&resources.container_ownership)? != primary_identity {
            return Ok(false);
        }
        let epoch = Digest::try_from(epoch).map_err(|_| provider_contract())?;
        self.network_admission_status_matches_epoch(resources, &epoch)
    }

    fn network_admission_status_matches_epoch(
        &mut self,
        resources: &DockerResourceSet,
        epoch: &Digest,
    ) -> Result<bool, ProviderFailure> {
        let expected =
            format!("version=1\nresolver={POLICY_RESOLVER_ADDRESS}\nstate=open\nepoch={epoch}\n");
        Ok(
            self.read_container_file(resources, ADMISSION_SUPERVISOR_STATUS, 4096)?
                == expected.as_bytes(),
        )
    }

    /// Return the exact live admission epoch maintained by this provider.
    /// A long-lived controller records it before transferring the owning
    /// provider into the Remote tunnel.
    pub fn active_network_admission_epoch(
        &mut self,
        recorded: &DockerResourceSet,
    ) -> Result<Option<Digest>, ProviderFailure> {
        let resources = self.running_owned_resources(recorded)?;
        if resources.network_access == DockerNetworkAccess::Unrestricted {
            return Ok(None);
        }
        if !self.network_admission_status_matches(&resources)? {
            return Err(provider_contract());
        }
        let active = self
            .active_network_admissions
            .get(&resources.container_name)
            .ok_or_else(provider_contract)?;
        let epoch = Digest::try_from(active.epoch.clone()).map_err(|_| provider_contract())?;
        Ok(Some(epoch))
    }

    /// Reuse a live admission owned by the persistent controller. The caller
    /// supplies the controller-recorded epoch; every operation still verifies
    /// the exact owned container and the supervisor's fail-closed status file.
    pub fn borrow_network_admission(
        &mut self,
        recorded: &DockerResourceSet,
        epoch: Option<&Digest>,
    ) -> Result<(), ProviderFailure> {
        let resources = self.running_owned_resources(recorded)?;
        if resources.network_access == DockerNetworkAccess::Unrestricted {
            return epoch.is_none().then_some(()).ok_or_else(provider_contract);
        }
        let epoch = epoch.ok_or_else(provider_contract)?;
        if self
            .active_network_admissions
            .contains_key(&resources.container_name)
            || !self.network_admission_status_matches_epoch(&resources, epoch)?
        {
            return Err(provider_contract());
        }
        self.borrowed_network_admissions
            .insert(resources.container_name, epoch.clone());
        Ok(())
    }

    fn require_network_admission(
        &mut self,
        resources: &DockerResourceSet,
    ) -> Result<bool, ProviderFailure> {
        if resources.network_access == DockerNetworkAccess::Unrestricted {
            return Ok(true);
        }
        let exact = if self
            .active_network_admissions
            .contains_key(&resources.container_name)
        {
            self.network_admission_status_matches(resources)?
        } else if let Some(epoch) = self
            .borrowed_network_admissions
            .get(&resources.container_name)
            .cloned()
        {
            self.network_admission_status_matches_epoch(resources, &epoch)?
        } else {
            false
        };
        if !exact {
            self.active_network_admissions
                .remove(&resources.container_name);
            self.borrowed_network_admissions
                .remove(&resources.container_name);
        }
        Ok(exact)
    }

    fn close_network_admission(&mut self, container_name: &str) {
        self.active_network_admissions.remove(container_name);
        self.borrowed_network_admissions.remove(container_name);
        self.pending_network_admissions.remove(container_name);
    }

    /// Spawn one literal argv in the proven primary container with stdin and
    /// both output streams piped and no TTY. The caller must supervise and
    /// reap the returned child.
    pub fn spawn_tty_free_exec(
        &mut self,
        recorded: &DockerResourceSet,
        argv: &[String],
    ) -> Result<Child, ProviderFailure> {
        CapturedExecRequest::new(recorded.clone(), argv.to_vec())
            .map_err(|_| provider_contract())?;
        let resources = self.running_owned_resources(recorded)?;
        if !self.require_network_admission(&resources)? {
            return Err(provider_contract());
        }
        self.spawn_container_process(&resources, argv)
    }

    /// Spawn one host-controller command as root in the exact owned
    /// container. It is separate from the project exec path so controller
    /// credentials can remain below a root-only runtime directory.
    pub fn spawn_controller_exec(
        &mut self,
        recorded: &DockerResourceSet,
        argv: &[String],
    ) -> Result<Child, ProviderFailure> {
        CapturedExecRequest::new(recorded.clone(), argv.to_vec())
            .map_err(|_| provider_contract())?;
        let resources = self.running_owned_resources(recorded)?;
        if matches!(resources.runtime_user.as_str(), "root" | "0") {
            return Err(provider_contract());
        }
        self.spawn_container_process_as(&resources, "0:0", "/", argv)
    }

    pub fn run_controller_exec(
        &mut self,
        recorded: &DockerResourceSet,
        argv: &[String],
        stdin: Option<Vec<u8>>,
        maximum_output_bytes: usize,
    ) -> Result<CapturedExecResult, ProviderFailure> {
        let limits = SupervisionLimits::new(
            u64::try_from(maximum_output_bytes).map_err(|_| provider_contract())?,
            u64::try_from(maximum_output_bytes).map_err(|_| provider_contract())?,
            Duration::from_secs(120),
        )
        .map_err(|_| provider_contract())?;
        let outcome = supervise_child(
            self.spawn_controller_exec(recorded, argv)?,
            stdin,
            limits,
            CancellationToken::default(),
        )
        .map_err(|_| uncertain())?;
        if outcome.termination != SupervisedTermination::Natural {
            return Err(uncertain());
        }
        let exit_code = match outcome.process {
            NativeProcessTermination::Exit { exit_code } => {
                Some(i32::try_from(exit_code).map_err(|_| provider_contract())?)
            }
            NativeProcessTermination::Signal { .. } => None,
        };
        let stdout_digest = Digest::of_bytes(&outcome.stdout);
        let stderr_digest = Digest::of_bytes(&outcome.stderr);
        Ok(CapturedExecResult {
            exit_code,
            stdout: outcome.stdout,
            stderr: outcome.stderr,
            stdout_digest,
            stderr_digest,
        })
    }

    pub fn remove_owned_file(
        &mut self,
        recorded: &DockerResourceSet,
        target_path: &str,
    ) -> Result<(), ProviderFailure> {
        let resources = self.running_owned_resources(recorded)?;
        if !runtime_home_path(&resources, target_path) {
            return Err(provider_contract());
        }
        self.container_exec(
            &resources,
            resources.runtime_user.as_str(),
            ["test", "!", "-L", target_path],
            false,
        )?;
        self.container_exec(
            &resources,
            resources.runtime_user.as_str(),
            ["rm", "--force", target_path],
            true,
        )?;
        Ok(())
    }

    /// Streamed provider content first lands in a controller-owned host file.
    /// This method copies only that verified regular file into the fixed
    /// root-owned Radio inbox and publishes it read-only under a
    /// controller-selected opaque name.
    pub fn publish_controller_data_file(
        &mut self,
        recorded: &DockerResourceSet,
        host_staging_root: &Path,
        source_path: &Path,
        target_path: &str,
        expected_digest: &Digest,
        expected_byte_length: u64,
    ) -> Result<(), ProviderFailure> {
        let resources = self.running_owned_resources(recorded)?;
        if !self.require_network_admission(&resources)?
            || matches!(resources.runtime_user.as_str(), "root" | "0")
            || !radio_attachment_path(target_path)
        {
            return Err(provider_contract());
        }
        let root = host_staging_root
            .canonicalize()
            .map_err(|_| provider_contract())?;
        let source_metadata =
            std::fs::symlink_metadata(source_path).map_err(|_| provider_contract())?;
        let source = source_path
            .canonicalize()
            .map_err(|_| provider_contract())?;
        if source_metadata.file_type().is_symlink()
            || !source_metadata.is_file()
            || source_metadata.len() != expected_byte_length
            || !source.starts_with(&root)
            || digest_file(&source).as_ref() != Ok(expected_digest)
        {
            return Err(provider_contract());
        }
        let source_argument = docker_host_path_argument(&source).ok_or_else(provider_contract)?;
        let parent = target_path
            .rsplit_once('/')
            .map(|value| value.0)
            .ok_or_else(provider_contract)?;
        for directory in ["/run/spacesuit", "/run/spacesuit/radio", parent] {
            self.container_exec(&resources, "0:0", ["mkdir", "--parents", directory], true)?;
            self.container_exec(&resources, "0:0", ["test", "!", "-L", directory], false)?;
            self.container_exec(&resources, "0:0", ["test", "-d", directory], false)?;
        }
        self.container_exec(
            &resources,
            "0:0",
            [
                "chmod",
                "0755",
                "/run/spacesuit",
                "/run/spacesuit/radio",
                parent,
            ],
            true,
        )?;
        if self.container_file_digest_transient_as(&resources, target_path, "0:0")?
            == Some(expected_digest.clone())
            && self.container_file_mode_transient_as(&resources, target_path, "0:0")? == Some(0o444)
        {
            return Ok(());
        }
        self.container_exec(&resources, "0:0", ["test", "!", "-e", target_path], false)?;
        let staging = format!("{target_path}.partial-{}", random_suffix()?);
        let destination = format!("{}:{staging}", resources.container_name);
        if self
            .successful_docker(
                vec![
                    "container".to_owned(),
                    "cp".to_owned(),
                    source_argument,
                    destination,
                ],
                true,
            )
            .is_err()
        {
            let _ =
                self.container_exec(&resources, "0:0", ["rm", "--force", staging.as_str()], true);
            return Err(uncertain());
        }
        for argv in [
            vec!["test", "!", "-L", staging.as_str()],
            vec!["test", "-f", staging.as_str()],
            vec!["chown", "0:0", staging.as_str()],
            vec!["chmod", "0444", staging.as_str()],
        ] {
            if self
                .container_exec_slice(&resources, "0:0", &argv, true)
                .is_err()
            {
                let _ = self.container_exec(
                    &resources,
                    "0:0",
                    ["rm", "--force", staging.as_str()],
                    true,
                );
                return Err(uncertain());
            }
        }
        if self.container_file_digest_transient_as(&resources, &staging, "0:0")?
            != Some(expected_digest.clone())
            || self.container_file_mode_transient_as(&resources, &staging, "0:0")? != Some(0o444)
        {
            let _ =
                self.container_exec(&resources, "0:0", ["rm", "--force", staging.as_str()], true);
            return Err(uncertain());
        }
        self.container_exec(
            &resources,
            "0:0",
            ["mv", "--no-target-directory", staging.as_str(), target_path],
            true,
        )?;
        Ok(())
    }

    pub fn remove_controller_data_file(
        &mut self,
        recorded: &DockerResourceSet,
        target_path: &str,
    ) -> Result<(), ProviderFailure> {
        let resources = self.running_owned_resources(recorded)?;
        if !radio_attachment_path(target_path) {
            return Err(provider_contract());
        }
        self.container_exec(&resources, "0:0", ["test", "!", "-L", target_path], false)?;
        self.container_exec(&resources, "0:0", ["rm", "--force", target_path], true)?;
        Ok(())
    }

    /// Create the one controller-derived writable result directory for a
    /// Radio job. Its parent remains root-owned, so the environment user
    /// cannot substitute another job root.
    pub fn prepare_controller_result_drop(
        &mut self,
        recorded: &DockerResourceSet,
        target_path: &str,
    ) -> Result<(), ProviderFailure> {
        let resources = self.running_owned_resources(recorded)?;
        if !self.require_network_admission(&resources)?
            || matches!(resources.runtime_user.as_str(), "root" | "0")
            || !radio_result_path(target_path)
        {
            return Err(provider_contract());
        }
        for directory in [
            "/run/spacesuit",
            "/run/spacesuit/radio",
            "/run/spacesuit/radio/outbox",
        ] {
            self.container_exec(&resources, "0:0", ["mkdir", "--parents", directory], true)?;
            self.container_exec(&resources, "0:0", ["test", "!", "-L", directory], false)?;
            self.container_exec(&resources, "0:0", ["test", "-d", directory], false)?;
            self.container_exec(&resources, "0:0", ["chown", "0:0", directory], true)?;
            self.container_exec(&resources, "0:0", ["chmod", "0755", directory], true)?;
        }
        self.container_exec(&resources, "0:0", ["mkdir", "--parents", target_path], true)?;
        self.container_exec(&resources, "0:0", ["test", "!", "-L", target_path], false)?;
        self.container_exec(&resources, "0:0", ["test", "-d", target_path], false)?;
        self.container_exec(&resources, "0:0", ["chmod", "0733", target_path], true)?;
        self.container_exec(
            &resources,
            resources.runtime_user.as_str(),
            ["test", "-w", target_path],
            false,
        )?;
        self.container_exec(
            &resources,
            resources.runtime_user.as_str(),
            ["test", "-x", target_path],
            false,
        )?;
        Ok(())
    }

    /// Freeze and read only stable, direct, regular files from the exact
    /// controller-created result drop. The before/after inode metadata and
    /// Docker archive header must agree for every accepted file.
    pub fn collect_controller_result_files(
        &mut self,
        recorded: &DockerResourceSet,
        target_path: &str,
        maximum_files: usize,
        maximum_file_bytes: u64,
        maximum_aggregate_bytes: u64,
    ) -> Result<Vec<DockerResultFile>, ProviderFailure> {
        let resources = self.running_owned_resources(recorded)?;
        if !self.require_network_admission(&resources)?
            || !radio_result_path(target_path)
            || maximum_files == 0
            || maximum_files > 10
            || maximum_file_bytes == 0
            || maximum_file_bytes > 100 * 1024 * 1024
            || maximum_aggregate_bytes == 0
            || maximum_aggregate_bytes > 250 * 1024 * 1024
        {
            return Err(provider_contract());
        }
        self.container_exec(&resources, "0:0", ["test", "!", "-L", target_path], false)?;
        self.container_exec(&resources, "0:0", ["test", "-d", target_path], false)?;
        self.container_exec(&resources, "0:0", ["chmod", "0500", target_path], true)?;

        let listing = self.run_controller_exec(
            &resources,
            &strings([
                "find",
                target_path,
                "-mindepth",
                "1",
                "-maxdepth",
                "1",
                "-printf",
                "%f\\0",
            ]),
            None,
            64 * 1024,
        )?;
        if listing.exit_code != Some(0) || !listing.stderr.is_empty() {
            return Err(provider_contract());
        }
        let mut names = parse_result_names(&listing.stdout)?;
        names.sort();
        if names.len() > maximum_files {
            return Err(provider_contract());
        }
        let runtime_uid = self.runtime_user_id(&resources)?;
        let mut aggregate = 0_u64;
        let mut files = Vec::with_capacity(names.len());
        for name in names {
            let path = format!("{target_path}/{name}");
            if !radio_result_child_path(target_path, &path) {
                return Err(provider_contract());
            }
            let before = self.radio_result_file_stat(&resources, &path)?;
            aggregate = aggregate
                .checked_add(before.byte_length)
                .ok_or_else(provider_contract)?;
            if before.byte_length > maximum_file_bytes
                || aggregate > maximum_aggregate_bytes
                || before.links != 1
                || before.uid != runtime_uid
                || before.mode & 0o170000 != 0o100000
            {
                return Err(provider_contract());
            }
            let maximum_size = usize::try_from(before.byte_length)
                .map_err(|_| provider_contract())?
                .min(usize::try_from(maximum_file_bytes).map_err(|_| provider_contract())?);
            let bytes = self.read_container_file(&resources, &path, maximum_size)?;
            let after = self.radio_result_file_stat(&resources, &path)?;
            if before != after || bytes.len() as u64 != before.byte_length {
                return Err(provider_contract());
            }
            files.push(DockerResultFile {
                display_name: name,
                content_digest: Digest::of_bytes(&bytes),
                bytes,
            });
        }
        Ok(files)
    }

    pub fn remove_controller_result_drop(
        &mut self,
        recorded: &DockerResourceSet,
        target_path: &str,
    ) -> Result<(), ProviderFailure> {
        let resources = self.running_owned_resources(recorded)?;
        if !radio_result_path(target_path) {
            return Err(provider_contract());
        }
        self.container_exec(&resources, "0:0", ["test", "!", "-L", target_path], false)?;
        self.container_exec(&resources, "0:0", ["test", "-d", target_path], false)?;
        self.container_exec(&resources, "0:0", ["chmod", "0700", target_path], true)?;
        self.container_exec(
            &resources,
            "0:0",
            ["rm", "--recursive", "--force", target_path],
            true,
        )?;
        Ok(())
    }

    fn radio_result_file_stat(
        &mut self,
        resources: &DockerResourceSet,
        path: &str,
    ) -> Result<DockerResultFileStat, ProviderFailure> {
        let outcome = self.run_controller_exec(
            resources,
            &strings(["stat", "--format=%s|%d|%i|%h|%u|%g|%f|%y|%z", "--", path]),
            None,
            4096,
        )?;
        if outcome.exit_code != Some(0) || !outcome.stderr.is_empty() {
            return Err(provider_contract());
        }
        parse_result_file_stat(&outcome.stdout)
    }

    fn runtime_user_id(&mut self, resources: &DockerResourceSet) -> Result<u64, ProviderFailure> {
        let principal = resources
            .runtime_user
            .as_str()
            .split_once(':')
            .map_or(resources.runtime_user.as_str(), |value| value.0);
        if let Ok(uid) = principal.parse::<u64>() {
            return Ok(uid);
        }
        let outcome = self.run_controller_exec(
            resources,
            &strings(["id", "--user", "--", principal]),
            None,
            64,
        )?;
        if outcome.exit_code != Some(0) || !outcome.stderr.is_empty() {
            return Err(provider_contract());
        }
        parse_runtime_user_id(&outcome.stdout)
    }

    /// Spawn the verified in-container Codex executable through the same
    /// TTY-free literal-argv path.
    pub fn spawn_headless_codex(
        &mut self,
        recorded: &DockerResourceSet,
        runtime: &CodexRuntimeIdentity,
        arguments: &[String],
    ) -> Result<Child, ProviderFailure> {
        let resources = self.running_owned_resources(recorded)?;
        if !self.require_network_admission(&resources)? {
            return Err(provider_contract());
        }
        if runtime.primary_container_id != resources.container_ownership.resource_id
            || runtime.installed_path != CODEX_INSTALL_PATH
            || self.current_codex_runtime(&resources)?.as_ref() != Some(runtime)
        {
            return Err(provider_contract());
        }
        let mut argv = Vec::with_capacity(arguments.len() + 1);
        argv.push(CODEX_INSTALL_PATH.to_owned());
        argv.extend(arguments.iter().cloned());
        CapturedExecRequest::new(resources.clone(), argv.clone())
            .map_err(|_| provider_contract())?;
        self.spawn_container_process(&resources, &argv)
    }

    /// Compare against the current owned target without exporting credentials,
    /// creating staging files, or relying on the last projected source version.
    pub fn codex_authentication_matches(
        &mut self,
        recorded: &DockerResourceSet,
        snapshot: &AuthenticationSnapshot,
    ) -> Result<bool, ProviderFailure> {
        let resources = self.running_owned_resources(recorded)?;
        if !self.require_network_admission(&resources)? {
            return Err(provider_contract());
        }
        let parent = format!("/home/{}/.codex", resources.runtime_user.as_str());
        let target = format!("{parent}/auth.json");
        if snapshot.target_path() != target {
            return Err(provider_contract());
        }
        let mut arguments = strings([
            "--context",
            self.execution_context.as_str(),
            "container",
            "exec",
            "--interactive",
            "--user",
            resources.runtime_user.as_str(),
            resources.container_name.as_str(),
            "/bin/sh",
            "-c",
            AUTHENTICATION_COMPARE_SCRIPT,
            "spacesuit-authentication-compare",
            target.as_str(),
        ]);
        arguments.extend(absolute_path_ancestors(&parent).ok_or_else(provider_contract)?);
        let secret = snapshot
            .try_clone_content()
            .map_err(|_| provider_contract())?;
        let outcome = self
            .runner
            .run_with_secret(&arguments, secret)
            .map_err(|()| provider_contract())?;
        match (
            outcome.exit_code,
            outcome.stdout.as_slice(),
            outcome.stderr.is_empty(),
        ) {
            (Some(0), b"same\n", true) => Ok(true),
            (Some(0), b"different\n", true) => Ok(false),
            _ => Err(provider_contract()),
        }
    }

    /// Compare the mounted file with a fresh engine binding by filesystem
    /// identity. A replaced host file must not masquerade as the old live view.
    /// Only metadata is read; no credentials are captured or synchronized.
    pub fn live_codex_authentication_binding_matches(
        &mut self,
        recorded: &DockerResourceSet,
        binding: &ProjectionMount,
    ) -> Result<bool, ProviderFailure> {
        let target = format!("/home/{}/.codex/auth.json", recorded.runtime_user);
        if binding.target_path() != target
            || !binding.writable()
            || !recorded
                .projection_mounts
                .contains(&DockerProjectionMountRecord::from(binding))
        {
            return Err(provider_contract());
        }
        let resources = self.running_owned_resources(recorded)?;
        if !self.require_network_admission(&resources)? {
            return Err(provider_contract());
        }
        let mounted = self.docker(strings([
            "container", "exec", "--user", resources.runtime_user.as_str(),
            resources.container_name.as_str(), "/bin/sh", "-c",
            "test ! -L \"$1\" && test -f \"$1\" && test -s \"$1\" && test -r \"$1\" && test -w \"$1\" && stat -c '%d:%i' -- \"$1\"",
            "spacesuit-live-auth-binding", target.as_str(),
        ]))?;
        if mounted.exit_code != Some(0) {
            return Ok(false);
        }
        let source =
            docker_host_path_argument(binding.source_path()).ok_or_else(provider_contract)?;
        if source.contains(',') {
            return Err(provider_contract());
        }
        let helper = format!("spacesuit-auth-binding-{}", random_suffix()?);
        if self.container_exists(&helper)? {
            return Err(provider_contract());
        }
        let mount = format!("type=bind,source={source},target=/run/spacesuit-auth-source,readonly");
        let mut args = strings([
            "container",
            "run",
            "--rm",
            "--name",
            helper.as_str(),
            "--pull",
            "never",
            "--network",
            "none",
            "--cap-drop",
            "ALL",
            "--security-opt",
            "no-new-privileges",
            "--read-only",
            "--user",
            resources.runtime_user.as_str(),
            "--mount",
            mount.as_str(),
        ]);
        for (key, value) in [
            (LABEL_OWNER, resources.owner_id.as_str()),
            (LABEL_NONCE, resources.creation_nonce.as_str()),
            (LABEL_RESOURCE_KIND, "auth-binding-probe"),
        ] {
            args.extend(["--label".into(), format!("{key}={value}")]);
        }
        args.extend(strings([
            "--entrypoint", "/bin/sh", resources.image.as_str(), "-c",
            "test ! -L /run/spacesuit-auth-source && test -f /run/spacesuit-auth-source && test -s /run/spacesuit-auth-source && stat -c '%d:%i' -- /run/spacesuit-auth-source",
        ]));
        let current = self.docker(args)?;
        // --rm owns this one temporary probe. Never remove another resource if
        // an uncertain command result leaves cleanup incomplete.
        if self.container_exists(&helper)? {
            return Err(uncertain());
        }
        Ok(current.exit_code == Some(0)
            && current.stderr.is_empty()
            && mounted.stderr.is_empty()
            && !mounted.stdout.is_empty()
            && mounted.stdout.len() < 128
            && mounted.stdout == current.stdout)
    }

    /// Seed on launch unless the same source already seeded a retained owned home.
    /// Explicit authentication refresh uses unconditional publication instead.
    pub fn seed_codex_authentication(
        &mut self,
        recorded: &DockerResourceSet,
        snapshot: AuthenticationSnapshot,
        previous_source: Option<&SourceVersion>,
    ) -> Result<bool, ProviderFailure> {
        if recorded.has_live_codex_authentication() {
            return Err(provider_contract());
        }
        if previous_source == Some(snapshot.source_version())
            && self.has_codex_authentication(recorded)?
        {
            return Ok(false);
        }
        self.publish_codex_authentication(recorded, snapshot)?;
        Ok(true)
    }

    /// Inspect only metadata; container-managed refreshed credentials never leave it.
    pub(crate) fn has_codex_authentication(
        &mut self,
        recorded: &DockerResourceSet,
    ) -> Result<bool, ProviderFailure> {
        let resources = self.running_owned_resources(recorded)?;
        if !self.require_network_admission(&resources)? {
            return Err(provider_contract());
        }
        let parent = format!("/home/{}/.codex", resources.runtime_user.as_str());
        let target = format!("{parent}/auth.json");
        let outcome = self.docker(strings([
            "container", "exec", "--user", resources.runtime_user.as_str(),
            resources.container_name.as_str(),
            "/bin/sh", "-c",
            "test ! -L \"$1\" && test ! -L \"$2\" && test -f \"$1\" && test -s \"$1\" && test \"$(stat -c %u:%a -- \"$1\")\" = \"$(id -u):600\"",
            "spacesuit-authentication-present", target.as_str(), parent.as_str(),
        ]))?;
        match outcome.exit_code {
            Some(0) => Ok(true),
            Some(1) => Ok(false),
            _ => Err(uncertain()),
        }
    }

    /// Publish one already captured official Codex authentication snapshot to
    /// the proven primary container. Secret bytes cross only the Docker exec
    /// stdin pipe; every command argument is target metadata.
    pub fn publish_codex_authentication(
        &mut self,
        recorded: &DockerResourceSet,
        snapshot: AuthenticationSnapshot,
    ) -> Result<AuthenticationMaterialization, ProviderFailure> {
        if recorded.has_live_codex_authentication() {
            return Err(provider_contract());
        }
        let resources = self.running_owned_resources(recorded)?;
        if !self.require_network_admission(&resources)? {
            return Err(provider_contract());
        }
        let expected_target = format!("/home/{}/.codex/auth.json", resources.runtime_user.as_str());
        let (
            projection_id,
            plan_fingerprint,
            target_claim_id_digest,
            target_path,
            source_version,
            prior_source_version,
            integrity_digest,
            secret,
        ) = snapshot.into_parts();
        if target_path != expected_target || secret.is_empty() {
            return Err(provider_contract());
        }
        let Some(parent) = target_path.rsplit_once('/').map(|(parent, _)| parent) else {
            return Err(provider_contract());
        };
        let staging = format!("{target_path}.spacesuit-staging-{}", random_suffix()?);

        let mut arguments = strings([
            "container",
            "exec",
            "--interactive",
            "--user",
            resources.runtime_user.as_str(),
            "--workdir",
            WORKSPACE_PATH,
            resources.container_name.as_str(),
            "/bin/sh",
            "-c",
            AUTHENTICATION_PUBLISH_SCRIPT,
            "spacesuit-authentication-publisher",
            target_path.as_str(),
            staging.as_str(),
            parent,
            integrity_digest
                .as_str()
                .strip_prefix("sha256:")
                .ok_or_else(provider_contract)?,
        ]);
        arguments.extend(absolute_path_ancestors(parent).ok_or_else(provider_contract)?);
        if self
            .successful_docker_with_secret(arguments, secret)
            .is_err()
        {
            return Err(uncertain());
        }

        let target_id = derived_id(
            "auth-target",
            &json!({
                "containerId": resources.container_ownership.resource_id,
                "targetPath": target_path,
            }),
        )?;
        let ownership_id = derived_id("ownership", &resources.container_ownership)?;
        let opaque_handle = OpaqueHandle::from_binding(&json!({
            "projectionId": projection_id,
            "planFingerprint": plan_fingerprint,
            "containerIdDigest": Digest::of_text(resources.container_ownership.resource_id.as_str()),
            "targetClaimIdDigest": target_claim_id_digest,
            "sourceVersion": source_version,
        }))
        .map_err(|_| provider_contract())?;
        let receipt_id = derived_id(
            "auth-receipt",
            &json!({
                "projectionId": projection_id,
                "targetId": target_id,
                "resultRef": opaque_handle,
                "sourceVersion": source_version,
            }),
        )?;
        let receipt = MaterializationReceipt::new(
            receipt_id,
            projection_id.clone(),
            target_id,
            opaque_handle,
            Timestamp::now().to_string(),
            ownership_id,
        );
        Ok(AuthenticationMaterialization {
            decision: RefreshDecision::synchronized(
                projection_id,
                source_version,
                prior_source_version,
            ),
            receipt,
        })
    }

    /// Publish accepted-plan-bound file projections after one ownership and
    /// admission check. Bounded ordered batches cross stdin-only container
    /// boundaries; content never enters argv, a host staging file, or logs.
    pub fn publish_projection_files(
        &mut self,
        recorded: &DockerResourceSet,
        files: Vec<ProjectionFile>,
    ) -> Result<Vec<MaterializationReceipt>, ProviderFailure> {
        if files.is_empty() {
            return Ok(Vec::new());
        }
        let resources = self.running_owned_resources(recorded)?;
        if !self.require_network_admission(&resources)? {
            return Err(provider_contract());
        }

        let mut receipts = Vec::with_capacity(files.len());
        let mut batch = Vec::new();
        let mut batch_content_bytes = 0usize;
        for file in files {
            let content_len = file.content_len();
            if content_len > MAX_PROJECTION_BATCH_CONTENT_BYTES {
                if !batch.is_empty() {
                    receipts.extend(
                        self.publish_projection_batch_owned(
                            &resources,
                            std::mem::take(&mut batch),
                        )?,
                    );
                    batch_content_bytes = 0;
                }
                receipts.push(self.publish_projection_file_owned(&resources, file)?);
                continue;
            }
            if batch.len() == MAX_PROJECTION_BATCH_FILES
                || batch_content_bytes.saturating_add(content_len)
                    > MAX_PROJECTION_BATCH_CONTENT_BYTES
            {
                receipts.extend(
                    self.publish_projection_batch_owned(&resources, std::mem::take(&mut batch))?,
                );
                batch_content_bytes = 0;
            }
            batch_content_bytes += content_len;
            batch.push(file);
        }
        if !batch.is_empty() {
            receipts.extend(self.publish_projection_batch_owned(&resources, batch)?);
        }
        Ok(receipts)
    }

    pub fn reconcile_projection_files(
        &mut self,
        recorded: &DockerResourceSet,
        prior: &[DockerProjectionFileRecord],
        files: Vec<ProjectionFile>,
    ) -> Result<Vec<DockerProjectionFileRecord>, ProviderFailure> {
        let current: Vec<_> = files.iter().map(DockerProjectionFileRecord::from).collect();
        let removed: Vec<_> = prior
            .iter()
            .filter(|prior| {
                !current
                    .iter()
                    .any(|file| file.target_path == prior.target_path)
            })
            .cloned()
            .collect();
        if !removed.is_empty() {
            self.check_projection_targets(recorded, &removed, true, false, None)?;
        }
        self.publish_projection_files(recorded, files)?;
        if !removed.is_empty() {
            self.check_projection_targets(recorded, &removed, true, true, None)?;
        }
        Ok(current)
    }

    pub fn projection_files_match(
        &mut self,
        recorded: &DockerResourceSet,
        files: &[DockerProjectionFileRecord],
    ) -> Result<bool, ProviderFailure> {
        // Callers first verify that the authored sources are unchanged. Codex
        // maintains this file at runtime; its path, owner and mode still matter,
        // but its current bytes are not a reason to restart healthy work.
        let codex_config = format!("/home/{}/.codex/config.toml", recorded.runtime_user);
        self.check_projection_targets(recorded, files, false, false, Some(&codex_config))
    }

    /// Resolve an interrupted publication using only its exact owned targets.
    /// Unlike healthy-service inspection, initial setup requires exact bytes,
    /// including config.toml; a later edit cannot prove that setup completed.
    pub(crate) fn projection_materialization_matches(
        &mut self,
        recorded: &DockerResourceSet,
        prior: &[DockerProjectionFileRecord],
        files: &[DockerProjectionFileRecord],
    ) -> Result<bool, ProviderFailure> {
        if !self.check_projection_targets(recorded, files, false, false, None)? {
            return Ok(false);
        }
        let removed: Vec<_> = prior
            .iter()
            .filter(|prior| {
                !files
                    .iter()
                    .any(|file| file.target_path == prior.target_path)
            })
            .collect();
        if removed.is_empty() {
            return Ok(true);
        }
        let resources = self.running_owned_resources(recorded)?;
        if !self.require_network_admission(&resources)? {
            return Err(provider_contract());
        }
        let mut arguments = strings([
            "container",
            "exec",
            "--user",
            resources.runtime_user.as_str(),
            resources.container_name.as_str(),
            "/bin/sh",
            "-c",
            "for target do parent=${target%/*}; while test -n \"$parent\"; do test ! -L \"$parent\" || exit 2; parent=${parent%/*}; done; test ! -e \"$target\" && test ! -L \"$target\" || exit 1; done",
            "spacesuit-projection-removal-inspect",
        ]);
        for file in removed {
            if !safe_absolute_container_path(&file.target_path) {
                return Err(provider_contract());
            }
            arguments.push(file.target_path.clone());
        }
        match self.docker(arguments)?.exit_code {
            Some(0) => Ok(true),
            Some(1) => Ok(false),
            _ => Err(provider_contract()),
        }
    }

    fn check_projection_targets(
        &mut self,
        recorded: &DockerResourceSet,
        files: &[DockerProjectionFileRecord],
        allow_missing: bool,
        remove: bool,
        mutable_content_target: Option<&str>,
    ) -> Result<bool, ProviderFailure> {
        if files.is_empty() {
            return Ok(true);
        }
        let resources = self.running_owned_resources(recorded)?;
        if !self.require_network_admission(&resources)? {
            return Err(provider_contract());
        }
        let script = r#"set -eu
allow_missing=$1
remove=$2
mutable_content_target=$3
shift 3
while test "$#" -gt 0; do
    target=$1
    expected=$2
    mode=$3
    shift 3
    parent=${target%/*}
    while test -n "$parent"; do
        test ! -L "$parent" || exit 2
        parent=${parent%/*}
    done
    if test ! -e "$target" && test ! -L "$target"; then
        test "$allow_missing" = yes && continue
        exit 1
    fi
    test -f "$target" && test ! -L "$target" || exit 2
    test "$(stat -c %u -- "$target")" = "$(id -u)" || exit 2
    if test "$target" != "$mutable_content_target"; then
        actual=$(sha256sum -- "$target")
        actual=${actual%% *}
        test "$actual" = "$expected" || exit 1
    fi
    test "$(stat -c %a -- "$target")" = "$mode" || exit 1
    if test "$remove" = yes; then rm -- "$target"; fi
done
"#;
        let mut arguments = strings([
            "container",
            "exec",
            "--user",
            resources.runtime_user.as_str(),
            resources.container_name.as_str(),
            "/bin/sh",
            "-c",
            script,
            "spacesuit-projection-reconcile",
            if allow_missing { "yes" } else { "no" },
            if remove { "yes" } else { "no" },
            mutable_content_target.unwrap_or(""),
        ]);
        for file in files {
            if !safe_absolute_container_path(&file.target_path) || file.permissions > 0o777 {
                return Err(provider_contract());
            }
            arguments.extend([
                file.target_path.clone(),
                file.integrity_digest.as_str()[7..].to_owned(),
                format!("{:o}", file.permissions),
            ]);
        }
        let result = self.docker(arguments)?;
        match result.exit_code {
            Some(0) => Ok(true),
            Some(1) if !allow_missing => Ok(false),
            _ => Err(if remove {
                uncertain()
            } else {
                provider_contract()
            }),
        }
    }

    /// Publish one projection. Kept as the narrow public adapter for callers
    /// that do not already have an ordered projection batch.
    pub fn publish_projection_file(
        &mut self,
        recorded: &DockerResourceSet,
        file: ProjectionFile,
    ) -> Result<MaterializationReceipt, ProviderFailure> {
        let resources = self.running_owned_resources(recorded)?;
        if !self.require_network_admission(&resources)? {
            return Err(provider_contract());
        }
        self.publish_projection_file_owned(&resources, file)
    }

    /// Materialize the ordered project context view in the running workspace.
    /// The in-image Rust helper owns collision checks, atomic reservation, Git
    /// isolation, idempotent repair, and ownership-safe cleanup.
    pub fn publish_context_injection(
        &mut self,
        recorded: &DockerResourceSet,
        files: Vec<ContextInjectionFile>,
    ) -> Result<Vec<MaterializationReceipt>, ProviderFailure> {
        self.context_injection(recorded, files, false)
    }

    pub(crate) fn inspect_context_injection(
        &mut self,
        recorded: &DockerResourceSet,
        files: Vec<ContextInjectionFile>,
    ) -> Result<(), ProviderFailure> {
        self.context_injection(recorded, files, true).map(|_| ())
    }

    fn context_injection(
        &mut self,
        recorded: &DockerResourceSet,
        files: Vec<ContextInjectionFile>,
        inspect_only: bool,
    ) -> Result<Vec<MaterializationReceipt>, ProviderFailure> {
        if files.len() > 64
            || files
                .iter()
                .map(ContextInjectionFile::content_len)
                .sum::<usize>()
                > 32 * 1024 * 1024
        {
            return Err(provider_contract());
        }
        let resources = self.running_owned_resources(recorded)?;
        if !self.require_network_admission(&resources)? {
            return Err(provider_contract());
        }

        let mut input = Zeroizing::new(Vec::new());
        input.extend_from_slice(if inspect_only {
            b"SPCTXR1\0"
        } else {
            b"SPCTX01\0"
        });
        append_context_u32(&mut input, files.len())?;
        let mut pending = Vec::with_capacity(files.len());
        for file in files {
            let (
                projection_id,
                source_identity,
                preferred_name,
                source_version,
                integrity_digest,
                content,
            ) = file.into_parts();
            let key = source_identity
                .as_str()
                .strip_prefix("sha256:")
                .filter(|value| valid_lower_hex(value, 64))
                .ok_or_else(provider_contract)?;
            if !safe_context_preferred_name(&preferred_name)
                || !integrity_digest
                    .as_str()
                    .strip_prefix("sha256:")
                    .is_some_and(|value| valid_lower_hex(value, 64))
            {
                return Err(provider_contract());
            }
            append_context_text(&mut input, key)?;
            append_context_text(&mut input, &preferred_name)?;
            append_context_u32(&mut input, content.len())?;
            content.expose(|bytes| input.extend_from_slice(bytes));
            pending.push(PendingContextPublication {
                projection_id,
                source_identity,
                source_version,
            });
        }

        let mut arguments = strings([
            "container",
            "exec",
            "--interactive",
            "--user",
            resources.runtime_user.as_str(),
            "--workdir",
            WORKSPACE_PATH,
            resources.container_name.as_str(),
            CONTEXT_INJECTOR_PATH,
        ]);
        if inspect_only {
            arguments.push("--inspect".into());
        }
        arguments.push(WORKSPACE_PATH.into());
        let secret = SecretBytes::new_zeroizing(input).map_err(|_| provider_contract())?;
        let output = self.successful_docker_with_secret(arguments, secret)?;
        let assigned = parse_context_assignments(&output.stdout, pending.len())?;
        pending
            .into_iter()
            .zip(assigned)
            .map(|(publication, assignment)| {
                if publication.source_identity != assignment.source_identity {
                    return Err(provider_contract());
                }
                projection_receipt(
                    &resources,
                    PublishedProjection {
                        projection_id: publication.projection_id,
                        target_claim_id_digest: Digest::of_text(&format!(
                            "context-injection:{}:{}",
                            resources.workspace_id, assignment.source_identity
                        )),
                        target_path: format!("{WORKSPACE_PATH}/{}", assignment.target),
                        source_version: publication.source_version,
                    },
                )
            })
            .collect()
    }

    /// Inspect an interrupted policy publication without changing either file.
    pub(crate) fn inspect_codex_managed_requirements(
        &mut self,
        recorded: &DockerResourceSet,
        requirements: Option<&PreparedManagedCodexRequirements>,
    ) -> Result<(), ProviderFailure> {
        let resources = self.running_owned_resources(recorded)?;
        if !self.require_network_admission(&resources)? {
            return Err(provider_contract());
        }
        let expected = requirements.map_or("-", |value| &value.integrity_digest().as_str()[7..]);
        self.successful_docker(
            strings([
                "container",
                "exec",
                "--user",
                "0:0",
                "--workdir",
                "/",
                resources.container_name.as_str(),
                "/bin/sh",
                "-c",
                CODEX_MANAGED_REQUIREMENTS_SCRIPT,
                "spacesuit-codex-requirements-inspect",
                "inspect",
                expected,
                "-",
                CODEX_MANAGED_REQUIREMENTS_PATH,
                CODEX_MANAGED_REQUIREMENTS_STATE,
            ]),
            false,
        )?;
        Ok(())
    }

    /// Reconcile the optional root-owned Codex requirements policy before any
    /// Codex process starts. Content crosses only stdin; fixed target metadata
    /// and a digest cross argv.
    pub fn reconcile_codex_managed_requirements(
        &mut self,
        recorded: &DockerResourceSet,
        requirements: Option<PreparedManagedCodexRequirements>,
    ) -> Result<(), ProviderFailure> {
        let resources = self.running_owned_resources(recorded)?;
        if !self.require_network_admission(&resources)? {
            return Err(provider_contract());
        }
        let suffix = random_suffix()?;
        match requirements {
            Some(requirements) => {
                if requirements.content_len() > MAX_CODEX_MANAGED_REQUIREMENTS_BYTES {
                    return Err(provider_contract());
                }
                let (integrity_digest, content) = requirements.into_parts();
                let expected = integrity_digest
                    .as_str()
                    .strip_prefix("sha256:")
                    .filter(|value| valid_lower_hex(value, 64))
                    .ok_or_else(provider_contract)?;
                let arguments = strings([
                    "container",
                    "exec",
                    "--interactive",
                    "--user",
                    "0:0",
                    "--workdir",
                    "/",
                    resources.container_name.as_str(),
                    "/bin/sh",
                    "-c",
                    CODEX_MANAGED_REQUIREMENTS_SCRIPT,
                    "spacesuit-codex-requirements-reconciler",
                    "present",
                    expected,
                    suffix.as_str(),
                    CODEX_MANAGED_REQUIREMENTS_PATH,
                    CODEX_MANAGED_REQUIREMENTS_STATE,
                ]);
                self.successful_docker_with_secret(arguments, content)?;
            }
            None => {
                let arguments = strings([
                    "container",
                    "exec",
                    "--user",
                    "0:0",
                    "--workdir",
                    "/",
                    resources.container_name.as_str(),
                    "/bin/sh",
                    "-c",
                    CODEX_MANAGED_REQUIREMENTS_SCRIPT,
                    "spacesuit-codex-requirements-reconciler",
                    "absent",
                    "-",
                    suffix.as_str(),
                    CODEX_MANAGED_REQUIREMENTS_PATH,
                    CODEX_MANAGED_REQUIREMENTS_STATE,
                ]);
                self.successful_docker(arguments, true)?;
            }
        }
        Ok(())
    }

    fn publish_projection_batch_owned(
        &mut self,
        resources: &DockerResourceSet,
        files: Vec<ProjectionFile>,
    ) -> Result<Vec<MaterializationReceipt>, ProviderFailure> {
        if files.is_empty()
            || files.len() > MAX_PROJECTION_BATCH_FILES
            || files.iter().map(ProjectionFile::content_len).sum::<usize>()
                > MAX_PROJECTION_BATCH_CONTENT_BYTES
        {
            return Err(provider_contract());
        }

        let content_bytes = files.iter().map(ProjectionFile::content_len).sum::<usize>();
        let archive_capacity =
            content_bytes.saturating_add(files.len().saturating_add(2).saturating_mul(1024));
        let archive = SensitiveArchive::with_capacity(archive_capacity);
        let mut builder = tar::Builder::new(archive);
        builder.mode(tar::HeaderMode::Deterministic);
        let mut published = Vec::with_capacity(files.len());
        let mut publish_arguments = Vec::with_capacity(files.len() * 3);

        for (index, file) in files.into_iter().enumerate() {
            let (
                projection_id,
                target_claim_id_digest,
                target_path,
                permissions,
                source_version,
                integrity_digest,
                content,
            ) = file.into_parts();
            if !safe_absolute_container_path(&target_path) || permissions > 0o777 {
                return Err(provider_contract());
            }
            let expected_digest = integrity_digest
                .as_str()
                .strip_prefix("sha256:")
                .ok_or_else(provider_contract)?;
            let mut header = tar::Header::new_gnu();
            header.set_size(content.len() as u64);
            header.set_mode(0o600);
            header.set_uid(0);
            header.set_gid(0);
            header.set_mtime(0);
            header.set_cksum();
            content
                .expose(|bytes| {
                    builder.append_data(&mut header, index.to_string(), Cursor::new(bytes))
                })
                .map_err(|_| provider_contract())?;
            publish_arguments.extend([
                target_path.clone(),
                format!("{permissions:o}"),
                expected_digest.to_owned(),
            ]);
            published.push(PublishedProjection {
                projection_id,
                target_claim_id_digest,
                target_path,
                source_version,
            });
        }
        builder.finish().map_err(|_| provider_contract())?;
        let archive = builder.into_inner().map_err(|_| provider_contract())?;
        let secret =
            SecretBytes::new_zeroizing(archive.into_inner()).map_err(|_| provider_contract())?;
        let suffix = random_suffix()?;
        let batch_path = format!("/tmp/spacesuit-projections-{suffix}");
        let count = published.len().to_string();
        let mut arguments = strings([
            "container",
            "exec",
            "--interactive",
            "--user",
            resources.runtime_user.as_str(),
            "--workdir",
            WORKSPACE_PATH,
            resources.container_name.as_str(),
            "/bin/sh",
            "-c",
            PROJECTION_BATCH_PUBLISH_SCRIPT,
            "spacesuit-projection-batch-publisher",
            batch_path.as_str(),
            count.as_str(),
            suffix.as_str(),
        ]);
        arguments.extend(publish_arguments);
        if self
            .successful_docker_with_secret(arguments, secret)
            .is_err()
        {
            return Err(uncertain());
        }
        published
            .into_iter()
            .map(|publication| projection_receipt(resources, publication))
            .collect()
    }

    fn publish_projection_file_owned(
        &mut self,
        resources: &DockerResourceSet,
        file: ProjectionFile,
    ) -> Result<MaterializationReceipt, ProviderFailure> {
        let (
            projection_id,
            target_claim_id_digest,
            target_path,
            permissions,
            source_version,
            integrity_digest,
            content,
        ) = file.into_parts();
        if !safe_absolute_container_path(&target_path) || permissions > 0o777 {
            return Err(provider_contract());
        }
        let parent = target_path
            .rsplit_once('/')
            .map(|(parent, _)| parent)
            .filter(|parent| !parent.is_empty())
            .ok_or_else(provider_contract)?;
        let staging = format!("{target_path}.spacesuit-staging-{}", random_suffix()?);
        let ancestors = absolute_path_ancestors(parent).ok_or_else(provider_contract)?;
        let expected_digest = integrity_digest
            .as_str()
            .strip_prefix("sha256:")
            .ok_or_else(provider_contract)?;
        let mode = format!("{permissions:o}");
        let mut arguments = strings([
            "container",
            "exec",
            "--interactive",
            "--user",
            resources.runtime_user.as_str(),
            "--workdir",
            WORKSPACE_PATH,
            resources.container_name.as_str(),
            "/bin/sh",
            "-c",
            PROJECTION_PUBLISH_SCRIPT,
            "spacesuit-projection-publisher",
            target_path.as_str(),
            staging.as_str(),
            parent,
            mode.as_str(),
            expected_digest,
        ]);
        arguments.extend(ancestors);
        if self
            .successful_docker_with_secret(arguments, content)
            .is_err()
        {
            return Err(uncertain());
        }
        projection_receipt(
            resources,
            PublishedProjection {
                projection_id,
                target_claim_id_digest,
                target_path,
                source_version,
            },
        )
    }

    pub fn start_desktop_ssh(
        &mut self,
        recorded: &DockerResourceSet,
        process: &AppServerProcess,
        authorized_public_key: &[u8],
    ) -> Result<DockerDesktopSshReady, ProviderFailure> {
        self.start_environment_ssh(recorded, process, authorized_public_key, None)
    }

    /// Start the one environment SSH service used by official clients and,
    /// when provisioned, by the installation Radio Hub. The Radio key is
    /// always restricted to the fixed agent-session command; it can never
    /// select a shell, command, path, identity, or upstream app-server.
    pub fn start_environment_ssh(
        &mut self,
        recorded: &DockerResourceSet,
        process: &AppServerProcess,
        desktop_authorized_public_key: &[u8],
        radio_session: Option<(&[u8], u64)>,
    ) -> Result<DockerDesktopSshReady, ProviderFailure> {
        self.ensure_environment_ssh(
            recorded,
            process,
            Some(desktop_authorized_public_key),
            radio_session,
            None,
        )
    }

    pub(crate) fn start_runtime_ssh(
        &mut self,
        recorded: &DockerResourceSet,
        process: &AppServerProcess,
        radio_session: Option<(&[u8], u64)>,
    ) -> Result<DockerDesktopSshReady, ProviderFailure> {
        self.ensure_environment_ssh(recorded, process, None, radio_session, None)
    }

    fn ensure_environment_ssh(
        &mut self,
        recorded: &DockerResourceSet,
        process: &AppServerProcess,
        desktop_authorized_public_key: Option<&[u8]>,
        radio_session: Option<(&[u8], u64)>,
        expected_host_public_key: Option<&str>,
    ) -> Result<DockerDesktopSshReady, ProviderFailure> {
        let resources = self.running_owned_resources(recorded)?;
        if !self.require_network_admission(&resources)?
            || !process.running
            || process.process_generation == 0
            || process.primary_container_id != resources.container_ownership.resource_id
            || !process.socket_path.starts_with(APP_SERVER_ROOT)
            || !self.container_socket_exists(&resources, &process.socket_path)?
        {
            return Err(provider_contract());
        }
        let observed_app_servers = self.observe_codex_processes(&resources)?;
        if observed_app_servers.len() != 1
            || observed_app_servers[0].pid != process.pid.unwrap_or_default()
            || observed_app_servers[0].socket_path != process.socket_path
        {
            return Err(provider_contract());
        }
        let desktop_authorized_public_key = desktop_authorized_public_key
            .map(|key| normalize_ed25519_public_key(key).ok_or_else(provider_contract))
            .transpose()?;
        let radio_hub_attachment = radio_session
            .map(|_| self.verified_radio_hub_attachment(&resources))
            .transpose()?;
        let radio_authorized_key = radio_session
            .map(|(public_key, environment_generation)| {
                let public_key =
                    normalize_ed25519_public_key(public_key).ok_or_else(provider_contract)?;
                if desktop_authorized_public_key.as_ref() == Some(&public_key) {
                    return Err(provider_contract());
                }
                restricted_radio_authorized_key(
                    &resources,
                    process,
                    environment_generation,
                    &public_key,
                    radio_hub_attachment
                        .as_ref()
                        .ok_or_else(provider_contract)?
                        .ipv4,
                )
                .ok_or_else(provider_contract)
            })
            .transpose()?;
        let publication =
            RequestedPublication::codex_desktop_ssh().map_err(|_| provider_contract())?;
        let observed = self
            .observe_container(&resources.container_name)
            .map_err(|issue| match issue {
                ObservationIssue::Mismatch => provider_contract(),
                ObservationIssue::Failure(failure) => failure,
            })?
            .ok_or_else(provider_contract)?;
        let endpoint = desktop_ssh_endpoint(&resources, &publication, &observed)?;

        let codex_home = codex_home_path(&resources.runtime_user);
        let directory = format!("{codex_home}/{DESKTOP_SSH_DIRECTORY_NAME}");
        let host_key = format!("{directory}/host_key");
        let host_public_key_path = format!("{host_key}.pub");
        let authorized_keys_path = format!("{directory}/authorized_keys");
        let configuration = format!("{directory}/sshd_config");
        let pid_file = format!("{directory}/sshd.pid");
        let control_directory = format!("{codex_home}/app-server-control");
        let control_socket = format!("{control_directory}/app-server-control.sock");

        let mut host_public_key = self
            .container_read_file(
                &resources,
                &host_public_key_path,
                resources.runtime_user.as_str(),
                1024,
            )?
            .and_then(|bytes| normalize_ed25519_public_key(&bytes));
        if let Some(expected) = expected_host_public_key {
            if normalize_ed25519_public_key(expected.as_bytes()).as_deref() != Some(expected)
                || host_public_key.as_deref() != Some(expected)
            {
                return Err(provider_contract());
            }
        } else {
            let mut probe = self.docker(strings([
                "container",
                "exec",
                "--user",
                resources.runtime_user.as_str(),
                resources.container_name.as_str(),
                "/bin/sh",
                "-c",
                DESKTOP_SSH_HOST_KEY_PROBE_SCRIPT,
                "spacesuit-ssh-host-probe",
                directory.as_str(),
                host_key.as_str(),
                host_public_key_path.as_str(),
            ]))?;
            let derived = match probe.exit_code {
                Some(0) => Some(
                    normalize_ed25519_public_key(&probe.stdout).ok_or_else(provider_contract)?,
                ),
                Some(42) => None,
                Some(41) => return Err(provider_contract()),
                _ => {
                    return Err(ProviderFailure {
                        retryable: true,
                        may_have_mutated: false,
                    });
                }
            };
            probe.stdout.zeroize();
            probe.stderr.zeroize();
            if let Some(derived) = &derived
                && host_public_key.as_ref() != Some(derived)
            {
                self.publish_desktop_ssh_file(
                    &resources,
                    &host_public_key_path,
                    "0600",
                    format!("{derived}\n").into_bytes(),
                )?;
            }
            host_public_key = derived;
        }
        if host_public_key.is_none() {
            self.container_exec(
                &resources,
                resources.runtime_user.as_str(),
                ["mkdir", "--parents", "--mode", "0700", directory.as_str()],
                true,
            )?;
            self.container_exec(
                &resources,
                resources.runtime_user.as_str(),
                [
                    "rm",
                    "--force",
                    host_key.as_str(),
                    host_public_key_path.as_str(),
                ],
                true,
            )?;
            self.container_exec(
                &resources,
                resources.runtime_user.as_str(),
                [
                    "/usr/bin/ssh-keygen",
                    "-q",
                    "-t",
                    "ed25519",
                    "-N",
                    "",
                    "-C",
                    "spacesuit",
                    "-f",
                    host_key.as_str(),
                ],
                true,
            )?;
            host_public_key = self
                .container_read_file(
                    &resources,
                    &host_public_key_path,
                    resources.runtime_user.as_str(),
                    1024,
                )?
                .and_then(|bytes| normalize_ed25519_public_key(&bytes));
        }
        let host_public_key = host_public_key.ok_or_else(provider_contract)?;
        self.container_exec(
            &resources,
            resources.runtime_user.as_str(),
            ["mkdir", "--parents", "--mode", "0700", directory.as_str()],
            true,
        )?;

        let mut authorized_keys = desktop_authorized_public_key
            .map(|key| format!("{key}\n"))
            .unwrap_or_default();
        if let Some(radio_authorized_key) = radio_authorized_key {
            authorized_keys.push_str(&radio_authorized_key);
            authorized_keys.push('\n');
        }
        if authorized_keys.is_empty() {
            return Err(provider_contract());
        }
        self.publish_desktop_ssh_file(
            &resources,
            &authorized_keys_path,
            "0600",
            authorized_keys.into_bytes(),
        )?;
        let sshd_configuration = format!(
            "Port {}\nListenAddress 0.0.0.0\nHostKey {host_key}\nPidFile {pid_file}\nAuthorizedKeysFile {authorized_keys_path}\nAllowUsers {}\nAuthenticationMethods publickey\nPubkeyAuthentication yes\nPasswordAuthentication no\nKbdInteractiveAuthentication no\nPermitEmptyPasswords no\nPermitRootLogin no\nPermitUserEnvironment no\nUsePAM no\nStrictModes yes\nDisableForwarding yes\nX11Forwarding no\nPermitTunnel no\nPrintMotd no\nPrintLastLog no\nUseDNS no\nLogLevel ERROR\nSetEnv CODEX_SSH_SKIP_APP_SERVER_BOOT=true CODEX_HOME={codex_home}\nSubsystem sftp internal-sftp\n",
            publication.environment_port,
            resources.runtime_user.as_str(),
        );
        self.publish_desktop_ssh_file(
            &resources,
            &configuration,
            "0600",
            sshd_configuration.into_bytes(),
        )?;
        self.container_exec(
            &resources,
            resources.runtime_user.as_str(),
            [
                "mkdir",
                "--parents",
                "--mode",
                "0700",
                control_directory.as_str(),
            ],
            true,
        )?;
        self.container_exec(
            &resources,
            resources.runtime_user.as_str(),
            [
                "ln",
                "--symbolic",
                "--force",
                "--no-dereference",
                process.socket_path.as_str(),
                control_socket.as_str(),
            ],
            true,
        )?;
        if !self.container_socket_exists(&resources, &control_socket)? {
            return Err(uncertain());
        }

        let running = self.observe_desktop_sshd(&resources, &configuration)?;
        if running > 1 {
            return Err(provider_contract());
        }
        if running == 0 {
            self.successful_docker(
                strings([
                    "container",
                    "exec",
                    "--detach",
                    "--user",
                    resources.runtime_user.as_str(),
                    "--workdir",
                    WORKSPACE_PATH,
                    resources.container_name.as_str(),
                    "/usr/sbin/sshd",
                    "-D",
                    "-e",
                    "-f",
                    configuration.as_str(),
                ]),
                true,
            )?;
        }
        let deadline = Instant::now() + DESKTOP_SSH_READY_TIMEOUT;
        loop {
            if self.desktop_ssh_host_key_is_ready(
                &resources,
                publication.environment_port,
                &host_public_key,
            )? {
                return Ok(DockerDesktopSshReady {
                    endpoint,
                    radio_endpoint: radio_hub_attachment
                        .as_ref()
                        .map(|_| DockerRadioSshEndpoint {
                            host: resources.container_name.clone(),
                            port: publication.environment_port,
                            runtime_user: resources.runtime_user.clone(),
                        }),
                    host_public_key,
                });
            }
            if Instant::now() >= deadline {
                return Err(uncertain());
            }
            thread::sleep(Duration::from_millis(100));
        }
    }

    pub(crate) fn restore_environment_ssh(
        &mut self,
        recorded: &DockerResourceSet,
        process: &AppServerProcess,
        desktop_authorized_public_key: Option<&[u8]>,
        radio_authorized_public_key: Option<&[u8]>,
        environment_generation: u64,
        expected_host_public_key: &str,
    ) -> Result<DockerDesktopSshReady, ProviderFailure> {
        self.ensure_environment_ssh(
            recorded,
            process,
            desktop_authorized_public_key,
            radio_authorized_public_key.map(|key| (key, environment_generation)),
            Some(expected_host_public_key),
        )
    }

    fn publish_desktop_ssh_file(
        &mut self,
        resources: &DockerResourceSet,
        target: &str,
        mode: &str,
        content: Vec<u8>,
    ) -> Result<(), ProviderFailure> {
        if !runtime_home_path(resources, target)
            || !matches!(mode, "0600" | "0644")
            || content.len() > 16 * 1024
        {
            return Err(provider_contract());
        }
        let arguments = strings([
            "container",
            "exec",
            "--interactive",
            "--user",
            resources.runtime_user.as_str(),
            "--workdir",
            WORKSPACE_PATH,
            resources.container_name.as_str(),
            "/bin/sh",
            "-c",
            DESKTOP_SSH_FILE_PUBLISH_SCRIPT,
            "spacesuit-desktop-ssh-file",
            target,
            mode,
        ]);
        let content = SecretBytes::new(content).map_err(|_| provider_contract())?;
        self.successful_docker_with_secret(arguments, content)?;
        Ok(())
    }

    fn observe_desktop_sshd(
        &mut self,
        resources: &DockerResourceSet,
        configuration: &str,
    ) -> Result<usize, ProviderFailure> {
        let outcome = self.container_exec(
            resources,
            resources.runtime_user.as_str(),
            ["ps", "--no-headers", "-eo", "args"],
            false,
        )?;
        let expected = format!("/usr/sbin/sshd -D -e -f {configuration}");
        let output = std::str::from_utf8(&outcome.stdout).map_err(|_| provider_contract())?;
        Ok(output
            .lines()
            .filter(|line| line.trim() == expected)
            .count())
    }

    fn desktop_ssh_host_key_is_ready(
        &mut self,
        resources: &DockerResourceSet,
        port: u16,
        expected: &str,
    ) -> Result<bool, ProviderFailure> {
        let port = port.to_string();
        let mut outcome = self.docker(strings([
            "container",
            "exec",
            "--user",
            resources.runtime_user.as_str(),
            resources.container_name.as_str(),
            "/usr/bin/ssh-keyscan",
            "-T",
            "1",
            "-t",
            "ed25519",
            "-p",
            port.as_str(),
            "127.0.0.1",
        ]))?;
        let ready = outcome.exit_code == Some(0)
            && std::str::from_utf8(&outcome.stdout)
                .ok()
                .is_some_and(|output| ssh_keyscan_contains(output, expected));
        outcome.stdout.zeroize();
        outcome.stderr.zeroize();
        Ok(ready)
    }

    pub fn open_app_server_proxy(
        &mut self,
        recorded: &DockerResourceSet,
        process: &AppServerProcess,
    ) -> Result<DockerProxyConnection, ProviderFailure> {
        let resources = self.validate_app_server_proxy_target(recorded, process)?;
        self.spawn_app_server_proxy(&resources, process)
    }

    pub(crate) fn validate_app_server_proxy_target(
        &mut self,
        recorded: &DockerResourceSet,
        process: &AppServerProcess,
    ) -> Result<DockerResourceSet, ProviderFailure> {
        let resources = match self.observe_recorded(recorded) {
            Ok(resources) => resources,
            Err(ObservationIssue::Mismatch) => return Err(provider_contract()),
            Err(ObservationIssue::Failure(failure)) => return Err(failure),
        };
        if !workspace_lifecycle_matches(&resources, true)
            || !self.private_engine_ready(&resources)?
        {
            return Err(provider_contract());
        }
        if !self.require_network_admission(&resources)? {
            return Err(provider_contract());
        }
        if !process.running
            || process.process_generation == 0
            || process.primary_container_id != resources.container_ownership.resource_id
            || !process.socket_path.starts_with(APP_SERVER_ROOT)
            || !self.container_socket_exists(&resources, &process.socket_path)?
        {
            return Err(provider_contract());
        }
        let observed = self.observe_codex_processes(&resources)?;
        if observed.len() != 1
            || observed[0].pid != process.pid.unwrap_or_default()
            || observed[0].socket_path != process.socket_path
        {
            return Err(provider_contract());
        }
        Ok(resources)
    }

    pub(crate) fn reopen_app_server_proxy(
        &mut self,
        recorded: &DockerResourceSet,
        process: &AppServerProcess,
    ) -> Result<DockerProxyConnection, ProviderFailure> {
        if recorded.network_access == DockerNetworkAccess::Isolated
            || recorded.private_engine.is_some()
        {
            return self.open_app_server_proxy(recorded, process);
        }
        if !recorded_proxy_target_matches(recorded, process, &self.target) {
            return Err(provider_contract());
        }
        self.spawn_app_server_proxy(recorded, process)
    }

    fn spawn_app_server_proxy(
        &self,
        resources: &DockerResourceSet,
        process: &AppServerProcess,
    ) -> Result<DockerProxyConnection, ProviderFailure> {
        let pid = process.pid.ok_or_else(provider_contract)?.to_string();
        let arguments = strings([
            "--context",
            self.execution_context.as_str(),
            "container",
            "exec",
            "--interactive",
            "--user",
            resources.runtime_user.as_str(),
            "--workdir",
            WORKSPACE_PATH,
            resources.container_ownership.resource_id.as_str(),
            "/bin/sh",
            "-c",
            APP_SERVER_PROXY_SCRIPT,
            "spacesuit-app-server-proxy",
            CODEX_INSTALL_PATH,
            pid.as_str(),
            process.socket_path.as_str(),
        ]);
        let child = native_docker_command(&arguments)
            .map_err(|_| provider_contract())?
            .spawn_piped()
            .map_err(|_| ProviderFailure {
                retryable: true,
                may_have_mutated: false,
            })?;
        Ok(DockerProxyConnection { child })
    }

    #[cfg(test)]
    fn with_runner(target: DockerTarget, runner: Box<dyn CommandRunner>) -> Self {
        let execution_context = Id::new(target.context()).expect("Docker target context is an ID");
        Self {
            target,
            execution_context,
            mounted_engine: false,
            runner,
            nvidia_gpu_support: None,
            workspace_https_credential: None,
            workspace_ssh_credential: None,
            workspace_checkpoint: None,
            pending_network_admissions: BTreeMap::new(),
            active_network_admissions: BTreeMap::new(),
            borrowed_network_admissions: BTreeMap::new(),
        }
    }

    fn docker(&mut self, arguments: Vec<String>) -> Result<CommandOutput, ProviderFailure> {
        let mut exact = vec![
            "--context".to_owned(),
            self.execution_context.as_str().to_owned(),
        ];
        exact.extend(arguments);
        self.runner.run(&exact).map_err(|()| ProviderFailure {
            retryable: true,
            may_have_mutated: false,
        })
    }

    fn docker_with_workspace_https_credential(
        &mut self,
        arguments: Vec<String>,
        repository: &RepositoryIdentity,
    ) -> Result<CommandOutput, ProviderFailure> {
        let mut exact = vec![
            "--context".to_owned(),
            self.execution_context.as_str().to_owned(),
        ];
        exact.extend(arguments);
        let handle = repository
            .credential_handle()
            .ok_or_else(provider_contract)?;
        let authority = https_remote_authority(repository).ok_or_else(provider_contract)?;
        let (runner, credential) = (
            &mut self.runner,
            self.workspace_https_credential
                .as_ref()
                .ok_or_else(provider_contract)?,
        );
        if credential.handle.as_str() != handle || !credential.host.eq_ignore_ascii_case(authority)
        {
            return Err(provider_contract());
        }
        runner
            .run_with_secret_environment(
                &exact,
                "GIT_CONFIG_VALUE_0",
                &credential.authorization_header,
            )
            .map_err(|()| ProviderFailure {
                retryable: true,
                may_have_mutated: false,
            })
    }

    fn matching_workspace_https_credential(
        &self,
        repository: &RepositoryIdentity,
    ) -> Option<&WorkspaceHttpsCredential> {
        let handle = repository.credential_handle()?;
        let authority = https_remote_authority(repository)?;
        self.workspace_https_credential
            .as_ref()
            .filter(|credential| {
                credential.handle.as_str() == handle
                    && credential.host.eq_ignore_ascii_case(authority)
            })
    }

    fn matching_workspace_ssh_credential(
        &self,
        repository: &RepositoryIdentity,
    ) -> Option<&WorkspaceSshCredential> {
        let handle = repository.credential_handle()?;
        let authority = ssh_remote_authority(repository)?;
        self.workspace_ssh_credential.as_ref().filter(|credential| {
            credential.handle.as_str() == handle && credential.host.eq_ignore_ascii_case(authority)
        })
    }

    fn successful_docker_with_secret(
        &mut self,
        arguments: Vec<String>,
        secret: SecretBytes,
    ) -> Result<CommandOutput, ProviderFailure> {
        let mut exact = vec![
            "--context".to_owned(),
            self.execution_context.as_str().to_owned(),
        ];
        exact.extend(arguments);
        let outcome = self
            .runner
            .run_with_secret(&exact, secret)
            .map_err(|()| uncertain())?;
        if outcome.exit_code == Some(0) {
            Ok(outcome)
        } else {
            Err(uncertain())
        }
    }

    fn successful_docker_with_environment(
        &mut self,
        arguments: Vec<String>,
        environment: &[ProjectionEnvironment],
        may_have_mutated: bool,
    ) -> Result<CommandOutput, ProviderFailure> {
        let mut exact = vec![
            "--context".to_owned(),
            self.execution_context.as_str().to_owned(),
        ];
        exact.extend(arguments);
        let outcome = self
            .runner
            .run_with_environment(&exact, environment)
            .map_err(|()| ProviderFailure {
                retryable: !may_have_mutated,
                may_have_mutated,
            })?;
        if outcome.exit_code == Some(0) {
            Ok(outcome)
        } else {
            Err(ProviderFailure {
                retryable: !may_have_mutated,
                may_have_mutated,
            })
        }
    }

    fn successful_docker_with_input(
        &mut self,
        arguments: Vec<String>,
        input: Vec<u8>,
        may_have_mutated: bool,
    ) -> Result<CommandOutput, ProviderFailure> {
        let mut exact = vec![
            "--context".to_owned(),
            self.execution_context.as_str().to_owned(),
        ];
        exact.extend(arguments);
        let outcome = self
            .runner
            .run_with_input(&exact, input)
            .map_err(|()| ProviderFailure {
                retryable: !may_have_mutated,
                may_have_mutated,
            })?;
        if outcome.exit_code == Some(0) {
            Ok(outcome)
        } else {
            Err(ProviderFailure {
                retryable: !may_have_mutated,
                may_have_mutated,
            })
        }
    }

    fn successful_docker_with_input_and_environment(
        &mut self,
        arguments: Vec<String>,
        input: Vec<u8>,
        environment: &[ProjectionEnvironment],
        may_have_mutated: bool,
    ) -> Result<CommandOutput, ProviderFailure> {
        let mut exact = vec![
            "--context".to_owned(),
            self.execution_context.as_str().to_owned(),
        ];
        exact.extend(arguments);
        let outcome = self
            .runner
            .run_with_input_and_environment(&exact, input, environment)
            .map_err(|()| ProviderFailure {
                retryable: !may_have_mutated,
                may_have_mutated,
            })?;
        if outcome.exit_code == Some(0) {
            Ok(outcome)
        } else {
            Err(ProviderFailure {
                retryable: !may_have_mutated,
                may_have_mutated,
            })
        }
    }

    fn running_owned_resources(
        &mut self,
        recorded: &DockerResourceSet,
    ) -> Result<DockerResourceSet, ProviderFailure> {
        let resources = match self.observe_recorded(recorded) {
            Ok(resources) => resources,
            Err(ObservationIssue::Mismatch) => return Err(provider_contract()),
            Err(ObservationIssue::Failure(failure)) => return Err(failure),
        };
        if workspace_lifecycle_matches(&resources, true) && self.private_engine_ready(&resources)? {
            Ok(resources)
        } else {
            Err(provider_contract())
        }
    }

    fn spawn_container_process(
        &self,
        resources: &DockerResourceSet,
        argv: &[String],
    ) -> Result<Child, ProviderFailure> {
        self.spawn_container_process_as(
            resources,
            resources.runtime_user.as_str(),
            WORKSPACE_PATH,
            argv,
        )
    }

    fn spawn_container_process_as(
        &self,
        resources: &DockerResourceSet,
        user: &str,
        workdir: &str,
        argv: &[String],
    ) -> Result<Child, ProviderFailure> {
        let mut command = NativeCommand::new("docker").map_err(|_| provider_contract())?;
        command = command.args([
            "--context",
            self.execution_context.as_str(),
            "container",
            "exec",
            "--interactive",
            "--user",
            user,
            "--workdir",
            workdir,
            resources.container_name.as_str(),
        ]);
        command = command.args(argv.iter().map(String::as_str));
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
        command.spawn_piped().map_err(|_| ProviderFailure {
            retryable: true,
            may_have_mutated: false,
        })
    }

    fn successful_docker(
        &mut self,
        arguments: Vec<String>,
        may_have_mutated: bool,
    ) -> Result<CommandOutput, ProviderFailure> {
        let outcome = self.docker(arguments).map_err(|mut failure| {
            failure.may_have_mutated = may_have_mutated;
            failure
        })?;
        if outcome.exit_code == Some(0) {
            Ok(outcome)
        } else {
            Err(ProviderFailure {
                retryable: !may_have_mutated,
                may_have_mutated,
            })
        }
    }

    fn discover(&mut self) -> Result<Handled, ProviderFailure> {
        let version_output = self.successful_docker(
            vec![
                "version".to_owned(),
                "--format".to_owned(),
                "{{json .Server}}".to_owned(),
            ],
            false,
        )?;
        let version: ServerVersion =
            serde_json::from_slice(&version_output.stdout).map_err(|_| ProviderFailure {
                retryable: false,
                may_have_mutated: false,
            })?;
        let info_output = self.successful_docker(
            vec![
                "info".to_owned(),
                "--format".to_owned(),
                "{{json .}}".to_owned(),
            ],
            false,
        )?;
        let info: EngineInfo =
            serde_json::from_slice(&info_output.stdout).map_err(|_| ProviderFailure {
                retryable: false,
                may_have_mutated: false,
            })?;
        if !ordinary_fact(&version.version)
            || !ordinary_fact(&version.api_version)
            || !ordinary_fact(&version.operating_system)
            || !ordinary_fact(&version.architecture)
            || !ordinary_fact(&version.platform.name)
            || !ordinary_fact(&info.server_version)
            || !ordinary_fact(&info.operating_system)
            || !ordinary_fact(&info.os_type)
            || !ordinary_fact(&info.architecture)
            || !ordinary_fact(&info.driver)
            || !target_product_matches(
                self.target.product(),
                &version.platform.name,
                &info.operating_system,
            )
            || version.version != info.server_version
            || !same_engine_platform(
                &version.operating_system,
                &version.architecture,
                &info.os_type,
                &info.architecture,
            )
        {
            return Err(ProviderFailure {
                retryable: false,
                may_have_mutated: false,
            });
        }
        let security_options = info.security_options.ok_or_else(provider_contract)?;
        if security_options.iter().any(|value| !ordinary_fact(value)) {
            return Err(provider_contract());
        }
        let driver_status = info.driver_status.ok_or_else(provider_contract)?;
        let snapshotter = parse_snapshotter(&driver_status)?;
        let daemon_mode = if security_options.iter().any(|option| {
            option
                .split(',')
                .any(|field| field.eq_ignore_ascii_case("name=rootless"))
        }) {
            DockerDaemonMode::Rootless
        } else {
            DockerDaemonMode::Rootful
        };
        let (host_os, host_architecture) = if self.mounted_engine {
            logical_engine_host_cell(&self.target, &info.architecture)?
        } else {
            native_host_cell()?
        };
        let nvidia_gpu_support =
            gpu_runtime_is_supported(&self.target, info.runtimes.keys().map(String::as_str));
        self.nvidia_gpu_support = Some(nvidia_gpu_support);
        Handled::success(DockerFoundationResponse::Discovery(DockerDiscovery {
            target: self.target.clone(),
            runtime: DockerRuntimeIdentity {
                target_fingerprint: self.target.fingerprint().clone(),
                product: self.target.product(),
                version: version.version,
                host_os,
                host_architecture,
                context_id: Id::new(self.target.context()).map_err(|_| provider_contract())?,
                engine_api: version.api_version,
                endpoint_kind: self.target.endpoint_kind(),
                daemon_mode,
                storage_driver: info.driver,
                snapshotter,
                nvidia_gpu_support,
            },
        }))
    }

    fn ensure_workspace(
        &mut self,
        metadata: &RequestMetadata,
        request: EnsureWorkspaceRequest,
    ) -> Result<Handled, ProviderFailure> {
        self.ensure_workspace_mode(metadata, request, None, None)
    }

    fn inspect_retained_workspace(
        &mut self,
        prior: &DockerResourceSet,
        allow_volume: bool,
    ) -> Result<Option<WorkspacePreparation>, ProviderFailure> {
        let primary = match &prior.compute_instance_id {
            Some(id) => self
                .observe_container(id.as_str())
                .map_err(observation_failure)?,
            None => None,
        };
        let labels = if let Some(primary) = primary {
            require_fresh_ownership(
                &self.target,
                &prior.container_name,
                &primary.config.labels,
                &prior.container_ownership,
            )?;
            Some(primary.config.labels)
        } else if allow_volume && let Some(name) = &prior.volume_name {
            match self.observe_volume(name).map_err(observation_failure)? {
                Some(volume) if recorded_matches_volume(prior, &volume, &self.target) => {
                    Some(volume.labels)
                }
                Some(_) => return Err(provider_contract()),
                None => None,
            }
        } else {
            None
        };
        let Some(labels) = labels else {
            return Ok(None);
        };
        let plan_digest = labels
            .get(LABEL_PLAN)
            .cloned()
            .and_then(|value| Digest::try_from(value).ok())
            .ok_or_else(provider_contract)?;
        let resolution = match (
            labels.get(LABEL_REMOTE_REF),
            labels.get(LABEL_REMOTE_COMMIT),
        ) {
            (Some(reference), Some(commit)) => Some(
                RemoteRefResolution::new(
                    serde_json::from_str(reference).map_err(|_| provider_contract())?,
                    commit.clone(),
                    RefSource::Authored,
                )
                .map_err(|_| provider_contract())?,
            ),
            (None, None) => None,
            _ => return Err(provider_contract()),
        };
        Ok(Some(WorkspacePreparation::Retained {
            workspace_id: prior.workspace_id.clone(),
            plan_digest,
            resolution,
        }))
    }

    fn prepare_workspace_for_ensure(
        &mut self,
        metadata: &RequestMetadata,
        request: &EnsureWorkspaceRequest,
        networked: bool,
    ) -> Result<WorkspacePreparation, ProviderFailure> {
        // Acquisition settings describe the next checkout. A surviving exact
        // workspace keeps its original acquisition binding and contents.
        if let Some(prior) = &request.prior_resources {
            if prior.owner_id != request.owner_id
                || prior.environment_id != request.environment_id
                || prior.environment_instance_id != request.environment_instance_id
                || !recorded_resource_contract_matches(prior, &self.target)
            {
                return Err(provider_contract());
            }
            if let Some(retained) = self.inspect_retained_workspace(
                prior,
                request.storage.workspace == StorageMode::Volume,
            )? {
                return Ok(retained);
            }
        }
        match &request.workspace {
            PreparedWorkspace::Local(plan) => {
                if !matches!(
                    plan.creation(),
                    ResolvedWorkspaceCreation::LocalOnly { initial_branch }
                        if initial_branch == "main"
                ) {
                    return Ok(WorkspacePreparation::Rejected(Handled::rejected(
                        FoundationRejectionCode::DkrContractMismatch,
                        "a pre-resolved remote cannot replace the configured workspace intent",
                    )));
                }
                Ok(WorkspacePreparation::Ready {
                    plan: plan.clone(),
                    remote: None,
                })
            }
            PreparedWorkspace::Remote(intent) => {
                let credential_available = match intent.repository().canonical_remote().kind() {
                    GitRemoteKind::Https => self
                        .matching_workspace_https_credential(intent.repository())
                        .is_some(),
                    GitRemoteKind::Ssh => self
                        .matching_workspace_ssh_credential(intent.repository())
                        .is_some(),
                };
                if let Some(rejection) = remote_acquisition_rejection(
                    request,
                    intent.repository(),
                    networked,
                    credential_available,
                ) {
                    return Ok(WorkspacePreparation::Rejected(rejection));
                }
                let workspace_id = match Id::new(intent.workspace_id()) {
                    Ok(workspace_id) => workspace_id,
                    Err(_) => {
                        return Ok(WorkspacePreparation::Rejected(Handled::rejected(
                            FoundationRejectionCode::DkrContractMismatch,
                            "workspace identity cannot be represented by the foundational provider",
                        )));
                    }
                };
                let volume_name = resource_name(
                    "workspace",
                    &request.owner_id,
                    &request.environment_id,
                    &workspace_id,
                );
                let pinned_resolution = self
                    .workspace_checkpoint
                    .as_ref()
                    .map(|plan| {
                        let ResolvedWorkspaceCreation::Remote {
                            resolved_ref,
                            ref_source,
                            ..
                        } = plan.creation()
                        else {
                            return Err(provider_contract());
                        };
                        let resolution = RemoteRefResolution::new(
                            resolved_ref.selected().clone(),
                            resolved_ref.commit(),
                            *ref_source,
                        )
                        .map_err(|_| provider_contract())?;
                        if intent
                            .resolve(resolution.clone())
                            .map_err(|_| provider_contract())?
                            != *plan
                        {
                            return Err(provider_contract());
                        }
                        Ok(resolution)
                    })
                    .transpose()?;
                let current_name = request
                    .prior_resources
                    .as_ref()
                    .map(|prior| prior.container_name.clone())
                    .unwrap_or_else(|| {
                        environment_container_name(
                            &request.owner_id,
                            &request.environment_instance_id,
                        )
                    });
                let mut current = self
                    .observe_container(&current_name)
                    .map_err(observation_failure)?;
                if current.is_none()
                    && let Some(id) = request
                        .prior_resources
                        .as_ref()
                        .and_then(|prior| prior.compute_instance_id.as_ref())
                {
                    current = self
                        .observe_container(id.as_str())
                        .map_err(observation_failure)?;
                }
                let retained_resolution = current.as_ref().and_then(|container| {
                    let labels = &container.config.labels;
                    let owned = [
                        (LABEL_OWNER, request.owner_id.as_str()),
                        (LABEL_ENVIRONMENT, request.environment_id.as_str()),
                        (LABEL_WORKSPACE, workspace_id.as_str()),
                        (LABEL_TARGET, self.target.fingerprint().as_str()),
                        (LABEL_RESOURCE_KIND, "primary-container"),
                    ]
                    .iter()
                    .all(|(key, value)| labels.get(*key).is_some_and(|actual| actual == value));
                    owned
                        .then(|| remote_resolution_from_labels(intent, labels))
                        .flatten()
                });
                let retained_volume = if request.storage.workspace == StorageMode::Volume {
                    self.observe_volume(&volume_name)
                } else {
                    Ok(None)
                };
                let resolution = if let Some(resolution) = retained_resolution {
                    resolution
                } else {
                    match retained_volume {
                        Ok(Some(volume)) => {
                            match remote_resolution_from_labels(intent, &volume.labels) {
                                Some(resolution) => resolution,
                                None => {
                                    return Ok(WorkspacePreparation::Rejected(Handled::rejected(
                                        FoundationRejectionCode::DkrOwnershipMismatch,
                                        "the existing workspace volume has no valid acquisition resolution",
                                    )));
                                }
                            }
                        }
                        Ok(None) if pinned_resolution.is_some() => pinned_resolution
                            .clone()
                            .expect("checked pinned resolution"),
                        Ok(None) => {
                            match self.resolve_remote_ref(
                                metadata,
                                request,
                                intent,
                                &workspace_id,
                            )? {
                                RemoteResolutionAttempt::Ready(resolution) => resolution,
                                RemoteResolutionAttempt::Rejected(rejection) => {
                                    return Ok(WorkspacePreparation::Rejected(*rejection));
                                }
                            }
                        }
                        Err(ObservationIssue::Mismatch) => {
                            return Ok(WorkspacePreparation::Rejected(Handled::rejected(
                                FoundationRejectionCode::DkrOwnershipMismatch,
                                "the existing workspace volume cannot be inspected exactly",
                            )));
                        }
                        Err(ObservationIssue::Failure(failure)) => return Err(failure),
                    }
                };
                if pinned_resolution
                    .as_ref()
                    .is_some_and(|pinned| pinned != &resolution)
                {
                    return Err(provider_contract());
                }
                let plan = match intent.resolve(resolution.clone()) {
                    Ok(plan) => plan,
                    Err(_) => {
                        return Ok(WorkspacePreparation::Rejected(Handled::rejected(
                            FoundationRejectionCode::DkrContractMismatch,
                            "the acquired ref does not match the configured workspace selector",
                        )));
                    }
                };
                Ok(WorkspacePreparation::Ready {
                    plan,
                    remote: Some(RemoteAcquisition {
                        repository: intent.repository().clone(),
                        resolution,
                        shallow: intent.shallow(),
                        depth: intent.depth(),
                        submodules: intent.submodules(),
                        lfs: intent.lfs(),
                    }),
                })
            }
        }
    }

    fn resolve_remote_ref(
        &mut self,
        metadata: &RequestMetadata,
        request: &EnsureWorkspaceRequest,
        intent: &RemoteWorkspaceIntent,
        workspace_id: &Id,
    ) -> Result<RemoteResolutionAttempt, ProviderFailure> {
        if let Some(reference) = intent.requested_ref()
            && reference.kind() == WorkspaceRefKind::Commit
        {
            let resolution =
                RemoteRefResolution::new(reference.clone(), reference.value(), RefSource::Authored)
                    .map_err(|_| provider_contract())?;
            return Ok(RemoteResolutionAttempt::Ready(resolution));
        }

        let helper_name = resource_name(
            "workspace-resolver",
            &request.owner_id,
            &request.environment_id,
            workspace_id,
        );
        let acquisition_digest = Digest::of_json(&json!({
            "workspaceId": intent.workspace_id(),
            "repository": intent.repository(),
            "requestedRef": intent.requested_ref(),
            "shallow": intent.shallow(),
            "depth": intent.depth(),
            "submodules": intent.submodules(),
            "lfs": intent.lfs(),
        }))
        .map_err(|_| provider_contract())?;
        let labels = remote_resolver_labels(
            &self.target,
            metadata,
            request,
            workspace_id,
            &acquisition_digest,
        );
        if let Some(observed) = self
            .observe_container(&helper_name)
            .map_err(observation_failure)?
        {
            if !valid_lower_hex(&observed.id, 64)
                || observed.name != format!("/{helper_name}")
                || observed.config.image != request.image.as_str()
                || observed.config.user != request.runtime_user.as_str()
                || !labels_match(&observed.config.labels, &labels, true)
                || observed.mounts.iter().any(|mount| mount.kind != "tmpfs")
            {
                return Ok(RemoteResolutionAttempt::Rejected(Box::new(
                    Handled::rejected(
                        FoundationRejectionCode::DkrOwnershipMismatch,
                        "the retained workspace resolver does not match this acquisition",
                    ),
                )));
            }
            // Ref lookup has no workspace or persistent output. Recover only
            // this operation's temporary helper, by immutable container ID.
            // A committed workspace checkpoint bypasses resolution entirely.
            self.successful_docker(strings(["container", "rm", "--force", &observed.id]), true)?;
            if self
                .container_exists(&helper_name)
                .map_err(cleanup_uncertain)?
            {
                return Err(uncertain());
            }
        }
        let remote = intent.repository().canonical_remote().url();
        let mut git_arguments = strings(["-c", "http.followRedirects=false", "ls-remote"]);
        if let Some(reference) = intent.requested_ref() {
            git_arguments.push("--exit-code".to_owned());
            git_arguments.push(remote.to_owned());
            let Some(remote_ref) = remote_ref_name(reference) else {
                return Ok(RemoteResolutionAttempt::Rejected(Box::new(
                    Handled::rejected(
                        FoundationRejectionCode::DkrContractMismatch,
                        "the selected remote ref is not an exact repository-local ref",
                    ),
                )));
            };
            git_arguments.push(remote_ref.clone());
            if reference.kind() == WorkspaceRefKind::Tag {
                git_arguments.push(format!("{remote_ref}^{{}}"));
            }
        } else {
            git_arguments.extend(strings(["--symref", "--exit-code", remote, "HEAD"]));
        }
        let outcome = if intent.repository().canonical_remote().kind() == GitRemoteKind::Ssh {
            self.ssh_remote_git(
                helper_name.as_str(),
                &labels,
                &request.image,
                &request.runtime_user,
                intent.repository(),
                "bridge",
                None,
                git_arguments,
                false,
            )?
        } else {
            let mut arguments = strings([
                "container",
                "run",
                "--rm",
                "--pull",
                "never",
                "--name",
                helper_name.as_str(),
                "--network",
                "bridge",
                "--cap-drop",
                "ALL",
                "--security-opt",
                "no-new-privileges",
                "--read-only",
                "--tmpfs",
                "/tmp:rw,noexec,nosuid,nodev,size=67108864",
                "--user",
                request.runtime_user.as_str(),
                "--env",
                "HOME=/tmp",
                "--env",
                "GIT_TERMINAL_PROMPT=0",
                "--env",
                "GIT_LFS_SKIP_SMUDGE=1",
                "--env",
                "GIT_CONFIG_NOSYSTEM=1",
                "--env",
                "GIT_CONFIG_GLOBAL=/dev/null",
            ]);
            let credentialed = append_workspace_https_credential_arguments(
                &mut arguments,
                intent.repository(),
                self.matching_workspace_https_credential(intent.repository())
                    .is_some(),
            )?;
            append_labels(&mut arguments, &labels);
            arguments.extend(strings(["--entrypoint", "git", request.image.as_str()]));
            arguments.extend(git_arguments);
            if credentialed {
                self.docker_with_workspace_https_credential(arguments, intent.repository())
            } else {
                self.docker(arguments)
            }
            .map_err(cleanup_uncertain)?
        };
        if self
            .container_exists(&helper_name)
            .map_err(cleanup_uncertain)?
        {
            return Err(uncertain());
        }
        if outcome.exit_code != Some(0) {
            return Ok(RemoteResolutionAttempt::Rejected(Box::new(
                Handled::rejected(
                    FoundationRejectionCode::DkrArtifactIntegrity,
                    "the configured public remote or ref could not be resolved",
                ),
            )));
        }
        let resolution = match intent.requested_ref() {
            Some(reference) => parse_explicit_remote_resolution(&outcome.stdout, reference),
            None => parse_default_remote_resolution(&outcome.stdout),
        };
        match resolution {
            Some(resolution) => Ok(RemoteResolutionAttempt::Ready(resolution)),
            None => Ok(RemoteResolutionAttempt::Rejected(Box::new(
                Handled::rejected(
                    FoundationRejectionCode::DkrArtifactIntegrity,
                    "the configured remote returned no unambiguous commit for the selected ref",
                ),
            ))),
        }
    }

    fn ensure_workspace_mode(
        &mut self,
        metadata: &RequestMetadata,
        mut request: EnsureWorkspaceRequest,
        networked: Option<&EnsureNetworkedWorkspaceRequest>,
        prepared: Option<WorkspacePreparation>,
    ) -> Result<Handled, ProviderFailure> {
        if request.engine_authority.validate_for(&self.target).is_err() {
            return Ok(Handled::rejected(
                FoundationRejectionCode::DkrContractMismatch,
                "engine authority is not exactly bound to the selected Docker target",
            ));
        }
        if request.runtime_security.validate().is_err() || !gpu_intents_are_valid(&request.gpus) {
            return Ok(Handled::rejected(
                FoundationRejectionCode::DkrContractMismatch,
                "runtime-security or GPU intent does not match the closed Docker contract",
            ));
        }
        if !runtime_security_is_supported(&request.runtime_security) {
            return Ok(Handled::unsupported(
                FoundationRejectionCode::DkrCapabilityUnsupported,
                "the selected Docker provider cannot realize and inspect the requested runtime-security combination exactly",
            ));
        }
        if matches!(
            request.runtime_security.seccomp,
            DockerSeccompIntent::Custom { .. }
        ) && !crate::seccomp::is_development(&request.runtime_security.seccomp)
        {
            return Ok(Handled::unsupported(
                FoundationRejectionCode::DkrCapabilityUnsupported,
                "custom seccomp requires an exact profile projection that is not available in this provider build",
            ));
        }
        if request.runtime_security.user_namespace == DockerUserNamespaceIntent::Private {
            return Ok(Handled::unsupported(
                FoundationRejectionCode::DkrCapabilityUnsupported,
                "a private user namespace cannot be discovered and inspected exactly in this provider build",
            ));
        }
        if !gpu_intents_are_supported(&self.target, self.nvidia_gpu_support, &request.gpus) {
            return Ok(Handled::unsupported(
                FoundationRejectionCode::DkrCapabilityUnsupported,
                "the selected Docker provider cannot realize the requested GPU vendor",
            ));
        }
        let private_engine_valid = match (
            request.engine_authority.private().access(),
            request.private_engine.as_ref(),
        ) {
            (DockerPrivateEngineAccess::Deny, None) => true,
            (DockerPrivateEngineAccess::Allow, Some(plan)) => plan.validate().is_ok(),
            _ => false,
        };
        if !private_engine_valid {
            return Ok(Handled::rejected(
                FoundationRejectionCode::DkrContractMismatch,
                "private-engine authority and exact mechanism plan do not agree",
            ));
        }
        if networked.is_some()
            && request.engine_authority.host().access() != DockerHostEngineAccess::Deny
        {
            return Ok(Handled::unsupported(
                FoundationRejectionCode::DkrCapabilityUnsupported,
                "a verified restricted network plan cannot expose raw host-engine authority",
            ));
        }
        if networked.is_some() && !request.runtime_security.is_restrictive() {
            return Ok(Handled::unsupported(
                FoundationRejectionCode::DkrCapabilityUnsupported,
                "a verified restricted network plan requires the exact restrictive runtime-security baseline",
            ));
        }
        let prepared = match prepared {
            Some(prepared) => prepared,
            None => self.prepare_workspace_for_ensure(metadata, &request, networked.is_some())?,
        };
        if let WorkspacePreparation::Rejected(rejection) = prepared {
            return Ok(rejection);
        }
        if let Some(prior) = &request.prior_resources {
            request.creation_nonce = prior.creation_nonce.clone();
        }
        let (mut workspace_id, plan_digest, resolution) = prepared.binding()?;
        if let Some(prior) = &request.prior_resources {
            workspace_id = prior.workspace_id.clone();
        }
        let remote = match prepared {
            WorkspacePreparation::Ready { remote, .. } => remote,
            _ => None,
        };
        let mut expected = if let Some(networked) = networked {
            ExpectedWorkspace::new_networked(
                &self.target,
                metadata,
                networked,
                workspace_id,
                plan_digest,
                resolution.clone(),
            )?
        } else if let Some(resolution) = resolution {
            ExpectedWorkspace::new_remote(
                &self.target,
                metadata,
                &request,
                workspace_id,
                plan_digest,
                resolution,
            )?
        } else {
            ExpectedWorkspace::new(&self.target, metadata, &request, workspace_id, plan_digest)?
        };

        self.bind_retained_storage(&mut expected, request.prior_resources.as_deref())?;
        if let Some(private_engine) = &expected.private_engine
            && !self.image_exists(private_engine.plan.image.as_str())?
        {
            return Ok(Handled::unsupported(
                FoundationRejectionCode::DkrCapabilityUnsupported,
                "the exact private-engine image is not present; Spacesuit never pulls it implicitly",
            ));
        }

        let Some(mut container_exists) = self.select_environment_container_name(
            &mut expected,
            networked
                .and_then(|request| request.retained_resources.as_ref())
                .map(|resources| &resources.container_ownership)
                .or(request.prior_replaceable_compute_ownership.as_ref())
                .or(request
                    .prior_resources
                    .as_ref()
                    .map(|resources| &resources.container_ownership)),
        )?
        else {
            return Ok(Handled::rejected(
                FoundationRejectionCode::DkrOwnershipMismatch,
                "no collision-free Docker container name is available for this environment",
            ));
        };
        if let Some(recorded) = networked.and_then(|request| request.retained_resources.as_ref()) {
            let mut retained = expected.clone();
            match self.bind_retained_network(&mut retained, recorded) {
                Ok(()) => expected = retained,
                Err(ObservationIssue::Mismatch)
                    if request.prior_resources.as_deref() == Some(recorded) => {}
                Err(ObservationIssue::Mismatch) => {
                    return Ok(Handled::rejected(
                        FoundationRejectionCode::DkrOwnershipMismatch,
                        "the retained restricted environment does not match its current immutable contract",
                    ));
                }
                Err(ObservationIssue::Failure(failure)) => return Err(failure),
            }
        }
        if !container_exists
            && remote.is_some()
            && self.workspace_checkpoint.is_some()
            && networked.is_none()
            && request.prior_resources.is_none()
            && request.prior_replaceable_compute_ownership.is_none()
        {
            // Runtime ensure is reached only before a resources checkpoint.
            // Its acknowledged effect owns this unpublished acquisition; later
            // recovery inspects retained resources without entering ensure.
            self.recover_unpublished_remote_acquisition(&expected)?;
        }
        if self.recover_initial_storage_staging(&expected, request.prior_resources.as_deref())? {
            container_exists = false;
        }
        let predecessor = self.prepare_storage_replacement(&expected, &request)?;
        if predecessor.is_some() {
            container_exists = self.container_exists(&expected.container_name)?;
        }
        let volume_exists = if expected.storage.workspace == StorageMode::Container {
            container_exists
        } else {
            self.volume_exists(&expected.volume_name)?
        };
        let codex_session_volume_exists = if expected.storage.codex_home == StorageMode::Container {
            container_exists
        } else {
            self.volume_exists(&expected.codex_session_volume_name)?
        };
        let network_exists = match &expected.network {
            Some(network) => self.network_exists(&network.name)?,
            None => false,
        };
        let private_presence = match &expected.private_engine {
            Some(engine) => Some((
                self.volume_exists(&engine.state_volume_name)?,
                self.volume_exists(&engine.socket_volume_name)?,
                self.container_exists(&engine.container_name)?,
            )),
            None => None,
        };
        if private_presence.is_some_and(|(state, socket, engine)| {
            state != socket
                || (predecessor.is_none() && socket != engine)
                || engine != container_exists
        }) {
            return Ok(Handled::rejected(
                FoundationRejectionCode::DkrOwnershipMismatch,
                "the private-engine resource set is partial and requires owned recovery",
            ));
        }
        if container_exists && (!volume_exists || !codex_session_volume_exists) {
            return Ok(Handled::rejected(
                FoundationRejectionCode::DkrOwnershipMismatch,
                "the primary container exists without both proven durable volumes",
            ));
        }
        if container_exists && expected.network.is_some() && !network_exists {
            if volume_exists
                && codex_session_volume_exists
                && self.replace_recorded_primary_container(
                    &expected,
                    request.prior_replaceable_compute_ownership.as_ref(),
                )?
            {
                container_exists = false;
            } else {
                return Ok(Handled::rejected(
                    FoundationRejectionCode::DkrOwnershipMismatch,
                    "the networked primary container exists without its proven owned network",
                ));
            }
        }

        if volume_exists
            && codex_session_volume_exists
            && container_exists
            && let Some(recorded) = request.prior_replaceable_compute_ownership.as_ref()
        {
            let primary = self
                .observe_container(&expected.container_name)
                .map_err(observation_failure)?
                .ok_or_else(provider_contract)?;
            // A retry after an uncertain response must recognize the
            // replacement created by this exact operation. Otherwise the
            // explicit ownership proof authorizes replacement of only the
            // previously recorded compute object, even when that object is
            // otherwise healthy and still matches the launch template.
            if !expected.container_matches(&primary, true) {
                if self.replace_recorded_primary_container(&expected, Some(recorded))? {
                    container_exists = false;
                } else {
                    return Ok(Handled::rejected(
                        FoundationRejectionCode::DkrOwnershipMismatch,
                        "the recorded primary compute cannot be replaced exactly",
                    ));
                }
            }
        }

        if volume_exists && codex_session_volume_exists && container_exists {
            let primary = self
                .observe_container(&expected.container_name)
                .map_err(observation_failure)?;
            let expected_network = expected.network.as_ref().ok_or_else(provider_contract)?;
            let network = self
                .observe_network(&expected_network.name)
                .map_err(observation_failure)?;
            if primary
                .as_ref()
                .is_some_and(|observed| expected.container_matches(observed, false))
                && network
                    .as_ref()
                    .is_some_and(|observed| expected_network.structure_matches(observed, false))
            {
                if expected.private_control_ingress.is_some() {
                    self.ensure_radio_hub_attachment(&expected)?;
                } else {
                    self.disconnect_radio_hub_attachment_from_network(
                        &expected_network.name,
                        &expected.owner_id,
                        &expected.environment_id,
                        &expected.workspace_id,
                    )?;
                }
            }
            match self.observe_expected(&expected, false) {
                Ok(mut resources) => {
                    if !expected.strong_network_control() {
                        self.ensure_primary_restart_policy(&expected, &resources)?;
                    }
                    // Owned primary compute is published only after acquisition.
                    // Reuse preserves its current checkout, including later edits;
                    // container-local staging may already have been removed.
                    resources.pending_storage_predecessor =
                        storage_retirement_source(request.prior_resources.as_deref(), &resources);
                    return Handled::success(DockerFoundationResponse::Workspace(Box::new(
                        resources,
                    )));
                }
                Err(ObservationIssue::Mismatch) => {
                    if self.replace_recorded_primary_container(
                        &expected,
                        request.prior_replaceable_compute_ownership.as_ref(),
                    )? {
                        container_exists = false;
                    } else {
                        return Ok(Handled::rejected(
                            FoundationRejectionCode::DkrOwnershipMismatch,
                            "existing Docker resources do not exactly match the workspace contract",
                        ));
                    }
                }
                Err(ObservationIssue::Failure(failure)) => return Err(failure),
            }
        }

        debug_assert!(!container_exists);

        let reused_durable_volume =
            if predecessor.is_some() && expected.storage.workspace == StorageMode::Container {
                true
            } else if volume_exists {
                match self.observe_volume(&expected.volume_name) {
                    Ok(Some(volume)) if expected.volume_matches(&volume, false) => true,
                    Ok(_) | Err(ObservationIssue::Mismatch) => {
                        return Ok(Handled::rejected(
                            FoundationRejectionCode::DkrOwnershipMismatch,
                            "partial workspace volume does not match this owned workspace intent",
                        ));
                    }
                    Err(ObservationIssue::Failure(failure)) => return Err(failure),
                }
            } else {
                if expected.storage.workspace == StorageMode::Container {
                    self.clear_storage_staging_volume(
                        &expected,
                        &expected.volume_name,
                        "workspace-staging-volume",
                    )?;
                }
                self.create_volume(&expected)?;
                match self.observe_volume(&expected.volume_name) {
                    Ok(Some(volume)) if expected.volume_matches(&volume, true) => false,
                    Ok(_) | Err(ObservationIssue::Mismatch) => return Err(uncertain()),
                    Err(ObservationIssue::Failure(_)) => return Err(uncertain()),
                }
            };

        if self.container_exists(&expected.helper_name)? {
            return Ok(Handled::rejected(
                FoundationRejectionCode::DkrOwnershipMismatch,
                "an earlier workspace initializer remains and requires reconciliation",
            ));
        }
        if self.container_exists(&expected.codex_session_helper_name)? {
            return Ok(Handled::rejected(
                FoundationRejectionCode::DkrOwnershipMismatch,
                "an earlier Codex session initializer remains and requires reconciliation",
            ));
        }
        if let Some(remote) = &remote
            && !reused_durable_volume
            && predecessor.is_none()
        {
            self.initialize_remote_git(&expected, remote)?;
        }
        if self.workspace_checkpoint.is_some()
            && reused_durable_volume
            && let Some(remote) = &remote
            && !self.remote_workspace_matches(&expected, remote)?
        {
            return Err(uncertain());
        }

        let reused_codex_session_volume = if predecessor.is_some()
            && expected.storage.codex_home == StorageMode::Container
        {
            true
        } else if codex_session_volume_exists {
            match self.observe_volume(&expected.codex_session_volume_name) {
                Ok(Some(volume)) if expected.codex_session_volume_matches(&volume, false) => true,
                Ok(_) | Err(ObservationIssue::Mismatch) => {
                    return Ok(Handled::rejected(
                        FoundationRejectionCode::DkrOwnershipMismatch,
                        "partial Codex session volume does not match this owned workspace intent",
                    ));
                }
                Err(ObservationIssue::Failure(failure)) => return Err(failure),
            }
        } else {
            if expected.storage.codex_home == StorageMode::Container {
                self.clear_storage_staging_volume(
                    &expected,
                    &expected.codex_session_volume_name,
                    "codex-session-staging-volume",
                )?;
            }
            self.create_codex_session_volume(&expected)?;
            match self.observe_volume(&expected.codex_session_volume_name) {
                Ok(Some(volume)) if expected.codex_session_volume_matches(&volume, true) => false,
                Ok(_) | Err(ObservationIssue::Mismatch) => return Err(uncertain()),
                Err(ObservationIssue::Failure(_)) => return Err(uncertain()),
            }
        };

        if let Some(network) = &expected.network {
            if network_exists {
                match self.observe_network(&network.name) {
                    Ok(Some(observed)) => {
                        let empty_owned_network = observed.containers.is_empty()
                            && network.structure_matches(&observed, network.restricted.is_some());
                        let exact_radio_remainder = if !empty_owned_network
                            && network.structure_matches(&observed, false)
                            && PrivateControlIngress::radio_hub_ssh().is_ok_and(|route| {
                                expected.private_control_ingress.as_ref() == Some(&route)
                            }) {
                            self.observe_container(RADIO_HUB_CONTAINER)
                                .map_err(observation_failure)?
                                .is_some_and(|hub| {
                                    radio_hub_container_is_verified(&hub, true)
                                        && Self::radio_hub_is_only_network_member(
                                            &observed,
                                            &expected.owner_id,
                                            &expected.environment_id,
                                            &expected.workspace_id,
                                            &hub,
                                        )
                                })
                        } else {
                            false
                        };
                        if !empty_owned_network && !exact_radio_remainder {
                            return Ok(Handled::rejected(
                                FoundationRejectionCode::DkrOwnershipMismatch,
                                "the retained network has incompatible ownership, structure, or members",
                            ));
                        }
                    }
                    Ok(_) | Err(ObservationIssue::Mismatch) => {
                        return Ok(Handled::rejected(
                            FoundationRejectionCode::DkrOwnershipMismatch,
                            "the retained network cannot be verified for this workspace",
                        ));
                    }
                    Err(ObservationIssue::Failure(failure)) => return Err(failure),
                }
            } else {
                self.create_network(network)?;
                match self.observe_network(&network.name) {
                    Ok(Some(observed)) if network.structure_matches(&observed, true) => {}
                    Ok(_) | Err(ObservationIssue::Mismatch) => return Err(uncertain()),
                    Err(ObservationIssue::Failure(_)) => return Err(uncertain()),
                }
            }
        }
        if let Some(private_engine) = &expected.private_engine {
            self.create_private_engine_volumes(private_engine)?;
            self.initialize_private_engine_volumes(private_engine)?;
            match self.observe_private_engine_volumes(private_engine, true) {
                Ok(_) => {}
                Err(_) => return Err(uncertain()),
            }
        }

        if remote.is_none() && predecessor.is_none() {
            self.initialize_local_git(&expected)?;
        }
        if predecessor.is_none() || expected.storage.codex_home == StorageMode::Volume {
            self.initialize_codex_session(&expected)?;
        }
        self.create_primary_container(&expected, predecessor.is_some())?;
        self.publish_container_storage(&expected, predecessor.as_ref())?;
        self.ensure_radio_hub_attachment(&expected)?;
        if let Some(private_engine) = &expected.private_engine {
            self.create_private_engine_container(&expected, private_engine)?;
        }
        let mut resources = match self.observe_expected(
            &expected,
            !(reused_durable_volume
                || reused_codex_session_volume
                || (network_exists
                    && expected.network_access == DockerNetworkAccess::Unrestricted)),
        ) {
            Ok(resources) => resources,
            Err(_) => return Err(uncertain()),
        };
        resources.pending_storage_predecessor = predecessor
            .map(Box::new)
            .or_else(|| storage_retirement_source(request.prior_resources.as_deref(), &resources));
        Handled::success(DockerFoundationResponse::Workspace(Box::new(resources)))
    }

    fn ensure_networked_workspace(
        &mut self,
        metadata: &RequestMetadata,
        mut request: EnsureNetworkedWorkspaceRequest,
    ) -> Result<Handled, ProviderFailure> {
        if request.plans.policy.validate().is_err()
            || request.plans.gateway.validate().is_err()
            || request
                .services
                .validate_for(&request.plans.policy)
                .is_err()
            || request.plans.policy.provider != NetworkProvider::Docker
        {
            return Ok(Handled::rejected(
                FoundationRejectionCode::DkrContractMismatch,
                "network compilation or host-service binding is invalid",
            ));
        }
        // Remote acquisition is a bounded controller setup operation completed
        // before the agent container starts. The resulting primary runtime is
        // still created only inside the compiled default-deny network.
        let prepared = self.prepare_workspace_for_ensure(metadata, &request.workspace, true)?;
        if let WorkspacePreparation::Rejected(rejection) = prepared {
            return Ok(rejection);
        }
        let (mut workspace_id, plan_digest, resolution) = prepared.binding()?;
        if let Some(prior) = &request.workspace.prior_resources {
            workspace_id = prior.workspace_id.clone();
            request.workspace.creation_nonce = prior.creation_nonce.clone();
        }
        let mut expected = ExpectedWorkspace::new_networked(
            &self.target,
            metadata,
            &request,
            workspace_id,
            plan_digest,
            resolution,
        )?;
        if let Some(prior) = request
            .workspace
            .prior_replaceable_compute_ownership
            .as_ref()
            .or(request
                .workspace
                .prior_resources
                .as_ref()
                .map(|prior| &prior.container_ownership))
        {
            if !environment_container_name_matches(
                &expected.owner_id,
                &expected.environment_instance_id,
                prior.resource_id.as_str(),
            ) {
                return Ok(Handled::rejected(
                    FoundationRejectionCode::DkrOwnershipMismatch,
                    "the recorded Docker container name does not match this environment",
                ));
            }
            expected.container_name = prior.resource_id.to_string();
        }
        self.bind_retained_storage(&mut expected, request.workspace.prior_resources.as_deref())?;
        if let Some(recorded) = &request.retained_resources {
            let mut retained = expected.clone();
            match self.bind_retained_network(&mut retained, recorded) {
                Ok(()) => expected = retained,
                Err(ObservationIssue::Mismatch)
                    if request.workspace.prior_resources.as_deref() == Some(recorded) => {}
                Err(ObservationIssue::Mismatch) => {
                    return Ok(Handled::rejected(
                        FoundationRejectionCode::DkrOwnershipMismatch,
                        "the retained restricted environment does not match its current immutable contract",
                    ));
                }
                Err(ObservationIssue::Failure(failure)) => return Err(failure),
            }
        }
        self.close_network_admission(&expected.container_name);
        let ensured = self.ensure_workspace_mode(
            metadata,
            request.workspace.clone(),
            Some(&request),
            Some(prepared),
        )?;
        let mut resources = match ensured.payload {
            DockerFoundationResponse::Workspace(resources) => *resources,
            DockerFoundationResponse::Rejected(rejection) => {
                return Ok(Handled::rejected(rejection.code, rejection.message));
            }
            _ => return Err(provider_contract()),
        };
        expected
            .container_name
            .clone_from(&resources.container_name);
        let receipt = match self.realize_network_admission(&expected, &request, &mut resources) {
            Ok(receipt) => receipt,
            Err(_) => {
                self.close_network_admission(&resources.container_name);
                let mut partial =
                    Handled::success(DockerFoundationResponse::Workspace(Box::new(resources)))?;
                partial.status = ProviderStatus::Partial;
                return Ok(partial);
            }
        };
        let workspace = DockerNetworkedWorkspace { resources, receipt };
        self.pending_network_admissions.insert(
            workspace.resources.container_name.clone(),
            PendingNetworkAdmission {
                request,
                expected,
                workspace: workspace.clone(),
            },
        );
        Handled::success(DockerFoundationResponse::NetworkedWorkspace(Box::new(
            workspace,
        )))
    }

    fn realize_network_admission(
        &mut self,
        expected: &ExpectedWorkspace,
        request: &EnsureNetworkedWorkspaceRequest,
        resources: &mut DockerResourceSet,
    ) -> Result<NetworkReceipt, ProviderFailure> {
        let started_here = !resources.running;
        if started_here {
            self.successful_docker(
                strings(["container", "start", resources.container_name.as_str()]),
                true,
            )?;
            *resources = match self.observe_recorded(resources) {
                Ok(observed) if observed.running => observed,
                Ok(_) | Err(_) => return Err(uncertain()),
            };
        }

        self.observe_admission_supervisor(resources, request)?;
        let host_gateway = self.observe_host_gateway(resources)?;
        let bridge_gateway = self.observe_bridge_gateway(expected)?;
        let table_exists = self.network_table_exists(expected, request)?;
        let radio_hub_attachment = match compiled_private_control_ingress(
            &request.plans.policy.private_control_ingress,
        )? {
            Some(route) if resources.private_control_ingress.as_ref() == Some(&route) => {
                Some(self.verified_radio_hub_attachment(resources)?)
            }
            Some(_) => return Err(provider_contract()),
            None if resources.private_control_ingress.is_none() => None,
            None => return Err(provider_contract()),
        };
        let rules = compile_nftables_program(
            request,
            host_gateway,
            bridge_gateway,
            radio_hub_attachment.as_ref(),
        )?;
        let existing_kernel_digest = if table_exists && !started_here {
            self.inspect_matching_network_program(expected, request, &rules)?
        } else {
            None
        };
        let (installer, observed_kernel_digest) = if let Some(digest) = existing_kernel_digest {
            (
                network_installer_receipt_id(expected, request, &rules)?,
                digest,
            )
        } else {
            let installer =
                self.install_network_program(expected, request, &rules, table_exists)?;
            let digest = self.inspect_network_program(expected, request, &rules)?;
            (installer, digest)
        };
        let (network_namespace_identity_digest, observed_interface_digest) =
            self.inspect_network_namespace(expected, request)?;
        if let Some(engine) = &resources.private_engine
            && !engine.running
        {
            self.successful_docker(
                strings(["container", "start", engine.container_name.as_str()]),
                true,
            )?;
            if self.wait_for_private_engine(resources).is_err() {
                let _ = self.successful_docker(
                    strings([
                        "container",
                        "stop",
                        "--time",
                        "10",
                        engine.container_name.as_str(),
                    ]),
                    true,
                );
                let _ = self.successful_docker(
                    strings([
                        "container",
                        "stop",
                        "--time",
                        "10",
                        resources.container_name.as_str(),
                    ]),
                    true,
                );
                return Err(uncertain());
            }
            *resources = match self.observe_recorded(resources) {
                Ok(observed) if workspace_lifecycle_matches(&observed, true) => observed,
                _ => return Err(uncertain()),
            };
        }
        let observed = self
            .observe_container(&resources.container_name)
            .map_err(|issue| match issue {
                ObservationIssue::Mismatch => provider_contract(),
                ObservationIssue::Failure(failure) => failure,
            })?
            .ok_or_else(provider_contract)?;
        let realized_publications = realized_publications(
            request,
            &observed,
            resources,
            request.admission.observed_at.clone(),
        )?;
        let receipt = network_receipt(
            request,
            resources,
            installer,
            observed_kernel_digest,
            network_namespace_identity_digest,
            observed_interface_digest,
            realized_publications,
            rules.realized_private_control_ingress.clone(),
        )?;
        receipt
            .validate_for(&request.plans.policy)
            .map_err(|_| provider_contract())?;
        Ok(receipt)
    }

    fn inspect_resources(
        &mut self,
        recorded: DockerResourceSet,
    ) -> Result<Handled, ProviderFailure> {
        match self.observe_recorded(&recorded) {
            Ok(resources) => {
                Handled::success(DockerFoundationResponse::Workspace(Box::new(resources)))
            }
            Err(ObservationIssue::Mismatch) => Ok(Handled::rejected(
                FoundationRejectionCode::DkrOwnershipMismatch,
                "recorded and observed Docker ownership do not exactly agree",
            )),
            Err(ObservationIssue::Failure(failure)) => Err(failure),
        }
    }

    fn set_running(
        &mut self,
        recorded: DockerResourceSet,
        running: bool,
    ) -> Result<Handled, ProviderFailure> {
        let observed = match self.observe_recorded(&recorded) {
            Ok(resources) => resources,
            Err(ObservationIssue::Mismatch) => {
                return Ok(Handled::rejected(
                    FoundationRejectionCode::DkrOwnershipMismatch,
                    "lifecycle mutation refused because Docker ownership is unproven",
                ));
            }
            Err(ObservationIssue::Failure(failure)) => return Err(failure),
        };
        if observed.network_access == DockerNetworkAccess::Isolated && running {
            return Ok(Handled::rejected(
                FoundationRejectionCode::DkrContractMismatch,
                "a networked primary can start only through fresh network admission",
            ));
        }
        if observed.network_access == DockerNetworkAccess::Isolated {
            self.close_network_admission(&observed.container_name);
        }
        if workspace_lifecycle_matches(&observed, running) {
            return Handled::success(DockerFoundationResponse::Workspace(Box::new(observed)));
        }
        if running {
            if !observed.running {
                self.successful_docker(
                    strings(["container", "start", observed.container_name.as_str()]),
                    true,
                )?;
            }
            if let Some(engine) = &observed.private_engine {
                if !engine.running {
                    self.successful_docker(
                        strings(["container", "start", engine.container_name.as_str()]),
                        true,
                    )?;
                }
                if self.wait_for_private_engine(&observed).is_err() {
                    let _ = self.successful_docker(
                        strings([
                            "container",
                            "stop",
                            "--time",
                            "10",
                            engine.container_name.as_str(),
                        ]),
                        true,
                    );
                    let _ = self.successful_docker(
                        strings([
                            "container",
                            "stop",
                            "--time",
                            "10",
                            observed.container_name.as_str(),
                        ]),
                        true,
                    );
                    return Err(uncertain());
                }
            }
        } else {
            if let Some(engine) = &observed.private_engine
                && engine.running
            {
                self.successful_docker(
                    strings([
                        "container",
                        "stop",
                        "--time",
                        "10",
                        engine.container_name.as_str(),
                    ]),
                    true,
                )?;
            }
            if observed.running {
                self.successful_docker(
                    strings([
                        "container",
                        "stop",
                        "--time",
                        "10",
                        observed.container_name.as_str(),
                    ]),
                    true,
                )?;
            }
        }
        let refreshed = bounded_lifecycle_observation(
            || match self.observe_recorded(&observed) {
                Ok(resources) if workspace_lifecycle_matches(&resources, running) => {
                    Ok(Some(resources))
                }
                Ok(_) | Err(ObservationIssue::Mismatch) => Ok(None),
                Err(ObservationIssue::Failure(failure)) => Err(failure),
            },
            || thread::sleep(LIFECYCLE_OBSERVATION_INTERVAL),
        )?;
        refreshed.map_or_else(
            || Err(uncertain()),
            |resources| Handled::success(DockerFoundationResponse::Workspace(Box::new(resources))),
        )
    }

    fn remove_workspace(
        &mut self,
        request: RemoveWorkspaceRequest,
    ) -> Result<Handled, ProviderFailure> {
        if request.resources.pending_storage_predecessor.is_some() {
            return Ok(Handled::rejected(
                FoundationRejectionCode::DkrProcessConflict,
                "complete the recorded storage transfer before cleanup",
            ));
        }
        if request.validate().is_err() {
            return Ok(Handled::rejected(
                FoundationRejectionCode::DkrContractMismatch,
                "cleanup scopes do not match the recorded Docker resource dependencies",
            ));
        }
        if !request
            .authorized_scopes
            .contains(&DockerCleanupScope::Compute)
        {
            return self.remove_retained_volumes(request);
        }
        let resources = match self.observe_cleanup_resources_checked(&request.resources) {
            Ok(resources) => resources,
            Err(ObservationIssue::Mismatch) => {
                return Ok(Handled::rejected(
                    FoundationRejectionCode::DkrOwnershipMismatch,
                    "cleanup refused because recorded and observed Docker ownership differ",
                ));
            }
            Err(ObservationIssue::Failure(failure)) => return Err(failure),
        };
        if !workspace_lifecycle_matches(&resources, false) {
            return Ok(Handled::rejected(
                FoundationRejectionCode::DkrProcessConflict,
                "cleanup requires the primary and private-engine containers to be stopped",
            ));
        }

        self.close_network_admission(&resources.container_name);
        let mut removed = Vec::with_capacity(6);

        self.disconnect_radio_hub_attachment(&resources)
            .map_err(|failure| cleanup_failure(failure, false))?;

        if let Some(engine) = &resources.private_engine {
            self.remove_owned_container(&engine.container_name, &engine.container_ownership)
                .map_err(|failure| cleanup_failure(failure, !removed.is_empty()))?;
            removed.push(engine.container_ownership.clone());
        }

        self.remove_owned_container(&resources.container_name, &resources.container_ownership)
            .map_err(|failure| cleanup_failure(failure, !removed.is_empty()))?;
        removed.push(resources.container_ownership.clone());

        if let (Some(name), Some(ownership)) =
            (&resources.network_name, &resources.network_ownership)
        {
            self.remove_owned_network(name, ownership)
                .map_err(|failure| cleanup_failure(failure, !removed.is_empty()))?;
            removed.push(ownership.clone());
        }

        if let Some(engine) = &resources.private_engine {
            self.remove_owned_volume(&engine.socket_volume_name, &engine.socket_volume_ownership)
                .map_err(|failure| cleanup_failure(failure, !removed.is_empty()))?;
            removed.push(engine.socket_volume_ownership.clone());
            self.remove_owned_volume(&engine.state_volume_name, &engine.state_volume_ownership)
                .map_err(|failure| cleanup_failure(failure, !removed.is_empty()))?;
            removed.push(engine.state_volume_ownership.clone());
        }

        if request
            .authorized_scopes
            .contains(&DockerCleanupScope::CodexSession)
            && let (Some(name), Some(ownership)) = (
                &resources.codex_session_volume_name,
                &resources.codex_session_volume_ownership,
            )
        {
            self.remove_owned_volume(name, ownership)
                .map_err(|failure| cleanup_failure(failure, !removed.is_empty()))?;
            removed.push(ownership.clone());
        }

        if request
            .authorized_scopes
            .contains(&DockerCleanupScope::Workspace)
            && let (Some(name), Some(ownership)) =
                (&resources.volume_name, &resources.volume_ownership)
        {
            self.remove_owned_volume(name, ownership)
                .map_err(|failure| cleanup_failure(failure, !removed.is_empty()))?;
            removed.push(ownership.clone());
        }

        Handled::success(DockerFoundationResponse::Cleanup(DockerCleanupReceipt {
            destructive_authorization_id: request.destructive_authorization_id,
            authorized_scopes: request.authorized_scopes,
            target_fingerprint: resources.target_fingerprint,
            owner_id: resources.owner_id,
            environment_id: resources.environment_id,
            workspace_id: resources.workspace_id,
            creation_nonce: resources.creation_nonce,
            removed_resources: removed,
        }))
    }

    fn remove_retained_volumes(
        &mut self,
        request: RemoveWorkspaceRequest,
    ) -> Result<Handled, ProviderFailure> {
        let resources = &request.resources;
        if !recorded_resource_contract_matches(resources, &self.target) {
            return Ok(Handled::rejected(
                FoundationRejectionCode::DkrOwnershipMismatch,
                "cleanup refused because the recorded Docker resource identity is invalid",
            ));
        }

        if request
            .authorized_scopes
            .contains(&DockerCleanupScope::CodexSession)
            && let Some(name) = &resources.codex_session_volume_name
        {
            match self.observe_volume(name) {
                Ok(Some(observed))
                    if recorded_matches_codex_session_volume(
                        resources,
                        &observed,
                        &self.target,
                    ) => {}
                Ok(_) | Err(ObservationIssue::Mismatch) => {
                    return Ok(Handled::rejected(
                        FoundationRejectionCode::DkrOwnershipMismatch,
                        "cleanup refused because recorded and observed Docker ownership differ",
                    ));
                }
                Err(ObservationIssue::Failure(failure)) => return Err(failure),
            }
        }
        if request
            .authorized_scopes
            .contains(&DockerCleanupScope::Workspace)
            && let Some(name) = &resources.volume_name
        {
            match self.observe_volume(name) {
                Ok(Some(observed))
                    if recorded_matches_volume(resources, &observed, &self.target) => {}
                Ok(_) | Err(ObservationIssue::Mismatch) => {
                    return Ok(Handled::rejected(
                        FoundationRejectionCode::DkrOwnershipMismatch,
                        "cleanup refused because recorded and observed Docker ownership differ",
                    ));
                }
                Err(ObservationIssue::Failure(failure)) => return Err(failure),
            }
        }

        match self.observe_container(&resources.container_name) {
            Ok(None) => {}
            Ok(Some(observed)) => {
                if require_fresh_ownership(
                    &self.target,
                    &resources.container_name,
                    &observed.config.labels,
                    &resources.container_ownership,
                )
                .is_err()
                {
                    return Ok(Handled::rejected(
                        FoundationRejectionCode::DkrOwnershipMismatch,
                        "cleanup refused because recorded and observed Docker ownership differ",
                    ));
                }
                return Ok(Handled::rejected(
                    FoundationRejectionCode::DkrProcessConflict,
                    "workspace and Codex session volumes cannot be removed while compute exists",
                ));
            }
            Err(ObservationIssue::Mismatch) => {
                return Ok(Handled::rejected(
                    FoundationRejectionCode::DkrOwnershipMismatch,
                    "cleanup refused because recorded and observed Docker ownership differ",
                ));
            }
            Err(ObservationIssue::Failure(failure)) => return Err(failure),
        }

        let mut removed = Vec::with_capacity(2);
        if request
            .authorized_scopes
            .contains(&DockerCleanupScope::CodexSession)
            && let (Some(name), Some(ownership)) = (
                &resources.codex_session_volume_name,
                &resources.codex_session_volume_ownership,
            )
        {
            self.remove_owned_volume(name, ownership)
                .map_err(|failure| cleanup_failure(failure, !removed.is_empty()))?;
            removed.push(ownership.clone());
        }
        if request
            .authorized_scopes
            .contains(&DockerCleanupScope::Workspace)
            && let (Some(name), Some(ownership)) =
                (&resources.volume_name, &resources.volume_ownership)
        {
            self.remove_owned_volume(name, ownership)
                .map_err(|failure| cleanup_failure(failure, !removed.is_empty()))?;
            removed.push(ownership.clone());
        }

        Handled::success(DockerFoundationResponse::Cleanup(DockerCleanupReceipt {
            destructive_authorization_id: request.destructive_authorization_id,
            authorized_scopes: request.authorized_scopes,
            target_fingerprint: resources.target_fingerprint.clone(),
            owner_id: resources.owner_id.clone(),
            environment_id: resources.environment_id.clone(),
            workspace_id: resources.workspace_id.clone(),
            creation_nonce: resources.creation_nonce.clone(),
            removed_resources: removed,
        }))
    }

    fn wait_for_private_engine(
        &mut self,
        resources: &DockerResourceSet,
    ) -> Result<(), ProviderFailure> {
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            if self.private_engine_ready(resources)? {
                return Ok(());
            }
            if Instant::now() >= deadline {
                return Err(uncertain());
            }
            thread::sleep(Duration::from_millis(100));
        }
    }

    fn private_engine_ready(
        &mut self,
        resources: &DockerResourceSet,
    ) -> Result<bool, ProviderFailure> {
        let Some(engine) = &resources.private_engine else {
            return Ok(true);
        };
        let info = self.docker(strings([
            "container",
            "exec",
            engine.container_name.as_str(),
            "docker",
            "--host",
            PRIVATE_ENGINE_DAEMON_SOCKET,
            "info",
            "--format",
            "{{json .}}",
        ]))?;
        if info.exit_code != Some(0) {
            return Ok(false);
        }
        let info: EngineInfo =
            serde_json::from_slice(&info.stdout).map_err(|_| provider_contract())?;
        if !engine_info_matches_private_plan(&info, &engine.plan)? {
            return Err(provider_contract());
        }
        let socket = self.docker(strings([
            "container",
            "exec",
            "--user",
            resources.runtime_user.as_str(),
            resources.container_name.as_str(),
            "test",
            "-S",
            PRIVATE_ENGINE_SOCKET,
        ]))?;
        Ok(socket.exit_code == Some(0))
    }

    fn captured_exec(&mut self, request: CapturedExecRequest) -> Result<Handled, ProviderFailure> {
        let resources = match self.observe_recorded(&request.resources) {
            Ok(resources) => resources,
            Err(ObservationIssue::Mismatch) => {
                return Ok(Handled::rejected(
                    FoundationRejectionCode::DkrOwnershipMismatch,
                    "container exec refused because Docker ownership is unproven",
                ));
            }
            Err(ObservationIssue::Failure(failure)) => return Err(failure),
        };
        if !workspace_lifecycle_matches(&resources, true) {
            return Ok(Handled::rejected(
                FoundationRejectionCode::DkrContractMismatch,
                "container exec requires the proven environment lifecycle to be running",
            ));
        }
        if resources.private_engine.is_some() && !self.private_engine_ready(&resources)? {
            return Ok(Handled::rejected(
                FoundationRejectionCode::DkrContractMismatch,
                "container exec requires the exact private engine to be ready",
            ));
        }
        if !self.require_network_admission(&resources)? {
            return Ok(Handled::rejected(
                FoundationRejectionCode::DkrContractMismatch,
                "container exec requires the current verified network admission",
            ));
        }
        let mut arguments = strings([
            "container",
            "exec",
            "--user",
            resources.runtime_user.as_str(),
            "--workdir",
            WORKSPACE_PATH,
            resources.container_name.as_str(),
        ]);
        arguments.extend(request.argv);
        let outcome = self.docker(arguments).map_err(|_| uncertain())?;
        if outcome.exit_code.is_none() {
            return Err(uncertain());
        }
        Handled::success(DockerFoundationResponse::Exec(CapturedExecResult {
            exit_code: outcome.exit_code,
            stdout_digest: Digest::of_bytes(&outcome.stdout),
            stderr_digest: Digest::of_bytes(&outcome.stderr),
            stdout: outcome.stdout,
            stderr: outcome.stderr,
        }))
    }

    fn inspect_codex(&mut self, recorded: DockerResourceSet) -> Result<Handled, ProviderFailure> {
        let resources = match self.owned_running_resources(&recorded, "Codex image inspection")? {
            Ok(resources) => resources,
            Err(rejected) => return Ok(rejected),
        };
        let Some(runtime) = self.current_codex_runtime(&resources)? else {
            return Ok(Handled::rejected(
                FoundationRejectionCode::DkrArtifactIntegrity,
                "the active Codex runtime is invalid or incompatible",
            ));
        };
        Handled::success(DockerFoundationResponse::CodexRuntime(runtime))
    }

    fn update_codex(&mut self, request: CodexUpdateRequest) -> Result<Handled, ProviderFailure> {
        let resources = match self.owned_running_resources(&request.resources, "Codex update")? {
            Ok(resources) => resources,
            Err(rejected) => return Ok(rejected),
        };
        if !self.require_network_admission(&resources)? {
            return Ok(Handled::rejected(
                FoundationRejectionCode::DkrContractMismatch,
                "Codex update requires the current verified network admission",
            ));
        }
        if Digest::of_bytes(&request.archive) != request.package_digest {
            return Ok(Handled::rejected(
                FoundationRejectionCode::DkrArtifactIntegrity,
                "the official Codex update package does not match its accepted metadata",
            ));
        }
        let Some(current) = self.current_codex_runtime(&resources)? else {
            return Ok(Handled::rejected(
                FoundationRejectionCode::DkrArtifactIntegrity,
                "the active Codex runtime is invalid or incompatible",
            ));
        };
        if current.architecture != request.architecture {
            return Ok(Handled::rejected(
                FoundationRejectionCode::DkrArtifactIntegrity,
                "the official Codex update package does not match its accepted metadata",
            ));
        }
        if current.release == request.release {
            return if current.runtime_digest == request.package_digest {
                Handled::success(DockerFoundationResponse::CodexRuntime(current))
            } else {
                Ok(Handled::rejected(
                    FoundationRejectionCode::DkrArtifactIntegrity,
                    "the same Codex release was presented with a different package identity",
                ))
            };
        }
        if !self.codex_runtime_is_quiescent_owned(&resources)? {
            return Ok(Handled::rejected(
                FoundationRejectionCode::DkrProcessConflict,
                "Codex update was deferred because the environment is active",
            ));
        }

        let digest = request
            .package_digest
            .as_str()
            .strip_prefix("sha256:")
            .expect("a validated digest has the sha256 prefix");
        let target_name = format!("{CODEX_RUNTIME_PACKAGE_PREFIX}{}", &digest[..24]);
        let (target_triple, architecture) = match request.architecture {
            DockerHostArchitecture::Amd64 => ("x86_64-unknown-linux-musl", "amd64"),
            DockerHostArchitecture::Arm64 => ("aarch64-unknown-linux-musl", "arm64"),
        };
        let suffix = random_suffix()?;
        let arguments = strings([
            "container",
            "exec",
            "--interactive",
            "--user",
            "root",
            resources.container_name.as_str(),
            "/bin/sh",
            "-c",
            CODEX_UPDATE_SCRIPT,
            "spacesuit-codex-updater",
            request.release.as_str(),
            target_triple,
            architecture,
            digest,
            target_name.as_str(),
            suffix.as_str(),
            CODEX_QUIESCENCE_SCRIPT,
        ]);
        let mut exact = vec![
            "--context".to_owned(),
            self.execution_context.as_str().to_owned(),
        ];
        exact.extend(arguments);
        let mut outcome = self
            .runner
            .run_with_input(&exact, request.archive)
            .map_err(|()| uncertain())?;
        if outcome.exit_code == Some(75) {
            outcome.stdout.zeroize();
            outcome.stderr.zeroize();
            return Ok(Handled::rejected(
                FoundationRejectionCode::DkrProcessConflict,
                "Codex update was deferred because the environment became active",
            ));
        }
        if outcome.exit_code == Some(76) {
            outcome.stdout.zeroize();
            outcome.stderr.zeroize();
            return Ok(Handled::rejected(
                FoundationRejectionCode::DkrArtifactIntegrity,
                "the official Codex package could not be prepared; the active runtime was retained",
            ));
        }
        if outcome.exit_code != Some(0) {
            outcome.stdout.zeroize();
            outcome.stderr.zeroize();
            return Err(uncertain());
        }
        outcome.stdout.zeroize();
        outcome.stderr.zeroize();

        let Some(updated) = self.current_codex_runtime(&resources)? else {
            return Err(uncertain());
        };
        if updated.release != request.release
            || updated.architecture != request.architecture
            || updated.runtime_digest != request.package_digest
        {
            return Err(uncertain());
        }
        Handled::success(DockerFoundationResponse::CodexRuntime(updated))
    }

    pub(crate) fn latest_codex_release(
        &mut self,
        resources: &DockerResourceSet,
        architecture: DockerHostArchitecture,
    ) -> Result<crate::OfficialCodexRelease, crate::CodexUpdateCheckError> {
        let metadata = self.fetch_codex_release_bytes(
            resources,
            "https://api.github.com/repos/openai/codex/releases/latest",
            1024 * 1024,
        )?;
        crate::OfficialCodexRelease::from_metadata(&metadata, architecture)
    }

    pub(crate) fn download_codex_release(
        &mut self,
        resources: &DockerResourceSet,
        release: &crate::OfficialCodexRelease,
    ) -> Result<Vec<u8>, crate::CodexUpdateCheckError> {
        release.validate()?;
        let archive =
            self.fetch_codex_release_bytes(resources, &release.package_url(), 256 * 1024 * 1024)?;
        if archive.is_empty() || Digest::of_bytes(&archive) != release.package_digest {
            return Err(crate::CodexUpdateCheckError::Invalid);
        }
        Ok(archive)
    }

    // The Controller remains network-isolated. Only this environment's existing
    // network grant is used; neither credentials nor host files enter the fetch.
    fn fetch_codex_release_bytes(
        &mut self,
        resources: &DockerResourceSet,
        url: &str,
        maximum_bytes: u64,
    ) -> Result<Vec<u8>, crate::CodexUpdateCheckError> {
        use crate::CodexUpdateCheckError::Unavailable;
        let arguments = strings([
            "/usr/bin/curl",
            "--disable",
            "--fail",
            "--silent",
            "--show-error",
            "--location",
            "--max-redirs",
            "5",
            "--proto",
            "=https",
            "--proto-redir",
            "=https",
            "--connect-timeout",
            "15",
            "--max-time",
            "120",
            "--max-filesize",
            &maximum_bytes.to_string(),
            "--user-agent",
            concat!("spacesuit/", env!("CARGO_PKG_VERSION")),
            url,
        ]);
        let child = self
            .spawn_tty_free_exec(resources, &arguments)
            .map_err(|_| Unavailable)?;
        let limits = SupervisionLimits::new(maximum_bytes, maximum_bytes, Duration::from_secs(125))
            .map_err(|_| Unavailable)?;
        let outcome = supervise_child(child, None, limits, CancellationToken::default())
            .map_err(|_| Unavailable)?;
        if outcome.termination != SupervisedTermination::Natural
            || !matches!(
                outcome.process,
                NativeProcessTermination::Exit { exit_code: 0 }
            )
        {
            return Err(Unavailable);
        }
        Ok(outcome.stdout)
    }

    pub fn codex_runtime_is_quiescent(
        &mut self,
        recorded: &DockerResourceSet,
    ) -> Result<bool, ProviderFailure> {
        let resources = self.running_owned_resources(recorded)?;
        self.codex_runtime_is_quiescent_owned(&resources)
    }

    fn codex_runtime_is_quiescent_owned(
        &mut self,
        resources: &DockerResourceSet,
    ) -> Result<bool, ProviderFailure> {
        let mut outcome = self.docker(strings([
            "container",
            "exec",
            "--user",
            "root",
            "--workdir",
            WORKSPACE_PATH,
            resources.container_name.as_str(),
            "/bin/sh",
            "-c",
            CODEX_QUIESCENCE_SCRIPT,
        ]))?;
        let quiescent = match outcome.exit_code {
            Some(0) => true,
            Some(75) => false,
            _ => {
                outcome.stdout.zeroize();
                outcome.stderr.zeroize();
                return Err(uncertain());
            }
        };
        outcome.stdout.zeroize();
        outcome.stderr.zeroize();
        Ok(quiescent)
    }

    fn current_codex_runtime(
        &mut self,
        resources: &DockerResourceSet,
    ) -> Result<Option<CodexRuntimeIdentity>, ProviderFailure> {
        let image_architecture = self.container_image_architecture(&resources.image)?;
        let Some(bytes) =
            self.container_read_file(resources, IMAGE_CONTRACT_PATH, "root", 64 * 1024)?
        else {
            return Ok(None);
        };
        let Ok(contract) = ImageContract::parse(&bytes, image_architecture) else {
            return Ok(None);
        };
        let Some(bytes) =
            self.container_read_file(resources, CODEX_RUNTIME_CONTRACT_PATH, "root", 4096)?
        else {
            return Ok(None);
        };
        let Ok(runtime) = CodexRuntimeContract::parse(&bytes, image_architecture) else {
            return Ok(None);
        };
        let Some(active_target) = self.active_codex_package_target(resources)? else {
            return Ok(None);
        };
        let target_matches = if active_target == CODEX_IMAGE_PACKAGE_NAME {
            runtime.release == contract.release
        } else {
            let digest_suffix = runtime
                .package_digest
                .as_str()
                .strip_prefix("sha256:")
                .map(|digest| &digest[..24]);
            active_target
                .strip_prefix(CODEX_RUNTIME_PACKAGE_PREFIX)
                .zip(digest_suffix)
                .is_some_and(|(target, expected)| target == expected)
        };
        if !target_matches || !self.codex_image_is_protected(resources)? {
            return Ok(None);
        }
        if !self.codex_package_manifest_matches(resources, &runtime)?
            || !self.codex_runtime_reports_release(resources, &runtime.release)?
        {
            return Ok(None);
        }

        Ok(Some(CodexRuntimeIdentity {
            primary_container_id: resources.container_ownership.resource_id.clone(),
            installed_path: CODEX_INSTALL_PATH.to_owned(),
            release: runtime.release,
            architecture: runtime.architecture,
            runtime_digest: runtime.package_digest,
        }))
    }

    fn container_image_architecture(
        &mut self,
        image: &ContainerImage,
    ) -> Result<DockerHostArchitecture, ProviderFailure> {
        let mut outcome = self.successful_docker(
            strings([
                "image",
                "inspect",
                "--format",
                "[{{json .Os}},{{json .Architecture}}]",
                image.as_str(),
            ]),
            false,
        )?;
        let architecture = serde_json::from_slice::<[String; 2]>(&outcome.stdout)
            .ok()
            .filter(|platform| platform[0] == "linux")
            .and_then(|platform| docker_host_architecture(&platform[1]));
        outcome.stdout.zeroize();
        outcome.stderr.zeroize();
        architecture.ok_or_else(provider_contract)
    }

    fn active_codex_package_target(
        &mut self,
        resources: &DockerResourceSet,
    ) -> Result<Option<String>, ProviderFailure> {
        let mut outcome = self.container_exec_slice(
            resources,
            "root",
            &["readlink", "--", CODEX_PACKAGE_PATH],
            false,
        )?;
        let target = if outcome.exit_code == Some(0) && outcome.stderr.is_empty() {
            std::str::from_utf8(&outcome.stdout)
                .ok()
                .map(str::trim)
                .filter(|target| {
                    *target == CODEX_IMAGE_PACKAGE_NAME
                        || target
                            .strip_prefix(CODEX_RUNTIME_PACKAGE_PREFIX)
                            .is_some_and(|suffix| valid_lower_hex(suffix, 24))
                })
                .map(str::to_owned)
        } else {
            None
        };
        outcome.stdout.zeroize();
        outcome.stderr.zeroize();
        Ok(target)
    }

    fn codex_image_is_protected(
        &mut self,
        resources: &DockerResourceSet,
    ) -> Result<bool, ProviderFailure> {
        let root_paths = [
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
            (AGENT_SESSION_PATH, "0:555"),
        ];
        let runtime_paths = [
            ("/run/spacesuit/radio/inbox", "1000:700"),
            ("/run/spacesuit/radio/outbox", "1000:700"),
        ];
        Ok(
            self.container_paths_have_modes(resources, "root", &root_paths)?
                && self.container_paths_have_modes(
                    resources,
                    resources.runtime_user.as_str(),
                    &runtime_paths,
                )?,
        )
    }

    fn container_paths_have_modes(
        &mut self,
        resources: &DockerResourceSet,
        user: &str,
        paths: &[(&str, &str)],
    ) -> Result<bool, ProviderFailure> {
        let mut arguments = strings([
            "container",
            "exec",
            "--user",
            user,
            resources.container_name.as_str(),
            "stat",
            "--dereference",
            "--format=%u:%a",
        ]);
        arguments.extend(paths.iter().map(|(path, _)| (*path).to_owned()));
        let mut outcome = self.docker(arguments)?;
        if outcome.exit_code != Some(0) {
            outcome.stdout.zeroize();
            outcome.stderr.zeroize();
            return Ok(false);
        }
        let observed = std::str::from_utf8(&outcome.stdout)
            .ok()
            .map(str::lines)
            .map(|lines| lines.collect::<Vec<_>>());
        let expected = paths
            .iter()
            .map(|(_, expected)| *expected)
            .collect::<Vec<_>>();
        let matches = observed.as_ref() == Some(&expected);
        outcome.stdout.zeroize();
        outcome.stderr.zeroize();
        Ok(matches)
    }

    fn codex_package_manifest_matches(
        &mut self,
        resources: &DockerResourceSet,
        contract: &CodexRuntimeContract,
    ) -> Result<bool, ProviderFailure> {
        let Some(bytes) =
            self.container_read_file(resources, CODEX_PACKAGE_MANIFEST_PATH, "root", 4096)?
        else {
            return Ok(false);
        };
        let Ok(manifest) = serde_json::from_slice::<CodexPackageManifest>(&bytes) else {
            return Ok(false);
        };
        Ok(manifest.matches_runtime(contract))
    }

    fn codex_runtime_reports_release(
        &mut self,
        resources: &DockerResourceSet,
        release: &str,
    ) -> Result<bool, ProviderFailure> {
        let mut outcome = self.container_exec_slice(
            resources,
            resources.runtime_user.as_str(),
            &[CODEX_INSTALL_PATH, "--version"],
            false,
        )?;
        let expected = format!("codex-cli {release}");
        let matches = outcome.exit_code == Some(0)
            && std::str::from_utf8(&outcome.stdout)
                .ok()
                .is_some_and(|value| value.trim() == expected);
        outcome.stdout.zeroize();
        outcome.stderr.zeroize();
        Ok(matches)
    }

    fn start_app_server(&mut self, request: AppServerRequest) -> Result<Handled, ProviderFailure> {
        let resources =
            match self.owned_running_resources(&request.resources, "app-server start")? {
                Ok(resources) => resources,
                Err(rejected) => return Ok(rejected),
            };
        if !self.require_network_admission(&resources)? {
            return Ok(Handled::rejected(
                FoundationRejectionCode::DkrContractMismatch,
                "app-server start requires the current verified network admission",
            ));
        }
        if self
            .current_codex_runtime(&resources)?
            .is_none_or(|runtime| runtime.runtime_digest != request.runtime_digest)
        {
            return Ok(Handled::rejected(
                FoundationRejectionCode::DkrArtifactIntegrity,
                "the app-server request does not match the active Codex runtime",
            ));
        }
        let socket_path = app_server_socket(&request);
        match self.observe_codex_processes(&resources)? {
            processes if processes.is_empty() => {}
            processes if processes.len() == 1 && processes[0].socket_path == socket_path => {
                return self.app_server_result(&resources, &request, &processes[0], true);
            }
            _ => {
                return Ok(Handled::rejected(
                    FoundationRejectionCode::DkrProcessConflict,
                    "a different or additional Codex app-server process is already present",
                ));
            }
        }

        self.container_exec(
            &resources,
            resources.runtime_user.as_str(),
            ["mkdir", "--parents", "--mode", "0700", APP_SERVER_ROOT],
            true,
        )?;
        self.container_exec(
            &resources,
            resources.runtime_user.as_str(),
            ["rm", "--force", socket_path.as_str()],
            true,
        )?;
        let mut arguments = strings([
            "container",
            "exec",
            "--detach",
            "--user",
            resources.runtime_user.as_str(),
            "--workdir",
            WORKSPACE_PATH,
            resources.container_name.as_str(),
            CODEX_INSTALL_PATH,
            "app-server",
            "--listen",
        ]);
        arguments.push(format!("unix://{socket_path}"));
        self.successful_docker(arguments, true)?;

        self.wait_for_started_app_server(&resources, &request, &socket_path)
    }

    fn wait_for_started_app_server(
        &mut self,
        resources: &DockerResourceSet,
        request: &AppServerRequest,
        socket_path: &str,
    ) -> Result<Handled, ProviderFailure> {
        // Detached dispatch already succeeded. Even a read-only readiness
        // failure leaves the process outcome uncertain until exact inspection.
        let deadline = Instant::now() + APP_SERVER_READY_TIMEOUT;
        loop {
            let processes = self
                .observe_codex_processes(resources)
                .map_err(|_| uncertain())?;
            if processes.len() > 1
                || processes
                    .first()
                    .is_some_and(|process| process.socket_path != socket_path)
            {
                return Err(uncertain());
            }
            if let Some(process) = processes.first()
                && self
                    .container_socket_exists(resources, socket_path)
                    .map_err(|_| uncertain())?
            {
                return self
                    .app_server_result(resources, request, process, true)
                    .map_err(|_| uncertain());
            }
            if Instant::now() >= deadline {
                return Err(uncertain());
            }
            thread::sleep(Duration::from_millis(100));
        }
    }

    /// Discover the single running app-server in an exactly owned environment.
    /// Its endpoint carries its process generation, independently of lifecycle
    /// management records held by other processes or clients.
    pub fn discover_app_server(
        &mut self,
        recorded: &DockerResourceSet,
        instance_id: &Id,
        runtime_digest: &Digest,
    ) -> Result<Option<AppServerProcess>, ProviderFailure> {
        let resources = match self.owned_running_resources(recorded, "app-server discovery")? {
            Ok(resources) => resources,
            Err(_) => return Err(provider_contract()),
        };
        if self
            .current_codex_runtime(&resources)?
            .is_none_or(|runtime| runtime.runtime_digest != *runtime_digest)
        {
            return Err(provider_contract());
        }
        let processes = self.observe_codex_processes(&resources)?;
        let process = match processes.as_slice() {
            [] => return Ok(None),
            [process] => process,
            _ => return Err(provider_contract()),
        };
        let generation = app_server_socket_generation(instance_id, &process.socket_path)
            .ok_or_else(provider_contract)?;
        if !self.container_socket_exists(&resources, &process.socket_path)? {
            return Err(provider_contract());
        }
        Ok(Some(AppServerProcess {
            app_server_instance_id: instance_id.clone(),
            process_generation: generation,
            primary_container_id: resources.container_ownership.resource_id.clone(),
            socket_path: process.socket_path.clone(),
            pid: Some(process.pid),
            running: true,
            runtime_digest: runtime_digest.clone(),
        }))
    }

    fn inspect_app_server(
        &mut self,
        request: AppServerRequest,
    ) -> Result<Handled, ProviderFailure> {
        let resources =
            match self.owned_running_resources(&request.resources, "app-server inspection")? {
                Ok(resources) => resources,
                Err(rejected) => return Ok(rejected),
            };
        let socket_path = app_server_socket(&request);
        let processes = self.observe_codex_processes(&resources)?;
        match processes.as_slice() {
            [] => Handled::success(DockerFoundationResponse::AppServer(AppServerProcess {
                app_server_instance_id: request.instance_id,
                process_generation: request.process_generation,
                primary_container_id: resources.container_ownership.resource_id.clone(),
                socket_path,
                pid: None,
                running: false,
                runtime_digest: request.runtime_digest,
            })),
            [process] if process.socket_path == socket_path => {
                let ready = self.container_socket_exists(&resources, &socket_path)?;
                self.app_server_result(&resources, &request, process, ready)
            }
            _ => Ok(Handled::rejected(
                FoundationRejectionCode::DkrProcessConflict,
                "app-server inspection found a different or additional process",
            )),
        }
    }

    fn stop_app_server(&mut self, request: AppServerRequest) -> Result<Handled, ProviderFailure> {
        let resources = match self.owned_running_resources(&request.resources, "app-server stop")? {
            Ok(resources) => resources,
            Err(rejected) => return Ok(rejected),
        };
        let socket_path = app_server_socket(&request);
        let (processes, proxies) = self.observe_codex_process_inventory(&resources)?;
        match processes.as_slice() {
            [] => {}
            [process] if process.socket_path == socket_path => {
                let expected = process.clone();
                // A stdio proxy may keep waiting for client input after the
                // listener exits. Close only proxies whose executable and
                // current socket peer are verified against this exact listener.
                for proxy_pid in proxies {
                    self.stop_verified_app_server_proxy(&resources, proxy_pid, &expected)?;
                }
                let _signal = self.container_exec(
                    &resources,
                    resources.runtime_user.as_str(),
                    ["kill", "-TERM", process.pid.to_string().as_str()],
                    true,
                );
                let remaining = self.wait_for_app_server_exit(&resources, &expected)?;
                match remaining.as_slice() {
                    [] => {}
                    [remaining] if remaining == &expected => {
                        let _signal = self.container_exec(
                            &resources,
                            resources.runtime_user.as_str(),
                            ["kill", "-KILL", process.pid.to_string().as_str()],
                            true,
                        );
                        match self
                            .wait_for_app_server_exit(&resources, &expected)?
                            .as_slice()
                        {
                            [] => {}
                            [remaining] if remaining == &expected => return Err(uncertain()),
                            _ => {
                                return Ok(Handled::rejected(
                                    FoundationRejectionCode::DkrProcessConflict,
                                    "app-server stop observed a different or additional process",
                                ));
                            }
                        }
                    }
                    _ => {
                        return Ok(Handled::rejected(
                            FoundationRejectionCode::DkrProcessConflict,
                            "app-server stop observed a different or additional process",
                        ));
                    }
                }
            }
            _ => {
                return Ok(Handled::rejected(
                    FoundationRejectionCode::DkrProcessConflict,
                    "app-server stop refused a different or additional process",
                ));
            }
        }
        self.container_exec(
            &resources,
            resources.runtime_user.as_str(),
            ["rm", "--force", socket_path.as_str()],
            true,
        )
        .map_err(|_| uncertain())?;
        Handled::success(DockerFoundationResponse::AppServer(AppServerProcess {
            app_server_instance_id: request.instance_id,
            process_generation: request.process_generation,
            primary_container_id: resources.container_ownership.resource_id.clone(),
            socket_path,
            pid: None,
            running: false,
            runtime_digest: request.runtime_digest,
        }))
    }

    fn wait_for_app_server_exit(
        &mut self,
        resources: &DockerResourceSet,
        expected: &ObservedAppServer,
    ) -> Result<Vec<ObservedAppServer>, ProviderFailure> {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let observed = match self.observe_codex_processes(resources) {
                Ok(observed) => observed,
                // The listener may exit before a verified client proxy has
                // disconnected. Retry observation without accepting an
                // unverified process inventory or signaling another process.
                Err(_) if Instant::now() < deadline => {
                    thread::sleep(Duration::from_millis(100));
                    continue;
                }
                Err(_) => return Err(uncertain()),
            };
            if !matches!(observed.as_slice(), [remaining] if remaining == expected)
                || Instant::now() >= deadline
            {
                return Ok(observed);
            }
            thread::sleep(Duration::from_millis(100));
        }
    }

    fn owned_running_resources(
        &mut self,
        recorded: &DockerResourceSet,
        operation: &str,
    ) -> Result<Result<DockerResourceSet, Handled>, ProviderFailure> {
        let resources = match self.observe_recorded(recorded) {
            Ok(resources) => resources,
            Err(ObservationIssue::Mismatch) => {
                return Ok(Err(Handled::rejected(
                    FoundationRejectionCode::DkrOwnershipMismatch,
                    format!("{operation} refused because Docker ownership is unproven"),
                )));
            }
            Err(ObservationIssue::Failure(failure)) => return Err(failure),
        };
        if !workspace_lifecycle_matches(&resources, true) {
            return Ok(Err(Handled::rejected(
                FoundationRejectionCode::DkrContractMismatch,
                format!("{operation} requires the proven environment lifecycle to be running"),
            )));
        }
        if !self.private_engine_ready(&resources)? {
            return Ok(Err(Handled::rejected(
                FoundationRejectionCode::DkrContractMismatch,
                format!("{operation} requires the exact private engine to be ready"),
            )));
        }
        Ok(Ok(resources))
    }

    fn container_exec<const N: usize>(
        &mut self,
        resources: &DockerResourceSet,
        user: &str,
        argv: [&str; N],
        may_have_mutated: bool,
    ) -> Result<CommandOutput, ProviderFailure> {
        let mut arguments = strings([
            "container",
            "exec",
            "--user",
            user,
            "--workdir",
            WORKSPACE_PATH,
            resources.container_name.as_str(),
        ]);
        arguments.extend(argv.into_iter().map(str::to_owned));
        self.successful_docker(arguments, may_have_mutated)
    }

    fn container_exec_slice(
        &mut self,
        resources: &DockerResourceSet,
        user: &str,
        argv: &[&str],
        may_have_mutated: bool,
    ) -> Result<CommandOutput, ProviderFailure> {
        let mut arguments = strings([
            "container",
            "exec",
            "--user",
            user,
            "--workdir",
            WORKSPACE_PATH,
            resources.container_name.as_str(),
        ]);
        arguments.extend(argv.iter().map(|value| (*value).to_owned()));
        self.successful_docker(arguments, may_have_mutated)
    }

    fn container_read_file(
        &mut self,
        resources: &DockerResourceSet,
        path: &str,
        user: &str,
        limit: usize,
    ) -> Result<Option<Vec<u8>>, ProviderFailure> {
        let mut outcome = self.docker(strings([
            "container",
            "exec",
            "--user",
            user,
            resources.container_name.as_str(),
            "cat",
            path,
        ]))?;
        if outcome.exit_code != Some(0) {
            outcome.stdout.zeroize();
            outcome.stderr.zeroize();
            return Ok(None);
        }
        if outcome.stdout.len() > limit {
            outcome.stdout.zeroize();
            outcome.stderr.zeroize();
            return Err(provider_contract());
        }
        outcome.stderr.zeroize();
        Ok(Some(std::mem::take(&mut outcome.stdout)))
    }

    fn container_file_digest_transient_as(
        &mut self,
        resources: &DockerResourceSet,
        path: &str,
        user: &str,
    ) -> Result<Option<Digest>, ProviderFailure> {
        let mut outcome = self.docker(strings([
            "container",
            "exec",
            "--user",
            user,
            resources.container_name.as_str(),
            "sha256sum",
            path,
        ]))?;
        let result = if outcome.exit_code != Some(0) {
            Ok(None)
        } else {
            std::str::from_utf8(&outcome.stdout)
                .ok()
                .and_then(|value| value.split_ascii_whitespace().next())
                .ok_or_else(provider_contract)
                .and_then(|value| {
                    Digest::try_from(format!("sha256:{value}")).map_err(|_| provider_contract())
                })
                .map(Some)
        };
        outcome.stdout.zeroize();
        outcome.stderr.zeroize();
        result
    }

    fn container_file_mode_transient_as(
        &mut self,
        resources: &DockerResourceSet,
        path: &str,
        user: &str,
    ) -> Result<Option<u32>, ProviderFailure> {
        let mut outcome = self.docker(strings([
            "container",
            "exec",
            "--user",
            user,
            resources.container_name.as_str(),
            "stat",
            "--format=%a",
            path,
        ]))?;
        let result = if outcome.exit_code != Some(0) {
            Ok(None)
        } else {
            std::str::from_utf8(&outcome.stdout)
                .ok()
                .map(str::trim)
                .and_then(|value| u32::from_str_radix(value, 8).ok())
                .map(Some)
                .ok_or_else(provider_contract)
        };
        outcome.stdout.zeroize();
        outcome.stderr.zeroize();
        result
    }

    fn observe_codex_processes(
        &mut self,
        resources: &DockerResourceSet,
    ) -> Result<Vec<ObservedAppServer>, ProviderFailure> {
        self.observe_codex_process_inventory(resources)
            .map(|(listeners, _)| listeners)
    }

    fn observe_codex_process_inventory(
        &mut self,
        resources: &DockerResourceSet,
    ) -> Result<(Vec<ObservedAppServer>, Vec<u32>), ProviderFailure> {
        let outcome = self.container_exec(
            resources,
            resources.runtime_user.as_str(),
            ["ps", "--no-headers", "-eo", "pid,args"],
            false,
        )?;
        let (listeners, proxies) =
            parse_app_servers(&outcome.stdout).map_err(|()| provider_contract())?;
        for &proxy_pid in &proxies {
            let [listener] = listeners.as_slice() else {
                return Err(provider_contract());
            };
            self.verify_app_server_proxy(resources, proxy_pid, listener)?;
        }
        Ok((listeners, proxies))
    }

    fn stop_verified_app_server_proxy(
        &mut self,
        resources: &DockerResourceSet,
        proxy_pid: u32,
        listener: &ObservedAppServer,
    ) -> Result<(), ProviderFailure> {
        // Repeat the executable, UID, lifetime, argv, and peer checks at the
        // mutation boundary; a process-list name is never signal authority.
        self.verify_app_server_proxy(resources, proxy_pid, listener)
            .map_err(|_| uncertain())?;
        self.container_exec(
            resources,
            resources.runtime_user.as_str(),
            ["kill", "-TERM", proxy_pid.to_string().as_str()],
            true,
        )
        .map(|_| ())
        .map_err(|_| uncertain())
    }

    fn verify_app_server_proxy(
        &mut self,
        resources: &DockerResourceSet,
        proxy_pid: u32,
        listener: &ObservedAppServer,
    ) -> Result<(), ProviderFailure> {
        // Official clients may invoke `codex app-server proxy` with its default
        // socket. Its short argv alone proves neither the executable nor peer.
        let outcome = self.container_exec(
            resources,
            resources.runtime_user.as_str(),
            [
                "/bin/sh",
                "-c",
                APP_SERVER_PROXY_OBSERVATION_SCRIPT,
                "spacesuit-app-server-proxy-observation",
                CODEX_INSTALL_PATH,
                &proxy_pid.to_string(),
                &listener.pid.to_string(),
                &listener.socket_path,
            ],
            false,
        )?;
        if !outcome.stderr.is_empty()
            || !app_server_proxy_peer_matches(&outcome.stdout, proxy_pid, listener)
        {
            return Err(provider_contract());
        }
        Ok(())
    }

    fn container_socket_exists(
        &mut self,
        resources: &DockerResourceSet,
        socket_path: &str,
    ) -> Result<bool, ProviderFailure> {
        let outcome = self.docker(strings([
            "container",
            "exec",
            "--user",
            resources.runtime_user.as_str(),
            resources.container_name.as_str(),
            "test",
            "-S",
            socket_path,
        ]))?;
        Ok(outcome.exit_code == Some(0))
    }

    fn app_server_result(
        &self,
        resources: &DockerResourceSet,
        request: &AppServerRequest,
        process: &ObservedAppServer,
        running: bool,
    ) -> Result<Handled, ProviderFailure> {
        Handled::success(DockerFoundationResponse::AppServer(AppServerProcess {
            app_server_instance_id: request.instance_id.clone(),
            process_generation: request.process_generation,
            primary_container_id: resources.container_ownership.resource_id.clone(),
            socket_path: process.socket_path.clone(),
            pid: Some(process.pid),
            running,
            runtime_digest: request.runtime_digest.clone(),
        }))
    }

    fn volume_exists(&mut self, name: &str) -> Result<bool, ProviderFailure> {
        self.named_resource_exists(
            strings([
                "volume",
                "ls",
                "--filter",
                &format!("name=^{name}$"),
                "--format",
                "{{json .Name}}",
            ]),
            name,
        )
    }

    fn container_exists(&mut self, name: &str) -> Result<bool, ProviderFailure> {
        if valid_lower_hex(name, 64) {
            return self.named_resource_exists(
                strings([
                    "container",
                    "ls",
                    "--all",
                    "--no-trunc",
                    "--filter",
                    &format!("id={name}"),
                    "--format",
                    "{{json .ID}}",
                ]),
                name,
            );
        }
        self.named_resource_exists(
            strings([
                "container",
                "ls",
                "--all",
                "--filter",
                &format!("name=^/{name}$"),
                "--format",
                "{{json .Names}}",
            ]),
            name,
        )
    }

    fn select_environment_container_name(
        &mut self,
        expected: &mut ExpectedWorkspace,
        prior: Option<&OwnershipProof>,
    ) -> Result<Option<bool>, ProviderFailure> {
        if let Some(prior) = prior {
            if !environment_container_name_matches(
                &expected.owner_id,
                &expected.environment_instance_id,
                prior.resource_id.as_str(),
            ) {
                return Ok(None);
            }
            expected.container_name = prior.resource_id.to_string();
            return self.container_exists(&expected.container_name).map(Some);
        }

        let mut exists = false;
        let selected = shortest_environment_container_name(
            &expected.owner_id,
            &expected.environment_instance_id,
            |candidate| {
                let observed = self
                    .observe_container(candidate)
                    .map_err(observation_failure)?;
                exists = observed.is_some();
                Ok(observed.is_some_and(|observed| {
                    !labels_match(&observed.config.labels, &expected.container_labels, false)
                }))
            },
        )?;
        let Some(selected) = selected else {
            return Ok(None);
        };
        expected.container_name = selected;
        Ok(Some(exists))
    }

    fn network_exists(&mut self, name: &str) -> Result<bool, ProviderFailure> {
        self.named_resource_exists(
            strings([
                "network",
                "ls",
                "--filter",
                &format!("name=^{name}$"),
                "--format",
                "{{json .Name}}",
            ]),
            name,
        )
    }

    fn image_exists(&mut self, image: &str) -> Result<bool, ProviderFailure> {
        let outcome = self.docker(strings([
            "image",
            "inspect",
            "--format",
            "{{json .Id}}",
            image,
        ]))?;
        match outcome.exit_code {
            Some(0) => {
                let observed: String = serde_json::from_slice(trim_ascii(&outcome.stdout))
                    .map_err(|_| provider_contract())?;
                Ok(!observed.is_empty())
            }
            Some(_) => Ok(false),
            None => Err(provider_contract()),
        }
    }

    fn named_resource_exists(
        &mut self,
        arguments: Vec<String>,
        name: &str,
    ) -> Result<bool, ProviderFailure> {
        let outcome = self.successful_docker(arguments, false)?;
        let mut found = false;
        for line in outcome.stdout.split(|byte| *byte == b'\n') {
            let line = trim_ascii(line);
            if line.is_empty() {
                continue;
            }
            let observed: String = serde_json::from_slice(line).map_err(|_| provider_contract())?;
            found |= observed == name;
        }
        Ok(found)
    }

    fn remove_owned_container(
        &mut self,
        name: &str,
        recorded: &OwnershipProof,
    ) -> Result<(), ProviderFailure> {
        let Some(observed) = self.observe_container(name).map_err(observation_failure)? else {
            return Ok(());
        };
        require_fresh_ownership(&self.target, name, &observed.config.labels, recorded)?;
        if observed.state.running {
            return Err(provider_contract());
        }
        self.successful_docker(strings(["container", "rm", name]), true)?;
        if self.container_exists(name).map_err(cleanup_uncertain)? {
            return Err(uncertain());
        }
        Ok(())
    }

    fn replace_recorded_primary_container(
        &mut self,
        expected: &ExpectedWorkspace,
        recorded: Option<&OwnershipProof>,
    ) -> Result<bool, ProviderFailure> {
        let Some(recorded) = recorded else {
            return Ok(false);
        };
        if expected.strong_network_control()
            || expected.private_engine.is_some()
            || recorded.owner_id != expected.owner_id
            || recorded.resource_id.as_str() != expected.container_name
            || recorded.provider_id != expected.provider_id
        {
            return Ok(false);
        }

        let volume_matches = match self.observe_volume(&expected.volume_name) {
            Ok(Some(observed)) => expected.volume_matches(&observed, false),
            Ok(None) | Err(ObservationIssue::Mismatch) => false,
            Err(ObservationIssue::Failure(failure)) => return Err(failure),
        };
        let codex_session_volume_matches =
            match self.observe_volume(&expected.codex_session_volume_name) {
                Ok(Some(observed)) => expected.codex_session_volume_matches(&observed, false),
                Ok(None) | Err(ObservationIssue::Mismatch) => false,
                Err(ObservationIssue::Failure(failure)) => return Err(failure),
            };
        if !volume_matches || !codex_session_volume_matches {
            return Ok(false);
        }

        let observed = match self.observe_container(&expected.container_name) {
            Ok(Some(observed)) => observed,
            Ok(None) | Err(ObservationIssue::Mismatch) => return Ok(false),
            Err(ObservationIssue::Failure(failure)) => return Err(failure),
        };
        if require_fresh_ownership(
            &self.target,
            &expected.container_name,
            &observed.config.labels,
            recorded,
        )
        .is_err()
        {
            return Ok(false);
        }

        let stopped_here = observed.state.running;
        if stopped_here {
            self.successful_docker(
                strings([
                    "container",
                    "stop",
                    "--time",
                    "10",
                    expected.container_name.as_str(),
                ]),
                true,
            )?;
        }
        self.remove_owned_container(&expected.container_name, recorded)
            .map_err(|failure| cleanup_failure(failure, stopped_here))?;
        Ok(true)
    }

    fn recover_unpublished_remote_acquisition(
        &mut self,
        expected: &ExpectedWorkspace,
    ) -> Result<(), ProviderFailure> {
        let volume = self
            .observe_volume(&expected.volume_name)
            .map_err(observation_failure)?;
        let helper = self
            .observe_container(&expected.helper_name)
            .map_err(observation_failure)?;
        if volume
            .as_ref()
            .is_some_and(|volume| !expected.volume_matches(volume, true))
        {
            return Err(provider_contract());
        }
        if let Some(helper) = &helper {
            let mut persistent = helper.mounts.iter().filter(|mount| mount.kind != "tmpfs");
            if volume.is_none()
                || !valid_lower_hex(&helper.id, 64)
                || helper.name != format!("/{}", expected.helper_name)
                || helper.config.image != expected.image.as_str()
                || helper.config.user != expected.runtime_user.as_str()
                || !labels_match(&helper.config.labels, &expected.helper_labels, true)
                || !persistent.next().is_some_and(|mount| {
                    mount.kind == "volume"
                        && mount.name == expected.volume_name
                        && mount.destination == WORKSPACE_PATH
                        && mount.read_write
                })
                || persistent.next().is_some()
            {
                return Err(provider_contract());
            }
            // Stop the old Git writer before replacing its incomplete staging.
            // Immutable ID prevents removing a same-name replacement helper.
            self.successful_docker(strings(["container", "rm", "--force", &helper.id]), true)?;
            if self
                .container_exists(&expected.helper_name)
                .map_err(cleanup_uncertain)?
            {
                return Err(uncertain());
            }
        }
        if let Some(volume) = volume {
            self.remove_owned_volume(
                &expected.volume_name,
                &ownership_proof(&expected.provider_id, &expected.volume_name, &volume.labels),
            )
            .map_err(|failure| cleanup_failure(failure, helper.is_some()))?;
        }
        Ok(())
    }

    fn recover_initial_storage_staging(
        &mut self,
        expected: &ExpectedWorkspace,
        prior: Option<&DockerResourceSet>,
    ) -> Result<bool, ProviderFailure> {
        let mut staged = false;
        for (mode, name, labels) in [
            (
                expected.storage.workspace,
                &expected.volume_name,
                &expected.volume_labels,
            ),
            (
                expected.storage.codex_home,
                &expected.codex_session_volume_name,
                &expected.codex_session_volume_labels,
            ),
        ] {
            if mode == StorageMode::Container
                && let Some(volume) = self.observe_volume(name).map_err(observation_failure)?
            {
                if !durable_volume_labels_match(&volume.labels, labels, false) {
                    return Err(provider_contract());
                }
                staged = true;
            }
        }
        if !staged {
            return Ok(false);
        }
        let primary = self
            .observe_container(&expected.container_name)
            .map_err(observation_failure)?;
        if let Some(primary) = &primary
            && (primary.state.running
                || !expected.container_matches(primary, false)
                || prior
                    .and_then(|prior| prior.compute_instance_id.as_ref())
                    .is_some_and(|id| id.as_str() == primary.id))
        {
            return Err(provider_contract());
        }
        if let Some(helper) = self
            .observe_container(&expected.codex_session_helper_name)
            .map_err(observation_failure)?
        {
            if helper.state.running
                || !labels_match(
                    &helper.config.labels,
                    &expected.codex_session_helper_labels,
                    false,
                )
            {
                return Err(provider_contract());
            }
            let proof = ownership_proof(
                &expected.provider_id,
                &expected.codex_session_helper_name,
                &helper.config.labels,
            );
            self.remove_owned_container(&expected.codex_session_helper_name, &proof)?;
        }
        if let Some(primary) = primary {
            let proof = ownership_proof(
                &expected.provider_id,
                &expected.container_name,
                &primary.config.labels,
            );
            self.remove_owned_container(&expected.container_name, &proof)?;
            return Ok(true);
        }
        Ok(false)
    }

    fn clear_storage_staging_volume(
        &mut self,
        expected: &ExpectedWorkspace,
        name: &str,
        kind: &str,
    ) -> Result<(), ProviderFailure> {
        let Some(volume) = self.observe_volume(name).map_err(observation_failure)? else {
            return Ok(());
        };
        if ![
            (LABEL_OWNER, expected.owner_id.as_str()),
            (LABEL_ENVIRONMENT, expected.environment_id.as_str()),
            (LABEL_WORKSPACE, expected.workspace_id.as_str()),
            (LABEL_TARGET, expected.target_fingerprint.as_str()),
            (LABEL_NONCE, expected.creation_nonce.as_str()),
            (LABEL_RESOURCE_KIND, kind),
        ]
        .iter()
        .all(|(key, value)| {
            volume
                .labels
                .get(*key)
                .is_some_and(|actual| actual == value)
        }) {
            return Err(provider_contract());
        }
        self.remove_owned_volume(
            name,
            &ownership_proof(&expected.provider_id, name, &volume.labels),
        )
    }

    fn bind_retained_storage(
        &mut self,
        expected: &mut ExpectedWorkspace,
        prior: Option<&DockerResourceSet>,
    ) -> Result<(), ProviderFailure> {
        let Some(prior) = prior else {
            return Ok(());
        };
        if !recorded_resource_contract_matches(prior, &self.target)
            || prior.pending_storage_predecessor.is_some()
            || prior.owner_id != expected.owner_id
            || prior.environment_id != expected.environment_id
            || prior.environment_instance_id != expected.environment_instance_id
            || prior.workspace_id != expected.workspace_id
        {
            return Err(provider_contract());
        }
        // Disabling a private engine must not orphan its recorded storage.
        // Engine-storage transitions require their own declared disposition.
        if prior.private_engine.is_some() && expected.private_engine.is_none() {
            return Err(provider_contract());
        }
        // A storage receipt identifies the surviving directory independently
        // of the settings with which its next compute object will be created.
        for (name, codex) in [
            (prior.volume_name.as_deref(), false),
            (prior.codex_session_volume_name.as_deref(), true),
        ] {
            if let Some(name) = name
                && let Some(volume) = self.observe_volume(name).map_err(observation_failure)?
            {
                let valid = if codex {
                    recorded_matches_codex_session_volume(prior, &volume, &self.target)
                } else {
                    recorded_matches_volume(prior, &volume, &self.target)
                };
                if !valid {
                    return Err(provider_contract());
                }
                if codex && expected.storage.codex_home == StorageMode::Volume {
                    expected.codex_session_volume_name = volume.name;
                    expected.codex_session_volume_labels = spacesuit_labels(&volume.labels);
                } else if !codex && expected.storage.workspace == StorageMode::Volume {
                    expected.volume_name = volume.name;
                    expected.volume_labels = spacesuit_labels(&volume.labels);
                }
            }
        }
        if let (Some(prior_engine), Some(engine)) =
            (&prior.private_engine, &mut expected.private_engine)
        {
            let mut retained_plan = prior_engine.plan.clone();
            retained_plan.runtime_resources = engine.plan.runtime_resources.clone();
            if retained_plan != engine.plan {
                return Err(provider_contract());
            }
            for (name, proof, labels) in [
                (
                    &prior_engine.state_volume_name,
                    &prior_engine.state_volume_ownership,
                    &mut engine.state_volume_labels,
                ),
                (
                    &prior_engine.socket_volume_name,
                    &prior_engine.socket_volume_ownership,
                    &mut engine.socket_volume_labels,
                ),
            ] {
                if let Some(volume) = self.observe_volume(name).map_err(observation_failure)? {
                    require_fresh_ownership(&self.target, name, &volume.labels, proof)?;
                    *labels = spacesuit_labels(&volume.labels);
                }
            }
        }
        Ok(())
    }

    fn prepare_storage_replacement(
        &mut self,
        expected: &ExpectedWorkspace,
        request: &EnsureWorkspaceRequest,
    ) -> Result<Option<DockerResourceSet>, ProviderFailure> {
        let Some(prior) = request.prior_resources.as_deref() else {
            return Ok(None);
        };
        if !recorded_resource_contract_matches(prior, &self.target)
            || prior.owner_id != expected.owner_id
            || prior.environment_id != expected.environment_id
            || prior.environment_instance_id != expected.environment_instance_id
            || prior.workspace_id != expected.workspace_id
            || prior.container_name != expected.container_name
        {
            return Err(provider_contract());
        }
        let Some(id) = &prior.compute_instance_id else {
            return Err(provider_contract());
        };
        let Some(observed) = self
            .observe_container(id.as_str())
            .map_err(observation_failure)?
        else {
            return Ok(None);
        };
        require_fresh_ownership(
            &self.target,
            &prior.container_name,
            &observed.config.labels,
            &prior.container_ownership,
        )?;
        if request.prior_replaceable_compute_ownership.is_none()
            && expected.container_matches(&observed, false)
        {
            return Ok(None);
        }
        if observed.id != id.as_str()
            || observed.config.image != prior.image.as_str()
            || !recorded_container_mounts_match(
                &observed.mounts,
                prior.volume_name.as_deref(),
                prior.codex_session_volume_name.as_deref(),
                &codex_home_path(&prior.runtime_user),
                &prior.engine_authority,
                prior
                    .private_engine
                    .as_ref()
                    .map(|engine| engine.socket_volume_name.as_str()),
                &prior.projection_mounts,
            )
        {
            return Err(provider_contract());
        }
        for (name, proof) in [
            (
                prior.volume_name.as_deref(),
                prior.volume_ownership.as_ref(),
            ),
            (
                prior.codex_session_volume_name.as_deref(),
                prior.codex_session_volume_ownership.as_ref(),
            ),
        ] {
            if let (Some(name), Some(proof)) = (name, proof) {
                let volume = self
                    .observe_volume(name)
                    .map_err(observation_failure)?
                    .ok_or_else(provider_contract)?;
                require_fresh_ownership(&self.target, name, &volume.labels, proof)?;
            }
        }
        let retained_name = format!("{}-previous-{}", prior.container_name, &id.as_str()[..12]);
        let name = observed.name.trim_start_matches('/');
        if name != prior.container_name && name != retained_name {
            return Err(provider_contract());
        }
        if name == retained_name && observed.state.running {
            return Err(provider_contract());
        }
        let partial = if name == retained_name {
            self.observe_container(&expected.container_name)
                .map_err(observation_failure)?
        } else {
            None
        };
        if partial
            .as_ref()
            .is_some_and(|partial| !expected.container_matches(partial, false))
        {
            return Err(uncertain());
        }
        self.close_network_admission(&prior.container_name);
        if let Some(engine) = &prior.private_engine
            && let Some(current) = self
                .observe_container(&engine.container_name)
                .map_err(observation_failure)?
        {
            let ownership = if require_fresh_ownership(
                &self.target,
                &engine.container_name,
                &current.config.labels,
                &engine.container_ownership,
            )
            .is_ok()
            {
                engine.container_ownership.clone()
            } else if let (Some(partial), Some(engine)) = (&partial, &expected.private_engine) {
                let mut engine = engine.clone();
                let intent = current
                    .config
                    .labels
                    .get(LABEL_INTENT)
                    .ok_or_else(provider_contract)?;
                if Digest::try_from(intent.clone()).is_err() {
                    return Err(provider_contract());
                }
                engine
                    .container_labels
                    .insert(LABEL_INTENT.to_owned(), intent.clone());
                if !engine.container_matches(&current, &partial.id, false) {
                    return Err(provider_contract());
                }
                ownership_proof(
                    &expected.provider_id,
                    &engine.container_name,
                    &current.config.labels,
                )
            } else {
                return Err(provider_contract());
            };
            if current.state.running {
                self.successful_docker(
                    strings(["container", "stop", "--time", "10", &current.id]),
                    true,
                )?;
            }
            self.remove_owned_container(&engine.container_name, &ownership)?;
        }
        if observed.state.running {
            self.successful_docker(
                strings(["container", "stop", "--time", "10", id.as_str()]),
                true,
            )?;
        }
        if name == prior.container_name {
            self.successful_docker(
                strings(["container", "rename", id.as_str(), &retained_name]),
                true,
            )?;
        } else if let Some(partial) = partial {
            if partial.state.running {
                self.successful_docker(
                    strings(["container", "stop", "--time", "10", &partial.id]),
                    true,
                )?;
            }
            let proof = ownership_proof(
                &expected.provider_id,
                &expected.container_name,
                &partial.config.labels,
            );
            self.remove_owned_container(&expected.container_name, &proof)?;
        }
        if let Some(network_name) = &prior.network_name
            && let Some(network) = self
                .observe_network(network_name)
                .map_err(observation_failure)?
        {
            let recorded_ownership = prior
                .network_ownership
                .as_ref()
                .ok_or_else(provider_contract)?;
            let ownership = if require_fresh_ownership(
                &self.target,
                network_name,
                &network.labels,
                recorded_ownership,
            )
            .is_ok()
            {
                recorded_ownership.clone()
            } else if name == retained_name {
                // An interrupted replacement may already have created the
                // new, still-closed network. Prove its complete current
                // contract against the retained source's owner and nonce.
                let mut replacement = expected.network.clone().ok_or_else(provider_contract)?;
                let intent = network
                    .labels
                    .get(LABEL_INTENT)
                    .ok_or_else(provider_contract)?;
                if Digest::try_from(intent.clone()).is_err() {
                    return Err(provider_contract());
                }
                replacement
                    .labels
                    .insert(LABEL_INTENT.to_owned(), intent.clone());
                if !labels_match(&network.labels, &replacement.labels, false)
                    || !replacement.structure_matches(&network, false)
                {
                    return Err(provider_contract());
                }
                ownership_proof(&expected.provider_id, network_name, &network.labels)
            } else {
                return Err(provider_contract());
            };
            if observed
                .network_settings
                .networks
                .contains_key(network_name)
            {
                self.successful_docker(
                    strings([
                        "network",
                        "disconnect",
                        "--force",
                        network_name,
                        id.as_str(),
                    ]),
                    true,
                )?;
            }
            if prior.network_access == DockerNetworkAccess::Isolated
                || expected.strong_network_control()
            {
                self.disconnect_radio_hub_attachment_from_network(
                    network_name,
                    &prior.owner_id,
                    &prior.environment_id,
                    &prior.workspace_id,
                )?;
                self.remove_owned_network(network_name, &ownership)?;
            }
        }
        Ok(Some(prior.clone()))
    }

    /// Call only after persisting this exact successful transfer result in the
    /// existing operation record. Retries retain that record until completion.
    pub fn complete_storage_transfer(
        &mut self,
        current: &DockerResourceSet,
    ) -> Result<DockerResourceSet, ProviderFailure> {
        let mut current = self
            .observe_recorded(current)
            .map_err(observation_failure)?;
        let Some(prior) = current.pending_storage_predecessor.as_deref() else {
            return Ok(current);
        };
        if prior.pending_storage_predecessor.is_some()
            || prior.target_fingerprint != current.target_fingerprint
            || prior.owner_id != current.owner_id
            || prior.environment_id != current.environment_id
            || prior.environment_instance_id != current.environment_instance_id
        {
            return Err(provider_contract());
        }
        let id = prior
            .compute_instance_id
            .as_ref()
            .ok_or_else(provider_contract)?;
        if current.compute_instance_id.as_ref() == Some(id) {
            return Err(provider_contract());
        }
        if let Some(source) = self
            .observe_container(id.as_str())
            .map_err(observation_failure)?
        {
            require_fresh_ownership(
                &self.target,
                &prior.container_name,
                &source.config.labels,
                &prior.container_ownership,
            )?;
            if source.state.running || source.id != id.as_str() {
                return Err(uncertain());
            }
            self.successful_docker(strings(["container", "rm", id.as_str()]), true)?;
        }
        for (selected, name, ownership) in [
            (
                current.volume_name.as_deref(),
                prior.volume_name.as_deref(),
                prior.volume_ownership.as_ref(),
            ),
            (
                current.codex_session_volume_name.as_deref(),
                prior.codex_session_volume_name.as_deref(),
                prior.codex_session_volume_ownership.as_ref(),
            ),
        ] {
            if let (Some(name), Some(ownership)) = (name, ownership)
                && selected != Some(name)
            {
                self.remove_owned_volume(name, ownership)?;
            }
        }
        current.pending_storage_predecessor = None;
        Ok(current)
    }

    fn radio_hub_attachment(
        network: &NetworkObservation,
        owner_id: &Id,
        environment_id: &Id,
        workspace_id: &Id,
        hub: &ContainerObservation,
    ) -> Result<RadioHubAttachment, ProviderFailure> {
        let ipv4 = radio_hub_ipv4(network).ok_or_else(provider_contract)?;
        Ok(RadioHubAttachment {
            container_id: hub.id.clone(),
            ipv4,
            alias: radio_hub_alias(owner_id, environment_id, workspace_id),
        })
    }

    fn radio_hub_attachment_matches(
        network: &NetworkObservation,
        hub: &ContainerObservation,
        attachment: &RadioHubAttachment,
    ) -> bool {
        let expected_ipv4 = format!("{}/28", attachment.ipv4);
        let network_member = network
            .containers
            .get(&attachment.container_id)
            .is_some_and(|member| {
                member.name == RADIO_HUB_CONTAINER
                    && !member.endpoint_id.is_empty()
                    && member.ipv4_address == expected_ipv4
                    && member.ipv6_address.is_empty()
            });
        let container_endpoint = hub
            .network_settings
            .networks
            .get(&network.name)
            .is_some_and(|endpoint| {
                !endpoint.network_id.is_empty()
                    && !endpoint.endpoint_id.is_empty()
                    && endpoint.ip_address == attachment.ipv4.to_string()
                    && endpoint.gw_priority == -1
                    && endpoint.global_ipv6_address.is_empty()
                    && endpoint
                        .aliases
                        .iter()
                        .any(|alias| alias == &attachment.alias)
            });
        network_member && container_endpoint
    }

    fn radio_hub_is_only_network_member(
        network: &NetworkObservation,
        owner_id: &Id,
        environment_id: &Id,
        workspace_id: &Id,
        hub: &ContainerObservation,
    ) -> bool {
        network.containers.len() == 1
            && Self::radio_hub_attachment(network, owner_id, environment_id, workspace_id, hub)
                .is_ok_and(|attachment| {
                    Self::radio_hub_attachment_matches(network, hub, &attachment)
                })
    }

    fn ensure_radio_hub_attachment(
        &mut self,
        expected: &ExpectedWorkspace,
    ) -> Result<(), ProviderFailure> {
        if expected.private_control_ingress.is_none() {
            return Ok(());
        }
        let expected_network = expected.network.as_ref().ok_or_else(provider_contract)?;
        let network = self
            .observe_network(&expected_network.name)
            .map_err(observation_failure)?
            .ok_or_else(provider_contract)?;
        if !expected_network.structure_matches(&network, false) {
            return Err(provider_contract());
        }
        self.ensure_radio_hub_attachment_to_network(
            &network,
            &expected.owner_id,
            &expected.environment_id,
            &expected.workspace_id,
        )
    }

    pub(crate) fn restore_radio_hub_attachment(
        &mut self,
        recorded: &DockerResourceSet,
    ) -> Result<DockerRadioHubAttachmentRestoreOutcome, ProviderFailure> {
        let Some(route) = recorded.private_control_ingress.as_ref() else {
            return Ok(DockerRadioHubAttachmentRestoreOutcome::Complete);
        };
        if !PrivateControlIngress::radio_hub_ssh().is_ok_and(|expected| route == &expected)
            || recorded.target_fingerprint != *self.target.fingerprint()
        {
            return Err(provider_contract());
        }
        let network_name = recorded
            .network_name
            .as_ref()
            .ok_or_else(provider_contract)?;
        let Some(network) = self
            .observe_network(network_name)
            .map_err(observation_failure)?
        else {
            return Ok(DockerRadioHubAttachmentRestoreOutcome::Stale);
        };
        let Some(primary) = self
            .observe_container(&recorded.container_name)
            .map_err(observation_failure)?
        else {
            return if missing_recorded_radio_control_primary_is_stale(
                recorded,
                &network,
                &self.target,
            ) {
                Ok(DockerRadioHubAttachmentRestoreOutcome::Stale)
            } else {
                Err(provider_contract())
            };
        };
        if !recorded_radio_control_resources_match(recorded, &primary, &network, &self.target) {
            return Err(provider_contract());
        }
        self.ensure_radio_hub_attachment_to_network(
            &network,
            &recorded.owner_id,
            &recorded.environment_id,
            &recorded.workspace_id,
        )?;
        Ok(DockerRadioHubAttachmentRestoreOutcome::Complete)
    }

    fn ensure_radio_hub_attachment_to_network(
        &mut self,
        network: &NetworkObservation,
        owner_id: &Id,
        environment_id: &Id,
        workspace_id: &Id,
    ) -> Result<(), ProviderFailure> {
        let hub = self
            .observe_container(RADIO_HUB_CONTAINER)
            .map_err(observation_failure)?
            .ok_or_else(provider_contract)?;
        if !radio_hub_container_is_verified(&hub, true) {
            return Err(provider_contract());
        }
        let attachment =
            Self::radio_hub_attachment(network, owner_id, environment_id, workspace_id, &hub)?;
        let named_hub_members = network
            .containers
            .values()
            .filter(|member| member.name == RADIO_HUB_CONTAINER)
            .count();
        if named_hub_members != 0 || hub.network_settings.networks.contains_key(&network.name) {
            return if named_hub_members == 1
                && Self::radio_hub_attachment_matches(network, &hub, &attachment)
            {
                Ok(())
            } else {
                Err(provider_contract())
            };
        }

        self.successful_docker(
            strings([
                "network",
                "connect",
                "--gw-priority",
                "-1",
                "--ip",
                &attachment.ipv4.to_string(),
                "--alias",
                attachment.alias.as_str(),
                network.name.as_str(),
                attachment.container_id.as_str(),
            ]),
            true,
        )?;
        let observed_network = self
            .observe_network(&network.name)
            .map_err(|_| uncertain())?
            .ok_or_else(uncertain)?;
        let hub = self
            .observe_container(RADIO_HUB_CONTAINER)
            .map_err(|_| uncertain())?
            .ok_or_else(uncertain)?;
        if !radio_hub_container_is_verified(&hub, true)
            || !Self::radio_hub_attachment_matches(&observed_network, &hub, &attachment)
        {
            return Err(uncertain());
        }
        Ok(())
    }

    fn verified_radio_hub_attachment(
        &mut self,
        resources: &DockerResourceSet,
    ) -> Result<RadioHubAttachment, ProviderFailure> {
        if !resources
            .private_control_ingress
            .as_ref()
            .is_some_and(|route| {
                PrivateControlIngress::radio_hub_ssh().is_ok_and(|expected| route == &expected)
            })
        {
            return Err(provider_contract());
        }
        let network_name = resources
            .network_name
            .as_ref()
            .ok_or_else(provider_contract)?;
        let network = self
            .observe_network(network_name)
            .map_err(observation_failure)?
            .ok_or_else(provider_contract)?;
        let hub = self
            .observe_container(RADIO_HUB_CONTAINER)
            .map_err(observation_failure)?
            .ok_or_else(provider_contract)?;
        if !radio_hub_container_is_verified(&hub, true) {
            return Err(provider_contract());
        }
        let attachment = Self::radio_hub_attachment(
            &network,
            &resources.owner_id,
            &resources.environment_id,
            &resources.workspace_id,
            &hub,
        )?;
        if network.containers.len() != 2
            || !Self::radio_hub_attachment_matches(&network, &hub, &attachment)
        {
            return Err(provider_contract());
        }
        Ok(attachment)
    }

    fn disconnect_radio_hub_attachment(
        &mut self,
        resources: &DockerResourceSet,
    ) -> Result<(), ProviderFailure> {
        let network_name = resources
            .network_name
            .as_ref()
            .ok_or_else(provider_contract)?;
        self.disconnect_radio_hub_attachment_from_network(
            network_name,
            &resources.owner_id,
            &resources.environment_id,
            &resources.workspace_id,
        )
    }

    fn disconnect_radio_hub_attachment_from_network(
        &mut self,
        network_name: &str,
        owner_id: &Id,
        environment_id: &Id,
        workspace_id: &Id,
    ) -> Result<(), ProviderFailure> {
        let Some(network) = self
            .observe_network(network_name)
            .map_err(observation_failure)?
        else {
            return Ok(());
        };
        let named_hub_members = network
            .containers
            .values()
            .filter(|member| member.name == RADIO_HUB_CONTAINER)
            .count();
        if named_hub_members == 0 {
            return Ok(());
        }
        let Some(hub) = self
            .observe_container(RADIO_HUB_CONTAINER)
            .map_err(observation_failure)?
        else {
            return Err(provider_contract());
        };
        if !radio_hub_container_is_verified(&hub, false) {
            return Err(provider_contract());
        }
        let container_has_network = hub.network_settings.networks.contains_key(network_name);
        let attachment =
            Self::radio_hub_attachment(&network, owner_id, environment_id, workspace_id, &hub)?;
        if named_hub_members != 1
            || !container_has_network
            || !Self::radio_hub_attachment_matches(&network, &hub, &attachment)
        {
            return Err(provider_contract());
        }
        self.successful_docker(
            strings([
                "network",
                "disconnect",
                network_name,
                attachment.container_id.as_str(),
            ]),
            true,
        )?;
        let observed = self
            .observe_network(network_name)
            .map_err(|_| uncertain())?
            .ok_or_else(uncertain)?;
        let hub = self
            .observe_container(RADIO_HUB_CONTAINER)
            .map_err(|_| uncertain())?
            .ok_or_else(uncertain)?;
        if observed
            .containers
            .values()
            .any(|member| member.name == RADIO_HUB_CONTAINER)
            || hub.network_settings.networks.contains_key(network_name)
        {
            return Err(uncertain());
        }
        Ok(())
    }

    fn remove_owned_network(
        &mut self,
        name: &str,
        recorded: &OwnershipProof,
    ) -> Result<(), ProviderFailure> {
        let Some(observed) = self.observe_network(name).map_err(observation_failure)? else {
            return Ok(());
        };
        require_fresh_ownership(&self.target, name, &observed.labels, recorded)?;
        if !observed.containers.is_empty() {
            return Err(provider_contract());
        }
        self.successful_docker(strings(["network", "rm", name]), true)?;
        if self.network_exists(name).map_err(cleanup_uncertain)? {
            return Err(uncertain());
        }
        Ok(())
    }

    fn remove_owned_volume(
        &mut self,
        name: &str,
        recorded: &OwnershipProof,
    ) -> Result<(), ProviderFailure> {
        let Some(observed) = self.observe_volume(name).map_err(observation_failure)? else {
            return Ok(());
        };
        require_fresh_ownership(&self.target, name, &observed.labels, recorded)?;
        self.successful_docker(strings(["volume", "rm", name]), true)?;
        if self.volume_exists(name).map_err(cleanup_uncertain)? {
            return Err(uncertain());
        }
        Ok(())
    }

    fn create_volume(&mut self, expected: &ExpectedWorkspace) -> Result<(), ProviderFailure> {
        let mut arguments = strings(["volume", "create", "--driver", "local"]);
        append_labels(&mut arguments, &expected.volume_labels);
        arguments.push(expected.volume_name.clone());
        self.successful_docker(arguments, true).map(|_| ())
    }

    fn create_codex_session_volume(
        &mut self,
        expected: &ExpectedWorkspace,
    ) -> Result<(), ProviderFailure> {
        let mut arguments = strings(["volume", "create", "--driver", "local"]);
        append_labels(&mut arguments, &expected.codex_session_volume_labels);
        arguments.push(expected.codex_session_volume_name.clone());
        self.successful_docker(arguments, true).map(|_| ())
    }

    fn create_network(&mut self, expected: &ExpectedNetwork) -> Result<(), ProviderFailure> {
        for attempt in 0..OWNED_NETWORK_SUBNET_ATTEMPTS {
            let subnet = owned_network_subnet(&expected.name, attempt);
            let mut arguments = strings([
                "network",
                "create",
                "--driver",
                "bridge",
                "--subnet",
                subnet.as_str(),
            ]);
            append_labels(&mut arguments, &expected.labels);
            arguments.push(expected.name.clone());
            let outcome = self.docker(arguments).map_err(|mut failure| {
                failure.may_have_mutated = true;
                failure
            })?;
            if outcome.exit_code == Some(0) {
                return Ok(());
            }
            if outcome.exit_code.is_none()
                || self
                    .network_exists(&expected.name)
                    .map_err(cleanup_uncertain)?
            {
                return Err(uncertain());
            }
        }
        Err(ProviderFailure {
            retryable: true,
            may_have_mutated: false,
        })
    }

    fn create_private_engine_volumes(
        &mut self,
        expected: &ExpectedPrivateEngine,
    ) -> Result<(), ProviderFailure> {
        for (name, labels) in [
            (&expected.state_volume_name, &expected.state_volume_labels),
            (&expected.socket_volume_name, &expected.socket_volume_labels),
        ] {
            let mut arguments = strings(["volume", "create", "--driver", "local"]);
            append_labels(&mut arguments, labels);
            arguments.push(name.clone());
            self.successful_docker(arguments, true)?;
        }
        Ok(())
    }

    fn initialize_private_engine_volumes(
        &mut self,
        expected: &ExpectedPrivateEngine,
    ) -> Result<(), ProviderFailure> {
        for (kind, volume, destination) in [
            (
                "private-engine-state-owner",
                expected.state_volume_name.as_str(),
                PRIVATE_ENGINE_STATE_DIRECTORY,
            ),
            (
                "private-engine-socket-owner",
                expected.socket_volume_name.as_str(),
                PRIVATE_ENGINE_RUNTIME_DIRECTORY,
            ),
        ] {
            self.run_private_engine_volume_helper(
                expected,
                &format!("{kind}-mode"),
                volume,
                destination,
                Some("FOWNER"),
                "chmod",
                &["0700", destination],
            )?;
            self.run_private_engine_volume_helper(
                expected,
                kind,
                volume,
                destination,
                Some("CHOWN"),
                "chown",
                &["1000:1000", destination],
            )?;
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn run_private_engine_volume_helper(
        &mut self,
        expected: &ExpectedPrivateEngine,
        kind: &str,
        volume: &str,
        destination: &str,
        capability: Option<&str>,
        entrypoint: &str,
        argv: &[&str],
    ) -> Result<(), ProviderFailure> {
        let helper_name = format!("{}-{kind}", expected.container_name);
        if self.container_exists(&helper_name)? {
            return Err(provider_contract());
        }
        let mut arguments = strings([
            "container",
            "run",
            "--rm",
            "--name",
            helper_name.as_str(),
            "--network",
            "none",
            "--cap-drop",
            "ALL",
            "--security-opt",
            "no-new-privileges",
            "--read-only",
            "--user",
            "0",
        ]);
        if let Some(capability) = capability {
            arguments.extend(strings(["--cap-add", capability]));
        }
        arguments.extend(strings([
            "--mount",
            &private_engine_volume_mount(volume, destination),
        ]));
        let mut labels = expected.container_labels.clone();
        labels.insert(LABEL_RESOURCE_KIND.to_owned(), kind.to_owned());
        append_labels(&mut arguments, &labels);
        arguments.extend(strings([
            "--entrypoint",
            entrypoint,
            expected.plan.image.as_str(),
        ]));
        arguments.extend(argv.iter().map(|value| (*value).to_owned()));
        self.successful_docker(arguments, true)?;
        if self.container_exists(&helper_name)? {
            Err(uncertain())
        } else {
            Ok(())
        }
    }

    fn observe_bridge_gateway(
        &mut self,
        expected: &ExpectedWorkspace,
    ) -> Result<std::net::Ipv4Addr, ProviderFailure> {
        let expected = expected.network.as_ref().ok_or_else(provider_contract)?;
        let observed = self
            .observe_network(&expected.name)
            .map_err(observation_failure)?
            .ok_or_else(provider_contract)?;
        expected.bridge_gateway(&observed)
    }

    fn observe_host_gateway(
        &mut self,
        resources: &DockerResourceSet,
    ) -> Result<std::net::Ipv4Addr, ProviderFailure> {
        let hosts = self.read_container_file(resources, "/etc/hosts", 32 * 1024)?;
        let addresses: std::collections::BTreeSet<_> = std::str::from_utf8(&hosts)
            .map_err(|_| provider_contract())?
            .lines()
            .filter_map(|line| {
                let mut fields = line.split_ascii_whitespace();
                let address = fields.next()?;
                fields
                    .any(|name| name.eq_ignore_ascii_case(HOST_GATEWAY_NAME))
                    .then_some(address)
            })
            .filter_map(|address| address.parse::<std::net::Ipv4Addr>().ok())
            .collect();
        if addresses.len() == 1 {
            Ok(*addresses.first().expect("one validated gateway address"))
        } else {
            Err(provider_contract())
        }
    }

    fn observe_admission_supervisor(
        &mut self,
        resources: &DockerResourceSet,
        request: &EnsureNetworkedWorkspaceRequest,
    ) -> Result<(), ProviderFailure> {
        if request.admission.supervisor_identity_digest
            != resources.image.admission_supervisor_identity()
        {
            return Err(provider_contract());
        }
        let processes = self.successful_docker(
            strings([
                "container",
                "top",
                resources.container_name.as_str(),
                "-eo",
                "pid,comm,args",
            ]),
            false,
        )?;
        let processes = std::str::from_utf8(&processes.stdout)
            .map_err(|_| provider_contract())?
            .lines()
            .skip(1)
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .collect::<Vec<_>>();
        let process_tree_is_exact = processes.len() == 2
            && processes.iter().any(|line| {
                line.contains(" tini ")
                    && line.ends_with(&format!("/usr/bin/tini -- {ADMISSION_SUPERVISOR_PATH}"))
            })
            && processes.iter().any(|line| {
                line.contains(" spacesuit-admis ") && line.ends_with(ADMISSION_SUPERVISOR_PATH)
            });
        if !process_tree_is_exact {
            return Err(provider_contract());
        }
        let expected_status =
            format!("version=1\nresolver={POLICY_RESOLVER_ADDRESS}\nstate=closed\n");
        let status = self.read_container_file(resources, ADMISSION_SUPERVISOR_STATUS, 4096)?;
        let resolver = self.read_container_file(resources, "/etc/resolv.conf", 4096)?;
        let resolver = std::str::from_utf8(&resolver).map_err(|_| provider_contract())?;
        let nameservers = resolver
            .lines()
            .filter_map(|line| line.strip_prefix("nameserver "))
            .collect::<Vec<_>>();
        if status == expected_status.as_bytes()
            && nameservers == [POLICY_RESOLVER_ADDRESS]
            && resolver
                .lines()
                .any(|line| line == "options attempts:1 timeout:1")
        {
            Ok(())
        } else {
            Err(provider_contract())
        }
    }

    fn read_container_file(
        &mut self,
        resources: &DockerResourceSet,
        path: &str,
        maximum_size: usize,
    ) -> Result<Vec<u8>, ProviderFailure> {
        let source = format!("{}:{path}", resources.container_name);
        let outcome =
            self.successful_docker(strings(["container", "cp", source.as_str(), "-"]), false)?;
        if outcome.stdout.len() > maximum_size.saturating_add(16 * 1024) {
            return Err(provider_contract());
        }
        let mut archive = tar::Archive::new(Cursor::new(outcome.stdout.as_slice()));
        let entries = archive.entries().map_err(|_| provider_contract())?;
        let mut contents = Vec::new();
        let mut count = 0_u8;
        for entry in entries {
            let mut entry = entry.map_err(|_| provider_contract())?;
            if !entry.header().entry_type().is_file()
                || entry.size() > u64::try_from(maximum_size).map_err(|_| provider_contract())?
            {
                return Err(provider_contract());
            }
            entry
                .read_to_end(&mut contents)
                .map_err(|_| provider_contract())?;
            count = count.checked_add(1).ok_or_else(provider_contract)?;
        }
        if count == 1 {
            Ok(contents)
        } else {
            Err(provider_contract())
        }
    }

    fn install_network_program(
        &mut self,
        expected: &ExpectedWorkspace,
        request: &EnsureNetworkedWorkspaceRequest,
        program: &CompiledNftablesProgram,
        replace_existing: bool,
    ) -> Result<Id, ProviderFailure> {
        let helper_name = resource_name(
            "network-installer",
            &expected.owner_id,
            &expected.environment_id,
            &expected.workspace_id,
        );
        if self.container_exists(&helper_name)? {
            return Err(provider_contract());
        }
        let mut labels = expected.helper_labels.clone();
        labels.insert(
            LABEL_RESOURCE_KIND.to_owned(),
            "network-installer".to_owned(),
        );
        labels.insert(
            LABEL_NETWORK_POLICY.to_owned(),
            request
                .plans
                .policy
                .canonical_digest()
                .map_err(|_| provider_contract())?
                .to_string(),
        );
        let mut arguments = strings([
            "container",
            "create",
            "--name",
            helper_name.as_str(),
            "--network",
            &format!("container:{}", expected.container_name),
            "--cap-drop",
            "ALL",
            "--cap-add",
            "NET_ADMIN",
            "--security-opt",
            "no-new-privileges",
            "--read-only",
            "--user",
            "0",
        ]);
        append_labels(&mut arguments, &labels);
        arguments.extend(strings([
            "--entrypoint",
            "/usr/bin/sleep",
            request.workspace.image.as_str(),
            "infinity",
        ]));
        self.successful_docker(arguments, true)?;
        self.successful_docker(strings(["container", "start", helper_name.as_str()]), true)?;
        self.inspect_network_installer(expected, request, &helper_name, &labels)?;
        let installation_source = if replace_existing {
            format!("delete table inet spacesuit\n{}", program.source)
        } else {
            program.source.clone()
        };
        self.successful_docker_with_input(
            strings([
                "container",
                "exec",
                "--interactive",
                "--user",
                "0",
                helper_name.as_str(),
                "/usr/sbin/nft",
                "--file",
                "-",
            ]),
            installation_source.into_bytes(),
            true,
        )?;
        let installed = self.successful_docker(
            strings([
                "container",
                "exec",
                "--user",
                "0",
                helper_name.as_str(),
                "/usr/sbin/nft",
                "--json",
                "list",
                "ruleset",
            ]),
            true,
        )?;
        let ruleset: serde_json::Value =
            serde_json::from_slice(&installed.stdout).map_err(|_| uncertain())?;
        validate_observed_ruleset(
            &ruleset,
            program.expected_rule_count,
            &program.identity_marker,
        )
        .map_err(|_| uncertain())?;
        self.successful_docker(
            strings(["container", "stop", "--time", "1", helper_name.as_str()]),
            true,
        )?;
        self.successful_docker(strings(["container", "rm", helper_name.as_str()]), true)?;
        if self.container_exists(&helper_name)? {
            return Err(uncertain());
        }
        network_installer_receipt_id(expected, request, program)
    }

    fn inspect_network_installer(
        &mut self,
        expected: &ExpectedWorkspace,
        request: &EnsureNetworkedWorkspaceRequest,
        helper_name: &str,
        expected_labels: &BTreeMap<String, String>,
    ) -> Result<(), ProviderFailure> {
        let primary = self
            .observe_container(&expected.container_name)
            .map_err(|issue| match issue {
                ObservationIssue::Mismatch => provider_contract(),
                ObservationIssue::Failure(failure) => failure,
            })?
            .ok_or_else(provider_contract)?;
        let helper = self
            .observe_container(helper_name)
            .map_err(|issue| match issue {
                ObservationIssue::Mismatch => provider_contract(),
                ObservationIssue::Failure(failure) => failure,
            })?
            .ok_or_else(provider_contract)?;
        let exact = primary.state.running
            && !primary.id.is_empty()
            && helper.state.running
            && helper.config.image == request.workspace.image.as_str()
            && helper.config.user == "0"
            && helper.config.entrypoint == ["/usr/bin/sleep"]
            && helper.config.cmd == ["infinity"]
            && helper.config.has_exact_runtime_path()
            && labels_match(&helper.config.labels, expected_labels, true)
            && helper.host_config.network_mode == format!("container:{}", primary.id)
            && helper.host_config.is_restricted_network_helper()
            && helper.mounts.is_empty()
            && helper.network_settings.ports.is_empty();
        if exact {
            Ok(())
        } else {
            Err(provider_contract())
        }
    }

    fn network_table_exists(
        &mut self,
        expected: &ExpectedWorkspace,
        request: &EnsureNetworkedWorkspaceRequest,
    ) -> Result<bool, ProviderFailure> {
        let outcome = self.run_network_helper(
            expected,
            request,
            "table-inspector",
            true,
            "/usr/sbin/nft",
            &["--json", "list", "tables"],
        )?;
        let value: serde_json::Value =
            serde_json::from_slice(&outcome.stdout).map_err(|_| provider_contract())?;
        let Some(entries) = value.get("nftables").and_then(serde_json::Value::as_array) else {
            return Err(provider_contract());
        };
        Ok(entries.iter().any(|entry| {
            entry
                .pointer("/table/family")
                .and_then(serde_json::Value::as_str)
                == Some("inet")
                && entry
                    .pointer("/table/name")
                    .and_then(serde_json::Value::as_str)
                    == Some("spacesuit")
        }))
    }

    fn inspect_network_program(
        &mut self,
        expected: &ExpectedWorkspace,
        request: &EnsureNetworkedWorkspaceRequest,
        program: &CompiledNftablesProgram,
    ) -> Result<Digest, ProviderFailure> {
        self.inspect_matching_network_program(expected, request, program)?
            .ok_or_else(provider_contract)
    }

    fn inspect_matching_network_program(
        &mut self,
        expected: &ExpectedWorkspace,
        request: &EnsureNetworkedWorkspaceRequest,
        program: &CompiledNftablesProgram,
    ) -> Result<Option<Digest>, ProviderFailure> {
        let outcome = self.run_network_helper(
            expected,
            request,
            "inspector",
            true,
            "/usr/sbin/nft",
            &["--json", "list", "ruleset"],
        )?;
        let ruleset: serde_json::Value =
            serde_json::from_slice(&outcome.stdout).map_err(|_| provider_contract())?;
        let digest = Digest::of_json(&ruleset).map_err(|_| provider_contract())?;
        Ok(validate_observed_ruleset(
            &ruleset,
            program.expected_rule_count,
            &program.identity_marker,
        )
        .is_ok()
        .then_some(digest))
    }

    fn inspect_network_namespace(
        &mut self,
        expected: &ExpectedWorkspace,
        request: &EnsureNetworkedWorkspaceRequest,
    ) -> Result<(Digest, Digest), ProviderFailure> {
        let primary = self
            .observe_container(&expected.container_name)
            .map_err(|issue| match issue {
                ObservationIssue::Mismatch => provider_contract(),
                ObservationIssue::Failure(failure) => failure,
            })?
            .filter(|primary| primary.state.running && expected.container_matches(primary, false))
            .ok_or_else(provider_contract)?;
        let network = expected.network.as_ref().ok_or_else(provider_contract)?;
        let endpoint = primary
            .network_settings
            .networks
            .get(&network.name)
            .ok_or_else(provider_contract)?;
        let inventory = self.run_read_only_network_helper(
            expected,
            request,
            "inventory",
            "/bin/sh",
            &[
                "-eu",
                "-c",
                concat!(
                    "/usr/bin/readlink /proc/self/ns/net\n",
                    "/usr/sbin/ip -json address show\n",
                    "/usr/sbin/ip -4 -json route show table all\n",
                    "/usr/sbin/ip -6 -json route show table all\n",
                ),
            ],
        )?;
        let output = std::str::from_utf8(&inventory.stdout).map_err(|_| provider_contract())?;
        let (namespace, observations) = output.split_once('\n').ok_or_else(provider_contract)?;
        if namespace
            .strip_prefix("net:[")
            .and_then(|value| value.strip_suffix(']'))
            .and_then(|value| value.parse::<u64>().ok())
            .is_none_or(|inode| inode == 0)
        {
            return Err(provider_contract());
        }
        let observations = serde_json::Deserializer::from_str(observations)
            .into_iter::<serde_json::Value>()
            .collect::<Result<Vec<_>, _>>()
            .map_err(|_| provider_contract())?;
        let [interfaces, ipv4_routes, ipv6_routes] = observations.as_slice() else {
            return Err(provider_contract());
        };
        Ok((
            Digest::of_text(namespace),
            observed_interface_inventory_digest(interfaces, ipv4_routes, ipv6_routes, endpoint)?,
        ))
    }

    fn run_network_probe_process(
        &mut self,
        pending: &PendingNetworkAdmission,
        entrypoint: &str,
        argv: &[String],
    ) -> Result<CapturedExecResult, ProviderFailure> {
        let expected = &pending.expected;
        let resources = &pending.workspace.resources;
        let probe_name = resource_name(
            "network-probe",
            &expected.owner_id,
            &expected.environment_id,
            &expected.workspace_id,
        );
        if self.container_exists(&probe_name)? {
            return Err(provider_contract());
        }
        let mut labels = expected.container_labels.clone();
        labels.insert(LABEL_RESOURCE_KIND.to_owned(), "network-probe".to_owned());
        let mut arguments = strings([
            "container",
            "create",
            "--name",
            probe_name.as_str(),
            "--network",
            &format!(
                "container:{}",
                resources.container_ownership.resource_id.as_str()
            ),
            "--restart",
            "no",
            "--cap-drop",
            "ALL",
            "--security-opt",
            "no-new-privileges",
            "--read-only",
            "--user",
            resources.runtime_user.as_str(),
        ]);
        append_labels(&mut arguments, &labels);
        arguments.extend(strings([
            "--entrypoint",
            entrypoint,
            expected.image.as_str(),
        ]));
        arguments.extend(argv.iter().cloned());
        self.successful_docker(arguments, true)?;

        let created = self
            .observe_container(&probe_name)
            .map_err(|issue| match issue {
                ObservationIssue::Mismatch => provider_contract(),
                ObservationIssue::Failure(failure) => failure,
            })?
            .ok_or_else(uncertain)?;
        let primary = self
            .observe_container(&expected.container_name)
            .map_err(|issue| match issue {
                ObservationIssue::Mismatch => provider_contract(),
                ObservationIssue::Failure(failure) => failure,
            })?
            .ok_or_else(uncertain)?;
        let exact = primary.state.running
            && !primary.id.is_empty()
            && !created.state.running
            && created.config.image == expected.image.as_str()
            && created.config.user == resources.runtime_user.as_str()
            && created.config.entrypoint == [entrypoint]
            && created.config.cmd == argv
            && created.config.has_exact_runtime_path()
            && labels_match(&created.config.labels, &labels, true)
            && created.host_config.network_mode == format!("container:{}", primary.id)
            && created.host_config.is_restricted_network_probe()
            && created.mounts.is_empty()
            && created.network_settings.ports.is_empty();
        if !exact {
            return Err(uncertain());
        }

        let outcome = self
            .docker(strings([
                "container",
                "start",
                "--attach",
                probe_name.as_str(),
            ]))
            .map_err(|_| uncertain())?;
        if outcome.exit_code.is_none() {
            return Err(uncertain());
        }
        let stopped = self
            .observe_container(&probe_name)
            .map_err(|issue| match issue {
                ObservationIssue::Mismatch => provider_contract(),
                ObservationIssue::Failure(failure) => failure,
            })?
            .ok_or_else(uncertain)?;
        if stopped.state.running
            || !labels_match(&stopped.config.labels, &labels, true)
            || stopped.id != created.id
        {
            return Err(uncertain());
        }
        self.successful_docker(strings(["container", "rm", probe_name.as_str()]), true)?;
        if self.container_exists(&probe_name)? {
            return Err(uncertain());
        }
        Ok(CapturedExecResult {
            exit_code: outcome.exit_code,
            stdout_digest: Digest::of_bytes(&outcome.stdout),
            stderr_digest: Digest::of_bytes(&outcome.stderr),
            stdout: outcome.stdout,
            stderr: outcome.stderr,
        })
    }

    fn run_read_only_network_helper(
        &mut self,
        expected: &ExpectedWorkspace,
        request: &EnsureNetworkedWorkspaceRequest,
        kind: &str,
        entrypoint: &str,
        argv: &[&str],
    ) -> Result<CommandOutput, ProviderFailure> {
        self.run_network_helper(expected, request, kind, false, entrypoint, argv)
    }

    fn run_network_helper(
        &mut self,
        expected: &ExpectedWorkspace,
        request: &EnsureNetworkedWorkspaceRequest,
        kind: &str,
        net_admin: bool,
        entrypoint: &str,
        argv: &[&str],
    ) -> Result<CommandOutput, ProviderFailure> {
        let helper_name = resource_name(
            &format!("network-{kind}"),
            &expected.owner_id,
            &expected.environment_id,
            &expected.workspace_id,
        );
        if self.container_exists(&helper_name)? {
            return Err(provider_contract());
        }
        let mut arguments = strings([
            "container",
            "run",
            "--rm",
            "--name",
            helper_name.as_str(),
            "--network",
            &format!("container:{}", expected.container_name),
            "--cap-drop",
            "ALL",
        ]);
        if net_admin {
            arguments.extend(strings(["--cap-add", "NET_ADMIN"]));
        }
        let mut labels = expected.helper_labels.clone();
        labels.insert(LABEL_RESOURCE_KIND.to_owned(), format!("network-{kind}"));
        labels.insert(
            LABEL_NETWORK_POLICY.to_owned(),
            request
                .plans
                .policy
                .canonical_digest()
                .map_err(|_| provider_contract())?
                .to_string(),
        );
        append_labels(&mut arguments, &labels);
        arguments.extend(strings([
            "--security-opt",
            "no-new-privileges",
            "--read-only",
            "--user",
            "0",
            "--entrypoint",
            entrypoint,
            request.workspace.image.as_str(),
        ]));
        arguments.extend(argv.iter().map(|value| (*value).to_owned()));
        let outcome = self.successful_docker(arguments, true)?;
        if self.container_exists(&helper_name)? {
            Err(uncertain())
        } else {
            Ok(outcome)
        }
    }

    fn initialize_local_git(
        &mut self,
        expected: &ExpectedWorkspace,
    ) -> Result<(), ProviderFailure> {
        let mut arguments = strings([
            "container",
            "run",
            "--rm",
            "--name",
            expected.helper_name.as_str(),
            "--network",
            "none",
            "--cap-drop",
            "ALL",
            "--security-opt",
            "no-new-privileges",
            "--read-only",
            "--user",
            expected.runtime_user.as_str(),
            "--mount",
            &volume_mount(&expected.volume_name),
        ]);
        append_labels(&mut arguments, &expected.helper_labels);
        arguments.extend(strings([
            "--entrypoint",
            "git",
            expected.image.as_str(),
            "init",
            "--initial-branch=main",
            WORKSPACE_PATH,
        ]));
        self.successful_docker(arguments, true).map(|_| ())
    }

    fn initialize_remote_git(
        &mut self,
        expected: &ExpectedWorkspace,
        remote: &RemoteAcquisition,
    ) -> Result<(), ProviderFailure> {
        let selected = remote.resolution.selected();
        let url = remote.repository.canonical_remote().url();
        let mut clone_arguments = strings([
            "clone",
            "--no-local",
            "--origin",
            "origin",
            "--no-checkout",
            "--no-recurse-submodules",
        ]);
        if selected.kind() == WorkspaceRefKind::Branch {
            // A shallow clone otherwise tracks only the advertised default branch.
            clone_arguments.push(format!("--branch={}", selected.value()));
        }
        if remote.shallow {
            clone_arguments.push(format!("--depth={}", remote.depth));
        }
        clone_arguments.extend([url.to_owned(), WORKSPACE_PATH.to_owned()]);
        self.remote_git(
            expected,
            &remote.repository,
            "bridge",
            clone_arguments,
            true,
        )?;

        let (fetch_source, fetch_destination) = match selected.kind() {
            WorkspaceRefKind::Commit => (selected.value().to_owned(), None),
            WorkspaceRefKind::Branch => (
                remote_ref_name(selected).ok_or_else(provider_contract)?,
                Some(format!("refs/remotes/origin/{}", selected.value())),
            ),
            WorkspaceRefKind::Tag => (
                remote_ref_name(selected).ok_or_else(provider_contract)?,
                Some(format!("refs/tags/{}", selected.value())),
            ),
            WorkspaceRefKind::RemoteRef | WorkspaceRefKind::PullRequest => (
                remote_ref_name(selected).ok_or_else(provider_contract)?,
                Some("refs/spacesuit/acquired".to_owned()),
            ),
        };
        let fetch_spec = fetch_destination.as_ref().map_or_else(
            || fetch_source.clone(),
            |destination| format!("+{fetch_source}:{destination}"),
        );
        let mut fetch_arguments = strings([
            "-C",
            WORKSPACE_PATH,
            "fetch",
            "--force",
            "--no-recurse-submodules",
        ]);
        if remote.shallow {
            fetch_arguments.push(format!("--depth={}", remote.depth));
        }
        fetch_arguments.extend(["origin".to_owned(), fetch_spec]);
        self.remote_git(
            expected,
            &remote.repository,
            "bridge",
            fetch_arguments,
            true,
        )?;

        let fetched = fetch_destination.as_deref().unwrap_or("FETCH_HEAD");
        let fetched_commit = self.remote_git(
            expected,
            &remote.repository,
            "none",
            strings([
                "-C",
                WORKSPACE_PATH,
                "rev-parse",
                "--verify",
                &format!("{fetched}^{{commit}}"),
            ]),
            false,
        )?;
        if trim_ascii(&fetched_commit.stdout) != remote.resolution.commit().as_bytes() {
            return Err(uncertain());
        }

        match selected.kind() {
            WorkspaceRefKind::Branch => {
                self.remote_git(
                    expected,
                    &remote.repository,
                    "none",
                    strings([
                        "-C",
                        WORKSPACE_PATH,
                        "checkout",
                        "--force",
                        "-B",
                        selected.value(),
                        remote.resolution.commit(),
                    ]),
                    true,
                )?;
                self.remote_git(
                    expected,
                    &remote.repository,
                    "none",
                    strings([
                        "-C",
                        WORKSPACE_PATH,
                        "branch",
                        &format!("--set-upstream-to=origin/{}", selected.value()),
                        selected.value(),
                    ]),
                    true,
                )?;
            }
            WorkspaceRefKind::Tag
            | WorkspaceRefKind::Commit
            | WorkspaceRefKind::RemoteRef
            | WorkspaceRefKind::PullRequest => {
                self.remote_git(
                    expected,
                    &remote.repository,
                    "none",
                    strings([
                        "-C",
                        WORKSPACE_PATH,
                        "checkout",
                        "--detach",
                        "--force",
                        remote.resolution.commit(),
                    ]),
                    true,
                )?;
            }
        }
        if matches!(
            selected.kind(),
            WorkspaceRefKind::RemoteRef | WorkspaceRefKind::PullRequest
        ) {
            self.remote_git(
                expected,
                &remote.repository,
                "none",
                strings([
                    "-C",
                    WORKSPACE_PATH,
                    "update-ref",
                    "-d",
                    "refs/spacesuit/acquired",
                ]),
                true,
            )?;
        }
        if remote.submodules {
            self.remote_git(
                expected,
                &remote.repository,
                "none",
                strings([
                    "-c",
                    "protocol.file.allow=never",
                    "-C",
                    WORKSPACE_PATH,
                    "submodule",
                    "sync",
                    "--recursive",
                ]),
                true,
            )?;
            self.remote_git(
                expected,
                &remote.repository,
                "bridge",
                strings([
                    "-c",
                    "protocol.file.allow=never",
                    "-C",
                    WORKSPACE_PATH,
                    "submodule",
                    "update",
                    "--init",
                    "--recursive",
                    "--force",
                ]),
                true,
            )?;
        }
        if remote.lfs {
            self.remote_git(
                expected,
                &remote.repository,
                "bridge",
                strings([
                    "-C",
                    WORKSPACE_PATH,
                    "lfs",
                    "fetch",
                    "origin",
                    remote.resolution.commit(),
                ]),
                true,
            )?;
            self.remote_git(
                expected,
                &remote.repository,
                "none",
                lfs_git_arguments(["-C", WORKSPACE_PATH, "lfs", "checkout"]),
                true,
            )?;
        }
        if self.remote_workspace_matches(expected, remote)? {
            Ok(())
        } else {
            Err(uncertain())
        }
    }

    fn remote_workspace_matches(
        &mut self,
        expected: &ExpectedWorkspace,
        remote: &RemoteAcquisition,
    ) -> Result<bool, ProviderFailure> {
        let head = self.remote_git(
            expected,
            &remote.repository,
            "none",
            strings([
                "-C",
                WORKSPACE_PATH,
                "rev-parse",
                "--verify",
                "HEAD^{commit}",
            ]),
            false,
        );
        let Ok(head) = head else {
            return Ok(false);
        };
        if trim_ascii(&head.stdout) != remote.resolution.commit().as_bytes() {
            return Ok(false);
        }
        let origin = self.remote_git(
            expected,
            &remote.repository,
            "none",
            strings(["-C", WORKSPACE_PATH, "remote", "get-url", "origin"]),
            false,
        );
        let Ok(origin) = origin else {
            return Ok(false);
        };
        if trim_ascii(&origin.stdout) != remote.repository.canonical_remote().url().as_bytes() {
            return Ok(false);
        }
        if remote.resolution.selected().kind() == WorkspaceRefKind::Branch {
            let branch = self.remote_git(
                expected,
                &remote.repository,
                "none",
                strings(["-C", WORKSPACE_PATH, "symbolic-ref", "--short", "HEAD"]),
                false,
            );
            let Ok(branch) = branch else {
                return Ok(false);
            };
            if trim_ascii(&branch.stdout) != remote.resolution.selected().value().as_bytes() {
                return Ok(false);
            }
        }
        if remote.submodules {
            let submodules = self.remote_git(
                expected,
                &remote.repository,
                "none",
                strings(["-C", WORKSPACE_PATH, "submodule", "status", "--recursive"]),
                false,
            );
            let Ok(submodules) = submodules else {
                return Ok(false);
            };
            if submodules.stdout.split(|byte| *byte == b'\n').any(|line| {
                trim_ascii(line)
                    .first()
                    .is_some_and(|byte| matches!(byte, b'-' | b'+' | b'U'))
            }) {
                return Ok(false);
            }
        }
        if remote.lfs
            && self
                .remote_git(
                    expected,
                    &remote.repository,
                    "none",
                    strings(["-C", WORKSPACE_PATH, "lfs", "fsck"]),
                    false,
                )
                .is_err()
        {
            return Ok(false);
        }
        let status_arguments = [
            "-C",
            WORKSPACE_PATH,
            "status",
            "--porcelain",
            "--untracked-files=all",
        ];
        let status = self.remote_git(
            expected,
            &remote.repository,
            "none",
            if remote.lfs {
                lfs_git_arguments(status_arguments)
            } else {
                strings(status_arguments)
            },
            false,
        );
        Ok(status.is_ok_and(|outcome| trim_ascii(&outcome.stdout).is_empty()))
    }

    fn remote_git(
        &mut self,
        expected: &ExpectedWorkspace,
        repository: &RepositoryIdentity,
        network: &str,
        argv: Vec<String>,
        may_have_mutated: bool,
    ) -> Result<CommandOutput, ProviderFailure> {
        if network != "none" && repository.canonical_remote().kind() == GitRemoteKind::Ssh {
            return self.ssh_remote_git(
                expected.helper_name.as_str(),
                &expected.helper_labels,
                &expected.image,
                &expected.runtime_user,
                repository,
                network,
                Some(expected.volume_name.as_str()),
                argv,
                may_have_mutated,
            );
        }
        let mut arguments = strings([
            "container",
            "run",
            "--rm",
            "--pull",
            "never",
            "--name",
            expected.helper_name.as_str(),
            "--network",
            network,
            "--cap-drop",
            "ALL",
            "--security-opt",
            "no-new-privileges",
            "--read-only",
            "--tmpfs",
            "/tmp:rw,noexec,nosuid,nodev,size=67108864",
            "--user",
            expected.runtime_user.as_str(),
            "--env",
            "HOME=/tmp",
            "--env",
            "GIT_TERMINAL_PROMPT=0",
            "--env",
            "GIT_LFS_SKIP_SMUDGE=1",
            "--env",
            "GIT_CONFIG_NOSYSTEM=1",
            "--env",
            "GIT_CONFIG_GLOBAL=/dev/null",
            "--mount",
            &volume_mount(&expected.volume_name),
        ]);
        let credentialed = network != "none"
            && append_workspace_https_credential_arguments(
                &mut arguments,
                repository,
                self.matching_workspace_https_credential(repository)
                    .is_some(),
            )?;
        append_labels(&mut arguments, &expected.helper_labels);
        arguments.extend(strings([
            "--entrypoint",
            "git",
            expected.image.as_str(),
            "-c",
            "http.followRedirects=false",
        ]));
        arguments.extend(argv);
        let outcome = if credentialed {
            self.docker_with_workspace_https_credential(arguments, repository)
        } else {
            self.docker(arguments)
        }
        .map_err(|mut failure| {
            failure.may_have_mutated = may_have_mutated;
            failure
        })?;
        if self.container_exists(&expected.helper_name)? {
            return Err(uncertain());
        }
        if outcome.exit_code == Some(0) {
            Ok(outcome)
        } else {
            Err(ProviderFailure {
                retryable: !may_have_mutated,
                may_have_mutated,
            })
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn ssh_remote_git(
        &mut self,
        helper_name: &str,
        helper_labels: &BTreeMap<String, String>,
        image: &ContainerImage,
        runtime_user: &Id,
        repository: &RepositoryIdentity,
        network: &str,
        volume_name: Option<&str>,
        argv: Vec<String>,
        may_have_mutated: bool,
    ) -> Result<CommandOutput, ProviderFailure> {
        if network == "none" || self.container_exists(helper_name)? {
            return Err(provider_contract());
        }
        let credential = self
            .matching_workspace_ssh_credential(repository)
            .ok_or_else(provider_contract)?;
        let host = credential.host.clone();
        let private_key = credential
            .private_key
            .try_clone()
            .map_err(|_| provider_contract())?;
        let known_hosts = credential
            .known_hosts
            .try_clone()
            .map_err(|_| provider_contract())?;
        let mut create = strings([
            "container",
            "create",
            "--rm",
            "--pull",
            "never",
            "--name",
            helper_name,
            "--network",
            network,
            "--cap-drop",
            "ALL",
            "--security-opt",
            "no-new-privileges",
            "--read-only",
            "--tmpfs",
            "/tmp:rw,noexec,nosuid,nodev,size=67108864",
            "--user",
            runtime_user.as_str(),
            "--env",
            "HOME=/tmp",
            "--env",
            "SSH_AUTH_SOCK=",
            "--env",
            "GIT_SSH_COMMAND=ssh -F /tmp/.ssh/config",
            "--env",
            "GIT_TERMINAL_PROMPT=0",
            "--env",
            "GIT_LFS_SKIP_SMUDGE=1",
            "--env",
            "GIT_CONFIG_NOSYSTEM=1",
            "--env",
            "GIT_CONFIG_GLOBAL=/dev/null",
        ]);
        if let Some(volume_name) = volume_name {
            create.extend(strings(["--mount", &volume_mount(volume_name)]));
        }
        append_labels(&mut create, helper_labels);
        create.extend(strings(["--entrypoint", "sleep", image.as_str(), "600"]));
        self.successful_docker(create, true)?;
        let operation = (|| {
            self.successful_docker(strings(["container", "start", helper_name]), true)?;
            self.successful_docker(
                strings([
                    "container",
                    "exec",
                    "--user",
                    runtime_user.as_str(),
                    helper_name,
                    "mkdir",
                    "--parents",
                    "/tmp/.ssh",
                ]),
                true,
            )?;
            self.successful_docker(
                strings([
                    "container",
                    "exec",
                    "--user",
                    runtime_user.as_str(),
                    helper_name,
                    "chmod",
                    "0700",
                    "/tmp/.ssh",
                ]),
                true,
            )?;
            self.publish_ssh_helper_file(
                helper_name,
                runtime_user,
                "/tmp/.ssh/id_spacesuit",
                "0600",
                private_key,
            )?;
            self.publish_ssh_helper_file(
                helper_name,
                runtime_user,
                "/tmp/.ssh/known_hosts",
                "0600",
                known_hosts,
            )?;
            let mut ssh_config = Zeroizing::new(String::new());
            write!(
                ssh_config,
                "Host {host}\n  IdentityFile /tmp/.ssh/id_spacesuit\n  IdentitiesOnly yes\n  IdentityAgent none\nHost *\n  BatchMode yes\n  IdentitiesOnly yes\n  IdentityAgent none\n  UserKnownHostsFile /tmp/.ssh/known_hosts\n  GlobalKnownHostsFile /dev/null\n  StrictHostKeyChecking yes\n  PasswordAuthentication no\n  KbdInteractiveAuthentication no\n  UpdateHostKeys no\n"
            )
            .map_err(|_| provider_contract())?;
            self.publish_ssh_helper_file(
                helper_name,
                runtime_user,
                "/tmp/.ssh/config",
                "0600",
                SecretBytes::new(ssh_config.as_bytes().to_vec())
                    .map_err(|_| provider_contract())?,
            )?;
            let mut arguments = strings([
                "container",
                "exec",
                "--user",
                runtime_user.as_str(),
                "--env",
                "HOME=/tmp",
                "--env",
                "SSH_AUTH_SOCK=",
                "--env",
                "GIT_SSH_COMMAND=ssh -F /tmp/.ssh/config",
                "--env",
                "GIT_TERMINAL_PROMPT=0",
                "--env",
                "GIT_LFS_SKIP_SMUDGE=1",
                "--env",
                "GIT_CONFIG_NOSYSTEM=1",
                "--env",
                "GIT_CONFIG_GLOBAL=/dev/null",
                helper_name,
                "git",
                "-c",
                "credential.helper=",
                "-c",
                "core.askPass=",
                "-c",
                "core.hooksPath=/dev/null",
                "-c",
                "http.followRedirects=false",
            ]);
            arguments.extend(argv);
            self.successful_docker(arguments, may_have_mutated)
        })();
        let cleanup =
            self.successful_docker(strings(["container", "rm", "--force", helper_name]), true);
        if cleanup.is_err() || self.container_exists(helper_name)? {
            return Err(uncertain());
        }
        operation
    }

    fn publish_ssh_helper_file(
        &mut self,
        helper_name: &str,
        runtime_user: &Id,
        path: &str,
        mode: &str,
        secret: SecretBytes,
    ) -> Result<(), ProviderFailure> {
        let mut arguments = strings([
            "container",
            "exec",
            "--interactive",
            "--user",
            runtime_user.as_str(),
            helper_name,
            "dd",
        ]);
        arguments.extend([
            format!("of={path}"),
            "bs=65536".to_owned(),
            "status=none".to_owned(),
            "conv=fsync,excl".to_owned(),
            "oflag=nofollow".to_owned(),
        ]);
        self.successful_docker_with_secret(arguments, secret)?;
        for argv in [
            strings([
                "container",
                "exec",
                "--user",
                runtime_user.as_str(),
                helper_name,
                "test",
                "!",
                "-L",
                path,
            ]),
            strings([
                "container",
                "exec",
                "--user",
                runtime_user.as_str(),
                helper_name,
                "chmod",
                mode,
                path,
            ]),
        ] {
            self.successful_docker(argv, true)?;
        }
        Ok(())
    }

    fn initialize_codex_session(
        &mut self,
        expected: &ExpectedWorkspace,
    ) -> Result<(), ProviderFailure> {
        let codex_home = codex_home_path(&expected.runtime_user);
        let mut arguments = strings([
            "container",
            "run",
            "--rm",
            "--name",
            expected.codex_session_helper_name.as_str(),
            "--network",
            "none",
            "--cap-drop",
            "ALL",
            "--cap-add",
            "CHOWN",
            "--cap-add",
            "DAC_OVERRIDE",
            "--cap-add",
            "FOWNER",
            "--security-opt",
            "no-new-privileges",
            "--read-only",
            "--user",
            "0",
            "--mount",
            &codex_session_volume_mount(&expected.codex_session_volume_name, &codex_home),
        ]);
        append_labels(&mut arguments, &expected.codex_session_helper_labels);
        arguments.extend(strings([
            "--entrypoint",
            "install",
            expected.image.as_str(),
            "--directory",
            "--mode",
            "0700",
            "--owner",
            expected.runtime_user.as_str(),
            codex_home.as_str(),
        ]));
        self.successful_docker(arguments, true).map(|_| ())
    }

    fn copy_container_directory(
        &mut self,
        source: &str,
        path: &str,
        destination: &str,
        parent: &str,
    ) -> Result<(), ProviderFailure> {
        let mut read = strings([
            "--context",
            self.execution_context.as_str(),
            "container",
            "cp",
            "--archive",
        ]);
        read.extend([format!("{source}:{path}"), "-".to_owned()]);
        // The incoming tar already contains numeric ownership. Docker's -a
        // extraction instead rewrites it to Config.User, which is root for
        // the admission supervisor and would make developer data unwritable.
        let mut write = strings([
            "--context",
            self.execution_context.as_str(),
            "container",
            "cp",
            "-",
        ]);
        write.push(format!("{destination}:{parent}"));
        self.runner
            .transfer_archive(&read, &write)
            .map_err(|_| uncertain())
    }

    /// The existing initializer volumes are bounded acquisition staging when
    /// a scope belongs to the primary filesystem. They never enter readiness
    /// records or remain after successful publication.
    fn publish_container_storage(
        &mut self,
        expected: &ExpectedWorkspace,
        predecessor: Option<&DockerResourceSet>,
    ) -> Result<(), ProviderFailure> {
        let staging_workspace =
            predecessor.is_none() && expected.storage.workspace == StorageMode::Container;
        let staging_codex =
            predecessor.is_none() && expected.storage.codex_home == StorageMode::Container;
        let destination = self
            .observe_container(&expected.container_name)
            .map_err(observation_failure)?
            .ok_or_else(uncertain)?;
        if destination.state.running || !expected.container_matches(&destination, false) {
            return Err(uncertain());
        }
        let mut helper = None;
        if staging_workspace || staging_codex {
            let mut create = strings([
                "container",
                "create",
                "--pull",
                "never",
                "--name",
                &expected.codex_session_helper_name,
                "--network",
                "none",
                "--entrypoint",
                "/bin/true",
            ]);
            if staging_workspace {
                create.extend(strings(["--mount", &volume_mount(&expected.volume_name)]));
            }
            if staging_codex {
                create.extend(strings([
                    "--mount",
                    &codex_session_volume_mount(
                        &expected.codex_session_volume_name,
                        &codex_home_path(&expected.runtime_user),
                    ),
                ]));
            }
            append_labels(&mut create, &expected.codex_session_helper_labels);
            create.extend([
                "--label".to_owned(),
                format!("com.docker.compose.project={}", expected.container_name),
                "--label".to_owned(),
                "com.docker.compose.service=storage-transfer".to_owned(),
                expected.image.as_str().to_owned(),
            ]);
            self.successful_docker(create, true)?;
            let observed = self
                .observe_container(&expected.codex_session_helper_name)
                .map_err(observation_failure)?
                .ok_or_else(uncertain)?;
            if observed.state.running
                || observed.config.image != expected.image.as_str()
                || !labels_match(
                    &observed.config.labels,
                    &expected.codex_session_helper_labels,
                    true,
                )
            {
                return Err(uncertain());
            }
            helper = Some(observed);
        }
        let source = predecessor
            .and_then(|prior| prior.compute_instance_id.as_ref())
            .map(Id::as_str)
            .or(helper.as_ref().map(|helper| helper.id.as_str()));
        let workspace_copy = match predecessor {
            Some(prior) => {
                prior.volume_name.as_deref() != expected.workspace_volume()
                    || expected.storage.workspace == StorageMode::Container
            }
            None => staging_workspace,
        };
        if workspace_copy {
            self.copy_container_directory(
                source.ok_or_else(provider_contract)?,
                WORKSPACE_PATH,
                &destination.id,
                "/",
            )?;
        }
        let codex_copy = match predecessor {
            Some(prior) => {
                prior.codex_session_volume_name.as_deref() != expected.codex_home_volume()
                    || expected.storage.codex_home == StorageMode::Container
            }
            None => staging_codex,
        };
        if codex_copy {
            let user = predecessor.map_or(&expected.runtime_user, |prior| &prior.runtime_user);
            let path = codex_home_path(user);
            let parent = codex_home_path(&expected.runtime_user)
                .rsplit_once('/')
                .ok_or_else(provider_contract)?
                .0
                .to_owned();
            self.copy_container_directory(
                source.ok_or_else(provider_contract)?,
                &path,
                &destination.id,
                &parent,
            )?;
        }
        if staging_workspace || staging_codex {
            let helper = helper.ok_or_else(provider_contract)?;
            let observed = self
                .observe_container(&helper.id)
                .map_err(observation_failure)?
                .ok_or_else(uncertain)?;
            if observed.id != helper.id
                || observed.state.running
                || observed.config.labels != helper.config.labels
            {
                return Err(uncertain());
            }
            self.successful_docker(strings(["container", "rm", &helper.id]), true)?;
            for (needed, name, labels) in [
                (
                    staging_workspace,
                    &expected.volume_name,
                    &expected.volume_labels,
                ),
                (
                    staging_codex,
                    &expected.codex_session_volume_name,
                    &expected.codex_session_volume_labels,
                ),
            ] {
                if needed {
                    let owned = self
                        .observe_volume(name)
                        .map_err(observation_failure)?
                        .ok_or_else(uncertain)?;
                    if !durable_volume_labels_match(&owned.labels, labels, false) {
                        return Err(uncertain());
                    }
                    self.remove_owned_volume(
                        name,
                        &ownership_proof(&expected.provider_id, name, &owned.labels),
                    )?;
                }
            }
        }
        Ok(())
    }

    fn create_primary_container(
        &mut self,
        expected: &ExpectedWorkspace,
        preserve_predecessor: bool,
    ) -> Result<(), ProviderFailure> {
        let compose_hash = if expected.dev_container_attach.is_some() {
            if !expected.strong_network_control() && !preserve_predecessor {
                return self.create_primary_container_with_compose(expected);
            }
            // Compose reconciles by service labels even after a container is
            // renamed, so it would delete the source before storage transfer.
            // Compose create leaves StdinOnce=false. Restricted admission
            // requires Docker to close stdin when its controller disconnects.
            // Keep the project image and editor selection, and use the existing
            // provider-owned creation path to express that runtime guarantee.
            let output = self.run_primary_compose(
                expected,
                &["config", "--hash", DEVCONTAINER_COMPOSE_SERVICE],
                false,
            )?;
            Some(parse_compose_service_hash(&output.stdout)?)
        } else {
            None
        };
        self.create_primary_container_direct(expected, compose_hash.as_deref())
    }

    fn create_primary_container_with_compose(
        &mut self,
        expected: &ExpectedWorkspace,
    ) -> Result<(), ProviderFailure> {
        self.run_primary_compose(
            expected,
            &[
                "create",
                "--no-build",
                "--pull",
                "never",
                "--yes",
                DEVCONTAINER_COMPOSE_SERVICE,
            ],
            true,
        )
        .map(|_| ())
    }

    fn run_primary_compose(
        &mut self,
        expected: &ExpectedWorkspace,
        command: &[&str],
        may_have_mutated: bool,
    ) -> Result<CommandOutput, ProviderFailure> {
        let identity = expected
            .dev_container_attach
            .as_ref()
            .ok_or_else(provider_contract)?;
        let project_root = PathBuf::from(identity.local_folder());
        let devcontainer_directory = project_root.join(".devcontainer");
        let compose_file = devcontainer_directory.join(DEVCONTAINER_COMPOSE_FILE);
        let environment_file = devcontainer_directory.join(DEVCONTAINER_COMPOSE_ENV_FILE);
        require_regular_host_file(&compose_file)?;
        publish_compose_environment(&environment_file, expected)?;

        let project_directory =
            docker_host_path_argument(&devcontainer_directory).ok_or_else(provider_contract)?;
        let compose_file =
            docker_host_path_argument(&compose_file).ok_or_else(provider_contract)?;
        let environment_file =
            docker_host_path_argument(&environment_file).ok_or_else(provider_contract)?;
        let mut arguments = strings([
            "compose",
            "--project-directory",
            &project_directory,
            "--project-name",
            expected.container_name.as_str(),
            "--env-file",
            &environment_file,
            "-f",
            &compose_file,
            "-f",
            "-",
        ]);
        arguments.extend(command.iter().map(|argument| (*argument).to_owned()));
        let profile = crate::seccomp::ProfileFile::for_intent(&expected.runtime_security.seccomp)
            .map_err(|_| provider_contract())?;
        let overlay = primary_compose_overlay(
            expected,
            profile.as_ref().map(crate::seccomp::ProfileFile::path),
        )?;
        self.successful_docker_with_input_and_environment(
            arguments,
            overlay,
            &expected.projection_environment,
            may_have_mutated,
        )
    }

    fn ensure_primary_restart_policy(
        &mut self,
        expected: &ExpectedWorkspace,
        resources: &DockerResourceSet,
    ) -> Result<(), ProviderFailure> {
        let id = resources
            .compute_instance_id
            .as_ref()
            .ok_or_else(provider_contract)?;
        let before = self
            .observe_container(&expected.container_name)
            .map_err(observation_failure)?
            .ok_or_else(provider_contract)?;
        if expected.strong_network_control()
            || before.id != id.as_str()
            || !expected.container_matches(&before, false)
        {
            return Err(provider_contract());
        }
        if before.host_config.restart_policy.is_unless_stopped() {
            return Ok(());
        }
        if !before.host_config.restart_policy.is_disabled() {
            return Err(provider_contract());
        }
        self.successful_docker(
            strings([
                "container",
                "update",
                "--restart",
                "unless-stopped",
                id.as_str(),
            ]),
            true,
        )?;
        let after = self
            .observe_container(&expected.container_name)
            .map_err(|_| uncertain())?
            .ok_or_else(uncertain)?;
        if after.id != before.id
            || after.state.running != before.state.running
            || !expected.container_matches(&after, false)
            || !after.host_config.restart_policy.is_unless_stopped()
        {
            return Err(uncertain());
        }
        Ok(())
    }

    fn create_primary_container_direct(
        &mut self,
        expected: &ExpectedWorkspace,
        compose_hash: Option<&str>,
    ) -> Result<(), ProviderFailure> {
        let mut arguments = strings([
            "container",
            "create",
            "--pull",
            "never",
            "--name",
            expected.container_name.as_str(),
        ]);
        if let Some(hash) = compose_hash {
            if !valid_compose_service_hash(hash) {
                return Err(provider_contract());
            }
            arguments.extend(strings([
                "--label",
                &format!("com.docker.compose.config-hash={hash}"),
            ]));
        }
        if expected.strong_network_control() {
            let network = expected.network.as_ref().ok_or_else(provider_contract)?;
            arguments.extend(strings([
                "--network",
                network.name.as_str(),
                "--interactive",
                "--attach",
                "stdin",
                "--restart",
                "no",
                "--cap-drop",
                "ALL",
                "--security-opt",
                "no-new-privileges",
                "--dns",
                POLICY_RESOLVER_ADDRESS,
                "--dns-option",
                "attempts:1",
                "--dns-option",
                "timeout:1",
                "--add-host",
                &format!("{HOST_GATEWAY_NAME}:host-gateway"),
                "--user",
                "0",
            ]));
        } else {
            let network = expected.network.as_ref().ok_or_else(provider_contract)?;
            arguments.extend(strings([
                "--network",
                network.name.as_str(),
                "--restart",
                "unless-stopped",
                "--user",
                expected.runtime_user.as_str(),
            ]));
            append_runtime_security_arguments(&mut arguments, &expected.runtime_security);
        }
        let profile = crate::seccomp::ProfileFile::for_intent(&expected.runtime_security.seccomp)
            .map_err(|_| provider_contract())?;
        if let Some(profile) = &profile {
            let path = docker_host_path_argument(profile.path()).ok_or_else(provider_contract)?;
            arguments.extend(strings(["--security-opt", &format!("seccomp={path}")]));
        }
        let publications = expected
            .network
            .as_ref()
            .and_then(|network| network.restricted.as_ref())
            .map_or_else(
                || std::slice::from_ref(&expected.desktop_ssh_publication),
                |restricted| restricted.publications.as_slice(),
            );
        for publication in publications {
            arguments.push("--publish".to_owned());
            arguments.push(publication_argument(publication));
        }
        if let Some(resources) = &expected.runtime_resources {
            append_runtime_resource_arguments(&mut arguments, resources);
        }
        for gpu in &expected.gpus {
            arguments.extend(["--gpus".to_owned(), gpu_argument(gpu)]);
        }
        if expected.engine_authority.host().access() == DockerHostEngineAccess::Raw {
            if expected.private_engine.is_none() {
                arguments.extend(strings(["--env", HOST_ENGINE_ENVIRONMENT]));
            }
            arguments.extend(strings([
                "--group-add",
                "0",
                "--mount",
                &host_engine_mount(),
            ]));
        }
        if let Some(private_engine) = &expected.private_engine {
            arguments.extend(strings([
                "--env",
                PRIVATE_ENGINE_ENVIRONMENT,
                "--mount",
                &private_engine_volume_mount(
                    &private_engine.socket_volume_name,
                    PRIVATE_ENGINE_PRIMARY_DIRECTORY,
                ),
            ]));
        }
        for binding in &expected.projection_environment {
            arguments.extend(["--env".to_owned(), binding.name().to_owned()]);
        }
        for mount in &expected.projection_mounts {
            arguments.extend([
                "--mount".to_owned(),
                projection_mount_argument(mount).ok_or_else(provider_contract)?,
            ]);
        }
        arguments.extend(strings(["--workdir", WORKSPACE_PATH]));
        if let Some(name) = expected.workspace_volume() {
            arguments.extend(strings(["--mount", &volume_mount(name)]));
        }
        if let Some(name) = expected.codex_home_volume() {
            arguments.extend(strings([
                "--mount",
                &codex_session_volume_mount(name, &codex_home_path(&expected.runtime_user)),
            ]));
        }
        append_labels(&mut arguments, &expected.container_labels);
        if let Some(identity) = &expected.dev_container_attach {
            let directory = PathBuf::from(identity.local_folder()).join(".devcontainer");
            let working_directory =
                docker_host_path_argument(&directory).ok_or_else(provider_contract)?;
            let compose_file =
                docker_host_path_argument(&directory.join(DEVCONTAINER_COMPOSE_FILE))
                    .ok_or_else(provider_contract)?;
            arguments.extend(strings([
                "--label",
                &format!(
                    "{DEVCONTAINER_LOCAL_FOLDER_LABEL}={}",
                    identity.local_folder()
                ),
                "--label",
                &format!(
                    "{DEVCONTAINER_CONFIG_FILE_LABEL}={}",
                    identity.config_file()
                ),
                "--label",
                &format!("com.docker.compose.project={}", expected.container_name),
                "--label",
                "com.docker.compose.service=spacesuit",
                "--label",
                &format!("com.docker.compose.project.working_dir={working_directory}"),
                "--label",
                &format!("com.docker.compose.project.config_files={compose_file}"),
                "--label",
                "com.docker.compose.container-number=1",
                "--label",
                "com.docker.compose.oneoff=False",
            ]));
        }
        arguments.push(expected.image.as_str().to_owned());
        if expected.strong_network_control() {
            arguments.push(ADMISSION_SUPERVISOR_PATH.to_owned());
        } else {
            arguments.extend(strings(["sleep", "infinity"]));
        }
        if expected.projection_environment.is_empty() {
            self.successful_docker(arguments, true).map(|_| ())
        } else {
            self.successful_docker_with_environment(
                arguments,
                &expected.projection_environment,
                true,
            )
            .map(|_| ())
        }
    }

    fn create_private_engine_container(
        &mut self,
        workspace: &ExpectedWorkspace,
        engine: &ExpectedPrivateEngine,
    ) -> Result<(), ProviderFailure> {
        let mut arguments = strings([
            "container",
            "create",
            "--pull",
            "never",
            "--name",
            engine.container_name.as_str(),
            "--network",
            &format!("container:{}", workspace.container_name),
            "--privileged",
            "--security-opt",
            "seccomp=unconfined",
            "--restart",
            "no",
            "--user",
            "1000:1000",
            "--env",
            "DOCKER_TLS_CERTDIR=",
            "--mount",
            &private_engine_volume_mount(&engine.state_volume_name, PRIVATE_ENGINE_STATE_DIRECTORY),
            "--mount",
            &private_engine_volume_mount(
                &engine.socket_volume_name,
                PRIVATE_ENGINE_RUNTIME_DIRECTORY,
            ),
            "--mount",
            &format!(
                "type=tmpfs,dst={PRIVATE_ENGINE_UNUSED_ROOTFUL_DIRECTORY},tmpfs-mode=0700,tmpfs-size=1048576"
            ),
        ]);
        if let Some(resources) = &engine.plan.runtime_resources {
            append_runtime_resource_arguments(&mut arguments, resources);
        }
        append_labels(&mut arguments, &engine.container_labels);
        arguments.extend(strings([
            engine.plan.image.as_str(),
            "dockerd",
            &format!("--host={PRIVATE_ENGINE_DAEMON_SOCKET}"),
        ]));
        self.successful_docker(arguments, true).map(|_| ())
    }

    fn bind_retained_network(
        &mut self,
        expected: &mut ExpectedWorkspace,
        recorded: &DockerResourceSet,
    ) -> Result<(), ObservationIssue> {
        if recorded.compute_instance_id.is_none()
            || recorded.owner_id != expected.owner_id
            || recorded.environment_id != expected.environment_id
            || recorded.environment_instance_id != expected.environment_instance_id
            || !environment_container_name_matches(
                &expected.owner_id,
                &expected.environment_instance_id,
                &recorded.container_name,
            )
        {
            return Err(ObservationIssue::Mismatch);
        }
        // The retained proof covers the complete resource graph, including
        // the immutable primary identity and every ownership receipt.
        let retained = self.observe_recorded(recorded)?;
        if retained.running
            || retained
                .private_engine
                .as_ref()
                .is_some_and(|engine| engine.running)
        {
            return Err(ObservationIssue::Mismatch);
        }
        let network = expected
            .network
            .as_mut()
            .ok_or(ObservationIssue::Mismatch)?;
        if recorded.network_name.as_ref() != Some(&network.name) {
            return Err(ObservationIssue::Mismatch);
        }
        let observed = self
            .observe_network(&network.name)?
            .ok_or(ObservationIssue::Mismatch)?;
        let creation_digest = observed
            .labels
            .get(LABEL_NETWORK_POLICY)
            .and_then(|value| Digest::try_from(value.clone()).ok())
            .ok_or(ObservationIssue::Mismatch)?;
        let creation_intent = observed
            .labels
            .get(LABEL_INTENT)
            .and_then(|value| Digest::try_from(value.clone()).ok())
            .ok_or(ObservationIssue::Mismatch)?;
        network
            .restricted
            .as_mut()
            .ok_or(ObservationIssue::Mismatch)?
            .policy_digest = creation_digest.clone();
        network
            .labels
            .insert(LABEL_NETWORK_POLICY.to_owned(), creation_digest.to_string());
        network
            .labels
            .insert(LABEL_INTENT.to_owned(), creation_intent.to_string());
        expected.container_name.clone_from(&recorded.container_name);
        // Only the recorded network creation binding is retained. All current
        // immutable intent and graph checks still apply before any start.
        let current = self.observe_expected(expected, false)?;
        if current.running
            || current
                .private_engine
                .as_ref()
                .is_some_and(|engine| engine.running)
            || current.compute_instance_id != recorded.compute_instance_id
            || current.network_ownership != recorded.network_ownership
        {
            return Err(ObservationIssue::Mismatch);
        }
        Ok(())
    }

    fn observe_expected(
        &mut self,
        expected: &ExpectedWorkspace,
        exact_creation: bool,
    ) -> Result<DockerResourceSet, ObservationIssue> {
        let volume = expected
            .workspace_volume()
            .map(|name| self.observe_volume(name)?.ok_or(ObservationIssue::Mismatch))
            .transpose()?;
        let codex_session_volume = expected
            .codex_home_volume()
            .map(|name| self.observe_volume(name)?.ok_or(ObservationIssue::Mismatch))
            .transpose()?;
        let primary_container = self
            .observe_container(&expected.container_name)?
            .ok_or(ObservationIssue::Mismatch)?;
        let network = match &expected.network {
            Some(expected_network) => {
                let observed = self
                    .observe_network(&expected_network.name)?
                    .ok_or(ObservationIssue::Mismatch)?;
                if !expected_network.structure_matches(&observed, exact_creation) {
                    return Err(ObservationIssue::Mismatch);
                }
                let primary_members = observed
                    .exact_primary_member_count(&primary_container, &expected_network.name)
                    .ok_or(ObservationIssue::Mismatch)?;
                let exact_members = if expected.private_control_ingress.is_some() {
                    let hub = self
                        .observe_container(RADIO_HUB_CONTAINER)?
                        .ok_or(ObservationIssue::Mismatch)?;
                    if !radio_hub_container_is_verified(&hub, true) {
                        false
                    } else {
                        let attachment = Self::radio_hub_attachment(
                            &observed,
                            &expected.owner_id,
                            &expected.environment_id,
                            &expected.workspace_id,
                            &hub,
                        )
                        .map_err(ObservationIssue::Failure)?;
                        observed.containers.len() == primary_members + 1
                            && Self::radio_hub_attachment_matches(&observed, &hub, &attachment)
                    }
                } else {
                    observed.containers.len() == primary_members
                };
                if !exact_members {
                    return Err(ObservationIssue::Mismatch);
                }
                Some(observed)
            }
            None => None,
        };
        let private_engine = match &expected.private_engine {
            Some(engine) => {
                let (state_volume, socket_volume) =
                    self.observe_private_engine_volumes(engine, exact_creation)?;
                let container = self
                    .observe_container(&engine.container_name)?
                    .ok_or(ObservationIssue::Mismatch)?;
                if !engine.container_matches(&container, &primary_container.id, exact_creation) {
                    return Err(ObservationIssue::Mismatch);
                }
                Some((state_volume, socket_volume, container))
            }
            None => None,
        };
        let volume_matches = volume
            .as_ref()
            .is_none_or(|volume| expected.volume_matches(volume, exact_creation));
        let codex_session_volume_matches = codex_session_volume
            .as_ref()
            .is_none_or(|volume| expected.codex_session_volume_matches(volume, exact_creation));
        let container_matches = expected.container_matches(&primary_container, exact_creation);
        if !volume_matches || !codex_session_volume_matches || !container_matches {
            return Err(ObservationIssue::Mismatch);
        }
        Ok(expected.resource_set(
            volume.as_ref(),
            codex_session_volume.as_ref(),
            &primary_container,
            network.as_ref(),
            private_engine.as_ref(),
        ))
    }

    fn observe_private_engine_volumes(
        &mut self,
        expected: &ExpectedPrivateEngine,
        exact_creation: bool,
    ) -> Result<(VolumeObservation, VolumeObservation), ObservationIssue> {
        let state = self
            .observe_volume(&expected.state_volume_name)?
            .ok_or(ObservationIssue::Mismatch)?;
        let socket = self
            .observe_volume(&expected.socket_volume_name)?
            .ok_or(ObservationIssue::Mismatch)?;
        if expected.state_volume_matches(&state, exact_creation)
            && expected.socket_volume_matches(&socket, exact_creation)
        {
            Ok((state, socket))
        } else {
            Err(ObservationIssue::Mismatch)
        }
    }

    fn observe_recorded(
        &mut self,
        recorded: &DockerResourceSet,
    ) -> Result<DockerResourceSet, ObservationIssue> {
        if !recorded_resource_contract_matches(recorded, &self.target) {
            return Err(ObservationIssue::Mismatch);
        }
        let volume = recorded
            .volume_name
            .as_deref()
            .map(|name| self.observe_volume(name)?.ok_or(ObservationIssue::Mismatch))
            .transpose()?;
        let codex_session_volume = recorded
            .codex_session_volume_name
            .as_deref()
            .map(|name| self.observe_volume(name)?.ok_or(ObservationIssue::Mismatch))
            .transpose()?;
        let primary_container = self
            .observe_container(&recorded.container_name)?
            .ok_or(ObservationIssue::Mismatch)?;
        let network = match (&recorded.network_name, &recorded.network_ownership) {
            (Some(name), Some(_)) => Some(
                self.observe_network(name)?
                    .ok_or(ObservationIssue::Mismatch)?,
            ),
            (None, None) => None,
            _ => return Err(ObservationIssue::Mismatch),
        };
        let private_engine = match &recorded.private_engine {
            Some(engine) => {
                if engine.container_name
                    != resource_name(
                        "private-engine",
                        &recorded.owner_id,
                        &recorded.environment_id,
                        &recorded.workspace_id,
                    )
                    || engine.state_volume_name
                        != resource_name(
                            "private-engine-state",
                            &recorded.owner_id,
                            &recorded.environment_id,
                            &recorded.workspace_id,
                        )
                    || engine.socket_volume_name
                        != resource_name(
                            "private-engine-socket",
                            &recorded.owner_id,
                            &recorded.environment_id,
                            &recorded.workspace_id,
                        )
                {
                    return Err(ObservationIssue::Mismatch);
                }
                let state_volume = self
                    .observe_volume(&engine.state_volume_name)?
                    .ok_or(ObservationIssue::Mismatch)?;
                let socket_volume = self
                    .observe_volume(&engine.socket_volume_name)?
                    .ok_or(ObservationIssue::Mismatch)?;
                let container = self
                    .observe_container(&engine.container_name)?
                    .ok_or(ObservationIssue::Mismatch)?;
                Some((state_volume, socket_volume, container))
            }
            None => None,
        };
        let primary_members = match &network {
            Some(network) => Some(
                network
                    .exact_primary_member_count(&primary_container, &network.name)
                    .ok_or(ObservationIssue::Mismatch)?,
            ),
            None => None,
        };
        let network_members_match = match &network {
            Some(network) => {
                let named_hub_members = network
                    .containers
                    .values()
                    .filter(|member| member.name == RADIO_HUB_CONTAINER)
                    .count();
                if recorded.private_control_ingress.is_none() {
                    named_hub_members == 0
                        && network.containers.len() == primary_members.unwrap_or_default()
                } else if named_hub_members == 0 {
                    network.containers.len() == primary_members.unwrap_or_default()
                } else if named_hub_members == 1 {
                    match self.observe_container(RADIO_HUB_CONTAINER)? {
                        Some(hub) if radio_hub_container_is_verified(&hub, false) => {
                            let attachment = Self::radio_hub_attachment(
                                network,
                                &recorded.owner_id,
                                &recorded.environment_id,
                                &recorded.workspace_id,
                                &hub,
                            )
                            .map_err(ObservationIssue::Failure)?;
                            network.containers.len() == primary_members.unwrap_or_default() + 1
                                && Self::radio_hub_attachment_matches(network, &hub, &attachment)
                        }
                        _ => false,
                    }
                } else {
                    false
                }
            }
            None => false,
        };
        let volume_matches = volume
            .as_ref()
            .is_none_or(|volume| recorded_matches_volume(recorded, volume, &self.target));
        let codex_session_matches = codex_session_volume.as_ref().is_none_or(|volume| {
            recorded_matches_codex_session_volume(recorded, volume, &self.target)
        });
        let container_matches =
            recorded_matches_container(recorded, &primary_container, &self.target);
        let network_matches = network
            .as_ref()
            .is_none_or(|network| recorded_matches_network(recorded, network, &self.target));
        let private_engine_matches =
            private_engine
                .as_ref()
                .is_none_or(|(state_volume, socket_volume, container)| {
                    recorded_matches_private_engine(
                        recorded,
                        state_volume,
                        socket_volume,
                        container,
                        &primary_container.id,
                        &self.target,
                    )
                });
        if !volume_matches
            || !codex_session_matches
            || !container_matches
            || !network_matches
            || !network_members_match
            || !private_engine_matches
        {
            return Err(ObservationIssue::Mismatch);
        }
        let mut refreshed = recorded.clone();
        refreshed.compute_instance_id =
            Some(Id::new(primary_container.id.clone()).map_err(|_| ObservationIssue::Mismatch)?);
        refreshed.running = primary_container.state.running;
        if let (Some(resources), Some((_, _, container))) =
            (&mut refreshed.private_engine, &private_engine)
        {
            resources.running = container.state.running;
        }
        Ok(refreshed)
    }

    /// A successful query must prove both the recorded immutable primary and
    /// its name absent. Stopped, renamed and same-name replacement containers
    /// retain client registrations; inspection failure never proves deletion.
    pub fn primary_container_absent(
        &mut self,
        recorded: &DockerResourceSet,
    ) -> Result<bool, ProviderFailure> {
        if !recorded_resource_contract_matches(recorded, &self.target) {
            return Err(provider_contract());
        }
        let id = recorded
            .compute_instance_id
            .as_ref()
            .ok_or_else(provider_contract)?;
        if !valid_lower_hex(id.as_str(), 64) {
            return Err(provider_contract());
        }
        Ok(!self.container_exists(id.as_str())?
            && !self.container_exists(&recorded.container_name)?)
    }

    /// Observe only the frozen removal set, accepting freshly proven absence
    /// of an already removed component. Every remaining component must retain
    /// its exact ownership. The returned ledger keeps all original identities.
    pub fn observe_cleanup_resources(
        &mut self,
        recorded: &DockerResourceSet,
    ) -> Result<DockerResourceSet, ProviderFailure> {
        self.observe_cleanup_resources_checked(recorded)
            .map_err(observation_failure)
    }

    fn observe_cleanup_resources_checked(
        &mut self,
        recorded: &DockerResourceSet,
    ) -> Result<DockerResourceSet, ObservationIssue> {
        if !recorded_resource_contract_matches(recorded, &self.target) {
            return Err(ObservationIssue::Mismatch);
        }
        let mut volumes: Vec<_> = [
            recorded
                .volume_name
                .as_ref()
                .zip(recorded.volume_ownership.as_ref()),
            recorded
                .codex_session_volume_name
                .as_ref()
                .zip(recorded.codex_session_volume_ownership.as_ref()),
        ]
        .into_iter()
        .flatten()
        .collect();
        if let Some(engine) = &recorded.private_engine {
            volumes.extend([
                (&engine.state_volume_name, &engine.state_volume_ownership),
                (&engine.socket_volume_name, &engine.socket_volume_ownership),
            ]);
        }
        for (name, ownership) in volumes {
            if let Some(observed) = self.observe_volume(name)? {
                require_fresh_ownership(&self.target, name, &observed.labels, ownership)
                    .map_err(|_| ObservationIssue::Mismatch)?;
            }
        }
        let mut refreshed = recorded.clone();
        refreshed.running = false;
        let mut containers = vec![(&recorded.container_name, &recorded.container_ownership)];
        if let Some(engine) = &recorded.private_engine {
            containers.push((&engine.container_name, &engine.container_ownership));
        }
        for (name, ownership) in &containers {
            let observed = self.observe_container(name)?;
            if let Some(observed) = &observed {
                require_fresh_ownership(&self.target, name, &observed.config.labels, ownership)
                    .map_err(|_| ObservationIssue::Mismatch)?;
            }
            let running = observed.is_some_and(|container| container.state.running);
            if *name == &recorded.container_name {
                refreshed.running = running;
            } else if let Some(engine) = &mut refreshed.private_engine {
                engine.running = running;
            }
        }
        if let (Some(name), Some(ownership)) = (&recorded.network_name, &recorded.network_ownership)
            && let Some(network) = self.observe_network(name)?
        {
            require_fresh_ownership(&self.target, name, &network.labels, ownership)
                .map_err(|_| ObservationIssue::Mismatch)?;
            if network.containers.values().any(|member| {
                member.name != RADIO_HUB_CONTAINER
                    && !containers.iter().any(|(name, _)| **name == member.name)
            }) {
                return Err(ObservationIssue::Mismatch);
            }
            if network
                .containers
                .values()
                .any(|member| member.name == RADIO_HUB_CONTAINER)
            {
                let hub = self
                    .observe_container(RADIO_HUB_CONTAINER)?
                    .ok_or(ObservationIssue::Mismatch)?;
                let attachment = Self::radio_hub_attachment(
                    &network,
                    &recorded.owner_id,
                    &recorded.environment_id,
                    &recorded.workspace_id,
                    &hub,
                )
                .map_err(ObservationIssue::Failure)?;
                if !radio_hub_container_is_verified(&hub, false)
                    || !Self::radio_hub_attachment_matches(&network, &hub, &attachment)
                {
                    return Err(ObservationIssue::Mismatch);
                }
            }
        }
        Ok(refreshed)
    }

    pub(crate) fn fresh_resources_absent(
        &mut self,
        _project: &Id,
        environment: &Id,
    ) -> Result<bool, ProviderFailure> {
        let environment = format!("label={LABEL_ENVIRONMENT}={environment}");
        for resource in ["container", "volume", "network"] {
            let mut args = strings([resource, "ls", "--quiet", "--filter", &environment]);
            if resource == "container" {
                args.push("--all".to_owned());
            }
            if !self
                .successful_docker(args, false)?
                .stdout
                .iter()
                .all(u8::is_ascii_whitespace)
            {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// Includes input probes, which precede workspace creation and intentionally
    /// have no environment label. Scope every query to this admitted creation.
    pub(crate) fn cancelled_launch_resources_absent(
        &mut self,
        execution: &spacesuit_core::runtime_control::RuntimeLaunchExecution,
    ) -> Result<bool, ProviderFailure> {
        if !self.fresh_resources_absent(
            &execution.request.project_id,
            &execution.receipt.environment_id,
        )? {
            return Ok(false);
        }
        if self.container_exists(&environment_container_name(
            &execution.request.project_id,
            &execution.environment_instance_id,
        ))? {
            return Ok(false);
        }
        let operation = execution
            .effect_id("check-inputs")
            .map_err(|_| provider_contract())?;
        let identity = Digest::of_json(&json!([
            execution.request.runtime_id,
            execution.request.project_id,
            operation
        ]))
        .map_err(|_| provider_contract())?;
        let helper = format!("spacesuit-input-check-{}", &identity.as_str()[7..31]);
        Ok(!self.runtime_input_probe_exists(&helper)?)
    }

    pub(crate) fn cancelled_launch_resources_retained(
        &mut self,
        resources: &DockerResourceSet,
    ) -> bool {
        self.observe_recorded(resources).is_ok()
    }

    /// Remove an unfinished creation after its executor has been joined. A
    /// complete resource set is not available when creation failed between
    /// Docker effects. Discover only this admitted environment, then prove all
    /// observed ownership before removing anything. The caller journals the
    /// whole-environment removal intent before entering this provider effect.
    pub(crate) fn remove_incomplete_runtime_launch(
        &mut self,
        execution: &spacesuit_core::runtime_control::RuntimeLaunchExecution,
    ) -> Result<(), ProviderFailure> {
        if !execution.receipt.cancellation_requested || !execution.removal_requested {
            return Err(provider_contract());
        }
        let nonce = execution
            .prior_environment
            .as_ref()
            .map_or(&execution.receipt.operation_id, |prior| {
                &prior.ownership.creation_nonce
            });
        let environment_filter = format!(
            "label={LABEL_ENVIRONMENT}={}",
            execution.receipt.environment_id
        );
        let provider = provider_id(&self.target).map_err(|_| provider_contract())?;
        let mut inventory = Vec::new();
        for kind in ["container", "network", "volume"] {
            let mut args = strings([kind, "ls", "--quiet", "--filter", &environment_filter]);
            if kind == "container" {
                args.extend(strings(["--all", "--no-trunc"]));
            }
            let result = self.successful_docker(args, false)?;
            let names = std::str::from_utf8(&result.stdout).map_err(|_| provider_contract())?;
            for handle in names.split_whitespace() {
                let (name, labels) = match kind {
                    "container" => {
                        let Some(observed) = self
                            .observe_container(handle)
                            .map_err(observation_failure)?
                        else {
                            continue;
                        };
                        (
                            observed.name.trim_start_matches('/').to_owned(),
                            observed.config.labels,
                        )
                    }
                    "network" => {
                        let Some(observed) =
                            self.observe_network(handle).map_err(observation_failure)?
                        else {
                            continue;
                        };
                        (observed.name, observed.labels)
                    }
                    _ => {
                        let Some(observed) =
                            self.observe_volume(handle).map_err(observation_failure)?
                        else {
                            continue;
                        };
                        (observed.name, observed.labels)
                    }
                };
                if labels.get(LABEL_OWNER).map(String::as_str)
                    != Some(execution.request.project_id.as_str())
                    || labels.get(LABEL_ENVIRONMENT).map(String::as_str)
                        != Some(execution.receipt.environment_id.as_str())
                    || labels.get(LABEL_NONCE).map(String::as_str) != Some(nonce.as_str())
                    || labels.get(LABEL_TARGET).map(String::as_str)
                        != Some(self.target.fingerprint().as_str())
                    || Id::new(&name).is_err()
                {
                    return Err(provider_contract());
                }
                inventory.push((
                    kind,
                    name.clone(),
                    ownership_proof(&provider, &name, &labels),
                ));
            }
        }
        // The input probe predates workspace creation and has no environment
        // label. Its exact name and nonce are derived from this execution.
        let probe_operation = execution
            .effect_id("check-inputs")
            .map_err(|_| provider_contract())?;
        let probe_identity = Digest::of_json(&json!([
            execution.request.runtime_id,
            execution.request.project_id,
            probe_operation,
        ]))
        .map_err(|_| provider_contract())?;
        let probe_name = format!("spacesuit-input-check-{}", &probe_identity.as_str()[7..31]);
        if let Some(probe) = self
            .observe_container(&probe_name)
            .map_err(observation_failure)?
        {
            let labels = &probe.config.labels;
            if labels.get(LABEL_OWNER).map(String::as_str)
                != Some(execution.request.project_id.as_str())
                || labels.get(LABEL_NONCE).map(String::as_str) != Some(probe_operation.as_str())
                || labels.get(LABEL_TARGET).map(String::as_str)
                    != Some(self.target.fingerprint().as_str())
                || labels.get(LABEL_RESOURCE_KIND).map(String::as_str)
                    != Some("runtime-input-probe")
            {
                return Err(provider_contract());
            }
            inventory.insert(
                0,
                (
                    "container",
                    probe_name.clone(),
                    ownership_proof(&provider, &probe_name, labels),
                ),
            );
        }
        let primary = environment_container_name(
            &execution.request.project_id,
            &execution.environment_instance_id,
        );
        if self.container_exists(&primary)?
            && !inventory
                .iter()
                .any(|(kind, name, _)| *kind == "container" && name == &primary)
        {
            return Err(provider_contract());
        }
        let cleanup = (|| {
            for (kind, name, ownership) in inventory {
                // Recheck each resource against the frozen proof immediately before
                // mutation. Docker container removal never deletes host bind mounts.
                match kind {
                    "container" => {
                        if let Some(observed) =
                            self.observe_container(&name).map_err(observation_failure)?
                        {
                            require_fresh_ownership(
                                &self.target,
                                &name,
                                &observed.config.labels,
                                &ownership,
                            )?;
                            if observed.state.running {
                                self.successful_docker(
                                    strings(["container", "stop", "--time", "10", &observed.id]),
                                    true,
                                )?;
                            }
                        }
                        self.remove_owned_container(&name, &ownership)?;
                    }
                    "network" => {
                        if let Some(observed) =
                            self.observe_network(&name).map_err(observation_failure)?
                        {
                            require_fresh_ownership(
                                &self.target,
                                &name,
                                &observed.labels,
                                &ownership,
                            )?;
                            let workspace = observed
                                .labels
                                .get(LABEL_WORKSPACE)
                                .ok_or_else(provider_contract)
                                .and_then(|value| {
                                    Id::new(value).map_err(|_| provider_contract())
                                })?;
                            self.disconnect_radio_hub_attachment_from_network(
                                &name,
                                &execution.request.project_id,
                                &execution.receipt.environment_id,
                                &workspace,
                            )?;
                        }
                        self.remove_owned_network(&name, &ownership)?;
                    }
                    _ => self.remove_owned_volume(&name, &ownership)?,
                }
            }
            if !self.cancelled_launch_resources_absent(execution)? {
                return Err(uncertain());
            }
            Ok(())
        })();
        // A later failure may follow successful removal of earlier components.
        // It must retain the cleanup intent rather than report no effects.
        cleanup.map_err(cleanup_uncertain)
    }

    fn observe_volume(
        &mut self,
        name: &str,
    ) -> Result<Option<VolumeObservation>, ObservationIssue> {
        if !self
            .volume_exists(name)
            .map_err(ObservationIssue::Failure)?
        {
            return Ok(None);
        }
        let outcome = self
            .successful_docker(
                strings(["volume", "inspect", "--format", "{{json .}}", name]),
                false,
            )
            .map_err(ObservationIssue::Failure)?;
        let observed = serde_json::from_slice(&outcome.stdout)
            .map_err(|_| ObservationIssue::Failure(provider_contract()))?;
        Ok(Some(observed))
    }

    fn observe_network(
        &mut self,
        name: &str,
    ) -> Result<Option<NetworkObservation>, ObservationIssue> {
        if !self
            .network_exists(name)
            .map_err(ObservationIssue::Failure)?
        {
            return Ok(None);
        }
        let outcome = self
            .successful_docker(
                strings(["network", "inspect", "--format", "{{json .}}", name]),
                false,
            )
            .map_err(ObservationIssue::Failure)?;
        let observed = serde_json::from_slice(&outcome.stdout)
            .map_err(|_| ObservationIssue::Failure(provider_contract()))?;
        Ok(Some(observed))
    }

    fn observe_container(
        &mut self,
        name: &str,
    ) -> Result<Option<ContainerObservation>, ObservationIssue> {
        if !self
            .container_exists(name)
            .map_err(ObservationIssue::Failure)?
        {
            return Ok(None);
        }
        let outcome = self
            .successful_docker(
                strings(["container", "inspect", "--format", "{{json .}}", name]),
                false,
            )
            .map_err(ObservationIssue::Failure)?;
        let observed = serde_json::from_slice(&outcome.stdout)
            .map_err(|_| ObservationIssue::Failure(provider_contract()))?;
        Ok(Some(observed))
    }
}

struct CompiledNftablesProgram {
    source: String,
    expected_rule_count: usize,
    identity_marker: String,
    realized_private_control_ingress: Vec<RealizedPrivateControlIngress>,
}

fn network_installer_receipt_id(
    expected: &ExpectedWorkspace,
    request: &EnsureNetworkedWorkspaceRequest,
    program: &CompiledNftablesProgram,
) -> Result<Id, ProviderFailure> {
    let helper_name = resource_name(
        "network-installer",
        &expected.owner_id,
        &expected.environment_id,
        &expected.workspace_id,
    );
    let digest = Digest::of_json(&json!({
        "helper": helper_name,
        "image": request.workspace.image.as_str(),
        "program": Digest::of_bytes(program.source.as_bytes()),
        "policy": request.plans.policy.policy_id,
    }))
    .map_err(|_| provider_contract())?;
    Id::new(format!("network-installer-{}", &digest.as_str()[7..31]))
        .map_err(|_| provider_contract())
}

fn network_resource_policy_digest(policy: &NetworkPolicyPlan) -> Result<Digest, ProviderFailure> {
    // Backend/report provenance and the derived plan/policy/rule identities
    // change on every launch. They bind fresh admission, not resource intent.
    // Private Hub ingress remains live attachment state.
    let input = &policy.input;
    let rules: Vec<_> = policy
        .rules
        .iter()
        .map(|rule| {
            json!({
                "originIds": &rule.origin_ids,
                "action": rule.action,
                "routeId": &rule.route_id,
            })
        })
        .collect();
    Digest::of_json(&json!({
        "input": {
            "defaultEgress": input.default_egress,
            "routes": &input.routes,
            "dnsMode": input.dns_mode,
            "dnsServers": &input.dns_servers,
            "requestedPublications": &input.requested_publications,
            "governedOrigins": &input.governed_origins,
            "codexEgress": &input.codex_egress,
            "containmentEligibility": {
                "disposition": input.containment_eligibility.disposition,
                "disqualifyingGrants": &input.containment_eligibility.disqualifying_grants,
            },
        },
        "provider": policy.provider,
        "tlsHandling": policy.tls_handling,
        "rules": rules,
        "interfaceInventoryDigest": &policy.interface_inventory_digest,
        "topology": &policy.topology,
        "admissionGate": policy.admission_gate,
        "enforcementPlacement": policy.enforcement_placement,
        "unmatchedTrafficDisposition": policy.unmatched_traffic_disposition,
        "originIdentityBinding": policy.origin_identity_binding,
        "dataPlaneFailureMode": policy.data_plane_failure_mode,
    }))
    .map_err(|_| provider_contract())
}

fn compiled_private_control_ingress(
    routes: &[PrivateControlIngress],
) -> Result<Option<PrivateControlIngress>, ProviderFailure> {
    match routes {
        [] => Ok(None),
        [route]
            if PrivateControlIngress::radio_hub_ssh().is_ok_and(|expected| route == &expected) =>
        {
            Ok(Some(route.clone()))
        }
        _ => Err(provider_contract()),
    }
}

fn compile_nftables_program(
    request: &EnsureNetworkedWorkspaceRequest,
    host_gateway: std::net::Ipv4Addr,
    bridge_gateway: std::net::Ipv4Addr,
    radio_hub_attachment: Option<&RadioHubAttachment>,
) -> Result<CompiledNftablesProgram, ProviderFailure> {
    let expected_private_control = request.plans.policy.private_control_ingress.as_slice();
    let realized_private_control_ingress = match (expected_private_control, radio_hub_attachment) {
        ([], None) => Vec::new(),
        ([route], Some(attachment))
            if route
                == &spacesuit_core::network_control::PrivateControlIngress::radio_hub_ssh()
                    .map_err(|_| provider_contract())? =>
        {
            let handle_digest = Digest::of_json(&json!({
                "container": &attachment.container_id,
                "address": attachment.ipv4,
                "alias": &attachment.alias,
                "route": &route.route_id,
            }))
            .map_err(|_| provider_contract())?;
            vec![RealizedPrivateControlIngress {
                route_id: route.route_id.clone(),
                peer: PrivateControlPeer::InstallationRadioHub,
                protocol: PublicationProtocol::Tcp,
                environment_port: route.environment_port,
                identity_binding: PrivateControlIdentityBinding::ProviderVerifiedNetworkAttachment,
                source_address: IpAddress::Ipv4 {
                    address: attachment.ipv4,
                },
                provider_handle: NetworkId::new(format!(
                    "docker-private-control-{}",
                    &handle_digest.as_str()[7..31]
                ))
                .map_err(|_| provider_contract())?,
            }]
        }
        _ => return Err(provider_contract()),
    };
    let mut program = String::new();
    writeln!(program, "add table inet spacesuit").expect("writing a string cannot fail");
    for declaration in [
        "add chain inet spacesuit output_nat { type nat hook output priority -150; policy accept; }",
        "add chain inet spacesuit input_filter { type filter hook input priority filter; policy drop; }",
        "add chain inet spacesuit output_filter { type filter hook output priority filter; policy drop; }",
        "add chain inet spacesuit forward_filter { type filter hook forward priority filter; policy drop; }",
    ] {
        writeln!(program, "{declaration}").expect("writing a string cannot fail");
    }
    for protocol in ["tcp", "udp"] {
        writeln!(
            program,
            "add rule inet spacesuit output_nat meta nfproto ipv4 {protocol} dport 53 dnat ip to {host_gateway}:{}",
            request.services.resolver_host_loopback_port,
        )
        .expect("writing a string cannot fail");
    }
    for binding in &request.services.routes {
        let protocol = match binding.protocol {
            GatewayTransport::Tcp => "tcp",
            GatewayTransport::Udp => "udp",
        };
        writeln!(
            program,
            "add rule inet spacesuit output_nat ip daddr {} {protocol} dport {} dnat ip to {host_gateway}:{}",
            binding.synthetic_ipv4,
            binding.destination_port,
            binding.host_loopback_port,
        )
        .expect("writing a string cannot fail");
    }
    for declaration in [
        "add rule inet spacesuit input_filter meta iiftype loopback accept",
        "add rule inet spacesuit input_filter ct state established,related accept",
        "add rule inet spacesuit output_filter meta oiftype loopback accept",
        "add rule inet spacesuit output_filter ct state established,related accept",
    ] {
        writeln!(program, "{declaration}").expect("writing a string cannot fail");
    }
    writeln!(
        program,
        "add rule inet spacesuit output_filter ip daddr {host_gateway} tcp dport {} accept",
        request.services.resolver_host_loopback_port,
    )
    .expect("writing a string cannot fail");
    writeln!(
        program,
        "add rule inet spacesuit output_filter ip daddr {host_gateway} udp dport {} accept",
        request.services.resolver_host_loopback_port,
    )
    .expect("writing a string cannot fail");
    for binding in &request.services.routes {
        let protocol = match binding.protocol {
            GatewayTransport::Tcp => "tcp",
            GatewayTransport::Udp => "udp",
        };
        writeln!(
            program,
            "add rule inet spacesuit output_filter ip daddr {host_gateway} {protocol} dport {} accept",
            binding.host_loopback_port,
        )
        .expect("writing a string cannot fail");
    }
    for route in &request.plans.policy.input.routes {
        match route {
            NetworkRoute::Transport(route) => {
                let address = direct_nft_destination(&route.destination)?;
                if address.is_none() {
                    continue;
                }
                let address = address.expect("direct destination was checked");
                for protocol in &route.protocols {
                    let protocol = match protocol {
                        spacesuit_core::network_control::TransportProtocol::Tcp => "tcp",
                        spacesuit_core::network_control::TransportProtocol::Udp => "udp",
                    };
                    for port in &route.ports {
                        writeln!(
                            program,
                            "add rule inet spacesuit output_filter {address} {protocol} dport {port} accept"
                        )
                        .expect("writing a string cannot fail");
                    }
                }
            }
            NetworkRoute::Icmp(route) => {
                let Some(address) = direct_nft_destination(&route.destination)? else {
                    return Err(provider_contract());
                };
                let protocol = if address.starts_with("ip6 ") {
                    "meta l4proto ipv6-icmp"
                } else {
                    "meta l4proto icmp"
                };
                writeln!(
                    program,
                    "add rule inet spacesuit output_filter {address} {protocol} accept"
                )
                .expect("writing a string cannot fail");
            }
        }
    }
    append_input_filter_rules(
        &mut program,
        host_gateway,
        bridge_gateway,
        &realized_private_control_ingress,
        &request.plans.publications.requests,
    )?;
    let expected_rule_count = program
        .lines()
        .filter(|line| line.starts_with("add rule inet spacesuit "))
        .count();
    let identity_marker = format!(
        "spacesuit-program:{}",
        Digest::of_bytes(program.as_bytes()).as_str()
    );
    let source = program
        .lines()
        .map(|line| {
            if line.starts_with("add rule inet spacesuit ") {
                format!("{line} comment \"{identity_marker}\"")
            } else {
                line.to_owned()
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
        + "\n";
    Ok(CompiledNftablesProgram {
        source,
        expected_rule_count,
        identity_marker,
        realized_private_control_ingress,
    })
}

fn append_input_filter_rules(
    program: &mut String,
    host_gateway: std::net::Ipv4Addr,
    bridge_gateway: std::net::Ipv4Addr,
    private_control: &[RealizedPrivateControlIngress],
    publications: &[spacesuit_core::network_control::RequestedPublication],
) -> Result<(), ProviderFailure> {
    for realized in private_control {
        let IpAddress::Ipv4 { address } = realized.source_address else {
            return Err(provider_contract());
        };
        let protocol = match realized.protocol {
            PublicationProtocol::Tcp => "tcp",
            PublicationProtocol::Udp => "udp",
        };
        writeln!(
            program,
            "add rule inet spacesuit input_filter ip saddr {address} {protocol} dport {} accept",
            realized.environment_port,
        )
        .expect("writing a string cannot fail");
    }
    // Published host traffic can be translated through the owned bridge rather
    // than the separate address used to reach host policy services.
    let host_sources = BTreeSet::from([host_gateway, bridge_gateway]);
    for publication in publications {
        let protocol = match publication.protocol {
            PublicationProtocol::Tcp => "tcp",
            PublicationProtocol::Udp => "udp",
        };
        for source in &host_sources {
            writeln!(
                program,
                "add rule inet spacesuit input_filter ip saddr {source} {protocol} dport {} accept",
                publication.environment_port,
            )
            .expect("writing a string cannot fail");
        }
    }
    Ok(())
}

fn direct_nft_destination(destination: &Destination) -> Result<Option<String>, ProviderFailure> {
    Ok(match destination {
        Destination::DnsName { .. } => None,
        Destination::HostService { .. } => return Err(provider_contract()),
        Destination::Ip { address } => Some(match address {
            IpAddress::Ipv4 { address } => format!("ip daddr {address}"),
            IpAddress::Ipv6 { address } => format!("ip6 daddr {address}"),
        }),
        Destination::Cidr { network } => Some(match network {
            spacesuit_core::network_control::CidrNetwork::Ipv4 {
                address,
                prefix_length,
            } => format!("ip daddr {address}/{prefix_length}"),
            spacesuit_core::network_control::CidrNetwork::Ipv6 {
                address,
                prefix_length,
            } => format!("ip6 daddr {address}/{prefix_length}"),
        }),
    })
}

fn validate_observed_ruleset(
    value: &serde_json::Value,
    expected_rule_count: usize,
    expected_identity_marker: &str,
) -> Result<(), ProviderFailure> {
    let entries = value
        .get("nftables")
        .and_then(serde_json::Value::as_array)
        .ok_or_else(provider_contract)?;
    let table = entries.iter().any(|entry| {
        entry
            .pointer("/table/family")
            .and_then(serde_json::Value::as_str)
            == Some("inet")
            && entry
                .pointer("/table/name")
                .and_then(serde_json::Value::as_str)
                == Some("spacesuit")
    });
    let expected = BTreeMap::from([
        ("input_filter", "drop"),
        ("output_filter", "drop"),
        ("forward_filter", "drop"),
        ("output_nat", "accept"),
    ]);
    let observed: BTreeMap<_, _> = entries
        .iter()
        .filter_map(|entry| {
            let chain = entry.get("chain")?;
            if chain.get("family")?.as_str()? != "inet"
                || chain.get("table")?.as_str()? != "spacesuit"
            {
                return None;
            }
            Some((chain.get("name")?.as_str()?, chain.get("policy")?.as_str()?))
        })
        .collect();
    let rules = entries
        .iter()
        .filter_map(|entry| entry.get("rule"))
        .filter(|rule| {
            rule.get("family").and_then(serde_json::Value::as_str) == Some("inet")
                && rule.get("table").and_then(serde_json::Value::as_str) == Some("spacesuit")
        })
        .collect::<Vec<_>>();
    let rules_are_bounded = rules.len() == expected_rule_count
        && rules.iter().all(|rule| {
            rule.get("chain")
                .and_then(serde_json::Value::as_str)
                .is_some_and(|chain| expected.contains_key(chain))
                && rule
                    .get("expr")
                    .and_then(serde_json::Value::as_array)
                    .is_some_and(|expressions| !expressions.is_empty())
                && rule.get("comment").and_then(serde_json::Value::as_str)
                    == Some(expected_identity_marker)
        });
    if table && expected == observed && rules_are_bounded {
        Ok(())
    } else {
        Err(provider_contract())
    }
}

fn observed_interface_inventory_digest(
    interfaces: &serde_json::Value,
    ipv4_routes: &serde_json::Value,
    ipv6_routes: &serde_json::Value,
    endpoint: &ContainerNetworkEndpoint,
) -> Result<Digest, ProviderFailure> {
    use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
    let primary_ipv4 = endpoint
        .ip_address
        .parse::<Ipv4Addr>()
        .map_err(|_| provider_contract())?;
    let primary_ipv6 = (!endpoint.global_ipv6_address.is_empty())
        .then(|| {
            endpoint
                .global_ipv6_address
                .parse::<Ipv6Addr>()
                .map_err(|_| provider_contract())
        })
        .transpose()?;
    let mac_parts: Vec<_> = endpoint.mac_address.split(':').collect();
    if endpoint.network_id.is_empty()
        || endpoint.endpoint_id.is_empty()
        || mac_parts.len() != 6
        || mac_parts
            .iter()
            .any(|part| part.len() != 2 || !part.bytes().all(|b| b.is_ascii_hexdigit()))
    {
        return Err(provider_contract());
    }
    let interfaces = interfaces.as_array().ok_or_else(provider_contract)?;
    let mut names = BTreeSet::new();
    let mut indexes = BTreeSet::new();
    let mut governed = BTreeSet::new();
    let (mut loopbacks, mut primaries) = (0, 0);
    for interface in interfaces {
        let name = interface
            .get("ifname")
            .and_then(serde_json::Value::as_str)
            .filter(|name| !name.is_empty())
            .ok_or_else(provider_contract)?;
        let index = interface
            .get("ifindex")
            .and_then(serde_json::Value::as_u64)
            .filter(|index| *index > 0)
            .ok_or_else(provider_contract)?;
        if !names.insert(name) || !indexes.insert(index) {
            return Err(provider_contract());
        }
        let flags = interface
            .get("flags")
            .and_then(serde_json::Value::as_array)
            .ok_or_else(provider_contract)?
            .iter()
            .map(|flag| flag.as_str().ok_or_else(provider_contract))
            .collect::<Result<BTreeSet<_>, _>>()?;
        let link_type = interface
            .get("link_type")
            .and_then(serde_json::Value::as_str)
            .filter(|kind| !kind.is_empty())
            .ok_or_else(provider_contract)?;
        let addresses = interface
            .get("addr_info")
            .and_then(serde_json::Value::as_array)
            .ok_or_else(provider_contract)?;
        let parsed = addresses
            .iter()
            .map(|address| {
                let ip = address
                    .get("local")
                    .and_then(serde_json::Value::as_str)
                    .and_then(|address| address.parse::<IpAddr>().ok())
                    .ok_or_else(provider_contract)?;
                let bits = match (
                    address.get("family").and_then(serde_json::Value::as_str),
                    ip,
                ) {
                    (Some("inet"), IpAddr::V4(_)) => 32,
                    (Some("inet6"), IpAddr::V6(_)) => 128,
                    _ => return Err(provider_contract()),
                };
                if address
                    .get("prefixlen")
                    .and_then(serde_json::Value::as_u64)
                    .is_none_or(|prefix| prefix > bits)
                {
                    return Err(provider_contract());
                }
                Ok(ip)
            })
            .collect::<Result<BTreeSet<_>, ProviderFailure>>()?;
        if parsed.len() != addresses.len()
            || flags.contains("LOOPBACK") != (link_type == "loopback")
        {
            return Err(provider_contract());
        }
        if link_type == "loopback" {
            if !flags.contains("UP")
                || parsed.is_empty()
                || parsed.iter().any(|ip| !ip.is_loopback())
            {
                return Err(provider_contract());
            }
            loopbacks += 1;
            governed.insert(name);
        } else if link_type == "ether"
            && interface
                .get("address")
                .and_then(serde_json::Value::as_str)
                .is_some_and(|mac| mac.eq_ignore_ascii_case(&endpoint.mac_address))
        {
            if !flags.contains("UP")
                || !parsed.contains(&IpAddr::V4(primary_ipv4))
                || primary_ipv6.is_some_and(|ip| !parsed.contains(&IpAddr::V6(ip)))
                || parsed.iter().any(|ip| match ip {
                    IpAddr::V4(ip) => *ip != primary_ipv4,
                    IpAddr::V6(ip) => Some(*ip) != primary_ipv6 && !ip.is_unicast_link_local(),
                })
            {
                return Err(provider_contract());
            }
            primaries += 1;
            governed.insert(name);
        } else if flags.contains("UP") || !parsed.is_empty() {
            return Err(provider_contract());
        }
    }
    let ipv4_routes = ipv4_routes.as_array().ok_or_else(provider_contract)?;
    let ipv6_routes = ipv6_routes.as_array().ok_or_else(provider_contract)?;
    if loopbacks != 1
        || primaries != 1
        || ipv4_routes.is_empty()
        || ipv4_routes
            .iter()
            .chain(ipv6_routes)
            .any(|route| !route_uses_governed_links(route, &governed))
    {
        return Err(provider_contract());
    }
    let mut inventory = json!({
        "network": endpoint.network_id, "endpoint": endpoint.endpoint_id,
        "interfaces": interfaces, "ipv4Routes": ipv4_routes, "ipv6Routes": ipv6_routes,
    });
    normalize_network_inventory(&mut inventory);
    Digest::of_json(&inventory).map_err(|_| provider_contract())
}

fn route_uses_governed_links(route: &serde_json::Value, governed: &BTreeSet<&str>) -> bool {
    if !route.is_object() {
        return false;
    }
    let device = route
        .get("dev")
        .map(|dev| dev.as_str().is_some_and(|name| governed.contains(name)));
    let nexthops = route.get("nexthops").map(|hops| {
        hops.as_array().is_some_and(|hops| {
            !hops.is_empty()
                && hops
                    .iter()
                    .all(|hop| route_uses_governed_links(hop, governed))
        })
    });
    device != Some(false)
        && nexthops != Some(false)
        && (device == Some(true)
            || nexthops == Some(true)
            || matches!(
                route.get("type").and_then(serde_json::Value::as_str),
                Some("unreachable" | "blackhole" | "prohibit" | "throw")
            ))
}

fn normalize_network_inventory(value: &mut serde_json::Value) {
    match value {
        serde_json::Value::Object(object) => {
            for countdown in ["valid_life_time", "preferred_life_time", "expires"] {
                object.remove(countdown);
            }
            for value in object.values_mut() {
                normalize_network_inventory(value);
            }
        }
        serde_json::Value::Array(values) => {
            for value in values.iter_mut() {
                normalize_network_inventory(value);
            }
            values.sort_by_cached_key(serde_json::Value::to_string);
        }
        _ => {}
    }
}

#[must_use]
pub fn local_interface_inventory_digest() -> Digest {
    // Allowed functional roles, independently of the runtime's observed links.
    Digest::of_json(&json!({
        "provider": "docker",
        "topology": "one-owned-bridge",
        "interfaces": ["loopback", "primary-owned-network"],
    }))
    .expect("fixed local interface inventory is canonical JSON")
}

fn realized_publications(
    request: &EnsureNetworkedWorkspaceRequest,
    observed: &ContainerObservation,
    resources: &DockerResourceSet,
    observed_at: spacesuit_core::network_control::Timestamp,
) -> Result<Vec<RealizedPublication>, ProviderFailure> {
    let requested = &request.plans.publications.requests;
    if observed.network_settings.ports.len() != requested.len() {
        return Err(provider_contract());
    }
    let ownership_id =
        NetworkId::new(resources.owner_id.as_str()).map_err(|_| provider_contract())?;
    let mut realized = Vec::with_capacity(requested.len());
    for publication in requested {
        let protocol = match publication.protocol {
            PublicationProtocol::Tcp => "tcp",
            PublicationProtocol::Udp => "udp",
        };
        let key = format!("{}/{protocol}", publication.environment_port);
        let Some(Some(bindings)) = observed.network_settings.ports.get(&key) else {
            return Err(provider_contract());
        };
        if bindings.len() != 1
            || !binding_address_matches(&bindings[0].host_ip, &publication.requested_host_address)
        {
            return Err(provider_contract());
        }
        let host_port = bindings[0]
            .host_port
            .parse::<u16>()
            .ok()
            .filter(|port| *port != 0)
            .ok_or_else(provider_contract)?;
        if publication
            .requested_host_port
            .is_some_and(|expected| expected != host_port)
        {
            return Err(provider_contract());
        }
        let handle_digest = Digest::of_json(&json!({
            "container": resources.container_name,
            "publication": publication.publication_id,
            "hostAddress": publication.requested_host_address,
            "hostPort": host_port,
        }))
        .map_err(|_| provider_contract())?;
        realized.push(RealizedPublication {
            publication_id: publication.publication_id.clone(),
            publication_class: publication.publication_class,
            service_id: publication.service_id.clone(),
            protocol: publication.protocol,
            environment_port: publication.environment_port,
            host_address: publication.requested_host_address.clone(),
            host_port,
            bind_scope: publication.bind_scope,
            provider_handle: NetworkId::new(format!(
                "docker-publication-{}",
                &handle_digest.as_str()[7..31]
            ))
            .map_err(|_| provider_contract())?,
            ownership_id: ownership_id.clone(),
            observed_at: observed_at.clone(),
        });
    }
    realized.sort();
    Ok(realized)
}

#[allow(clippy::too_many_arguments)]
fn network_receipt(
    request: &EnsureNetworkedWorkspaceRequest,
    resources: &DockerResourceSet,
    installer_receipt_id: Id,
    observed_kernel_digest: Digest,
    network_namespace_identity_digest: Digest,
    observed_interface_inventory_digest: Digest,
    realized_publications: Vec<RealizedPublication>,
    realized_private_control_ingress: Vec<RealizedPrivateControlIngress>,
) -> Result<NetworkReceipt, ProviderFailure> {
    let policy = &request.plans.policy;
    let topology_digest = policy.topology_digest().map_err(|_| provider_contract())?;
    let binding_digest = Digest::of_json(&json!({
        "policy": policy.policy_id,
        "namespace": network_namespace_identity_digest,
        "nonce": request.admission.admission_nonce_digest,
        "kernel": observed_kernel_digest,
        "gateway": request.services.gateway_identity_digest,
        "resolver": request.services.resolver_identity_digest,
        "installer": installer_receipt_id,
        "interfaceInventory": observed_interface_inventory_digest,
    }))
    .map_err(|_| provider_contract())?;
    let binding = NetworkNamespaceAdmissionBinding {
        binding_id: id_from_digest("network-binding", &binding_digest)?,
        network_namespace_identity_digest,
        admission_nonce_digest: request.admission.admission_nonce_digest.clone(),
        supervisor_identity_digest: request.admission.supervisor_identity_digest.clone(),
        topology_digest: topology_digest.clone(),
        kernel_program_digest: observed_kernel_digest,
        gateway_identity_digest: request.services.gateway_identity_digest.clone(),
        resolver_identity_digest: request.services.resolver_identity_digest.clone(),
        installer_receipt_id,
        installer_disposition: InstallerDisposition::HelperExitedAndRemoved,
        workload_authority: WorkloadNetworkAuthority {
            net_admin: false,
            net_raw: false,
            bpf: false,
            sys_admin: false,
            host_namespace: false,
            uncontrolled_devices: false,
            raw_host_engine_endpoint: false,
        },
        gate_state: AdmissionGateState::Closed,
        bound_at: request.admission.observed_at.as_str().to_owned(),
    };
    let receipt_digest = Digest::of_json(&json!({
        "binding": &binding,
        "container": resources.container_ownership.receipt_digest,
        "network": resources.network_ownership,
        "publications": &realized_publications,
        "privateControlIngress": &realized_private_control_ingress,
    }))
    .map_err(|_| provider_contract())?;
    Ok(NetworkReceipt {
        receipt_id: id_from_digest("network-receipt", &receipt_digest)?,
        policy_id: policy.policy_id.clone(),
        provider: NetworkProvider::Docker,
        observed_rule_digest: policy
            .enforcement_program_digest()
            .map_err(|_| provider_contract())?,
        observed_interface_inventory_digest,
        realized_publications,
        realized_private_control_ingress,
        observed_topology: policy.topology.clone(),
        topology_digest,
        admission_binding: binding,
        observed_gateway_placement: PolicyServicePlanPlacement::NativeHostProcess,
        observed_resolver_placement: PolicyServicePlanPlacement::NativeHostProcess,
        observed_hostname_routing: HostnameRouting::HostPolicyGatewayOnly,
        observed_direct_upstream_routing: DirectUpstreamRouting::ExplicitIpOrCidrOnly,
        app_server_port_publication_observed: false,
        tls_handling: TlsHandling::EndToEndPassThrough,
        tls_evidence_id: request.admission.tls_evidence_id.clone(),
        observed_enforcement_placement:
            EnforcementPlacement::PrimaryNetworkNamespaceKernelWorkloadInaccessible,
        observed_data_plane_failure_mode: DataPlaneFailureMode::DenyOrNoConnectivity,
        anti_spoof_verified: true,
        observed_at: request.admission.observed_at.clone(),
        ownership_id: resources.owner_id.clone(),
    })
}

fn id_from_digest(prefix: &str, digest: &Digest) -> Result<Id, ProviderFailure> {
    Id::new(format!("{prefix}-{}", &digest.as_str()[7..31])).map_err(|_| provider_contract())
}

impl Provider for DockerFoundationProvider {
    type Request = DockerFoundationRequest;
    type Response = DockerFoundationResponse;

    fn invoke(
        &mut self,
        request: ProviderRequest<Self::Request>,
    ) -> Result<ProviderResponse<Self::Response>, ProviderFailure> {
        let metadata = RequestMetadata {
            operation_id: request.operation_id.clone(),
            idempotency_key: request.idempotency_key.clone(),
            intent_digest: request.intent_digest,
        };
        let handled = match request.payload {
            DockerFoundationRequest::Discover => self.discover(),
            DockerFoundationRequest::EnsureWorkspace(payload) => {
                self.ensure_workspace(&metadata, payload)
            }
            DockerFoundationRequest::EnsureNetworkedWorkspace(payload) => {
                self.ensure_networked_workspace(&metadata, *payload)
            }
            DockerFoundationRequest::Inspect(resources) => self.inspect_resources(resources),
            DockerFoundationRequest::Start(resources) => self.set_running(resources, true),
            DockerFoundationRequest::Stop(resources) => self.set_running(resources, false),
            DockerFoundationRequest::Remove(payload) => self.remove_workspace(payload),
            DockerFoundationRequest::Exec(payload) => self.captured_exec(payload),
            DockerFoundationRequest::InspectCodex(resources) => self.inspect_codex(resources),
            DockerFoundationRequest::UpdateCodex(payload) => self.update_codex(*payload),
            DockerFoundationRequest::StartAppServer(payload) => self.start_app_server(payload),
            DockerFoundationRequest::InspectAppServer(payload) => self.inspect_app_server(payload),
            DockerFoundationRequest::StopAppServer(payload) => self.stop_app_server(payload),
        }?;
        Ok(ProviderResponse {
            operation_id: metadata.operation_id,
            idempotency_key: metadata.idempotency_key,
            status: handled.status,
            receipt_digest: handled.receipt_digest,
            payload: handled.payload,
        })
    }
}

struct RequestMetadata {
    operation_id: Id,
    idempotency_key: Id,
    intent_digest: Digest,
}

struct Handled {
    status: ProviderStatus,
    receipt_digest: Option<Digest>,
    payload: DockerFoundationResponse,
}

impl Handled {
    fn success(payload: DockerFoundationResponse) -> Result<Self, ProviderFailure> {
        let value = match &payload {
            DockerFoundationResponse::Discovery(value) => serde_json::to_value(value),
            DockerFoundationResponse::Workspace(value) => serde_json::to_value(value),
            DockerFoundationResponse::NetworkedWorkspace(value) => serde_json::to_value(value),
            DockerFoundationResponse::Exec(value) => serde_json::to_value(value),
            DockerFoundationResponse::CodexRuntime(value) => serde_json::to_value(value),
            DockerFoundationResponse::AppServer(value) => serde_json::to_value(value),
            DockerFoundationResponse::Cleanup(value) => serde_json::to_value(value),
            DockerFoundationResponse::Rejected(_) => unreachable!("rejections are not receipts"),
        }
        .map_err(|_| provider_contract())?;
        let receipt_digest = Digest::of_json(&value).map_err(|_| provider_contract())?;
        Ok(Self {
            status: ProviderStatus::Succeeded,
            receipt_digest: Some(receipt_digest),
            payload,
        })
    }

    fn rejected(code: FoundationRejectionCode, message: impl Into<String>) -> Self {
        Self {
            status: ProviderStatus::Failed,
            receipt_digest: None,
            payload: DockerFoundationResponse::Rejected(FoundationRejection {
                code,
                message: message.into(),
            }),
        }
    }

    fn unsupported(code: FoundationRejectionCode, message: impl Into<String>) -> Self {
        Self {
            status: ProviderStatus::Unsupported,
            receipt_digest: None,
            payload: DockerFoundationResponse::Rejected(FoundationRejection {
                code,
                message: message.into(),
            }),
        }
    }
}

enum WorkspacePreparation {
    Ready {
        plan: WorkspacePlan,
        remote: Option<RemoteAcquisition>,
    },
    Retained {
        workspace_id: Id,
        plan_digest: Digest,
        resolution: Option<RemoteRefResolution>,
    },
    Rejected(Handled),
}

impl WorkspacePreparation {
    fn binding(&self) -> Result<(Id, Digest, Option<RemoteRefResolution>), ProviderFailure> {
        match self {
            Self::Ready { plan, remote } => {
                let valid = serde_json::to_value(plan).ok().and_then(|value| WorkspaceContract::from_json(value).ok())
                    .is_some_and(|contract| matches!(contract, WorkspaceContract::Plan(validated) if &validated == plan));
                if !valid || plan.runtime_path() != WORKSPACE_PATH {
                    return Err(provider_contract());
                }
                Ok((
                    Id::new(plan.workspace_id()).map_err(|_| provider_contract())?,
                    digest_json(plan)?,
                    remote.as_ref().map(|remote| remote.resolution.clone()),
                ))
            }
            Self::Retained {
                workspace_id,
                plan_digest,
                resolution,
            } => Ok((
                workspace_id.clone(),
                plan_digest.clone(),
                resolution.clone(),
            )),
            Self::Rejected(_) => Err(provider_contract()),
        }
    }
}

enum RemoteResolutionAttempt {
    Ready(RemoteRefResolution),
    Rejected(Box<Handled>),
}

#[derive(Clone)]
struct RemoteAcquisition {
    repository: RepositoryIdentity,
    resolution: RemoteRefResolution,
    shallow: bool,
    depth: u32,
    submodules: bool,
    lfs: bool,
}

#[derive(Clone)]
struct ExpectedWorkspace {
    owner_id: Id,
    environment_id: Id,
    environment_instance_id: EnvironmentInstanceId,
    workspace_id: Id,
    creation_nonce: Id,
    image: crate::ContainerImage,
    runtime_user: Id,
    storage: StorageConfiguration,
    engine_authority: crate::DockerEngineAuthorityRequest,
    network_access: DockerNetworkAccess,
    private_control_ingress: Option<PrivateControlIngress>,
    runtime_security: DockerRuntimeSecurityIntent,
    runtime_resources: Option<ResourceLimits>,
    gpus: Vec<DockerGpuIntent>,
    dev_container_attach: Option<DevContainerAttachIdentity>,
    projection_mounts: Vec<ProjectionMount>,
    projection_environment: Vec<ProjectionEnvironment>,
    target_fingerprint: Digest,
    provider_id: Id,
    volume_name: String,
    codex_session_volume_name: String,
    container_name: String,
    helper_name: String,
    codex_session_helper_name: String,
    desktop_ssh_publication: RequestedPublication,
    network: Option<ExpectedNetwork>,
    private_engine: Option<ExpectedPrivateEngine>,
    volume_labels: BTreeMap<String, String>,
    codex_session_volume_labels: BTreeMap<String, String>,
    container_labels: BTreeMap<String, String>,
    helper_labels: BTreeMap<String, String>,
    codex_session_helper_labels: BTreeMap<String, String>,
}

#[derive(Clone)]
struct ExpectedNetwork {
    name: String,
    restricted: Option<ExpectedRestrictedNetwork>,
    labels: BTreeMap<String, String>,
}

#[derive(Clone)]
struct ExpectedRestrictedNetwork {
    policy_digest: Digest,
    supervisor_identity_digest: Digest,
    publications: Vec<spacesuit_core::network_control::RequestedPublication>,
}

struct RadioHubAttachment {
    container_id: String,
    ipv4: std::net::Ipv4Addr,
    alias: String,
}

#[derive(Clone)]
struct ExpectedPrivateEngine {
    plan: DockerPrivateEnginePlan,
    durability: crate::DockerEngineDurability,
    container_name: String,
    state_volume_name: String,
    socket_volume_name: String,
    container_labels: BTreeMap<String, String>,
    state_volume_labels: BTreeMap<String, String>,
    socket_volume_labels: BTreeMap<String, String>,
}

impl ExpectedWorkspace {
    fn workspace_volume(&self) -> Option<&str> {
        (self.storage.workspace == StorageMode::Volume).then_some(self.volume_name.as_str())
    }

    fn codex_home_volume(&self) -> Option<&str> {
        (self.storage.codex_home == StorageMode::Volume)
            .then_some(self.codex_session_volume_name.as_str())
    }
    fn strong_network_control(&self) -> bool {
        self.network
            .as_ref()
            .and_then(|network| network.restricted.as_ref())
            .is_some()
    }

    fn new(
        target: &DockerTarget,
        metadata: &RequestMetadata,
        request: &EnsureWorkspaceRequest,
        workspace_id: Id,
        plan_digest: Digest,
    ) -> Result<Self, ProviderFailure> {
        Self::new_internal(
            target,
            metadata,
            request,
            workspace_id,
            plan_digest,
            None,
            None,
        )
    }

    fn new_remote(
        target: &DockerTarget,
        metadata: &RequestMetadata,
        request: &EnsureWorkspaceRequest,
        workspace_id: Id,
        plan_digest: Digest,
        resolution: RemoteRefResolution,
    ) -> Result<Self, ProviderFailure> {
        Self::new_internal(
            target,
            metadata,
            request,
            workspace_id,
            plan_digest,
            Some(resolution),
            None,
        )
    }

    fn new_networked(
        target: &DockerTarget,
        metadata: &RequestMetadata,
        request: &EnsureNetworkedWorkspaceRequest,
        workspace_id: Id,
        plan_digest: Digest,
        remote_resolution: Option<RemoteRefResolution>,
    ) -> Result<Self, ProviderFailure> {
        let policy_digest = network_resource_policy_digest(&request.plans.policy)?;
        let mut workspace = request.workspace.clone();
        workspace.private_control_ingress =
            compiled_private_control_ingress(&request.plans.policy.private_control_ingress)?;
        Self::new_internal(
            target,
            metadata,
            &workspace,
            workspace_id,
            plan_digest,
            remote_resolution,
            Some((
                policy_digest,
                request.plans.publications.requests.clone(),
                request.admission.supervisor_identity_digest.clone(),
            )),
        )
    }

    fn new_internal(
        target: &DockerTarget,
        metadata: &RequestMetadata,
        request: &EnsureWorkspaceRequest,
        workspace_id: Id,
        plan_digest: Digest,
        remote_resolution: Option<RemoteRefResolution>,
        network: Option<(
            Digest,
            Vec<spacesuit_core::network_control::RequestedPublication>,
            Digest,
        )>,
    ) -> Result<Self, ProviderFailure> {
        let desktop_ssh_publication =
            RequestedPublication::codex_desktop_ssh().map_err(|_| provider_contract())?;
        let private_control_is_supported =
            request
                .private_control_ingress
                .as_ref()
                .is_none_or(|route| {
                    PrivateControlIngress::radio_hub_ssh().is_ok_and(|expected| route == &expected)
                });
        if network.as_ref().is_some_and(|(_, publications, _)| {
            publications
                .iter()
                .filter(|publication| {
                    publication.publication_class
                        == spacesuit_core::network_control::PublicationClass::CodexDesktopSsh
                })
                .count()
                != 1
                || !publications.contains(&desktop_ssh_publication)
        }) || !private_control_is_supported
        {
            return Err(provider_contract());
        }
        if (network.is_some() && request.network_access != DockerNetworkAccess::Isolated)
            || (network.is_none() && request.network_access != DockerNetworkAccess::Unrestricted)
        {
            return Err(provider_contract());
        }
        let volume_name = resource_name(
            if request.storage.workspace == StorageMode::Volume {
                "workspace"
            } else {
                "workspace-staging"
            },
            &request.owner_id,
            &request.environment_id,
            &workspace_id,
        );
        let codex_session_volume_name = resource_name(
            if request.storage.codex_home == StorageMode::Volume {
                "codex-session"
            } else {
                "codex-session-staging"
            },
            &request.owner_id,
            &request.environment_id,
            &workspace_id,
        );
        let container_name =
            environment_container_name(&request.owner_id, &request.environment_instance_id);
        let helper_name = resource_name(
            "initializer",
            &request.owner_id,
            &request.environment_id,
            &workspace_id,
        );
        let codex_session_helper_name = resource_name(
            "codex-session-initializer",
            &request.owner_id,
            &request.environment_id,
            &workspace_id,
        );
        let provider_id = provider_id(target)?;
        let common = common_labels(
            target,
            metadata,
            request,
            &workspace_id,
            &plan_digest,
            remote_resolution.as_ref(),
        );
        let name = resource_name(
            "network",
            &request.owner_id,
            &request.environment_id,
            &workspace_id,
        );
        let mut network_labels = labels_for(&common, "environment-network");
        let restricted = network.map(
            |(policy_digest, publications, supervisor_identity_digest)| {
                network_labels.insert(LABEL_NETWORK_POLICY.to_owned(), policy_digest.to_string());
                ExpectedRestrictedNetwork {
                    policy_digest,
                    supervisor_identity_digest,
                    publications,
                }
            },
        );
        let network = Some(ExpectedNetwork {
            name,
            restricted,
            labels: network_labels,
        });
        let private_engine = request
            .private_engine
            .as_ref()
            .map(|plan| ExpectedPrivateEngine {
                plan: plan.clone(),
                durability: request.engine_authority.private().durability(),
                container_name: resource_name(
                    "private-engine",
                    &request.owner_id,
                    &request.environment_id,
                    &workspace_id,
                ),
                state_volume_name: resource_name(
                    "private-engine-state",
                    &request.owner_id,
                    &request.environment_id,
                    &workspace_id,
                ),
                socket_volume_name: resource_name(
                    "private-engine-socket",
                    &request.owner_id,
                    &request.environment_id,
                    &workspace_id,
                ),
                container_labels: labels_for(&common, "private-engine-container"),
                state_volume_labels: labels_for(&common, "private-engine-state-volume"),
                socket_volume_labels: labels_for(&common, "private-engine-socket-volume"),
            });
        let dev_container_attach = request.dev_container_attach.clone();
        let projection_mounts = request.projection_mounts.clone();
        let projection_environment = request.projection_environment.clone();
        let projection_mount_records = projection_mounts
            .iter()
            .map(DockerProjectionMountRecord::from)
            .collect::<Vec<_>>();
        let projection_environment_records = projection_environment
            .iter()
            .map(DockerProjectionEnvironmentRecord::from)
            .collect::<Vec<_>>();
        let mut container_labels = labels_for(&common, "primary-container");
        if let Some(identity) = &dev_container_attach {
            container_labels.insert(
                LABEL_DEVCONTAINER_ATTACH.to_owned(),
                digest_json(identity)?.to_string(),
            );
        }
        container_labels.insert(
            LABEL_PROJECTION_MOUNTS.to_owned(),
            digest_json(&projection_mount_records)?.to_string(),
        );
        container_labels.insert(
            LABEL_PROJECTION_ENVIRONMENT.to_owned(),
            digest_json(&projection_environment_records)?.to_string(),
        );
        Ok(Self {
            owner_id: request.owner_id.clone(),
            environment_id: request.environment_id.clone(),
            environment_instance_id: request.environment_instance_id.clone(),
            workspace_id,
            creation_nonce: request.creation_nonce.clone(),
            image: request.image.clone(),
            runtime_user: request.runtime_user.clone(),
            storage: request.storage,
            engine_authority: request.engine_authority.clone(),
            network_access: request.network_access,
            private_control_ingress: request.private_control_ingress.clone(),
            runtime_security: request.runtime_security.clone(),
            runtime_resources: request.runtime_resources.clone(),
            gpus: request.gpus.clone(),
            dev_container_attach,
            projection_mounts,
            projection_environment,
            target_fingerprint: target.fingerprint().clone(),
            provider_id,
            volume_name,
            codex_session_volume_name,
            container_name,
            helper_name,
            codex_session_helper_name,
            desktop_ssh_publication,
            network,
            private_engine,
            volume_labels: labels_for(
                &common,
                if request.storage.workspace == StorageMode::Volume {
                    "workspace-volume"
                } else {
                    "workspace-staging-volume"
                },
            ),
            codex_session_volume_labels: labels_for(
                &common,
                if request.storage.codex_home == StorageMode::Volume {
                    "codex-session-volume"
                } else {
                    "codex-session-staging-volume"
                },
            ),
            container_labels,
            helper_labels: labels_for(&common, "workspace-initializer"),
            codex_session_helper_labels: labels_for(&common, "codex-session-initializer"),
        })
    }

    fn volume_matches(&self, observed: &VolumeObservation, exact_creation: bool) -> bool {
        observed.name == self.volume_name
            && observed.driver == "local"
            && durable_volume_labels_match(&observed.labels, &self.volume_labels, exact_creation)
    }

    fn codex_session_volume_matches(
        &self,
        observed: &VolumeObservation,
        exact_creation: bool,
    ) -> bool {
        observed.name == self.codex_session_volume_name
            && observed.driver == "local"
            && durable_volume_labels_match(
                &observed.labels,
                &self.codex_session_volume_labels,
                exact_creation,
            )
    }

    fn container_matches(&self, observed: &ContainerObservation, exact_creation: bool) -> bool {
        let network_matches = match &self.network {
            Some(network) => {
                let security_matches = match &network.restricted {
                    Some(restricted) => {
                        let baseline = observed.host_config.is_restricted_networked_primary(
                            &self.gpus,
                            &self.runtime_security.seccomp,
                        );
                        let supervisor = observed.config.is_exact_admission_supervisor(
                            &restricted.supervisor_identity_digest,
                            &self.image,
                        );
                        let publications = requested_port_bindings_match(
                            &restricted.publications,
                            &observed.host_config.port_bindings,
                        );
                        baseline && supervisor && publications
                    }
                    None => {
                        observed.config.user == self.runtime_user.as_str()
                            && observed
                                .host_config
                                .runtime_security_matches(&self.runtime_security, &network.name)
                            && observed.host_config.gpu_requests_match(&self.gpus)
                            && observed.host_config.dns.is_empty()
                            && observed.host_config.dns_options.is_empty()
                            && observed.host_config.dns_search.is_empty()
                            && observed.host_config.extra_hosts.is_empty()
                            && requested_port_bindings_match(
                                std::slice::from_ref(&self.desktop_ssh_publication),
                                &observed.host_config.port_bindings,
                            )
                    }
                };
                let mode_matches = observed.host_config.network_mode == network.name;
                let assignment_matches =
                    container_network_assignment_matches(observed, &network.name);
                mode_matches && security_matches && assignment_matches
            }
            None => false,
        };
        let id_matches = Id::new(observed.id.clone()).is_ok();
        let name_matches = observed.name.trim_start_matches('/') == self.container_name;
        let image_matches = observed.config.image == self.image.as_str();
        let runtime_resources_match = observed
            .host_config
            .runtime_resources_match(self.runtime_resources.as_ref());
        let mounts_match = container_mounts_match(
            &observed.mounts,
            self.workspace_volume(),
            self.codex_home_volume(),
            &codex_home_path(&self.runtime_user),
            &self.engine_authority,
            self.private_engine
                .as_ref()
                .map(|engine| engine.socket_volume_name.as_str()),
            &self.projection_mounts,
        );
        let projection_environment_matches =
            projection_environment_matches(&observed.config.env, &self.projection_environment);
        let engine_authority_matches =
            container_engine_authority_matches(observed, &self.engine_authority);
        let mut current_labels = self.container_labels.clone();
        if !exact_creation
            && let Some(intent) = observed.config.labels.get(LABEL_INTENT)
            && Digest::try_from(intent.clone()).is_ok()
        {
            current_labels.insert(LABEL_INTENT.to_owned(), intent.clone());
        }
        let labels_match = labels_match(&observed.config.labels, &current_labels, exact_creation);
        let dev_container_attach_matches = dev_container_attach_matches(
            &observed.config.labels,
            self.dev_container_attach.as_ref(),
        );
        let compose_discovery_matches = self.dev_container_attach.is_none()
            || observed
                .config
                .labels
                .get("com.docker.compose.config-hash")
                .is_some_and(|hash| valid_compose_service_hash(hash));
        id_matches
            && name_matches
            && image_matches
            && network_matches
            && runtime_resources_match
            && mounts_match
            && projection_environment_matches
            && engine_authority_matches
            && labels_match
            && dev_container_attach_matches
            && compose_discovery_matches
    }

    fn resource_set(
        &self,
        volume: Option<&VolumeObservation>,
        codex_session_volume: Option<&VolumeObservation>,
        container: &ContainerObservation,
        network: Option<&NetworkObservation>,
        private_engine: Option<&(VolumeObservation, VolumeObservation, ContainerObservation)>,
    ) -> DockerResourceSet {
        let private_engine = self.private_engine.as_ref().and_then(|expected| {
            private_engine.map(|(state_volume, socket_volume, container)| {
                DockerPrivateEngineResources {
                    plan: expected.plan.clone(),
                    durability: expected.durability,
                    container_name: expected.container_name.clone(),
                    state_volume_name: expected.state_volume_name.clone(),
                    socket_volume_name: expected.socket_volume_name.clone(),
                    container_ownership: ownership_proof(
                        &self.provider_id,
                        &expected.container_name,
                        &container.config.labels,
                    ),
                    state_volume_ownership: ownership_proof(
                        &self.provider_id,
                        &expected.state_volume_name,
                        &state_volume.labels,
                    ),
                    socket_volume_ownership: ownership_proof(
                        &self.provider_id,
                        &expected.socket_volume_name,
                        &socket_volume.labels,
                    ),
                    running: container.state.running,
                }
            })
        });
        DockerResourceSet {
            target_fingerprint: self.target_fingerprint.clone(),
            owner_id: self.owner_id.clone(),
            environment_id: self.environment_id.clone(),
            environment_instance_id: self.environment_instance_id.clone(),
            workspace_id: self.workspace_id.clone(),
            creation_nonce: self.creation_nonce.clone(),
            image: self.image.clone(),
            runtime_user: self.runtime_user.clone(),
            engine_authority: self.engine_authority.clone(),
            network_access: self.network_access,
            private_control_ingress: self.private_control_ingress.clone(),
            runtime_security: self.runtime_security.clone(),
            runtime_resources: self.runtime_resources.clone(),
            gpus: self.gpus.clone(),
            projection_mounts: self
                .projection_mounts
                .iter()
                .map(DockerProjectionMountRecord::from)
                .collect(),
            projection_environment: self
                .projection_environment
                .iter()
                .map(DockerProjectionEnvironmentRecord::from)
                .collect(),
            volume_name: volume.map(|volume| volume.name.clone()),
            codex_session_volume_name: codex_session_volume.map(|volume| volume.name.clone()),
            container_name: self.container_name.clone(),
            compute_instance_id: Some(
                Id::new(container.id.clone())
                    .expect("an accepted Docker container has a valid immutable ID"),
            ),
            pending_storage_predecessor: None,
            volume_ownership: volume
                .map(|volume| ownership_proof(&self.provider_id, &volume.name, &volume.labels)),
            codex_session_volume_ownership: codex_session_volume
                .map(|volume| ownership_proof(&self.provider_id, &volume.name, &volume.labels)),
            container_ownership: ownership_proof(
                &self.provider_id,
                &self.container_name,
                &container.config.labels,
            ),
            network_name: self.network.as_ref().map(|network| network.name.clone()),
            network_ownership: network
                .map(|network| ownership_proof(&self.provider_id, &network.name, &network.labels)),
            private_engine,
            running: container.state.running,
        }
    }
}

impl ExpectedNetwork {
    fn bridge_gateway(
        &self,
        observed: &NetworkObservation,
    ) -> Result<std::net::Ipv4Addr, ProviderFailure> {
        if !self.structure_matches(observed, false) {
            return Err(provider_contract());
        }
        // Structure verification proves exactly one provider-owned /28 subnet.
        let config = &observed.ipam.config[0];
        let subnet = config
            .subnet
            .strip_suffix("/28")
            .ok_or_else(provider_contract)?
            .parse::<std::net::Ipv4Addr>()
            .map_err(|_| provider_contract())?;
        let gateway = config
            .gateway
            .parse::<std::net::Ipv4Addr>()
            .map_err(|_| provider_contract())?;
        let network = u32::from(subnet);
        if !(network + 1..network + 15).contains(&u32::from(gateway)) {
            return Err(provider_contract());
        }
        Ok(gateway)
    }

    fn structure_matches(&self, observed: &NetworkObservation, exact_creation: bool) -> bool {
        // An ordinary network belongs to the workspace, not to a particular
        // launch or replaceable compute template. Strong mode keeps its full
        // creation and policy contract.
        let ownership_matches = if !exact_creation && self.restricted.is_none() {
            [
                LABEL_OWNER,
                LABEL_ENVIRONMENT,
                LABEL_WORKSPACE,
                LABEL_NONCE,
                LABEL_TARGET,
                LABEL_RESOURCE_KIND,
            ]
            .iter()
            .all(|key| {
                observed
                    .labels
                    .get(*key)
                    .is_some_and(|actual| self.labels.get(*key) == Some(actual))
            })
        } else {
            labels_match(&observed.labels, &self.labels, exact_creation)
        };
        let policy_matches = match &self.restricted {
            Some(restricted) => observed
                .labels
                .get(LABEL_NETWORK_POLICY)
                .is_some_and(|digest| digest == restricted.policy_digest.as_str()),
            None => !observed.labels.contains_key(LABEL_NETWORK_POLICY),
        };
        observed.name == self.name
            && !observed.id.is_empty()
            && observed.driver == "bridge"
            && !observed.internal
            && observed.has_owned_subnet_for(&self.name)
            && ownership_matches
            && policy_matches
    }
}

impl ExpectedPrivateEngine {
    fn state_volume_matches(&self, observed: &VolumeObservation, exact_creation: bool) -> bool {
        observed.name == self.state_volume_name
            && observed.driver == "local"
            && labels_match(&observed.labels, &self.state_volume_labels, exact_creation)
    }

    fn socket_volume_matches(&self, observed: &VolumeObservation, exact_creation: bool) -> bool {
        observed.name == self.socket_volume_name
            && observed.driver == "local"
            && labels_match(&observed.labels, &self.socket_volume_labels, exact_creation)
    }

    fn container_matches(
        &self,
        observed: &ContainerObservation,
        primary_container_name: &str,
        exact_creation: bool,
    ) -> bool {
        private_engine_container_contract_matches(
            observed,
            &self.container_name,
            primary_container_name,
            &self.plan,
            &self.state_volume_name,
            &self.socket_volume_name,
        ) && labels_match(
            &observed.config.labels,
            &self.container_labels,
            exact_creation,
        )
    }
}

fn remote_acquisition_rejection(
    request: &EnsureWorkspaceRequest,
    repository: &RepositoryIdentity,
    networked: bool,
    credential_available: bool,
) -> Option<Handled> {
    if repository.canonical_remote().kind() == GitRemoteKind::Ssh
        && (repository.credential_handle().is_none() || !credential_available)
    {
        return Some(Handled::unsupported(
            FoundationRejectionCode::DkrCapabilityUnsupported,
            "SSH Git acquisition requires the configured key and known-host projection",
        ));
    }
    if repository.canonical_remote().kind() == GitRemoteKind::Https
        && repository.credential_handle().is_some()
        && !credential_available
    {
        return Some(Handled::unsupported(
            FoundationRejectionCode::DkrCapabilityUnsupported,
            "authenticated Git acquisition requires the configured credential projection",
        ));
    }
    if !networked && request.network_access != DockerNetworkAccess::Unrestricted {
        return Some(Handled::unsupported(
            FoundationRejectionCode::DkrCapabilityUnsupported,
            "public Git acquisition requires an explicitly enabled bounded acquisition path",
        ));
    }
    None
}

fn https_remote_authority(repository: &RepositoryIdentity) -> Option<&str> {
    if repository.canonical_remote().kind() != GitRemoteKind::Https {
        return None;
    }
    repository
        .canonical_remote()
        .url()
        .strip_prefix("https://")?
        .split_once('/')
        .map(|(authority, _)| authority)
}

fn ssh_remote_authority(repository: &RepositoryIdentity) -> Option<&str> {
    if repository.canonical_remote().kind() != GitRemoteKind::Ssh {
        return None;
    }
    let remote = repository.canonical_remote().url();
    if let Some(authority) = remote.strip_prefix("ssh://") {
        let authority = authority.split_once('/')?.0;
        let authority = authority
            .rsplit_once('@')
            .map_or(authority, |(_, host)| host);
        return Some(
            authority
                .split_once(':')
                .map_or(authority, |(host, _)| host),
        );
    }
    let authority = remote.split_once(':')?.0;
    Some(
        authority
            .rsplit_once('@')
            .map_or(authority, |(_, host)| host),
    )
}

fn valid_git_credential_host(host: &str) -> bool {
    !host.is_empty()
        && host.len() <= 255
        && host.split('.').all(|label| {
            !label.is_empty()
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
        })
}

fn append_workspace_https_credential_arguments(
    arguments: &mut Vec<String>,
    repository: &RepositoryIdentity,
    credential_available: bool,
) -> Result<bool, ProviderFailure> {
    match repository.credential_handle() {
        None => Ok(false),
        Some(_) if !credential_available => Err(provider_contract()),
        Some(_) => {
            let authority = https_remote_authority(repository).ok_or_else(provider_contract)?;
            arguments.extend(strings([
                "--env",
                "GIT_CONFIG_COUNT=1",
                "--env",
                &format!("GIT_CONFIG_KEY_0=http.https://{authority}/.extraHeader"),
                "--env",
                "GIT_CONFIG_VALUE_0",
            ]));
            Ok(true)
        }
    }
}

fn remote_resolution_from_labels(
    intent: &RemoteWorkspaceIntent,
    labels: &BTreeMap<String, String>,
) -> Option<RemoteRefResolution> {
    let selected: WorkspaceRef = serde_json::from_str(labels.get(LABEL_REMOTE_REF)?).ok()?;
    let source = if intent.requested_ref().is_some() {
        RefSource::Authored
    } else {
        RefSource::AdvertisedDefault
    };
    RemoteRefResolution::new(selected, labels.get(LABEL_REMOTE_COMMIT)?.clone(), source).ok()
}

fn remote_ref_name(reference: &WorkspaceRef) -> Option<String> {
    match reference.kind() {
        WorkspaceRefKind::Branch => Some(format!("refs/heads/{}", reference.value())),
        WorkspaceRefKind::Tag => Some(format!("refs/tags/{}", reference.value())),
        WorkspaceRefKind::RemoteRef if reference.value().starts_with("refs/") => {
            Some(reference.value().to_owned())
        }
        WorkspaceRefKind::PullRequest => Some(format!("refs/pull/{}/head", reference.value())),
        WorkspaceRefKind::Commit | WorkspaceRefKind::RemoteRef => None,
    }
}

fn parse_default_remote_resolution(output: &[u8]) -> Option<RemoteRefResolution> {
    let mut branch = None;
    let mut commit = None;
    for (value, name) in git_remote_records(output)? {
        if name != "HEAD" {
            continue;
        }
        if let Some(reference) = value.strip_prefix("ref: refs/heads/") {
            branch = Some(reference.to_owned());
        } else {
            commit = Some(value.to_owned());
        }
    }
    RemoteRefResolution::new(
        WorkspaceRef::new(WorkspaceRefKind::Branch, branch?).ok()?,
        commit?,
        RefSource::AdvertisedDefault,
    )
    .ok()
}

fn parse_explicit_remote_resolution(
    output: &[u8],
    selected: &WorkspaceRef,
) -> Option<RemoteRefResolution> {
    let remote_ref = remote_ref_name(selected)?;
    let peeled = format!("{remote_ref}^{{}}");
    let mut direct = None;
    let mut dereferenced = None;
    for (value, name) in git_remote_records(output)? {
        if name == remote_ref {
            direct = Some(value.to_owned());
        } else if name == peeled {
            dereferenced = Some(value.to_owned());
        }
    }
    let commit = if selected.kind() == WorkspaceRefKind::Tag {
        dereferenced.or(direct)?
    } else {
        direct?
    };
    RemoteRefResolution::new(selected.clone(), commit, RefSource::Authored).ok()
}

fn git_remote_records(output: &[u8]) -> Option<Vec<(&str, &str)>> {
    let text = std::str::from_utf8(output).ok()?;
    text.lines()
        .filter(|line| !line.is_empty())
        .map(|line| line.trim_end_matches('\r').split_once('\t'))
        .collect()
}

fn remote_resolver_labels(
    target: &DockerTarget,
    metadata: &RequestMetadata,
    request: &EnsureWorkspaceRequest,
    workspace_id: &Id,
    acquisition_digest: &Digest,
) -> BTreeMap<String, String> {
    BTreeMap::from([
        (LABEL_OWNER.to_owned(), request.owner_id.to_string()),
        (
            LABEL_ENVIRONMENT.to_owned(),
            request.environment_id.to_string(),
        ),
        (LABEL_WORKSPACE.to_owned(), workspace_id.to_string()),
        (LABEL_NONCE.to_owned(), request.creation_nonce.to_string()),
        (LABEL_TARGET.to_owned(), target.fingerprint().to_string()),
        (LABEL_IMAGE.to_owned(), request.image.as_str().to_owned()),
        (
            LABEL_RUNTIME_USER.to_owned(),
            request.runtime_user.to_string(),
        ),
        (LABEL_PLAN.to_owned(), acquisition_digest.to_string()),
        (LABEL_ACQUISITION.to_owned(), acquisition_digest.to_string()),
        (LABEL_INTENT.to_owned(), metadata.intent_digest.to_string()),
        (
            LABEL_OPERATION.to_owned(),
            metadata.operation_id.to_string(),
        ),
        (
            LABEL_IDEMPOTENCY.to_owned(),
            metadata.idempotency_key.to_string(),
        ),
        (
            LABEL_RESOURCE_KIND.to_owned(),
            "workspace-resolver".to_owned(),
        ),
    ])
}

fn common_labels(
    target: &DockerTarget,
    metadata: &RequestMetadata,
    request: &EnsureWorkspaceRequest,
    workspace_id: &Id,
    plan_digest: &Digest,
    remote_resolution: Option<&RemoteRefResolution>,
) -> BTreeMap<String, String> {
    let mut labels = BTreeMap::from([
        (LABEL_OWNER.to_owned(), request.owner_id.to_string()),
        (
            LABEL_ENVIRONMENT.to_owned(),
            request.environment_id.to_string(),
        ),
        (LABEL_WORKSPACE.to_owned(), workspace_id.to_string()),
        (LABEL_NONCE.to_owned(), request.creation_nonce.to_string()),
        (LABEL_TARGET.to_owned(), target.fingerprint().to_string()),
        (LABEL_IMAGE.to_owned(), request.image.as_str().to_owned()),
        (
            LABEL_RUNTIME_USER.to_owned(),
            request.runtime_user.to_string(),
        ),
        (
            LABEL_ENGINE_AUTHORITY.to_owned(),
            digest_json(&request.engine_authority)
                .expect("validated engine authority is canonical JSON")
                .to_string(),
        ),
        (
            LABEL_PRIVATE_ENGINE_PLAN.to_owned(),
            digest_json(&request.private_engine)
                .expect("validated private-engine intent is canonical JSON")
                .to_string(),
        ),
        (
            LABEL_RUNTIME_SECURITY.to_owned(),
            digest_json(&request.runtime_security)
                .expect("validated runtime-security intent is canonical JSON")
                .to_string(),
        ),
        (
            LABEL_GPUS.to_owned(),
            digest_json(&request.gpus)
                .expect("validated GPU intent is canonical JSON")
                .to_string(),
        ),
        (LABEL_PLAN.to_owned(), plan_digest.to_string()),
        (LABEL_INTENT.to_owned(), metadata.intent_digest.to_string()),
        (
            LABEL_OPERATION.to_owned(),
            metadata.operation_id.to_string(),
        ),
        (
            LABEL_IDEMPOTENCY.to_owned(),
            metadata.idempotency_key.to_string(),
        ),
    ]);
    if let Some(resolution) = remote_resolution {
        labels.insert(
            LABEL_REMOTE_REF.to_owned(),
            serde_json::to_string(resolution.selected())
                .expect("a typed workspace ref is canonical JSON"),
        );
        labels.insert(
            LABEL_REMOTE_COMMIT.to_owned(),
            resolution.commit().to_owned(),
        );
    }
    labels
}

fn gpu_intents_are_valid(gpus: &[DockerGpuIntent]) -> bool {
    let mut grant_ids = BTreeSet::new();
    gpus.iter()
        .all(|gpu| gpu.validate().is_ok() && grant_ids.insert(gpu.grant_id.clone()))
}

fn gpu_intents_are_supported(
    target: &DockerTarget,
    nvidia_gpu_support: Option<bool>,
    gpus: &[DockerGpuIntent],
) -> bool {
    gpus.is_empty()
        || (nvidia_gpu_support == Some(true)
            && cfg!(target_os = "windows")
            && target.product() == DockerProduct::DockerDesktop
            && gpus
                .iter()
                .all(|gpu| gpu.vendor == crate::DockerGpuVendor::Nvidia))
}

fn gpu_runtime_is_supported<'a>(
    target: &DockerTarget,
    runtimes: impl IntoIterator<Item = &'a str>,
) -> bool {
    target.endpoint_kind() == crate::DockerEndpointKind::WindowsNamedPipe
        && target.product() == DockerProduct::DockerDesktop
        && runtimes
            .into_iter()
            .any(|runtime| runtime.eq_ignore_ascii_case("nvidia"))
}

fn gpu_argument(gpu: &DockerGpuIntent) -> String {
    let selection = match &gpu.selection {
        crate::DockerGpuSelection::All => "all".to_owned(),
        crate::DockerGpuSelection::Specific { device_handles } => format!(
            "\"device={}\"",
            device_handles
                .iter()
                .map(String::as_str)
                .collect::<Vec<_>>()
                .join(",")
        ),
    };
    let functions = gpu
        .functions
        .iter()
        .map(|function| match function {
            crate::DockerGpuFunction::Compute => "compute",
            crate::DockerGpuFunction::Utility => "utility",
            crate::DockerGpuFunction::Graphics => "graphics",
            crate::DockerGpuFunction::Video => "video",
            crate::DockerGpuFunction::Display => "display",
        })
        .collect::<Vec<_>>()
        .join(",");
    format!("driver=nvidia,{selection},\"capabilities={functions}\"")
}

fn require_regular_host_file(path: &Path) -> Result<(), ProviderFailure> {
    let metadata = fs::symlink_metadata(path).map_err(|_| provider_contract())?;
    if metadata.file_type().is_symlink() || !metadata.is_file() {
        Err(provider_contract())
    } else {
        Ok(())
    }
}

fn valid_compose_service_hash(hash: &str) -> bool {
    hash.len() == 64
        && hash
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

fn parse_compose_service_hash(output: &[u8]) -> Result<String, ProviderFailure> {
    let output = std::str::from_utf8(output).map_err(|_| provider_contract())?;
    let fields: Vec<_> = output.split_whitespace().collect();
    match fields.as_slice() {
        [DEVCONTAINER_COMPOSE_SERVICE, hash] if valid_compose_service_hash(hash) => {
            Ok((*hash).to_owned())
        }
        _ => Err(provider_contract()),
    }
}

fn publish_compose_environment(
    path: &Path,
    expected: &ExpectedWorkspace,
) -> Result<(), ProviderFailure> {
    if let Ok(metadata) = fs::symlink_metadata(path) {
        if metadata.file_type().is_symlink() || !metadata.is_file() {
            return Err(provider_contract());
        }
        let current = fs::read_to_string(path).map_err(|_| provider_contract())?;
        if !current.starts_with(DEVCONTAINER_COMPOSE_ENV_MARKER) {
            return Err(provider_contract());
        }
    }

    let network_mode = expected
        .network
        .as_ref()
        .map(|network| network.name.as_str())
        .ok_or_else(provider_contract)?;
    let container_user = if expected.strong_network_control() {
        "0"
    } else {
        expected.runtime_user.as_str()
    };
    let values = [
        ("COMPOSE_PROJECT_NAME", expected.container_name.as_str()),
        ("SPACESUIT_RESOLVED_IMAGE", expected.image.as_str()),
        ("SPACESUIT_CONTAINER_NAME", expected.container_name.as_str()),
        ("SPACESUIT_NETWORK_MODE", network_mode),
        ("SPACESUIT_CONTAINER_USER", container_user),
        ("SPACESUIT_WORKSPACE_VOLUME", expected.volume_name.as_str()),
        (
            "SPACESUIT_CODEX_SESSION_VOLUME",
            expected.codex_session_volume_name.as_str(),
        ),
    ];
    if values.iter().any(|(_, value)| {
        value.is_empty()
            || value
                .chars()
                .any(|character| character.is_control() || character.is_whitespace())
    }) {
        return Err(provider_contract());
    }
    let mut content = DEVCONTAINER_COMPOSE_ENV_MARKER.to_owned();
    for (name, value) in values {
        writeln!(&mut content, "{name}={value}").map_err(|_| provider_contract())?;
    }
    if fs::read(path).is_ok_and(|current| current == content.as_bytes()) {
        return Ok(());
    }
    let mut file = OpenOptions::new()
        .create(true)
        .truncate(true)
        .write(true)
        .open(path)
        .map_err(|_| uncertain())?;
    file.write_all(content.as_bytes())
        .and_then(|()| file.sync_all())
        .map_err(|_| uncertain())
}

fn primary_compose_overlay(
    expected: &ExpectedWorkspace,
    profile_path: Option<&Path>,
) -> Result<Vec<u8>, ProviderFailure> {
    let profile_option = match (&expected.runtime_security.seccomp, profile_path) {
        (intent @ DockerSeccompIntent::Custom { .. }, Some(path))
            if crate::seccomp::is_development(intent) =>
        {
            Some(format!(
                "seccomp={}",
                docker_host_path_argument(path).ok_or_else(provider_contract)?
            ))
        }
        (
            DockerSeccompIntent::RuntimeDefault
            | DockerSeccompIntent::Unconfined { acknowledged: true },
            None,
        ) => None,
        _ => return Err(provider_contract()),
    };
    let mut service = JsonMap::new();
    service.insert(
        "restart".to_owned(),
        json!(if expected.strong_network_control() {
            "no"
        } else {
            "unless-stopped"
        }),
    );
    let mut labels = expected.container_labels.clone();
    if let Some(identity) = &expected.dev_container_attach {
        labels.insert(
            DEVCONTAINER_LOCAL_FOLDER_LABEL.to_owned(),
            identity.local_folder().to_owned(),
        );
        labels.insert(
            DEVCONTAINER_CONFIG_FILE_LABEL.to_owned(),
            identity.config_file().to_owned(),
        );
    }
    service.insert("labels".to_owned(), json!(labels));

    let publications = expected
        .network
        .as_ref()
        .and_then(|network| network.restricted.as_ref())
        .map_or_else(
            || std::slice::from_ref(&expected.desktop_ssh_publication),
            |restricted| restricted.publications.as_slice(),
        );
    service.insert(
        "ports".to_owned(),
        json!(
            publications
                .iter()
                .map(publication_argument)
                .collect::<Vec<_>>()
        ),
    );

    if let Some(resources) = &expected.runtime_resources {
        service.insert(
            "cpus".to_owned(),
            json!(format!(
                "{}.{:03}",
                resources.cpu_milli / 1000,
                resources.cpu_milli % 1000
            )),
        );
        service.insert("mem_limit".to_owned(), json!(resources.memory_bytes));
        service.insert("pids_limit".to_owned(), json!(resources.process_limit));
        service.insert(
            "storage_opt".to_owned(),
            json!({"size": resources.storage_bytes.to_string()}),
        );
    }

    if !expected.gpus.is_empty() {
        let requests = expected
            .gpus
            .iter()
            .map(|gpu| {
                let mut request = JsonMap::new();
                request.insert("driver".to_owned(), json!("nvidia"));
                match &gpu.selection {
                    crate::DockerGpuSelection::All => {
                        request.insert("count".to_owned(), json!("all"));
                    }
                    crate::DockerGpuSelection::Specific { device_handles } => {
                        request.insert("device_ids".to_owned(), json!(device_handles));
                    }
                }
                request.insert(
                    "capabilities".to_owned(),
                    json!(
                        gpu.functions
                            .iter()
                            .map(|function| match function {
                                crate::DockerGpuFunction::Compute => "compute",
                                crate::DockerGpuFunction::Utility => "utility",
                                crate::DockerGpuFunction::Graphics => "graphics",
                                crate::DockerGpuFunction::Video => "video",
                                crate::DockerGpuFunction::Display => "display",
                            })
                            .collect::<Vec<_>>()
                    ),
                );
                JsonValue::Object(request)
            })
            .collect::<Vec<_>>();
        service.insert("gpus".to_owned(), JsonValue::Array(requests));
    }

    let mut environment = Vec::new();
    let mut volumes = Vec::new();
    let mut external_volumes = JsonMap::new();
    for (key, name, target) in [
        (
            "workspace",
            expected.workspace_volume(),
            WORKSPACE_PATH.to_owned(),
        ),
        (
            "codex-session",
            expected.codex_home_volume(),
            codex_home_path(&expected.runtime_user),
        ),
    ] {
        if let Some(name) = name {
            volumes.push(json!({"type": "volume", "source": key, "target": target}));
            external_volumes.insert(key.to_owned(), json!({"external": true, "name": name}));
        }
    }
    if expected.engine_authority.host().access() == DockerHostEngineAccess::Raw {
        if expected.private_engine.is_none() {
            environment.push(HOST_ENGINE_ENVIRONMENT.to_owned());
        }
        volumes.push(json!({
            "type": "bind",
            "source": HOST_ENGINE_SOURCE,
            "target": HOST_ENGINE_DESTINATION,
            "bind": {"create_host_path": false}
        }));
        service.insert("group_add".to_owned(), json!(["0"]));
    }
    if let Some(private_engine) = &expected.private_engine {
        environment.push(PRIVATE_ENGINE_ENVIRONMENT.to_owned());
        volumes.push(json!({
            "type": "volume",
            "source": "private-engine",
            "target": PRIVATE_ENGINE_PRIMARY_DIRECTORY
        }));
        external_volumes.insert(
            "private-engine".to_owned(),
            json!({
                "external": true,
                "name": private_engine.socket_volume_name
            }),
        );
    }
    environment.extend(
        expected
            .projection_environment
            .iter()
            .map(|binding| binding.name().to_owned()),
    );
    for mount in &expected.projection_mounts {
        let source =
            docker_host_path_argument(mount.source_path()).ok_or_else(provider_contract)?;
        volumes.push(json!({
            "type": "bind",
            "source": source,
            "target": mount.target_path(),
            "read_only": !mount.writable(),
            "bind": {"create_host_path": false}
        }));
    }
    if !environment.is_empty() {
        service.insert("environment".to_owned(), json!(environment));
    }
    service.insert("volumes".to_owned(), JsonValue::Array(volumes));

    if expected.strong_network_control() {
        service.insert("stdin_open".to_owned(), json!(true));
        service.insert("cap_drop".to_owned(), json!(["ALL"]));
        let mut options = vec!["no-new-privileges".to_owned()];
        options.extend(profile_option);
        service.insert("security_opt".to_owned(), json!(options));
        service.insert("dns".to_owned(), json!([POLICY_RESOLVER_ADDRESS]));
        service.insert("dns_opt".to_owned(), json!(["attempts:1", "timeout:1"]));
        service.insert(
            "extra_hosts".to_owned(),
            json!([format!("{HOST_GATEWAY_NAME}:host-gateway")]),
        );
        service.insert("command".to_owned(), json!([ADMISSION_SUPERVISOR_PATH]));
    } else {
        let security = &expected.runtime_security;
        if security.privileged {
            service.insert("privileged".to_owned(), json!(true));
        }
        let mut security_options = Vec::new();
        if security.no_new_privileges {
            security_options.push("no-new-privileges".to_owned());
        }
        if matches!(
            security.seccomp,
            DockerSeccompIntent::Unconfined { acknowledged: true }
        ) {
            security_options.push("seccomp=unconfined".to_owned());
        }
        security_options.extend(profile_option);
        if !security_options.is_empty() {
            service.insert("security_opt".to_owned(), json!(security_options));
        }
        if !security.capability_drop.is_empty() {
            service.insert("cap_drop".to_owned(), json!(security.capability_drop));
        }
        let mut capability_add = security.capability_add.clone();
        if security.sys_ptrace && !capability_add.iter().any(|value| value == "SYS_PTRACE") {
            capability_add.insert("SYS_PTRACE".to_owned());
        }
        if !capability_add.is_empty() {
            service.insert("cap_add".to_owned(), json!(capability_add));
        }
        if security.user_namespace == DockerUserNamespaceIntent::Host {
            service.insert("userns_mode".to_owned(), json!("host"));
        }
        for namespace in &security.host_namespaces {
            match namespace {
                DockerHostNamespace::Network => {}
                DockerHostNamespace::Pid => {
                    service.insert("pid".to_owned(), json!("host"));
                }
                DockerHostNamespace::Ipc => {
                    service.insert("ipc".to_owned(), json!("host"));
                }
                DockerHostNamespace::Uts => {
                    service.insert("uts".to_owned(), json!("host"));
                }
                DockerHostNamespace::Cgroup => {
                    service.insert("cgroup".to_owned(), json!("host"));
                }
            }
        }
    }

    // Replace the base template's mount list, including templates created
    // before container storage was available. JSON values are valid YAML;
    // only Compose's standard override tag needs YAML syntax.
    let mut document = format!("services:\n  {DEVCONTAINER_COMPOSE_SERVICE}:\n");
    for (key, value) in service {
        let tag = if key == "volumes" { "!override " } else { "" };
        writeln!(document, "    {key}: {tag}{value}").map_err(|_| provider_contract())?;
    }
    if !external_volumes.is_empty() {
        writeln!(document, "volumes: {}", JsonValue::Object(external_volumes))
            .map_err(|_| provider_contract())?;
    }
    Ok(document.into_bytes())
}

fn runtime_security_is_supported(intent: &DockerRuntimeSecurityIntent) -> bool {
    let capabilities_are_supported = intent
        .capability_add
        .iter()
        .chain(intent.capability_drop.iter())
        .all(|capability| known_linux_capability(capability));
    let privileged_is_explicit = !intent.privileged
        || (!intent.no_new_privileges
            && matches!(
                intent.seccomp,
                DockerSeccompIntent::Unconfined { acknowledged: true }
            ));
    capabilities_are_supported
        && privileged_is_explicit
        && !intent
            .host_namespaces
            .contains(&DockerHostNamespace::Network)
}

fn known_linux_capability(value: &str) -> bool {
    matches!(
        value,
        "ALL"
            | "AUDIT_CONTROL"
            | "AUDIT_READ"
            | "AUDIT_WRITE"
            | "BLOCK_SUSPEND"
            | "BPF"
            | "CHECKPOINT_RESTORE"
            | "CHOWN"
            | "DAC_OVERRIDE"
            | "DAC_READ_SEARCH"
            | "FOWNER"
            | "FSETID"
            | "IPC_LOCK"
            | "IPC_OWNER"
            | "KILL"
            | "LEASE"
            | "LINUX_IMMUTABLE"
            | "MAC_ADMIN"
            | "MAC_OVERRIDE"
            | "MKNOD"
            | "NET_ADMIN"
            | "NET_BIND_SERVICE"
            | "NET_BROADCAST"
            | "NET_RAW"
            | "PERFMON"
            | "SETFCAP"
            | "SETGID"
            | "SETPCAP"
            | "SETUID"
            | "SYS_ADMIN"
            | "SYS_BOOT"
            | "SYS_CHROOT"
            | "SYS_MODULE"
            | "SYS_NICE"
            | "SYS_PACCT"
            | "SYS_PTRACE"
            | "SYS_RAWIO"
            | "SYS_RESOURCE"
            | "SYS_TIME"
            | "SYS_TTY_CONFIG"
            | "SYSLOG"
            | "WAKE_ALARM"
    )
}

fn append_runtime_security_arguments(
    arguments: &mut Vec<String>,
    intent: &DockerRuntimeSecurityIntent,
) {
    if intent.privileged {
        arguments.push("--privileged".to_owned());
    }
    if intent.no_new_privileges {
        arguments.extend(strings(["--security-opt", "no-new-privileges"]));
    }
    for capability in &intent.capability_drop {
        arguments.extend(strings(["--cap-drop", capability]));
    }
    for capability in &intent.capability_add {
        arguments.extend(strings(["--cap-add", capability]));
    }
    if intent.sys_ptrace {
        arguments.extend(strings(["--cap-add", "SYS_PTRACE"]));
    }
    match intent.seccomp {
        // Custom profile arguments are added by the caller while it owns the
        // temporary file needed by Docker.
        DockerSeccompIntent::Custom { .. } if crate::seccomp::is_development(&intent.seccomp) => {}
        DockerSeccompIntent::RuntimeDefault => {}
        DockerSeccompIntent::Unconfined { acknowledged: true } => {
            arguments.extend(strings(["--security-opt", "seccomp=unconfined"]));
        }
        DockerSeccompIntent::Unconfined {
            acknowledged: false,
        }
        | DockerSeccompIntent::Custom { .. } => {
            debug_assert!(
                false,
                "unsupported seccomp intent passed provider preflight"
            );
        }
    }
    match intent.user_namespace {
        DockerUserNamespaceIntent::RuntimeDefault => {}
        DockerUserNamespaceIntent::Host => arguments.extend(strings(["--userns", "host"])),
        DockerUserNamespaceIntent::Private => {
            debug_assert!(
                false,
                "unsupported private user namespace passed provider preflight"
            );
        }
    }
    for namespace in &intent.host_namespaces {
        match namespace {
            DockerHostNamespace::Network => {}
            DockerHostNamespace::Pid => arguments.extend(strings(["--pid", "host"])),
            DockerHostNamespace::Ipc => arguments.extend(strings(["--ipc", "host"])),
            DockerHostNamespace::Uts => arguments.extend(strings(["--uts", "host"])),
            DockerHostNamespace::Cgroup => arguments.extend(strings(["--cgroupns", "host"])),
        }
    }
}

fn append_runtime_resource_arguments(arguments: &mut Vec<String>, resources: &ResourceLimits) {
    let cpu = format!(
        "{}.{:03}",
        resources.cpu_milli / 1000,
        resources.cpu_milli % 1000
    );
    arguments.extend([
        "--cpus".to_owned(),
        cpu,
        "--memory".to_owned(),
        resources.memory_bytes.to_string(),
        "--pids-limit".to_owned(),
        resources.process_limit.to_string(),
        "--storage-opt".to_owned(),
        format!("size={}", resources.storage_bytes),
    ]);
}

fn labels_for(common: &BTreeMap<String, String>, resource_kind: &str) -> BTreeMap<String, String> {
    let mut labels = common.clone();
    labels.insert(LABEL_RESOURCE_KIND.to_owned(), resource_kind.to_owned());
    labels
}

fn labels_match(
    observed: &BTreeMap<String, String>,
    expected: &BTreeMap<String, String>,
    exact_creation: bool,
) -> bool {
    let observed = spacesuit_labels(observed);
    if exact_creation {
        return observed == *expected;
    }
    observed.len() == expected.len()
        && expected.iter().all(|(key, value)| {
            matches!(key.as_str(), LABEL_OPERATION | LABEL_IDEMPOTENCY)
                || observed.get(key) == Some(value)
        })
        && [LABEL_OPERATION, LABEL_IDEMPOTENCY].iter().all(|key| {
            observed
                .get(*key)
                .is_some_and(|value| Id::new(value).is_ok())
        })
}

fn durable_volume_labels_match(
    observed: &BTreeMap<String, String>,
    expected: &BTreeMap<String, String>,
    exact_creation: bool,
) -> bool {
    if exact_creation {
        return labels_match(observed, expected, true);
    }
    let observed = spacesuit_labels(observed);
    observed.len() == expected.len()
        && expected.iter().all(|(key, value)| {
            matches!(
                key.as_str(),
                LABEL_OPERATION | LABEL_IDEMPOTENCY | LABEL_IMAGE | LABEL_INTENT
            ) || observed.get(key) == Some(value)
        })
        && [LABEL_OPERATION, LABEL_IDEMPOTENCY].iter().all(|key| {
            observed
                .get(*key)
                .is_some_and(|value| Id::new(value).is_ok())
        })
        && observed
            .get(LABEL_IMAGE)
            .is_some_and(|value| ContainerImage::new(value).is_ok())
        && observed
            .get(LABEL_INTENT)
            .is_some_and(|value| Digest::try_from(value.clone()).is_ok())
}

fn dev_container_attach_matches(
    labels: &BTreeMap<String, String>,
    expected: Option<&DevContainerAttachIdentity>,
) -> bool {
    match expected {
        Some(identity) => {
            labels
                .get(DEVCONTAINER_LOCAL_FOLDER_LABEL)
                .map(String::as_str)
                == Some(identity.local_folder())
                && labels
                    .get(DEVCONTAINER_CONFIG_FILE_LABEL)
                    .map(String::as_str)
                    == Some(identity.config_file())
        }
        None => {
            !labels.contains_key(DEVCONTAINER_LOCAL_FOLDER_LABEL)
                && !labels.contains_key(DEVCONTAINER_CONFIG_FILE_LABEL)
        }
    }
}

fn recorded_dev_container_attach_matches(labels: &BTreeMap<String, String>) -> bool {
    match (
        labels.get(DEVCONTAINER_LOCAL_FOLDER_LABEL),
        labels.get(DEVCONTAINER_CONFIG_FILE_LABEL),
        labels.get(LABEL_DEVCONTAINER_ATTACH),
    ) {
        (None, None, None) => true,
        (Some(local_folder), Some(config_file), Some(recorded_digest)) => {
            DevContainerAttachIdentity::from_label_values(local_folder.clone(), config_file.clone())
                .ok()
                .and_then(|identity| digest_json(&identity).ok())
                .is_some_and(|digest| digest.as_str() == recorded_digest)
        }
        _ => false,
    }
}

fn storage_retirement_source(
    prior: Option<&DockerResourceSet>,
    current: &DockerResourceSet,
) -> Option<Box<DockerResourceSet>> {
    prior
        .filter(|prior| {
            prior.compute_instance_id.is_some()
                && prior.compute_instance_id != current.compute_instance_id
                && [
                    (&prior.volume_name, &current.volume_name),
                    (
                        &prior.codex_session_volume_name,
                        &current.codex_session_volume_name,
                    ),
                ]
                .iter()
                .any(|(previous, selected)| previous.is_some() && previous != selected)
        })
        .cloned()
        .map(Box::new)
}

fn recorded_resource_contract_matches(recorded: &DockerResourceSet, target: &DockerTarget) -> bool {
    recorded.target_fingerprint == *target.fingerprint()
        && recorded.engine_authority.validate_for(target).is_ok()
        && matches!(
            (
                recorded.engine_authority.private().access(),
                recorded.private_engine.as_ref(),
            ),
            (DockerPrivateEngineAccess::Deny, None) | (DockerPrivateEngineAccess::Allow, Some(_))
        )
        && recorded
            .private_control_ingress
            .as_ref()
            .is_none_or(|route| {
                PrivateControlIngress::radio_hub_ssh().is_ok_and(|expected| route == &expected)
            })
        && recorded.volume_name.as_ref().is_none_or(|name| {
            *name
                == resource_name(
                    "workspace",
                    &recorded.owner_id,
                    &recorded.environment_id,
                    &recorded.workspace_id,
                )
        })
        && recorded.volume_name.is_some() == recorded.volume_ownership.is_some()
        && recorded.codex_session_volume_name.is_some()
            == recorded.codex_session_volume_ownership.is_some()
        && recorded
            .codex_session_volume_name
            .as_ref()
            .is_none_or(|name| {
                *name
                    == resource_name(
                        "codex-session",
                        &recorded.owner_id,
                        &recorded.environment_id,
                        &recorded.workspace_id,
                    )
            })
        && recorded_environment_container_name_matches(recorded)
}

fn recorded_labels_match(
    recorded: &DockerResourceSet,
    labels: &BTreeMap<String, String>,
    target: &DockerTarget,
    resource_kind: &str,
) -> bool {
    recorded_labels_match_inner(recorded, labels, target, resource_kind, false)
}

fn recorded_durable_volume_labels_match(
    recorded: &DockerResourceSet,
    labels: &BTreeMap<String, String>,
    target: &DockerTarget,
    resource_kind: &str,
) -> bool {
    recorded_labels_match_inner(recorded, labels, target, resource_kind, true)
}

fn recorded_labels_match_inner(
    recorded: &DockerResourceSet,
    labels: &BTreeMap<String, String>,
    target: &DockerTarget,
    resource_kind: &str,
    durable_volume: bool,
) -> bool {
    let labels = spacesuit_labels(labels);
    let policy_label_len = usize::from(
        resource_kind == "environment-network"
            && recorded.network_access == DockerNetworkAccess::Isolated,
    );
    let base_len = 16 + policy_label_len;
    let remote_resolution_is_valid = match (
        labels.get(LABEL_REMOTE_REF),
        labels.get(LABEL_REMOTE_COMMIT),
    ) {
        (None, None) => true,
        (Some(reference), Some(commit)) => serde_json::from_str::<WorkspaceRef>(reference)
            .ok()
            .and_then(|reference| {
                RemoteRefResolution::new(reference, commit.clone(), RefSource::Authored).ok()
            })
            .is_some(),
        _ => false,
    };
    let remote_len = usize::from(labels.contains_key(LABEL_REMOTE_REF)) * 2;
    let attach_label = labels.get(LABEL_DEVCONTAINER_ATTACH);
    let attach_len = usize::from(resource_kind == "primary-container" && attach_label.is_some());
    let projection_len = usize::from(resource_kind == "primary-container") * 2;
    let expected_len = base_len + remote_len + attach_len + projection_len;
    if durable_volume {
        // Callers additionally compare the complete freshly observed ownership
        // receipt. Creation-time runtime settings do not describe stored data.
        return labels.len() == expected_len
            && remote_resolution_is_valid
            && [
                (LABEL_OWNER, recorded.owner_id.as_str()),
                (LABEL_ENVIRONMENT, recorded.environment_id.as_str()),
                (LABEL_WORKSPACE, recorded.workspace_id.as_str()),
                (LABEL_TARGET, target.fingerprint().as_str()),
                (LABEL_RESOURCE_KIND, resource_kind),
            ]
            .iter()
            .all(|(key, value)| labels.get(*key).is_some_and(|actual| actual == value))
            && [
                LABEL_NONCE,
                LABEL_RUNTIME_USER,
                LABEL_OPERATION,
                LABEL_IDEMPOTENCY,
            ]
            .iter()
            .all(|key| labels.get(*key).is_some_and(|value| Id::new(value).is_ok()))
            && [
                LABEL_PLAN,
                LABEL_INTENT,
                LABEL_ENGINE_AUTHORITY,
                LABEL_PRIVATE_ENGINE_PLAN,
                LABEL_RUNTIME_SECURITY,
                LABEL_GPUS,
            ]
            .iter()
            .all(|key| {
                labels
                    .get(*key)
                    .is_some_and(|value| Digest::try_from(value.clone()).is_ok())
            })
            && labels
                .get(LABEL_IMAGE)
                .is_some_and(|value| ContainerImage::new(value).is_ok());
    }
    let fixed = [
        (LABEL_OWNER, recorded.owner_id.as_str()),
        (LABEL_ENVIRONMENT, recorded.environment_id.as_str()),
        (LABEL_WORKSPACE, recorded.workspace_id.as_str()),
        (LABEL_NONCE, recorded.creation_nonce.as_str()),
        (LABEL_TARGET, target.fingerprint().as_str()),
        (LABEL_RUNTIME_USER, recorded.runtime_user.as_str()),
        (LABEL_RESOURCE_KIND, resource_kind),
    ];
    labels.len() == expected_len
        && remote_resolution_is_valid
        && labels
            .get(LABEL_IMAGE)
            .is_some_and(|value| value == recorded.image.as_str())
        && if resource_kind == "primary-container" {
            attach_label.is_none_or(|value| Digest::try_from(value.clone()).is_ok())
                && labels.get(LABEL_PROJECTION_MOUNTS).is_some_and(|value| {
                    digest_json(&recorded.projection_mounts)
                        .is_ok_and(|expected| value == expected.as_str())
                })
                && labels
                    .get(LABEL_PROJECTION_ENVIRONMENT)
                    .is_some_and(|value| {
                        digest_json(&recorded.projection_environment)
                            .is_ok_and(|expected| value == expected.as_str())
                    })
        } else {
            attach_label.is_none()
                && !labels.contains_key(LABEL_PROJECTION_MOUNTS)
                && !labels.contains_key(LABEL_PROJECTION_ENVIRONMENT)
        }
        && fixed
            .iter()
            .all(|(key, value)| labels.get(*key).is_some_and(|actual| actual == value))
        && labels
            .get(LABEL_PLAN)
            .is_some_and(|value| Digest::try_from(value.clone()).is_ok())
        && labels
            .get(LABEL_INTENT)
            .is_some_and(|value| Digest::try_from(value.clone()).is_ok())
        && labels.get(LABEL_ENGINE_AUTHORITY).is_some_and(|value| {
            digest_json(&recorded.engine_authority).is_ok_and(|expected| value == expected.as_str())
        })
        && labels.get(LABEL_PRIVATE_ENGINE_PLAN).is_some_and(|value| {
            let plan = recorded
                .private_engine
                .as_ref()
                .map(|resources| &resources.plan);
            digest_json(&plan).is_ok_and(|expected| value == expected.as_str())
        })
        && labels.get(LABEL_RUNTIME_SECURITY).is_some_and(|value| {
            digest_json(&recorded.runtime_security).is_ok_and(|expected| value == expected.as_str())
        })
        && labels.get(LABEL_GPUS).is_some_and(|value| {
            digest_json(&recorded.gpus).is_ok_and(|expected| value == expected.as_str())
        })
        && [LABEL_OPERATION, LABEL_IDEMPOTENCY]
            .iter()
            .all(|key| labels.get(*key).is_some_and(|value| Id::new(value).is_ok()))
}

fn recorded_matches_volume(
    recorded: &DockerResourceSet,
    observed: &VolumeObservation,
    target: &DockerTarget,
) -> bool {
    if Some(&observed.name) != recorded.volume_name.as_ref()
        || observed.driver != "local"
        || !recorded_durable_volume_labels_match(
            recorded,
            &observed.labels,
            target,
            "workspace-volume",
        )
    {
        return false;
    }
    let proof = ownership_proof(
        &provider_id(target).expect("validated target"),
        &observed.name,
        &observed.labels,
    );
    recorded
        .volume_ownership
        .as_ref()
        .is_some_and(|owned| require_exact_ownership(owned, &proof).is_ok())
}

fn recorded_matches_codex_session_volume(
    recorded: &DockerResourceSet,
    observed: &VolumeObservation,
    target: &DockerTarget,
) -> bool {
    if Some(&observed.name) != recorded.codex_session_volume_name.as_ref()
        || observed.driver != "local"
        || !recorded_durable_volume_labels_match(
            recorded,
            &observed.labels,
            target,
            "codex-session-volume",
        )
    {
        return false;
    }
    let proof = ownership_proof(
        &provider_id(target).expect("validated target"),
        &observed.name,
        &observed.labels,
    );
    recorded
        .codex_session_volume_ownership
        .as_ref()
        .is_some_and(|owned| require_exact_ownership(owned, &proof).is_ok())
}

fn container_network_assignment_matches(
    observed: &ContainerObservation,
    expected_network: &str,
) -> bool {
    let networks = &observed.network_settings.networks;
    if observed.state.running {
        return networks.len() == 1
            && networks.get(expected_network).is_some_and(|endpoint| {
                !endpoint.network_id.is_empty()
                    && !endpoint.endpoint_id.is_empty()
                    && endpoint.ip_address.parse::<std::net::Ipv4Addr>().is_ok()
                    && (endpoint.global_ipv6_address.is_empty()
                        || endpoint
                            .global_ipv6_address
                            .parse::<std::net::Ipv6Addr>()
                            .is_ok())
            });
    }
    networks.is_empty()
        || (networks.len() == 1
            && networks.get(expected_network).is_some_and(|endpoint| {
                endpoint.endpoint_id.is_empty()
                    && endpoint.ip_address.is_empty()
                    && endpoint.global_ipv6_address.is_empty()
            }))
}

fn recorded_matches_container(
    recorded: &DockerResourceSet,
    observed: &ContainerObservation,
    target: &DockerTarget,
) -> bool {
    let network_matches = match &recorded.network_name {
        Some(network) => {
            let security_matches = match recorded.network_access {
                DockerNetworkAccess::Isolated => {
                    observed.host_config.is_restricted_networked_primary(
                        &recorded.gpus,
                        &recorded.runtime_security.seccomp,
                    ) && observed.config.is_bound_admission_supervisor()
                }
                DockerNetworkAccess::Unrestricted => {
                    observed.config.user == recorded.runtime_user.as_str()
                        && observed
                            .host_config
                            .runtime_security_matches(&recorded.runtime_security, network)
                        && observed.host_config.gpu_requests_match(&recorded.gpus)
                        && observed.host_config.dns.is_empty()
                        && observed.host_config.dns_options.is_empty()
                        && observed.host_config.dns_search.is_empty()
                        && observed.host_config.extra_hosts.is_empty()
                        && RequestedPublication::codex_desktop_ssh().is_ok_and(|publication| {
                            requested_port_bindings_match(
                                std::slice::from_ref(&publication),
                                &observed.host_config.port_bindings,
                            )
                        })
                }
            };
            observed.host_config.network_mode == *network
                && security_matches
                && container_network_assignment_matches(observed, network)
        }
        None => false,
    };
    if Id::new(observed.id.clone()).is_err()
        || recorded
            .compute_instance_id
            .as_ref()
            .is_some_and(|expected| expected.as_str() != observed.id)
        || observed.name.trim_start_matches('/') != recorded.container_name
        || observed.config.image != recorded.image.as_str()
        || !network_matches
        || !observed
            .host_config
            .runtime_resources_match(recorded.runtime_resources.as_ref())
        || !recorded_container_mounts_match(
            &observed.mounts,
            recorded.volume_name.as_deref(),
            recorded.codex_session_volume_name.as_deref(),
            &codex_home_path(&recorded.runtime_user),
            &recorded.engine_authority,
            recorded
                .private_engine
                .as_ref()
                .map(|engine| engine.socket_volume_name.as_str()),
            &recorded.projection_mounts,
        )
        || !recorded_projection_environment_matches(
            &observed.config.env,
            &recorded.projection_environment,
        )
        || !container_engine_authority_matches(observed, &recorded.engine_authority)
        || !recorded_labels_match(
            recorded,
            &observed.config.labels,
            target,
            "primary-container",
        )
        || !recorded_dev_container_attach_matches(&observed.config.labels)
    {
        return false;
    }
    let proof = ownership_proof(
        &provider_id(target).expect("validated target"),
        &recorded.container_name,
        &observed.config.labels,
    );
    require_exact_ownership(&recorded.container_ownership, &proof).is_ok()
}

fn recorded_matches_private_engine(
    recorded: &DockerResourceSet,
    state_volume: &VolumeObservation,
    socket_volume: &VolumeObservation,
    container: &ContainerObservation,
    primary_container_id: &str,
    target: &DockerTarget,
) -> bool {
    let Some(engine) = &recorded.private_engine else {
        return false;
    };
    if recorded.engine_authority.private().access() != DockerPrivateEngineAccess::Allow
        || recorded.engine_authority.private().durability() != engine.durability
        || engine.plan.validate().is_err()
        || state_volume.name != engine.state_volume_name
        || state_volume.driver != "local"
        || socket_volume.name != engine.socket_volume_name
        || socket_volume.driver != "local"
        || !recorded_durable_volume_labels_match(
            recorded,
            &state_volume.labels,
            target,
            "private-engine-state-volume",
        )
        || !recorded_durable_volume_labels_match(
            recorded,
            &socket_volume.labels,
            target,
            "private-engine-socket-volume",
        )
        || !private_engine_container_contract_matches(
            container,
            &engine.container_name,
            primary_container_id,
            &engine.plan,
            &engine.state_volume_name,
            &engine.socket_volume_name,
        )
        || !recorded_labels_match(
            recorded,
            &container.config.labels,
            target,
            "private-engine-container",
        )
    {
        return false;
    }
    let provider = provider_id(target).expect("validated target");
    let observed_container =
        ownership_proof(&provider, &engine.container_name, &container.config.labels);
    let observed_state =
        ownership_proof(&provider, &engine.state_volume_name, &state_volume.labels);
    let observed_socket =
        ownership_proof(&provider, &engine.socket_volume_name, &socket_volume.labels);
    require_exact_ownership(&engine.container_ownership, &observed_container).is_ok()
        && require_exact_ownership(&engine.state_volume_ownership, &observed_state).is_ok()
        && require_exact_ownership(&engine.socket_volume_ownership, &observed_socket).is_ok()
}

fn private_engine_container_contract_matches(
    observed: &ContainerObservation,
    container_name: &str,
    primary_container_name: &str,
    plan: &DockerPrivateEnginePlan,
    state_volume_name: &str,
    socket_volume_name: &str,
) -> bool {
    let expected_host = format!("--host={PRIVATE_ENGINE_DAEMON_SOCKET}");
    observed.name.trim_start_matches('/') == container_name
        && observed.config.image == plan.image.as_str()
        && observed.config.user == "1000:1000"
        && observed.config.entrypoint == ["dockerd-entrypoint.sh"]
        && observed.config.cmd == ["dockerd", expected_host.as_str()]
        && observed
            .config
            .env
            .iter()
            .filter(|value| value.starts_with("DOCKER_TLS_CERTDIR="))
            .map(String::as_str)
            .eq(["DOCKER_TLS_CERTDIR="])
        && observed
            .host_config
            .is_exact_private_engine(primary_container_name)
        && observed
            .host_config
            .runtime_resources_match(plan.runtime_resources.as_ref())
        && private_engine_mounts_match(&observed.mounts, state_volume_name, socket_volume_name)
}

fn ownership_proof(
    provider_id: &Id,
    resource_name: &str,
    labels: &BTreeMap<String, String>,
) -> OwnershipProof {
    let exact = spacesuit_labels(labels);
    OwnershipProof {
        owner_id: Id::new(exact[LABEL_OWNER].clone()).expect("validated ownership label"),
        resource_id: Id::new(resource_name).expect("generated Docker resource name"),
        provider_id: provider_id.clone(),
        creation_nonce: Id::new(exact[LABEL_NONCE].clone()).expect("validated nonce label"),
        receipt_digest: Digest::of_json(&json!({
            "resourceName": resource_name,
            "labels": exact,
        }))
        .expect("owned Docker labels are canonical JSON"),
    }
}

fn spacesuit_labels(labels: &BTreeMap<String, String>) -> BTreeMap<String, String> {
    labels
        .iter()
        .filter(|(key, _)| key.starts_with(LABEL_PREFIX))
        .map(|(key, value)| (key.clone(), value.clone()))
        .collect()
}

fn resource_name(kind: &str, owner: &Id, environment: &Id, workspace: &Id) -> String {
    format!(
        "spacesuit-{kind}-{}",
        resource_identity_suffix(owner, environment, workspace)
    )
}

fn environment_container_name(owner: &Id, environment_instance: &EnvironmentInstanceId) -> String {
    environment_container_name_with_suffix_length(
        owner,
        environment_instance,
        ENVIRONMENT_CONTAINER_SUFFIX_MIN,
    )
    .expect("bounded typed environment identity has a readable container name")
}

fn environment_container_name_with_suffix_length(
    owner: &Id,
    environment_instance: &EnvironmentInstanceId,
    suffix_length: usize,
) -> Option<String> {
    // The complete name is also the container's Docker DNS name. Keep both
    // readable identity segments bounded so a named environment remains one
    // valid DNS label. Six digest characters are normally sufficient; the
    // caller extends the same digest only when an existing name collides.
    const SLUG_LIMIT: usize = 13;

    let owner_slug = readable_resource_slug(owner.as_str(), SLUG_LIMIT);
    let prefix = if environment_instance.is_default() {
        format!("spacesuit-{owner_slug}")
    } else {
        let instance_slug = readable_resource_slug(environment_instance.as_str(), SLUG_LIMIT);
        format!("spacesuit-{owner_slug}-{instance_slug}")
    };
    let suffix = Digest::of_json(&json!({
        "owner": owner,
        "environmentInstance": environment_instance,
    }))
    .expect("typed environment identity is canonical JSON");
    let suffix = &suffix.as_str()[7..];
    if suffix_length < ENVIRONMENT_CONTAINER_SUFFIX_MIN
        || suffix_length > suffix.len()
        || prefix.len() + 1 + suffix_length > DOCKER_DNS_LABEL_MAX
    {
        return None;
    }
    Some(format!("{prefix}-{}", &suffix[..suffix_length]))
}

fn shortest_environment_container_name<E>(
    owner: &Id,
    environment_instance: &EnvironmentInstanceId,
    mut collides: impl FnMut(&str) -> Result<bool, E>,
) -> Result<Option<String>, E> {
    for suffix_length in ENVIRONMENT_CONTAINER_SUFFIX_MIN.. {
        let Some(candidate) = environment_container_name_with_suffix_length(
            owner,
            environment_instance,
            suffix_length,
        ) else {
            break;
        };
        if !collides(&candidate)? {
            return Ok(Some(candidate));
        }
    }
    Ok(None)
}

fn readable_resource_slug(value: &str, limit: usize) -> String {
    let mut slug = String::with_capacity(value.len().min(limit));
    let mut separator_pending = false;
    for byte in value.bytes() {
        if slug.len() >= limit {
            break;
        }
        if byte.is_ascii_alphanumeric() {
            if separator_pending && !slug.is_empty() && slug.len() < limit {
                slug.push('-');
            }
            if slug.len() < limit {
                slug.push(byte.to_ascii_lowercase() as char);
            }
            separator_pending = false;
        } else {
            separator_pending = !slug.is_empty();
        }
    }
    while slug.ends_with('-') {
        slug.pop();
    }
    debug_assert!(!slug.is_empty());
    slug
}

fn recorded_environment_container_name_matches(resources: &DockerResourceSet) -> bool {
    environment_container_name_matches(
        &resources.owner_id,
        &resources.environment_instance_id,
        &resources.container_name,
    )
}

fn environment_container_name_matches(
    owner: &Id,
    environment_instance: &EnvironmentInstanceId,
    candidate: &str,
) -> bool {
    candidate
        .rsplit_once('-')
        .and_then(|(_, suffix)| {
            environment_container_name_with_suffix_length(owner, environment_instance, suffix.len())
        })
        .is_some_and(|expected| candidate == expected)
}

fn resource_identity_suffix(owner: &Id, environment: &Id, workspace: &Id) -> String {
    let digest = Digest::of_json(&json!({
        "owner": owner,
        "environment": environment,
        "workspace": workspace,
    }))
    .expect("typed resource identity is canonical JSON");
    digest.as_str()[7..31].to_owned()
}

fn owned_network_subnet(name: &str, attempt: u16) -> String {
    let digest = Sha256::digest(name.as_bytes());
    let seed = u16::from_be_bytes([digest[0], digest[1]]) & 0x0fff;
    let index = (seed + attempt) & 0x0fff;
    format!("198.18.{}.{}/28", index / 16, (index % 16) * 16)
}

fn radio_hub_ipv4(network: &NetworkObservation) -> Option<std::net::Ipv4Addr> {
    let subnet = network.ipam.config.as_slice();
    let [subnet] = subnet else {
        return None;
    };
    let (address, prefix) = subnet.subnet.split_once('/')?;
    if prefix != "28" {
        return None;
    }
    let address = address.parse::<std::net::Ipv4Addr>().ok()?;
    let mut octets = address.octets();
    if octets[3] & 0x0f != 0 {
        return None;
    }
    octets[3] = octets[3].checked_add(14)?;
    Some(std::net::Ipv4Addr::from(octets))
}

fn radio_hub_alias(owner: &Id, environment: &Id, workspace: &Id) -> String {
    resource_name("radio-hub-peer", owner, environment, workspace)
}

fn radio_hub_container_is_verified(observed: &ContainerObservation, require_running: bool) -> bool {
    let system_endpoint = observed
        .network_settings
        .networks
        .get(RADIO_HUB_SYSTEM_NETWORK)
        .is_some_and(|endpoint| {
            !endpoint.network_id.is_empty()
                && !endpoint.endpoint_id.is_empty()
                && endpoint.ip_address.parse::<std::net::Ipv4Addr>().is_ok()
                && endpoint.global_ipv6_address.is_empty()
                && endpoint.gw_priority == 0
                && endpoint
                    .aliases
                    .iter()
                    .any(|alias| alias == RADIO_HUB_CONTAINER)
                && endpoint
                    .aliases
                    .iter()
                    .any(|alias| alias == RADIO_HUB_COMPOSE_SERVICE)
        });
    let exact_environment = observed
        .config
        .env
        .iter()
        .filter(|value| value.starts_with("PATH="))
        .count()
        == 1
        && observed
            .config
            .env
            .iter()
            .filter(|value| value.starts_with("SSL_CERT_FILE="))
            .count()
            <= 1
        && observed.config.env.iter().all(|value| {
            value.starts_with("PATH=")
                || value == "SSL_CERT_FILE=/etc/ssl/certs/ca-certificates.crt"
        });
    // Compose's image label is a valid content identity, but newer Compose
    // releases do not guarantee that it equals Docker's immutable image ID.
    let exact_image_identity = ContainerImage::new(observed.image_id.clone()).is_ok()
        && observed
            .config
            .labels
            .get(RADIO_HUB_COMPOSE_IMAGE_LABEL)
            .is_some_and(|identity| ContainerImage::new(identity.clone()).is_ok());
    let exact_security_options = observed.host_config.security_opt.len() == 1
        && observed.host_config.security_opt[0].eq_ignore_ascii_case("no-new-privileges:true");
    observed.name.trim_start_matches('/') == RADIO_HUB_CONTAINER
        && !observed.id.is_empty()
        && exact_image_identity
        && (!require_running || observed.state.running)
        && (!require_running
            || observed
                .state
                .health
                .as_ref()
                .is_some_and(|health| health.status.eq_ignore_ascii_case("healthy")))
        && !observed.config.image.is_empty()
        && observed.config.user == RADIO_HUB_RUNTIME_USER
        && observed.config.entrypoint == RADIO_HUB_ENTRYPOINT
        && observed.config.cmd == RADIO_HUB_COMMAND
        && exact_environment
        && !observed.config.open_stdin
        && !observed.config.stdin_once
        && observed.config.healthcheck.is_exact_radio_hub()
        && observed
            .config
            .labels
            .get(RADIO_HUB_ROLE_LABEL)
            .map(String::as_str)
            == Some(RADIO_HUB_ROLE)
        && observed
            .config
            .labels
            .get(RADIO_HUB_CONTRACT_LABEL)
            .map(String::as_str)
            == Some(RADIO_HUB_CONTRACT)
        && observed
            .config
            .labels
            .get(RADIO_HUB_COMPOSE_PROJECT_LABEL)
            .map(String::as_str)
            == Some("spacesuit-system")
        && observed
            .config
            .labels
            .get(RADIO_HUB_COMPOSE_SERVICE_LABEL)
            .map(String::as_str)
            == Some(RADIO_HUB_COMPOSE_SERVICE)
        && !observed.host_config.privileged
        && observed.host_config.readonly_rootfs
        && observed.host_config.cap_add.is_empty()
        && observed.host_config.cap_drop.len() == 1
        && observed.host_config.cap_drop[0].eq_ignore_ascii_case("ALL")
        && observed.host_config.group_add.is_empty()
        && !is_host_namespace(&observed.host_config.pid_mode)
        && !is_host_namespace(&observed.host_config.ipc_mode)
        && !is_host_namespace(&observed.host_config.uts_mode)
        && !is_host_namespace(&observed.host_config.userns_mode)
        && !is_host_namespace(&observed.host_config.cgroupns_mode)
        && observed.host_config.devices.is_empty()
        && observed.host_config.device_requests.is_empty()
        && observed.host_config.device_cgroup_rules.is_empty()
        && observed.host_config.network_mode == RADIO_HUB_SYSTEM_NETWORK
        && observed.host_config.restart_policy.is_unless_stopped()
        && system_endpoint
        && radio_hub_mounts_are_verified(observed)
        && observed.host_config.links.is_empty()
        && observed.host_config.dns.is_empty()
        && observed.host_config.dns_options.is_empty()
        && observed.host_config.dns_search.is_empty()
        && observed.host_config.extra_hosts.is_empty()
        && observed.host_config.port_bindings.is_empty()
        && exact_security_options
}

fn radio_hub_mounts_are_verified(observed: &ContainerObservation) -> bool {
    let expected_binds = BTreeSet::from([
        format!("{RADIO_HUB_STATE_VOLUME}:{RADIO_HUB_STATE_DIRECTORY}:rw"),
        format!("{RADIO_HUB_SECRETS_VOLUME}:{RADIO_HUB_SECRETS_DIRECTORY}:rw"),
        format!("{RUNTIME_CONTROLLER_CONTROL_VOLUME}:{RUNTIME_CONTROLLER_CONTROL_DIRECTORY}:ro"),
    ]);
    let observed_binds = observed
        .host_config
        .binds
        .iter()
        .cloned()
        .collect::<BTreeSet<_>>();
    let expected_tmpfs = BTreeMap::from([
        ("/run".to_owned(), RADIO_HUB_TMPFS_OPTIONS.to_owned()),
        ("/tmp".to_owned(), RADIO_HUB_TMPFS_OPTIONS.to_owned()),
    ]);
    let expected_mounts = [
        (RADIO_HUB_STATE_VOLUME, RADIO_HUB_STATE_DIRECTORY, true),
        (RADIO_HUB_SECRETS_VOLUME, RADIO_HUB_SECRETS_DIRECTORY, true),
        (
            RUNTIME_CONTROLLER_CONTROL_VOLUME,
            RUNTIME_CONTROLLER_CONTROL_DIRECTORY,
            false,
        ),
    ];

    observed.host_config.binds.len() == expected_binds.len()
        && observed_binds == expected_binds
        && observed.host_config.tmpfs == expected_tmpfs
        && observed.mounts.len() == expected_mounts.len()
        && expected_mounts
            .iter()
            .all(|(name, destination, read_write)| {
                observed.mounts.iter().any(|mount| {
                    mount.kind == "volume"
                        && mount.name == *name
                        && !mount.source.is_empty()
                        && mount.destination == *destination
                        && mount.read_write == *read_write
                })
            })
}

fn provider_id(target: &DockerTarget) -> Result<Id, ProviderFailure> {
    Id::new(format!("docker-{}", &target.fingerprint().as_str()[7..31]))
        .map_err(|_| provider_contract())
}

fn digest_json(value: &impl Serialize) -> Result<Digest, ProviderFailure> {
    let value = serde_json::to_value(value).map_err(|_| provider_contract())?;
    Digest::of_json(&value).map_err(|_| provider_contract())
}

fn append_labels(arguments: &mut Vec<String>, labels: &BTreeMap<String, String>) {
    for (key, value) in labels {
        arguments.push("--label".to_owned());
        arguments.push(format!("{key}={value}"));
    }
}

fn volume_mount(volume_name: &str) -> String {
    format!("type=volume,src={volume_name},dst={WORKSPACE_PATH}")
}

fn codex_home_path(runtime_user: &Id) -> String {
    format!("/home/{runtime_user}/.codex")
}

fn codex_session_volume_mount(volume_name: &str, destination: &str) -> String {
    format!("type=volume,src={volume_name},dst={destination}")
}

fn private_engine_volume_mount(volume_name: &str, destination: &str) -> String {
    format!("type=volume,src={volume_name},dst={destination}")
}

fn host_engine_mount() -> String {
    format!("type=bind,src={HOST_ENGINE_SOURCE},dst={HOST_ENGINE_DESTINATION}")
}

fn projection_mount_argument(mount: &ProjectionMount) -> Option<String> {
    let source = docker_host_path_argument(mount.source_path())?;
    let mut value = format!(
        "type=bind,src={},dst={}",
        docker_mount_field(&source),
        docker_mount_field(mount.target_path())
    );
    if !mount.writable() {
        value.push_str(",readonly");
    }
    Some(value)
}

fn docker_mount_field(value: &str) -> String {
    if value.contains([',', '"']) {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value.to_owned()
    }
}

fn is_engine_environment(value: &str) -> bool {
    value.split_once('=').is_some_and(|(name, _)| {
        matches!(
            name.to_ascii_uppercase().as_str(),
            "DOCKER_HOST"
                | "DOCKER_CONTEXT"
                | "DOCKER_TLS"
                | "DOCKER_TLS_VERIFY"
                | "DOCKER_CERT_PATH"
                | "CONTAINER_HOST"
        )
    })
}

fn container_mounts_match(
    mounts: &[ContainerMount],
    volume_name: Option<&str>,
    codex_session_volume_name: Option<&str>,
    codex_home: &str,
    authority: &crate::DockerEngineAuthorityRequest,
    private_socket_volume: Option<&str>,
    projection_mounts: &[ProjectionMount],
) -> bool {
    if !storage_mount_matches(mounts, volume_name, WORKSPACE_PATH)
        || !storage_mount_matches(mounts, codex_session_volume_name, codex_home)
    {
        return false;
    }
    let host_mounts = mounts
        .iter()
        .filter(|mount| {
            mount.kind == "bind"
                && mount.source == HOST_ENGINE_SOURCE
                && mount.destination == HOST_ENGINE_DESTINATION
                && mount.read_write
        })
        .count();
    let host_count = match authority.host().access() {
        DockerHostEngineAccess::Deny => 0,
        DockerHostEngineAccess::Raw if host_mounts == 1 => 1,
        DockerHostEngineAccess::Raw => return false,
    };
    let private_count = match (authority.private().access(), private_socket_volume) {
        (DockerPrivateEngineAccess::Deny, None) => 0,
        (DockerPrivateEngineAccess::Allow, Some(volume))
            if mounts
                .iter()
                .filter(|mount| {
                    mount.kind == "volume"
                        && mount.name == volume
                        && mount.destination == PRIVATE_ENGINE_PRIMARY_DIRECTORY
                        && mount.read_write
                })
                .count()
                == 1 =>
        {
            1
        }
        _ => return false,
    };
    let projections_match = projection_mounts.iter().all(|expected| {
        mounts
            .iter()
            .filter(|mount| {
                mount.kind == "bind"
                    && host_mount_source_matches(&mount.source, expected.source_path())
                    && mount.destination == expected.target_path()
                    && mount.read_write == expected.writable()
            })
            .count()
            == 1
    });
    projections_match
        && mounts.len()
            == usize::from(volume_name.is_some())
                + usize::from(codex_session_volume_name.is_some())
                + host_count
                + private_count
                + projection_mounts.len()
}

fn storage_mount_matches(mounts: &[ContainerMount], volume: Option<&str>, path: &str) -> bool {
    let at_path: Vec<_> = mounts
        .iter()
        .filter(|mount| mount.destination == path)
        .collect();
    match (volume, at_path.as_slice()) {
        (None, []) => true,
        (Some(name), [mount]) => mount.kind == "volume" && mount.name == name && mount.read_write,
        _ => false,
    }
}

fn recorded_container_mounts_match(
    mounts: &[ContainerMount],
    volume_name: Option<&str>,
    codex_session_volume_name: Option<&str>,
    codex_home: &str,
    authority: &crate::DockerEngineAuthorityRequest,
    private_socket_volume: Option<&str>,
    projection_mounts: &[DockerProjectionMountRecord],
) -> bool {
    if !storage_mount_matches(mounts, volume_name, WORKSPACE_PATH)
        || !storage_mount_matches(mounts, codex_session_volume_name, codex_home)
    {
        return false;
    }
    let host_count = match authority.host().access() {
        DockerHostEngineAccess::Deny => 0,
        DockerHostEngineAccess::Raw
            if mounts
                .iter()
                .filter(|mount| {
                    mount.kind == "bind"
                        && mount.source == HOST_ENGINE_SOURCE
                        && mount.destination == HOST_ENGINE_DESTINATION
                        && mount.read_write
                })
                .count()
                == 1 =>
        {
            1
        }
        DockerHostEngineAccess::Raw => return false,
    };
    let private_count = match (authority.private().access(), private_socket_volume) {
        (DockerPrivateEngineAccess::Deny, None) => 0,
        (DockerPrivateEngineAccess::Allow, Some(volume))
            if mounts
                .iter()
                .filter(|mount| {
                    mount.kind == "volume"
                        && mount.name == volume
                        && mount.destination == PRIVATE_ENGINE_PRIMARY_DIRECTORY
                        && mount.read_write
                })
                .count()
                == 1 =>
        {
            1
        }
        _ => return false,
    };
    let projections_match = projection_mounts.iter().all(|expected| {
        mounts
            .iter()
            .filter(|mount| {
                mount.kind == "bind"
                    && Digest::of_text(&normalized_host_mount_source(&mount.source))
                        == expected.source_path_digest
                    && mount.destination == expected.target_path
                    && mount.read_write == expected.writable
            })
            .count()
            == 1
    });
    projections_match
        && mounts.len()
            == usize::from(volume_name.is_some())
                + usize::from(codex_session_volume_name.is_some())
                + host_count
                + private_count
                + projection_mounts.len()
}

fn host_mount_source_matches(observed: &str, expected: &Path) -> bool {
    docker_host_path_argument(expected).is_some_and(|expected| {
        normalized_host_mount_source(observed) == normalized_host_mount_source(&expected)
    })
}

fn normalized_host_mount_source(value: &str) -> String {
    let value = docker_host_path_argument(Path::new(value)).unwrap_or_else(|| value.to_owned());
    let bytes = value.as_bytes();
    if bytes.len() >= 2 && bytes[1] == b':' && bytes[0].is_ascii_alphabetic() {
        return format!(
            "{}{}",
            char::from(bytes[0].to_ascii_lowercase()),
            &value[1..]
        );
    }
    value
}

fn projection_environment_matches(observed: &[String], expected: &[ProjectionEnvironment]) -> bool {
    expected.iter().all(|binding| {
        observed
            .iter()
            .filter(|value| {
                value.split_once('=').is_some_and(|(name, value)| {
                    name == binding.name()
                        && binding.expose(|expected| expected.as_bytes() == value.as_bytes())
                })
            })
            .count()
            == 1
    })
}

fn recorded_projection_environment_matches(
    observed: &[String],
    expected: &[DockerProjectionEnvironmentRecord],
) -> bool {
    expected.iter().all(|binding| {
        observed
            .iter()
            .filter(|value| {
                value.split_once('=').is_some_and(|(name, value)| {
                    name == binding.name
                        && Digest::of_bytes(value.as_bytes()) == binding.value_digest
                })
            })
            .count()
            == 1
    })
}

fn private_engine_mounts_match(
    mounts: &[ContainerMount],
    state_volume: &str,
    socket_volume: &str,
) -> bool {
    mounts.len() == 3
        && mounts
            .iter()
            .filter(|mount| {
                mount.kind == "volume"
                    && mount.name == state_volume
                    && mount.destination == PRIVATE_ENGINE_STATE_DIRECTORY
                    && mount.read_write
            })
            .count()
            == 1
        && mounts
            .iter()
            .filter(|mount| {
                mount.kind == "tmpfs"
                    && mount.destination == PRIVATE_ENGINE_UNUSED_ROOTFUL_DIRECTORY
                    && mount.read_write
            })
            .count()
            == 1
        && mounts
            .iter()
            .filter(|mount| {
                mount.kind == "volume"
                    && mount.name == socket_volume
                    && mount.destination == PRIVATE_ENGINE_RUNTIME_DIRECTORY
                    && mount.read_write
            })
            .count()
            == 1
}

fn expected_engine_environment(
    authority: &crate::DockerEngineAuthorityRequest,
) -> &'static [&'static str] {
    if authority.private().access() == DockerPrivateEngineAccess::Allow {
        &[PRIVATE_ENGINE_ENVIRONMENT]
    } else if authority.host().access() == DockerHostEngineAccess::Raw {
        &[HOST_ENGINE_ENVIRONMENT]
    } else {
        &[]
    }
}

fn container_engine_authority_matches(
    observed: &ContainerObservation,
    authority: &crate::DockerEngineAuthorityRequest,
) -> bool {
    let engine_environment = observed
        .config
        .env
        .iter()
        .filter(|value| is_engine_environment(value))
        .map(String::as_str)
        .collect::<Vec<_>>();
    let group_matches = if authority.host().access() == DockerHostEngineAccess::Raw {
        observed.host_config.group_add == ["0"]
    } else {
        observed.host_config.group_add.is_empty()
    };
    engine_environment == expected_engine_environment(authority) && group_matches
}

fn recorded_matches_network(
    recorded: &DockerResourceSet,
    observed: &NetworkObservation,
    target: &DockerTarget,
) -> bool {
    let (Some(name), Some(recorded_proof)) = (&recorded.network_name, &recorded.network_ownership)
    else {
        return false;
    };
    let ownership_matches = if recorded.network_access == DockerNetworkAccess::Unrestricted {
        [
            (LABEL_OWNER, recorded.owner_id.as_str()),
            (LABEL_ENVIRONMENT, recorded.environment_id.as_str()),
            (LABEL_WORKSPACE, recorded.workspace_id.as_str()),
            (LABEL_NONCE, recorded.creation_nonce.as_str()),
            (LABEL_TARGET, target.fingerprint().as_str()),
            (LABEL_RESOURCE_KIND, "environment-network"),
        ]
        .iter()
        .all(|(key, value)| {
            observed
                .labels
                .get(*key)
                .is_some_and(|actual| actual == value)
        })
    } else {
        recorded_labels_match(recorded, &observed.labels, target, "environment-network")
    };
    let policy_matches = match recorded.network_access {
        DockerNetworkAccess::Isolated => observed
            .labels
            .get(LABEL_NETWORK_POLICY)
            .is_some_and(|value| Digest::try_from(value.clone()).is_ok()),
        DockerNetworkAccess::Unrestricted => !observed.labels.contains_key(LABEL_NETWORK_POLICY),
    };
    if &observed.name != name
        || observed.driver != "bridge"
        || observed.internal
        || !observed.has_owned_subnet_for(name)
        || !ownership_matches
        || !policy_matches
    {
        return false;
    }
    let proof = ownership_proof(
        &provider_id(target).expect("validated target"),
        name,
        &observed.labels,
    );
    require_exact_ownership(recorded_proof, &proof).is_ok()
}

fn recorded_radio_control_resources_match(
    recorded: &DockerResourceSet,
    primary: &ContainerObservation,
    network: &NetworkObservation,
    target: &DockerTarget,
) -> bool {
    let Some(primary_members) = network.exact_primary_member_count(primary, &network.name) else {
        return false;
    };
    let hub_members = network
        .containers
        .values()
        .filter(|member| member.name == RADIO_HUB_CONTAINER)
        .count();
    PrivateControlIngress::radio_hub_ssh()
        .is_ok_and(|expected| recorded.private_control_ingress.as_ref() == Some(&expected))
        && recorded_matches_container(recorded, primary, target)
        && recorded_matches_network(recorded, network, target)
        && hub_members <= 1
        && network.containers.len() == primary_members + hub_members
}

fn missing_recorded_radio_control_primary_is_stale(
    recorded: &DockerResourceSet,
    network: &NetworkObservation,
    target: &DockerTarget,
) -> bool {
    recorded_matches_network(recorded, network, target)
}

fn publication_argument(
    publication: &spacesuit_core::network_control::RequestedPublication,
) -> String {
    let address = match &publication.requested_host_address {
        IpAddress::Ipv4 { address } => address.to_string(),
        IpAddress::Ipv6 { address } => format!("[{address}]"),
    };
    let host_port = publication
        .requested_host_port
        .map_or_else(String::new, |port| port.to_string());
    let protocol = match publication.protocol {
        PublicationProtocol::Tcp => "tcp",
        PublicationProtocol::Udp => "udp",
    };
    format!(
        "{address}:{host_port}:{}/{protocol}",
        publication.environment_port
    )
}

fn desktop_ssh_endpoint(
    resources: &DockerResourceSet,
    publication: &RequestedPublication,
    observed: &ContainerObservation,
) -> Result<DockerDesktopSshEndpoint, ProviderFailure> {
    if publication.protocol != PublicationProtocol::Tcp
        || !publication.requested_host_address.is_loopback()
    {
        return Err(provider_contract());
    }
    let key = format!("{}/tcp", publication.environment_port);
    let Some(Some(bindings)) = observed.network_settings.ports.get(&key) else {
        return Err(provider_contract());
    };
    let [binding] = bindings.as_slice() else {
        return Err(provider_contract());
    };
    if !binding_address_matches(&binding.host_ip, &publication.requested_host_address) {
        return Err(provider_contract());
    }
    let host_port = binding
        .host_port
        .parse::<u16>()
        .ok()
        .filter(|port| *port != 0)
        .ok_or_else(provider_contract)?;
    let host_address = match &publication.requested_host_address {
        IpAddress::Ipv4 { address } => address.to_string(),
        IpAddress::Ipv6 { address } => address.to_string(),
    };
    Ok(DockerDesktopSshEndpoint {
        host_address,
        host_port,
        runtime_user: resources.runtime_user.clone(),
    })
}

pub(crate) use spacesuit_core::runtime_control::normalize_ed25519_public_key;

fn restricted_radio_authorized_key(
    resources: &DockerResourceSet,
    process: &AppServerProcess,
    environment_generation: u64,
    public_key: &str,
    hub_source_ipv4: std::net::Ipv4Addr,
) -> Option<String> {
    if environment_generation == 0
        || !process.running
        || process.process_generation == 0
        || process.primary_container_id != resources.container_ownership.resource_id
        || !process.socket_path.starts_with(APP_SERVER_ROOT)
        || normalize_ed25519_public_key(public_key.as_bytes()).as_deref() != Some(public_key)
    {
        return None;
    }
    let generation = environment_generation.to_string();
    let arguments = [
        AGENT_SESSION_PATH,
        "--project-id",
        resources.owner_id.as_str(),
        "--environment-id",
        resources.environment_id.as_str(),
        "--app-server-id",
        process.app_server_instance_id.as_str(),
        "--environment-generation",
        generation.as_str(),
        "--app-server-socket",
        process.socket_path.as_str(),
        "--inbox-root",
        RADIO_ATTACHMENT_ROOT.trim_end_matches('/'),
        "--outbox-root",
        RADIO_RESULT_ROOT.trim_end_matches('/'),
    ];
    let command = arguments
        .into_iter()
        .map(restricted_ssh_command_word)
        .collect::<Option<Vec<_>>>()?
        .join(" ");
    Some(format!(
        "from=\"{hub_source_ipv4}\",restrict,command=\"{command}\" {public_key}"
    ))
}

fn restricted_ssh_command_word(value: &str) -> Option<&str> {
    (!value.is_empty()
        && value.len() <= 4096
        && value.bytes().all(|byte| {
            byte.is_ascii_alphanumeric() || matches!(byte, b'/' | b'.' | b'_' | b'-' | b':')
        }))
    .then_some(value)
}

fn ssh_keyscan_contains(output: &str, expected: &str) -> bool {
    output.lines().any(|line| {
        let mut fields = line.split_ascii_whitespace();
        let Some(_host) = fields.next() else {
            return false;
        };
        let (Some(key_type), Some(encoded)) = (fields.next(), fields.next()) else {
            return false;
        };
        normalize_ed25519_public_key(format!("{key_type} {encoded}").as_bytes()).as_deref()
            == Some(expected)
    })
}

fn requested_port_bindings_match(
    requested: &[spacesuit_core::network_control::RequestedPublication],
    observed: &BTreeMap<String, Option<Vec<ObservedPortBinding>>>,
) -> bool {
    if requested.len() != observed.len() {
        return false;
    }
    requested.iter().all(|publication| {
        let protocol = match publication.protocol {
            PublicationProtocol::Tcp => "tcp",
            PublicationProtocol::Udp => "udp",
        };
        let key = format!("{}/{protocol}", publication.environment_port);
        let Some(Some(bindings)) = observed.get(&key) else {
            return false;
        };
        bindings.len() == 1
            && binding_address_matches(&bindings[0].host_ip, &publication.requested_host_address)
            && publication.requested_host_port.is_none_or(|expected| {
                bindings[0]
                    .host_port
                    .parse::<u16>()
                    .is_ok_and(|actual| actual == expected)
            })
    })
}

fn binding_address_matches(observed: &str, expected: &IpAddress) -> bool {
    match expected {
        IpAddress::Ipv4 { address } => observed.parse::<std::net::Ipv4Addr>() == Ok(*address),
        IpAddress::Ipv6 { address } => observed.parse::<std::net::Ipv6Addr>() == Ok(*address),
    }
}

fn projection_receipt(
    resources: &DockerResourceSet,
    published: PublishedProjection,
) -> Result<MaterializationReceipt, ProviderFailure> {
    let PublishedProjection {
        projection_id,
        target_claim_id_digest,
        target_path,
        source_version,
    } = published;
    let target_id = derived_id(
        "projection-target",
        &json!({
            "containerId": resources.container_ownership.resource_id,
            "targetPath": target_path,
        }),
    )?;
    let result_ref = OpaqueHandle::from_binding(&json!({
        "projectionId": projection_id,
        "targetClaimIdDigest": target_claim_id_digest,
        "sourceVersion": source_version,
        "containerIdDigest": Digest::of_text(resources.container_ownership.resource_id.as_str()),
    }))
    .map_err(|_| provider_contract())?;
    let receipt_id = derived_id(
        "projection-receipt",
        &json!({
            "projectionId": projection_id,
            "targetId": target_id,
            "resultRef": result_ref,
            "sourceVersion": source_version,
        }),
    )?;
    Ok(MaterializationReceipt::new(
        receipt_id,
        projection_id,
        target_id,
        result_ref,
        Timestamp::now().to_string(),
        derived_id("ownership", &resources.container_ownership)?,
    ))
}

fn safe_absolute_container_path(path: &str) -> bool {
    path.starts_with('/')
        && path != "/"
        && !path.ends_with('/')
        && path.len() <= 4096
        && !path.chars().any(char::is_control)
        && !path
            .split('/')
            .any(|component| component == "." || component == "..")
}

fn absolute_path_ancestors(path: &str) -> Option<Vec<String>> {
    if !safe_absolute_container_path(path) {
        return None;
    }
    let mut current = String::new();
    let mut ancestors = Vec::new();
    for component in path.split('/').filter(|component| !component.is_empty()) {
        current.push('/');
        current.push_str(component);
        ancestors.push(current.clone());
    }
    Some(ancestors)
}

fn runtime_home_path(resources: &DockerResourceSet, path: &str) -> bool {
    safe_absolute_container_path(path)
        && path.starts_with(&format!("/home/{}/", resources.runtime_user.as_str()))
}

fn radio_attachment_path(path: &str) -> bool {
    let Some(component) = path.strip_prefix(RADIO_ATTACHMENT_ROOT) else {
        return false;
    };
    component.len() == 64
        && component
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
}

fn radio_result_path(path: &str) -> bool {
    let Some(component) = path.strip_prefix(RADIO_RESULT_ROOT) else {
        return false;
    };
    component.len() == 64
        && component
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
}

fn radio_result_child_path(root: &str, path: &str) -> bool {
    path.strip_prefix(root)
        .and_then(|value| value.strip_prefix('/'))
        .is_some_and(|component| {
            !component.is_empty()
                && !component.contains(['/', '\\', '\0'])
                && component != "."
                && component != ".."
        })
}

fn parse_runtime_user_id(bytes: &[u8]) -> Result<u64, ProviderFailure> {
    let value = std::str::from_utf8(trim_ascii(bytes)).map_err(|_| provider_contract())?;
    if value.is_empty() || !value.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(provider_contract());
    }
    value.parse::<u64>().map_err(|_| provider_contract())
}

fn parse_result_names(bytes: &[u8]) -> Result<Vec<String>, ProviderFailure> {
    if bytes.is_empty() {
        return Ok(Vec::new());
    }
    if bytes.last() != Some(&0) {
        return Err(provider_contract());
    }
    let mut names = Vec::new();
    for value in bytes[..bytes.len() - 1].split(|byte| *byte == 0) {
        let name = std::str::from_utf8(value).map_err(|_| provider_contract())?;
        if !(1..=255).contains(&value.len())
            || name.chars().any(char::is_control)
            || name.contains(['/', '\\'])
            || matches!(name, "." | "..")
        {
            return Err(provider_contract());
        }
        names.push(name.to_owned());
    }
    let unique = names.iter().collect::<BTreeSet<_>>();
    if unique.len() != names.len() {
        return Err(provider_contract());
    }
    Ok(names)
}

fn parse_result_file_stat(bytes: &[u8]) -> Result<DockerResultFileStat, ProviderFailure> {
    let value = std::str::from_utf8(trim_ascii(bytes)).map_err(|_| provider_contract())?;
    let fields = value.split('|').collect::<Vec<_>>();
    if fields.len() != 9 || fields.iter().any(|field| field.is_empty()) {
        return Err(provider_contract());
    }
    Ok(DockerResultFileStat {
        byte_length: fields[0].parse().map_err(|_| provider_contract())?,
        device: fields[1].parse().map_err(|_| provider_contract())?,
        inode: fields[2].parse().map_err(|_| provider_contract())?,
        links: fields[3].parse().map_err(|_| provider_contract())?,
        uid: fields[4].parse().map_err(|_| provider_contract())?,
        gid: fields[5].parse().map_err(|_| provider_contract())?,
        mode: u32::from_str_radix(fields[6], 16).map_err(|_| provider_contract())?,
        modified: fields[7].to_owned(),
        changed: fields[8].to_owned(),
    })
}

fn append_context_u32(output: &mut Vec<u8>, value: usize) -> Result<(), ProviderFailure> {
    let value = u32::try_from(value).map_err(|_| provider_contract())?;
    output.extend_from_slice(&value.to_be_bytes());
    Ok(())
}

fn append_context_text(output: &mut Vec<u8>, value: &str) -> Result<(), ProviderFailure> {
    append_context_u32(output, value.len())?;
    output.extend_from_slice(value.as_bytes());
    Ok(())
}

fn parse_context_assignments(
    bytes: &[u8],
    expected: usize,
) -> Result<Vec<ContextAssignment>, ProviderFailure> {
    if expected == 0 {
        return if trim_ascii(bytes).is_empty() {
            Ok(Vec::new())
        } else {
            Err(provider_contract())
        };
    }
    let text = std::str::from_utf8(bytes).map_err(|_| provider_contract())?;
    let mut assignments = Vec::with_capacity(expected);
    let mut keys = BTreeSet::new();
    let mut targets = BTreeSet::new();
    for line in text.lines() {
        let fields = line.split('\t').collect::<Vec<_>>();
        if fields.len() != 3
            || !valid_lower_hex(fields[0], 64)
            || !safe_context_preferred_name(fields[1])
            || !(valid_lower_hex(fields[2], 40) || valid_lower_hex(fields[2], 64))
            || !keys.insert(fields[0])
            || !targets.insert(fields[1])
        {
            return Err(provider_contract());
        }
        assignments.push(ContextAssignment {
            source_identity: Digest::try_from(format!("sha256:{}", fields[0]))
                .map_err(|_| provider_contract())?,
            target: fields[1].to_owned(),
        });
    }
    if assignments.len() == expected {
        Ok(assignments)
    } else {
        Err(provider_contract())
    }
}

fn safe_context_preferred_name(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 240
        && !value.starts_with('.')
        && !matches!(value, "." | "..")
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
}

fn valid_lower_hex(value: &str, length: usize) -> bool {
    value.len() == length
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

fn strings<'a>(values: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    values.into_iter().map(str::to_owned).collect()
}

fn lfs_git_arguments<'a>(values: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    let mut arguments = strings([
        "-c",
        "filter.lfs.process=git-lfs filter-process",
        "-c",
        "filter.lfs.required=true",
        "-c",
        "filter.lfs.clean=git-lfs clean -- %f",
        "-c",
        "filter.lfs.smudge=git-lfs smudge --skip -- %f",
    ]);
    arguments.extend(values.into_iter().map(str::to_owned));
    arguments
}

fn random_suffix() -> Result<String, ProviderFailure> {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut bytes = [0_u8; 16];
    getrandom::getrandom(&mut bytes).map_err(|_| provider_contract())?;
    let mut encoded = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        encoded.push(char::from(HEX[usize::from(byte >> 4)]));
        encoded.push(char::from(HEX[usize::from(byte & 0x0f)]));
    }
    Ok(encoded)
}

fn derived_id(prefix: &str, binding: &impl Serialize) -> Result<Id, ProviderFailure> {
    let digest = Digest::of_json(&json!({"binding": binding})).map_err(|_| provider_contract())?;
    Id::new(format!("{prefix}-{}", &digest.as_str()[7..39])).map_err(|_| provider_contract())
}

fn trim_ascii(mut bytes: &[u8]) -> &[u8] {
    while bytes.first().is_some_and(u8::is_ascii_whitespace) {
        bytes = &bytes[1..];
    }
    while bytes.last().is_some_and(u8::is_ascii_whitespace) {
        bytes = &bytes[..bytes.len() - 1];
    }
    bytes
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct ObservedAppServer {
    pid: u32,
    socket_path: String,
}

fn app_server_socket(request: &AppServerRequest) -> String {
    let identity = Digest::of_text(request.instance_id.as_str());
    format!(
        "{APP_SERVER_ROOT}/{}-{}.sock",
        &identity.as_str()[7..23],
        request.process_generation
    )
}

fn app_server_socket_generation(instance_id: &Id, socket: &str) -> Option<u64> {
    let identity = Digest::of_text(instance_id.as_str());
    let prefix = format!("{APP_SERVER_ROOT}/{}-", &identity.as_str()[7..23]);
    let value = socket.strip_prefix(&prefix)?.strip_suffix(".sock")?;
    let generation = value.parse::<u64>().ok()?;
    (generation > 0 && generation.to_string() == value).then_some(generation)
}

// Read kernel metadata without opening a session, inspecting credentials, or
// changing the process. Recheck PID lifetimes and identities after the socket
// snapshot so process exit/reuse cannot turn a mixed observation into proof.
const APP_SERVER_PROXY_OBSERVATION_SCRIPT: &str = r#"set -eu
runtime=$(/usr/bin/readlink -f -- "$1")
proxy=$2
listener=$3
socket=$4
resolved_socket=$(/usr/bin/readlink -f -- "$socket")
start_time() {
    /usr/bin/awk '{ sub(/^.*\) /, ""); print $20 }' "/proc/$1/stat"
}
check_processes() {
    test "$runtime" = "$(/usr/bin/readlink -f -- "$1")"
    test "$resolved_socket" = "$(/usr/bin/readlink -f -- "$socket")"
    test -S "$resolved_socket"
    test "/proc/$proxy/exe" -ef "$runtime"
    test "/proc/$listener/exe" -ef "$runtime"
    test "$(/usr/bin/stat -c %u -- "/proc/$proxy")" = "$(/usr/bin/id -u)"
    test "$(/usr/bin/stat -c %u -- "/proc/$listener")" = "$(/usr/bin/id -u)"
    test "$(/usr/bin/readlink -- "/proc/$proxy/exe")" = "$runtime"
    test "$(/usr/bin/readlink -- "/proc/$listener/exe")" = "$runtime"
    test "$(/usr/bin/tr '\000' '\n' <"/proc/$proxy/cmdline")" = "$(printf 'codex\napp-server\nproxy')"
    test "$(/usr/bin/tr '\000' '\n' <"/proc/$listener/cmdline")" = "$(printf '%s\napp-server\n--listen\nunix://%s' "$1" "$socket")"
}
proxy_start=$(start_time "$proxy")
listener_start=$(start_time "$listener")
case "$proxy_start:$listener_start" in *[!0-9:]*|:*|*:) exit 1;; esac
check_processes "$1"
peers=$(/usr/bin/ss -Hxnp)
check_processes "$1"
test "$proxy_start" = "$(start_time "$proxy")"
test "$listener_start" = "$(start_time "$listener")"
printf '%s\n' "$resolved_socket" "$peers"
"#;

fn app_server_proxy_peer_matches(
    output: &[u8],
    proxy_pid: u32,
    listener: &ObservedAppServer,
) -> bool {
    let Ok(output) = std::str::from_utf8(output) else {
        return false;
    };
    let Some((resolved_socket, peers)) = output.split_once('\n') else {
        return false;
    };
    if !resolved_socket.starts_with('/') || resolved_socket.chars().any(char::is_control) {
        return false;
    }
    let sockets = peers
        .lines()
        .filter_map(|line| {
            let fields = line.split_ascii_whitespace().collect::<Vec<_>>();
            if fields.len() != 9 || fields[0] != "u_str" || fields[1] != "ESTAB" {
                return None;
            }
            let inode = fields[5].parse::<u64>().ok().filter(|inode| *inode > 0)?;
            let peer = fields[7].parse::<u64>().ok().filter(|inode| *inode > 0)?;
            let owner = fields[8]
                .strip_prefix("users:((\"codex\",pid=")?
                .strip_suffix("))")?;
            let (pid, fd) = owner.split_once(",fd=")?;
            let pid = pid.parse::<u32>().ok().filter(|pid| *pid > 0)?;
            fd.parse::<u32>().ok()?;
            Some((fields[4], inode, peer, pid))
        })
        .collect::<Vec<_>>();
    sockets.iter().any(|&(path, inode, peer, pid)| {
        path == "*"
            && pid == proxy_pid
            && sockets.iter().any(|&(path, other_inode, other_peer, pid)| {
                path == resolved_socket
                    && pid == listener.pid
                    && other_inode == peer
                    && other_peer == inode
            })
    })
}

fn parse_app_servers(output: &[u8]) -> Result<(Vec<ObservedAppServer>, Vec<u32>), ()> {
    let output = std::str::from_utf8(output).map_err(|_| ())?;
    let mut observed = Vec::new();
    let mut proxies = Vec::new();
    for line in output.lines() {
        let mut fields = line.trim().splitn(2, char::is_whitespace);
        let Some(pid) = fields.next().and_then(|value| value.parse::<u32>().ok()) else {
            continue;
        };
        let arguments = fields.next().unwrap_or_default();
        let tokens = arguments.split_ascii_whitespace().collect::<Vec<_>>();
        if tokens == ["codex", "app-server", "proxy"] {
            proxies.push(pid);
            continue;
        }
        if tokens.first().copied() != Some(CODEX_INSTALL_PATH)
            || tokens.get(1).copied() != Some("app-server")
        {
            if tokens.windows(2).any(|pair| {
                (pair[0] == "codex" || pair[0].ends_with("/codex")) && pair[1] == "app-server"
            }) {
                return Err(());
            }
            continue;
        }
        if tokens.len() == 5
            && tokens[2] == "proxy"
            && tokens[3] == "--sock"
            && is_managed_app_server_socket(tokens[4])
        {
            continue;
        }
        if tokens.len() != 4 || tokens[2] != "--listen" {
            return Err(());
        }
        let socket_path = tokens
            .get(3)
            .and_then(|value| value.strip_prefix("unix://"))
            .filter(|value| is_managed_app_server_socket(value))
            .ok_or(())?;
        observed.push(ObservedAppServer {
            pid,
            socket_path: socket_path.to_owned(),
        });
    }
    Ok((observed, proxies))
}

fn is_managed_app_server_socket(path: &str) -> bool {
    path.strip_prefix(APP_SERVER_ROOT)
        .and_then(|suffix| suffix.strip_prefix('/'))
        .is_some_and(|name| {
            name.ends_with(".sock") && !name.contains('/') && !name.chars().any(char::is_control)
        })
}

pub(super) fn digest_file(path: &Path) -> Result<Digest, ()> {
    let mut file = File::open(path).map_err(|_| ())?;
    let mut hasher = Sha256::new();
    let mut buffer = [0_u8; 64 * 1024];
    loop {
        let count = file.read(&mut buffer).map_err(|_| ())?;
        if count == 0 {
            break;
        }
        hasher.update(&buffer[..count]);
    }
    let bytes = hasher.finalize();
    let mut value = String::with_capacity(71);
    value.push_str("sha256:");
    for byte in bytes {
        use std::fmt::Write as _;
        write!(&mut value, "{byte:02x}").map_err(|_| ())?;
    }
    Digest::try_from(value).map_err(|_| ())
}

fn ordinary_fact(value: &str) -> bool {
    !value.is_empty() && value.len() <= 256 && !value.chars().any(char::is_control)
}

fn parse_snapshotter(driver_status: &[Vec<String>]) -> Result<Option<String>, ProviderFailure> {
    let mut snapshotter = None;
    for row in driver_status {
        if row.len() != 2 || row.iter().any(|value| !ordinary_fact(value)) {
            return Err(provider_contract());
        }
        if row[0].eq_ignore_ascii_case("driver-type")
            && snapshotter.replace(row[1].clone()).is_some()
        {
            return Err(provider_contract());
        }
    }
    Ok(snapshotter)
}

fn engine_info_matches_private_plan(
    info: &EngineInfo,
    plan: &DockerPrivateEnginePlan,
) -> Result<bool, ProviderFailure> {
    let rootless = info.security_options.as_deref().is_some_and(|options| {
        options.iter().any(|option| {
            option
                .split(',')
                .any(|field| field.eq_ignore_ascii_case("name=rootless"))
        })
    });
    let snapshotter = parse_snapshotter(info.driver_status.as_deref().unwrap_or_default())?;
    Ok(plan.validate().is_ok()
        && plan.daemon_mode == DockerDaemonMode::Rootless
        && rootless
        && ordinary_fact(&info.server_version)
        && info.os_type.eq_ignore_ascii_case("linux")
        && ordinary_fact(&info.operating_system)
        && normalize_engine_architecture(&info.architecture).is_some()
        && info.driver == plan.storage_driver
        && snapshotter == plan.snapshotter)
}

fn workspace_lifecycle_matches(resources: &DockerResourceSet, running: bool) -> bool {
    resources.running == running
        && resources
            .private_engine
            .as_ref()
            .is_none_or(|engine| engine.running == running)
}

fn recorded_proxy_target_matches(
    resources: &DockerResourceSet,
    process: &AppServerProcess,
    target: &DockerTarget,
) -> bool {
    let expected_provider = provider_id(target).ok();
    resources.target_fingerprint == *target.fingerprint()
        && resources.engine_authority.validate_for(target).is_ok()
        && resources.engine_authority.private().access() == DockerPrivateEngineAccess::Deny
        && resources.network_access == DockerNetworkAccess::Unrestricted
        && resources.network_name.is_some()
        && resources.network_ownership.is_some()
        && resources.private_engine.is_none()
        && workspace_lifecycle_matches(resources, true)
        && recorded_environment_container_name_matches(resources)
        && resources.container_ownership.owner_id == resources.owner_id
        && resources.container_ownership.creation_nonce == resources.creation_nonce
        && expected_provider
            .as_ref()
            .is_some_and(|provider| resources.container_ownership.provider_id == *provider)
        && process.running
        && process.process_generation != 0
        && process.pid.is_some_and(|pid| pid != 0)
        && process.primary_container_id == resources.container_ownership.resource_id
        && is_managed_app_server_socket(&process.socket_path)
}

fn normalize_engine_architecture(value: &str) -> Option<&'static str> {
    match value.to_ascii_lowercase().as_str() {
        "amd64" | "x86_64" => Some("amd64"),
        "arm64" | "aarch64" => Some("arm64"),
        _ => None,
    }
}

fn docker_host_architecture(value: &str) -> Option<DockerHostArchitecture> {
    match normalize_engine_architecture(value)? {
        "amd64" => Some(DockerHostArchitecture::Amd64),
        "arm64" => Some(DockerHostArchitecture::Arm64),
        _ => None,
    }
}

fn same_engine_platform(
    version_os: &str,
    version_architecture: &str,
    info_os: &str,
    info_architecture: &str,
) -> bool {
    version_os.eq_ignore_ascii_case(info_os)
        && normalize_engine_architecture(version_architecture).is_some_and(|version| {
            normalize_engine_architecture(info_architecture).is_some_and(|info| version == info)
        })
}

/// The existing desktop target retains the endpoint selected by its native
/// owner, not the Unix socket used inside the Controller. In the supported
/// desktop matrix named-pipe targets are Windows; Unix targets are macOS.
/// Architecture comes from the observed engine, never the Controller binary.
fn logical_engine_host_cell(
    target: &DockerTarget,
    engine_architecture: &str,
) -> Result<(DockerHostOperatingSystem, DockerHostArchitecture), ProviderFailure> {
    let host = match (target.product(), target.endpoint_kind()) {
        (DockerProduct::DockerDesktop, crate::DockerEndpointKind::WindowsNamedPipe) => {
            DockerHostOperatingSystem::Windows
        }
        (_, crate::DockerEndpointKind::UnixSocket) => DockerHostOperatingSystem::Macos,
        _ => return Err(provider_contract()),
    };
    let architecture = match engine_architecture {
        "amd64" | "x86_64" => DockerHostArchitecture::Amd64,
        "arm64" | "aarch64" => DockerHostArchitecture::Arm64,
        _ => return Err(provider_contract()),
    };
    Ok((host, architecture))
}

fn native_host_cell() -> Result<(DockerHostOperatingSystem, DockerHostArchitecture), ProviderFailure>
{
    let operating_system = if cfg!(target_os = "windows") {
        DockerHostOperatingSystem::Windows
    } else if cfg!(target_os = "macos") {
        DockerHostOperatingSystem::Macos
    } else {
        return Err(provider_contract());
    };
    let architecture = if cfg!(target_arch = "x86_64") {
        DockerHostArchitecture::Amd64
    } else if cfg!(target_arch = "aarch64") {
        DockerHostArchitecture::Arm64
    } else {
        return Err(provider_contract());
    };
    Ok((operating_system, architecture))
}

fn target_product_matches(
    product: crate::DockerProduct,
    platform_name: &str,
    operating_system: &str,
) -> bool {
    let platform_name = platform_name.to_ascii_lowercase();
    match product {
        crate::DockerProduct::DockerDesktop => platform_name.contains("docker desktop"),
        crate::DockerProduct::OrbStack => {
            platform_name.contains("orbstack")
                || (platform_name == "docker engine - community"
                    && operating_system.eq_ignore_ascii_case("OrbStack"))
        }
    }
}

fn provider_contract() -> ProviderFailure {
    ProviderFailure {
        retryable: false,
        may_have_mutated: false,
    }
}

fn uncertain() -> ProviderFailure {
    ProviderFailure {
        retryable: false,
        may_have_mutated: true,
    }
}

fn observation_failure(issue: ObservationIssue) -> ProviderFailure {
    match issue {
        ObservationIssue::Mismatch => provider_contract(),
        ObservationIssue::Failure(failure) => failure,
    }
}

fn cleanup_uncertain(mut failure: ProviderFailure) -> ProviderFailure {
    failure.retryable = false;
    failure.may_have_mutated = true;
    failure
}

fn cleanup_failure(mut failure: ProviderFailure, already_mutated: bool) -> ProviderFailure {
    if already_mutated {
        failure = cleanup_uncertain(failure);
    }
    failure
}

fn require_fresh_ownership(
    target: &DockerTarget,
    resource_name: &str,
    labels: &BTreeMap<String, String>,
    recorded: &OwnershipProof,
) -> Result<(), ProviderFailure> {
    let exact = spacesuit_labels(labels);
    let owner_id = exact
        .get(LABEL_OWNER)
        .cloned()
        .ok_or_else(provider_contract)
        .and_then(|value| Id::new(value).map_err(|_| provider_contract()))?;
    let creation_nonce = exact
        .get(LABEL_NONCE)
        .cloned()
        .ok_or_else(provider_contract)
        .and_then(|value| Id::new(value).map_err(|_| provider_contract()))?;
    let observed = OwnershipProof {
        owner_id,
        resource_id: Id::new(resource_name).map_err(|_| provider_contract())?,
        provider_id: provider_id(target)?,
        creation_nonce,
        receipt_digest: Digest::of_json(&json!({
            "resourceName": resource_name,
            "labels": exact,
        }))
        .map_err(|_| provider_contract())?,
    };
    require_exact_ownership(recorded, &observed).map_err(|_| provider_contract())
}

enum ObservationIssue {
    Failure(ProviderFailure),
    Mismatch,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct ServerVersion {
    platform: ServerPlatform,
    version: String,
    api_version: String,
    #[serde(rename = "Os")]
    operating_system: String,
    #[serde(rename = "Arch")]
    architecture: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct ServerPlatform {
    name: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct EngineInfo {
    server_version: String,
    operating_system: String,
    #[serde(rename = "OSType")]
    os_type: String,
    architecture: String,
    driver: String,
    driver_status: Option<Vec<Vec<String>>>,
    security_options: Option<Vec<String>>,
    #[serde(default, deserialize_with = "null_default")]
    runtimes: BTreeMap<String, serde_json::Value>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct VolumeObservation {
    name: String,
    driver: String,
    #[serde(default, deserialize_with = "null_default")]
    labels: BTreeMap<String, String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct ContainerObservation {
    #[serde(default)]
    id: String,
    #[serde(default, rename = "Image")]
    image_id: String,
    name: String,
    config: ContainerConfig,
    host_config: ContainerHostConfig,
    mounts: Vec<ContainerMount>,
    state: ContainerState,
    network_settings: ContainerNetworkSettings,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct ContainerConfig {
    image: String,
    user: String,
    #[serde(default, deserialize_with = "null_default")]
    env: Vec<String>,
    #[serde(default, deserialize_with = "null_default")]
    entrypoint: Vec<String>,
    #[serde(default, deserialize_with = "null_default")]
    cmd: Vec<String>,
    #[serde(default, deserialize_with = "null_default")]
    labels: BTreeMap<String, String>,
    #[serde(default, deserialize_with = "null_default")]
    healthcheck: ContainerHealthcheck,
    #[serde(default)]
    open_stdin: bool,
    #[serde(default)]
    stdin_once: bool,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct ContainerHealthcheck {
    #[serde(default, deserialize_with = "null_default")]
    test: Vec<String>,
    #[serde(default)]
    interval: i64,
    #[serde(default)]
    timeout: i64,
    #[serde(default)]
    retries: u64,
    #[serde(default)]
    start_period: i64,
}

impl ContainerHealthcheck {
    fn is_exact_radio_hub(&self) -> bool {
        self.test
            == RADIO_HUB_HEALTHCHECK
                .into_iter()
                .chain(std::iter::once(RADIO_HUB_HEALTHCHECK_SOCKET))
                .collect::<Vec<_>>()
            && self.interval == 10_000_000_000
            && self.timeout == 3_000_000_000
            && self.retries == 3
            && self.start_period == 10_000_000_000
    }
}

impl ContainerConfig {
    fn has_exact_runtime_path(&self) -> bool {
        // Helpers inherit the immutable image's authored environment, but the
        // provider supplies no projected runtime environment to them. Custom
        // project images may therefore add variables while still requiring
        // exactly one usable executable-search path.
        self.env
            .iter()
            .filter(|value| value.starts_with("PATH=") && value.len() > "PATH=".len())
            .count()
            == 1
    }

    fn is_exact_admission_supervisor(
        &self,
        supervisor_identity_digest: &Digest,
        image: &crate::ContainerImage,
    ) -> bool {
        self.is_bound_admission_supervisor()
            && supervisor_identity_digest == &image.admission_supervisor_identity()
    }

    fn is_bound_admission_supervisor(&self) -> bool {
        self.user == "0"
            && self.entrypoint == ["/usr/bin/tini", "--"]
            && self.cmd == [ADMISSION_SUPERVISOR_PATH]
            && self.has_exact_runtime_path()
            && self.open_stdin
            && self.stdin_once
    }
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct ContainerHostConfig {
    network_mode: String,
    #[serde(default)]
    nano_cpus: i64,
    #[serde(default)]
    memory: i64,
    #[serde(default)]
    pids_limit: Option<i64>,
    #[serde(default, deserialize_with = "null_default")]
    storage_opt: BTreeMap<String, String>,
    #[serde(default)]
    privileged: bool,
    #[serde(default)]
    readonly_rootfs: bool,
    #[serde(default, deserialize_with = "null_default")]
    cap_add: Vec<String>,
    #[serde(default, deserialize_with = "null_default")]
    cap_drop: Vec<String>,
    #[serde(default, deserialize_with = "null_default")]
    group_add: Vec<String>,
    #[serde(default)]
    pid_mode: String,
    #[serde(default)]
    ipc_mode: String,
    #[serde(rename = "UTSMode", default)]
    uts_mode: String,
    #[serde(default)]
    userns_mode: String,
    #[serde(default)]
    cgroupns_mode: String,
    #[serde(default, deserialize_with = "null_default")]
    devices: Vec<serde_json::Value>,
    #[serde(default, deserialize_with = "null_default")]
    device_requests: Vec<ObservedDeviceRequest>,
    #[serde(default, deserialize_with = "null_default")]
    device_cgroup_rules: Vec<String>,
    #[serde(default, deserialize_with = "null_default")]
    binds: Vec<String>,
    #[serde(default, deserialize_with = "null_default")]
    tmpfs: BTreeMap<String, String>,
    #[serde(default, deserialize_with = "null_default")]
    links: Vec<String>,
    #[serde(default, deserialize_with = "null_default")]
    dns: Vec<String>,
    #[serde(default, deserialize_with = "null_default")]
    dns_options: Vec<String>,
    #[serde(default, deserialize_with = "null_default")]
    dns_search: Vec<String>,
    #[serde(default, deserialize_with = "null_default")]
    security_opt: Vec<String>,
    #[serde(default)]
    auto_remove: bool,
    #[serde(default)]
    restart_policy: ContainerRestartPolicy,
    #[serde(default, deserialize_with = "null_default")]
    extra_hosts: Vec<String>,
    #[serde(default, deserialize_with = "null_default")]
    port_bindings: BTreeMap<String, Option<Vec<ObservedPortBinding>>>,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct ObservedDeviceRequest {
    driver: String,
    #[serde(default)]
    count: i64,
    #[serde(rename = "DeviceIDs", default, deserialize_with = "null_default")]
    device_ids: Vec<String>,
    #[serde(default, deserialize_with = "null_default")]
    capabilities: Vec<Vec<String>>,
    #[serde(default, deserialize_with = "null_default")]
    options: BTreeMap<String, String>,
}

impl ContainerHostConfig {
    fn runtime_resources_match(&self, expected: Option<&ResourceLimits>) -> bool {
        let Some(expected) = expected else {
            return true;
        };
        let expected_nano_cpus = expected
            .cpu_milli
            .checked_mul(1_000_000)
            .and_then(|value| i64::try_from(value).ok());
        let expected_memory = i64::try_from(expected.memory_bytes).ok();
        let expected_processes = i64::try_from(expected.process_limit).ok();
        self.nano_cpus == expected_nano_cpus.unwrap_or(-1)
            && self.memory == expected_memory.unwrap_or(-1)
            && self.pids_limit == expected_processes
            && self.storage_opt
                == BTreeMap::from([("size".to_owned(), expected.storage_bytes.to_string())])
    }

    fn gpu_requests_match(&self, expected: &[DockerGpuIntent]) -> bool {
        if self.device_requests.len() != expected.len() {
            return false;
        }
        let mut matched = vec![false; self.device_requests.len()];
        expected.iter().all(|gpu| {
            self.device_requests
                .iter()
                .enumerate()
                .find(|(index, observed)| !matched[*index] && device_request_matches(observed, gpu))
                .is_some_and(|(index, _)| {
                    matched[index] = true;
                    true
                })
        })
    }

    fn is_restrictive_baseline(
        &self,
        expected_gpus: &[DockerGpuIntent],
        seccomp: &DockerSeccompIntent,
    ) -> bool {
        let mut intent = DockerRuntimeSecurityIntent::restrictive();
        intent.seccomp = seccomp.clone();
        !self.privileged
            && self.cap_add.is_empty()
            && self.cap_drop.len() == 1
            && self.cap_drop[0].eq_ignore_ascii_case("ALL")
            && !is_host_namespace(&self.pid_mode)
            && !is_host_namespace(&self.ipc_mode)
            && !is_host_namespace(&self.uts_mode)
            && !is_host_namespace(&self.userns_mode)
            && !is_host_namespace(&self.cgroupns_mode)
            && self.devices.is_empty()
            && self.gpu_requests_match(expected_gpus)
            && self.device_cgroup_rules.is_empty()
            && self.links.is_empty()
            && intent.is_restrictive()
            && normalized_security_options(&self.security_opt, false)
                == Some(expected_security_options(&intent))
            && !self.auto_remove
            && self.restart_policy.is_disabled()
    }

    fn runtime_security_matches(
        &self,
        intent: &DockerRuntimeSecurityIntent,
        expected_network_mode: &str,
    ) -> bool {
        let mut expected_capability_add = intent.capability_add.clone();
        if intent.sys_ptrace {
            expected_capability_add.insert("SYS_PTRACE".to_owned());
        }
        let Some(observed_capability_add) = normalized_capabilities(&self.cap_add) else {
            return false;
        };
        let Some(observed_capability_drop) = normalized_capabilities(&self.cap_drop) else {
            return false;
        };
        let expected_security_options = expected_security_options(intent);
        let Some(observed_security_options) =
            normalized_security_options(&self.security_opt, intent.privileged)
        else {
            return false;
        };
        self.network_mode == expected_network_mode
            && self.privileged == intent.privileged
            && !self.readonly_rootfs
            && observed_capability_add == expected_capability_add
            && observed_capability_drop == intent.capability_drop
            && is_host_namespace(&self.pid_mode)
                == intent.host_namespaces.contains(&DockerHostNamespace::Pid)
            && is_host_namespace(&self.ipc_mode)
                == intent.host_namespaces.contains(&DockerHostNamespace::Ipc)
            && is_host_namespace(&self.uts_mode)
                == intent.host_namespaces.contains(&DockerHostNamespace::Uts)
            && match intent.user_namespace {
                DockerUserNamespaceIntent::RuntimeDefault => !is_host_namespace(&self.userns_mode),
                DockerUserNamespaceIntent::Host => is_host_namespace(&self.userns_mode),
                DockerUserNamespaceIntent::Private => false,
            }
            && is_host_namespace(&self.cgroupns_mode)
                == intent
                    .host_namespaces
                    .contains(&DockerHostNamespace::Cgroup)
            && self.devices.is_empty()
            && self.device_cgroup_rules.is_empty()
            && self.links.is_empty()
            && observed_security_options == expected_security_options
            && !self.auto_remove
            && (self.restart_policy.is_disabled() || self.restart_policy.is_unless_stopped())
    }

    fn is_restricted_networked_primary(
        &self,
        expected_gpus: &[DockerGpuIntent],
        seccomp: &DockerSeccompIntent,
    ) -> bool {
        let host_gateway_is_exact = self.extra_hosts.len() == 1
            && self.extra_hosts[0]
                .strip_prefix(&format!("{HOST_GATEWAY_NAME}:"))
                .is_some_and(|address| {
                    address == "host-gateway" || address.parse::<std::net::IpAddr>().is_ok()
                });
        self.is_restrictive_baseline(expected_gpus, seccomp)
            && self.dns == [POLICY_RESOLVER_ADDRESS]
            && self.dns_options == ["attempts:1", "timeout:1"]
            && self.dns_search.is_empty()
            && host_gateway_is_exact
    }

    fn is_restricted_network_helper(&self) -> bool {
        !self.privileged
            && self.readonly_rootfs
            && self.cap_add.len() == 1
            && matches_capability(&self.cap_add[0], "NET_ADMIN")
            && self.cap_drop.len() == 1
            && self.cap_drop[0].eq_ignore_ascii_case("ALL")
            && !is_host_namespace(&self.pid_mode)
            && !is_host_namespace(&self.ipc_mode)
            && !is_host_namespace(&self.uts_mode)
            && !is_host_namespace(&self.userns_mode)
            && !is_host_namespace(&self.cgroupns_mode)
            && self.devices.is_empty()
            && self.device_requests.is_empty()
            && self.device_cgroup_rules.is_empty()
            && self.binds.is_empty()
            && self.links.is_empty()
            && self.dns.is_empty()
            && self.dns_options.is_empty()
            && self.dns_search.is_empty()
            && self.extra_hosts.is_empty()
            && self.port_bindings.is_empty()
            && self.security_opt.len() == 1
            && self.security_opt[0].eq_ignore_ascii_case("no-new-privileges")
            && !self.auto_remove
            && self.restart_policy.is_disabled()
    }

    fn is_restricted_network_probe(&self) -> bool {
        !self.privileged
            && self.readonly_rootfs
            && self.cap_add.is_empty()
            && self.cap_drop.len() == 1
            && self.cap_drop[0].eq_ignore_ascii_case("ALL")
            && !is_host_namespace(&self.pid_mode)
            && !is_host_namespace(&self.ipc_mode)
            && !is_host_namespace(&self.uts_mode)
            && !is_host_namespace(&self.userns_mode)
            && !is_host_namespace(&self.cgroupns_mode)
            && self.devices.is_empty()
            && self.device_requests.is_empty()
            && self.device_cgroup_rules.is_empty()
            && self.binds.is_empty()
            && self.links.is_empty()
            && self.dns.is_empty()
            && self.dns_options.is_empty()
            && self.dns_search.is_empty()
            && self.extra_hosts.is_empty()
            && self.port_bindings.is_empty()
            && self.security_opt.len() == 1
            && self.security_opt[0].eq_ignore_ascii_case("no-new-privileges")
            && !self.auto_remove
            && self.restart_policy.is_disabled()
    }

    fn is_exact_private_engine(&self, primary_container_id: &str) -> bool {
        self.network_mode == format!("container:{primary_container_id}")
            && self.privileged
            && !self.readonly_rootfs
            && self.group_add.is_empty()
            && !is_host_namespace(&self.pid_mode)
            && !is_host_namespace(&self.ipc_mode)
            && !is_host_namespace(&self.uts_mode)
            && !is_host_namespace(&self.userns_mode)
            && !is_host_namespace(&self.cgroupns_mode)
            && self.binds.is_empty()
            && self.links.is_empty()
            && self.dns.is_empty()
            && self.dns_options.is_empty()
            && self.dns_search.is_empty()
            && self.extra_hosts.is_empty()
            && self.port_bindings.is_empty()
            && self.security_opt.len() == 2
            && self
                .security_opt
                .iter()
                .any(|option| option == "seccomp=unconfined")
            && self
                .security_opt
                .iter()
                .any(|option| option == "label=disable")
            && !self.auto_remove
            && self.restart_policy.is_disabled()
    }
}

fn normalized_capabilities(values: &[String]) -> Option<BTreeSet<String>> {
    let normalized = values
        .iter()
        .map(|value| {
            value
                .strip_prefix("CAP_")
                .unwrap_or(value)
                .to_ascii_uppercase()
        })
        .collect::<BTreeSet<_>>();
    (normalized.len() == values.len()).then_some(normalized)
}

fn device_request_matches(observed: &ObservedDeviceRequest, expected: &DockerGpuIntent) -> bool {
    if observed.driver != "nvidia" || !observed.options.is_empty() {
        return false;
    }
    let selection_matches = match &expected.selection {
        crate::DockerGpuSelection::All => observed.count == -1 && observed.device_ids.is_empty(),
        crate::DockerGpuSelection::Specific { device_handles } => {
            observed.count == 0
                && observed.device_ids == device_handles.iter().cloned().collect::<Vec<_>>()
        }
    };
    let mut expected_functions = expected
        .functions
        .iter()
        .map(|function| {
            match function {
                crate::DockerGpuFunction::Compute => "compute",
                crate::DockerGpuFunction::Utility => "utility",
                crate::DockerGpuFunction::Graphics => "graphics",
                crate::DockerGpuFunction::Video => "video",
                crate::DockerGpuFunction::Display => "display",
            }
            .to_owned()
        })
        .collect::<BTreeSet<_>>();
    expected_functions.insert("gpu".to_owned());
    selection_matches
        && observed.capabilities.len() == 1
        && observed.capabilities[0].len() == expected_functions.len()
        && observed.capabilities[0]
            .iter()
            .map(|function| function.to_ascii_lowercase())
            .collect::<BTreeSet<_>>()
            == expected_functions
}

fn expected_security_options(intent: &DockerRuntimeSecurityIntent) -> BTreeSet<String> {
    let mut options = BTreeSet::new();
    if intent.no_new_privileges {
        options.insert("no-new-privileges".to_owned());
    }
    match &intent.seccomp {
        DockerSeccompIntent::RuntimeDefault => {}
        DockerSeccompIntent::Unconfined { .. } => {
            options.insert("seccomp=unconfined".to_owned());
        }
        DockerSeccompIntent::Custom { profile_digest } => {
            options.insert(format!("seccomp={profile_digest}"));
        }
    }
    options
}

fn normalized_security_options(values: &[String], privileged: bool) -> Option<BTreeSet<String>> {
    let mut normalized = BTreeSet::new();
    for value in values {
        if let Some(profile) = value
            .strip_prefix("seccomp=")
            .filter(|profile| *profile != "unconfined")
        {
            let digest = crate::seccomp::profile_digest(profile)?;
            if !normalized.insert(format!("seccomp={digest}")) {
                return None;
            }
            continue;
        }
        let value = value.to_ascii_lowercase();
        let canonical = match value.as_str() {
            "no-new-privileges" | "no-new-privileges:true" => "no-new-privileges",
            "seccomp=unconfined" => "seccomp=unconfined",
            "label=disable" | "apparmor=unconfined" if privileged => continue,
            _ => return None,
        };
        if !normalized.insert(canonical.to_owned()) {
            return None;
        }
    }
    Some(normalized)
}

fn matches_capability(observed: &str, expected: &str) -> bool {
    observed.eq_ignore_ascii_case(expected)
        || observed
            .strip_prefix("CAP_")
            .is_some_and(|value| value.eq_ignore_ascii_case(expected))
}

fn is_host_namespace(mode: &str) -> bool {
    mode.eq_ignore_ascii_case("host") || mode.to_ascii_lowercase().starts_with("host:")
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct ContainerRestartPolicy {
    #[serde(default)]
    name: String,
    #[serde(default)]
    maximum_retry_count: u64,
}

impl ContainerRestartPolicy {
    fn is_disabled(&self) -> bool {
        (self.name.is_empty() || self.name.eq_ignore_ascii_case("no"))
            && self.maximum_retry_count == 0
    }

    fn is_unless_stopped(&self) -> bool {
        self.name.eq_ignore_ascii_case(RADIO_HUB_RESTART_POLICY) && self.maximum_retry_count == 0
    }
}

#[derive(Clone, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct ObservedPortBinding {
    host_ip: String,
    host_port: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct ContainerNetworkSettings {
    #[serde(default, deserialize_with = "null_default")]
    networks: BTreeMap<String, ContainerNetworkEndpoint>,
    #[serde(default, deserialize_with = "null_default")]
    ports: BTreeMap<String, Option<Vec<ObservedPortBinding>>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct ContainerNetworkEndpoint {
    #[serde(rename = "NetworkID")]
    network_id: String,
    #[serde(rename = "EndpointID")]
    endpoint_id: String,
    #[serde(rename = "IPAddress")]
    ip_address: String,
    #[serde(rename = "GlobalIPv6Address")]
    global_ipv6_address: String,
    #[serde(default)]
    mac_address: String,
    #[serde(default)]
    gw_priority: i32,
    #[serde(default, deserialize_with = "null_default")]
    aliases: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct NetworkObservation {
    name: String,
    id: String,
    driver: String,
    internal: bool,
    #[serde(rename = "IPAM")]
    ipam: NetworkIpamObservation,
    #[serde(default, deserialize_with = "null_default")]
    labels: BTreeMap<String, String>,
    #[serde(default, deserialize_with = "null_default")]
    containers: BTreeMap<String, NetworkContainerObservation>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct NetworkContainerObservation {
    name: String,
    #[serde(rename = "EndpointID")]
    endpoint_id: String,
    #[serde(rename = "IPv4Address")]
    ipv4_address: String,
    #[serde(rename = "IPv6Address")]
    ipv6_address: String,
}

impl NetworkObservation {
    fn has_owned_subnet_for(&self, name: &str) -> bool {
        self.ipam.config.len() == 1
            && (0..OWNED_NETWORK_SUBNET_ATTEMPTS)
                .any(|attempt| self.ipam.config[0].subnet == owned_network_subnet(name, attempt))
    }

    fn has_exact_primary_member(&self, primary: &ContainerObservation) -> bool {
        self.containers.get(&primary.id).is_some_and(|member| {
            member.name == primary.name.trim_start_matches('/')
                && !member.endpoint_id.is_empty()
                && member
                    .ipv4_address
                    .split_once('/')
                    .is_some_and(|(address, prefix)| {
                        prefix == "28" && address.parse::<std::net::Ipv4Addr>().is_ok()
                    })
                && member.ipv6_address.is_empty()
        })
    }

    fn exact_primary_member_count(
        &self,
        primary: &ContainerObservation,
        network_name: &str,
    ) -> Option<usize> {
        if self.has_exact_primary_member(primary) {
            return Some(1);
        }
        if !primary.state.running && primary.network_settings.networks.is_empty() {
            return Some(0);
        }
        if primary.network_settings.networks.len() != 1 {
            return None;
        }
        let endpoint = primary.network_settings.networks.get(network_name)?;
        (!primary.state.running
            && endpoint.endpoint_id.is_empty()
            && endpoint.ip_address.is_empty()
            && endpoint.global_ipv6_address.is_empty()
            && (endpoint.network_id.is_empty() || endpoint.network_id == self.id))
            .then_some(0)
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct NetworkIpamObservation {
    #[serde(default, deserialize_with = "null_default")]
    config: Vec<NetworkIpamConfigObservation>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct NetworkIpamConfigObservation {
    subnet: String,
    #[serde(default)]
    gateway: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct ContainerMount {
    #[serde(rename = "Type")]
    kind: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    source: String,
    destination: String,
    #[serde(rename = "RW")]
    read_write: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct ContainerState {
    running: bool,
    #[serde(default, deserialize_with = "null_default")]
    health: Option<ContainerHealth>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct ContainerHealth {
    status: String,
}

fn null_default<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de> + Default,
{
    Option::<T>::deserialize(deserializer).map(Option::unwrap_or_default)
}

#[cfg(test)]
pub(crate) mod runtime_input_tests;

#[cfg(test)]
mod tests {
    use std::{
        collections::{BTreeMap, BTreeSet},
        sync::{Arc, Mutex},
    };

    use base64::Engine as _;
    use serde_json::json;
    use spacesuit_core::{
        backend::{Provider, ProviderRequest, ProviderStatus},
        configuration::Digest,
        environment::{EnvironmentInstanceId, ResourceLimits},
        host_control::Id,
        network_control::PrivateControlIngress,
        projections::{AuthenticationSnapshot, SecretBytes},
        workspace::{
            GitRemote, GitRemoteKind, PreparedWorkspace, RemoteWorkspaceIntent, WorkspacePlan,
            WorkspaceRef, WorkspaceRefKind,
        },
    };

    use crate::{
        ContainerImage, DevContainerAttachIdentity, DockerCleanupScope, DockerEndpointKind,
        DockerEngineAuthorityRequest, DockerEngineDurability, DockerFoundationRequest,
        DockerFoundationResponse, DockerGpuFunction, DockerGpuIntent, DockerGpuSelection,
        DockerGpuVendor, DockerHostArchitecture, DockerHostEngineEndpointIdentity,
        DockerHostEngineRequest, DockerHostNamespace, DockerNetworkAccess, DockerPrivateEnginePlan,
        DockerPrivateEngineRequest, DockerProduct, DockerRuntimeSecurityIntent,
        DockerSeccompIntent, DockerTarget, DockerUserNamespaceIntent, EnsureWorkspaceRequest,
        FoundationRejectionCode, RemoveWorkspaceRequest,
    };

    use super::{
        CommandOutput, CommandRunner, ContainerConfig, ContainerHostConfig, ContainerMount,
        ContainerNetworkEndpoint, ContainerNetworkSettings, ContainerObservation, ContainerState,
        DockerFoundationProvider, ExpectedWorkspace, NetworkContainerObservation,
        NetworkIpamConfigObservation, NetworkIpamObservation, NetworkObservation,
        ObservedAppServer, RequestMetadata, VolumeObservation, codex_home_path,
        dev_container_attach_matches, docker_host_path_argument, environment_container_name,
        environment_container_name_matches, environment_container_name_with_suffix_length,
        owned_network_subnet, parse_app_servers, parse_context_assignments,
        parse_default_remote_resolution, parse_explicit_remote_resolution, parse_result_file_stat,
        parse_result_names, parse_snapshotter, radio_result_child_path, radio_result_path,
        recorded_dev_container_attach_matches, remote_ref_name, restricted_radio_authorized_key,
        same_engine_platform, shortest_environment_container_name, target_product_matches,
    };

    // TC-CON-CODEX-001: active Codex vetoes updates without cross-UID exe reads.
    #[cfg(unix)]
    #[test]
    fn codex_update_defers_for_live_processes_and_rejects_failed_observation() {
        let script = format!(
            "ps() {{ printf '%s\\n' \"$SPACESUIT_TEST_PROCESSES\"; return \"$SPACESUIT_TEST_PS_EXIT\"; }}\n{}",
            super::CODEX_QUIESCENCE_SCRIPT
        );
        for (processes, observation_exit, expected) in [
            ("S bash\nSs sshd\nR ps", "0", 0),
            ("Ssl codex\nR ps", "0", 75),
            ("T codex-code-mode\nR ps", "0", 75),
            ("S codex-voice-hos\nR ps", "0", 75),
            ("Z codex <defunct>\nX codex\nR ps", "0", 0),
            ("Z codex <defunct>\nS codex\nR ps", "0", 75),
            ("", "0", 1),
            ("R ps", "1", 1),
        ] {
            let output = std::process::Command::new("/bin/sh")
                .args(["-c", &script])
                .env("SPACESUIT_TEST_PROCESSES", processes)
                .env("SPACESUIT_TEST_PS_EXIT", observation_exit)
                .output()
                .unwrap();
            assert_eq!(output.status.code(), Some(expected), "{processes:?}");
            assert!(output.stdout.is_empty());
        }
    }

    // TC-CON-CODEX-001: a busy runtime is an ordinary deferral, not a provider failure.
    #[test]
    fn codex_quiescence_distinguishes_busy_from_failed_observations() {
        struct GuardResult(Option<i32>);
        impl CommandRunner for GuardResult {
            fn run(&mut self, _: &[String]) -> Result<CommandOutput, ()> {
                Ok(CommandOutput {
                    exit_code: self.0,
                    stdout: Vec::new(),
                    stderr: Vec::new(),
                })
            }
        }
        let target = DockerTarget::new_for_host_endpoint(
            DockerProduct::DockerDesktop,
            "desktop-linux",
            DockerEndpointKind::WindowsNamedPipe,
        )
        .unwrap();
        let resources = recorded_resources().0;
        for exit in [Some(0), Some(75), Some(1), None] {
            let mut provider =
                DockerFoundationProvider::with_runner(target.clone(), Box::new(GuardResult(exit)));
            let result = provider.codex_runtime_is_quiescent_owned(&resources);
            match exit {
                Some(0) => assert!(result.unwrap()),
                Some(75) => assert!(!result.unwrap()),
                _ => assert!(result.is_err()),
            }
        }
    }

    #[test]
    fn mounted_engine_preserves_logical_target_and_uses_local_context() {
        let target = DockerTarget::new_for_host_endpoint(
            DockerProduct::DockerDesktop,
            "desktop-linux",
            DockerEndpointKind::WindowsNamedPipe,
        )
        .unwrap();
        let provider = DockerFoundationProvider::new_for_mounted_engine(target.clone());

        assert_eq!(provider.target(), &target);
        assert_eq!(provider.execution_context.as_str(), "default");
    }

    #[test]
    fn codex_runtime_architecture_comes_from_the_target_image() {
        let target = DockerTarget::new_for_host_endpoint(
            DockerProduct::DockerDesktop,
            "desktop-linux",
            DockerEndpointKind::WindowsNamedPipe,
        )
        .unwrap();
        let calls = Arc::new(Mutex::new(Vec::new()));
        let mut provider = DockerFoundationProvider::with_runner(
            target,
            Box::new(ImageArchitectureRunner {
                calls: Arc::clone(&calls),
                operating_system: "linux",
                architecture: "arm64",
            }),
        );
        let image = ContainerImage::new(format!("sha256:{}", "a".repeat(64))).unwrap();

        assert_eq!(
            provider.container_image_architecture(&image).unwrap(),
            DockerHostArchitecture::Arm64
        );
        let calls = calls.lock().unwrap();
        assert_eq!(calls.len(), 1);
        assert_eq!(
            calls[0],
            [
                "--context",
                "desktop-linux",
                "image",
                "inspect",
                "--format",
                "[{{json .Os}},{{json .Architecture}}]",
                image.as_str(),
            ]
            .map(str::to_owned)
        );
    }

    #[test]
    fn codex_runtime_architecture_rejects_non_linux_and_unknown_images() {
        let target = DockerTarget::new_for_host_endpoint(
            DockerProduct::DockerDesktop,
            "desktop-linux",
            DockerEndpointKind::WindowsNamedPipe,
        )
        .unwrap();
        let image = ContainerImage::new(format!("sha256:{}", "a".repeat(64))).unwrap();
        for (operating_system, architecture) in [("windows", "amd64"), ("linux", "riscv64")] {
            let mut provider = DockerFoundationProvider::with_runner(
                target.clone(),
                Box::new(ImageArchitectureRunner {
                    calls: Arc::new(Mutex::new(Vec::new())),
                    operating_system,
                    architecture,
                }),
            );
            assert!(provider.container_image_architecture(&image).is_err());
        }
    }

    #[test]
    fn codex_runtime_inspection_accepts_image_and_updated_packages() {
        struct RuntimeRunner {
            release: &'static str,
            reported_release: &'static str,
            active_target: String,
        }

        impl CommandRunner for RuntimeRunner {
            fn run(&mut self, arguments: &[String]) -> Result<CommandOutput, ()> {
                let stdout = if arguments[2..4] == ["image", "inspect"] {
                    br#"["linux","amd64"]"#.to_vec()
                } else if arguments.iter().any(|arg| arg == "cat") {
                    let value = match arguments.last().unwrap().as_str() {
                        super::IMAGE_CONTRACT_PATH => json!({
                            "kind": "spacesuit-image-contract", "contractVersion": 1,
                            "release": "0.153.2", "environmentPlatform": "linux",
                            "architecture": "amd64",
                            "features": ["app-server", "network-control", "radio-session", "ssh"]
                        }),
                        super::CODEX_RUNTIME_CONTRACT_PATH => json!({
                            "kind": "spacesuit-codex-runtime", "contractVersion": 1,
                            "release": self.release, "architecture": "amd64",
                            "packageDigest": format!("sha256:{}", "a".repeat(64))
                        }),
                        super::CODEX_PACKAGE_MANIFEST_PATH => json!({
                            "layoutVersion": 1, "version": self.release,
                            "target": "x86_64-unknown-linux-musl", "variant": "codex",
                            "entrypoint": "bin/codex", "resourcesDir": "codex-resources",
                            "pathDir": "codex-path"
                        }),
                        _ => return Err(()),
                    };
                    serde_json::to_vec(&value).unwrap()
                } else if arguments.iter().any(|arg| arg == "readlink") {
                    format!("{}\n", self.active_target).into_bytes()
                } else if let Some(index) = arguments.iter().position(|arg| arg == "--format=%u:%a")
                {
                    arguments[index + 1..]
                        .iter()
                        .map(|path| {
                            if path.starts_with("/run/spacesuit/radio/") {
                                "1000:700\n"
                            } else if path.ends_with(".json") {
                                "0:444\n"
                            } else {
                                "0:555\n"
                            }
                        })
                        .collect::<String>()
                        .into_bytes()
                } else if arguments.last().is_some_and(|arg| arg == "--version") {
                    format!("codex-cli {}\n", self.reported_release).into_bytes()
                } else {
                    return Err(());
                };
                Ok(CommandOutput {
                    exit_code: Some(0),
                    stdout,
                    stderr: Vec::new(),
                })
            }
        }

        let updated = format!("{}{}", super::CODEX_RUNTIME_PACKAGE_PREFIX, "a".repeat(24));
        for (active_target, release, reported_release, accepted) in [
            (super::CODEX_IMAGE_PACKAGE_NAME, "0.153.2", "0.153.2", true),
            (updated.as_str(), "0.154.0", "0.154.0", true),
            (updated.as_str(), "0.155.0", "0.155.0", true),
            (updated.as_str(), "0.154.0", "0.153.2", false),
        ] {
            let mut provider = DockerFoundationProvider::with_runner(
                target(),
                Box::new(RuntimeRunner {
                    release,
                    reported_release,
                    active_target: active_target.to_owned(),
                }),
            );
            let runtime = provider
                .current_codex_runtime(&recorded_resources().0)
                .unwrap();
            assert_eq!(runtime.is_some(), accepted);
            if let Some(runtime) = runtime {
                assert_eq!(runtime.release, release);
                assert_eq!(runtime.architecture, DockerHostArchitecture::Amd64);
                assert_eq!(
                    runtime.runtime_digest.as_str(),
                    format!("sha256:{}", "a".repeat(64))
                );
            }
        }
    }

    #[test]
    fn radio_result_paths_and_provider_records_are_closed() {
        let root = format!("/run/spacesuit/radio/outbox/{}", "a".repeat(64));
        assert!(radio_result_path(&root));
        assert!(radio_result_child_path(
            &root,
            &format!("{root}/report.txt")
        ));
        assert!(!radio_result_path(
            "/run/spacesuit/radio/outbox/not-a-digest"
        ));
        assert!(!radio_result_child_path(
            &root,
            &format!("{root}/nested/report.txt")
        ));
        assert_eq!(
            parse_result_names(b"report.txt\0image.png\0").unwrap(),
            ["report.txt", "image.png"]
        );
        assert!(parse_result_names(b"nested/name\0").is_err());
        assert!(parse_result_names(b"unterminated").is_err());
        let stat = parse_result_file_stat(
            b"12|34|56|1|1000|1000|81a4|2026-08-24 00:00:00.000000000 +0000|2026-08-24 00:00:00.000000000 +0000\n",
        )
        .unwrap();
        assert_eq!(stat.byte_length, 12);
        assert_eq!(stat.mode & 0o170000, 0o100000);
    }

    #[test]
    fn context_assignment_output_is_ordered_and_closed() {
        let first = "a".repeat(64);
        let second = "b".repeat(64);
        let output = format!(
            "{first}\tPROJECT-{}.md\t{}\n{second}\tSECURITY-{}.md\t{}\n",
            "1".repeat(32),
            "c".repeat(40),
            "2".repeat(32),
            "d".repeat(40),
        );
        let assignments = parse_context_assignments(output.as_bytes(), 2).unwrap();
        assert_eq!(assignments.len(), 2);
        assert_eq!(
            assignments[0].source_identity.as_str(),
            format!("sha256:{first}")
        );
        assert_eq!(
            assignments[1].target,
            format!("SECURITY-{}.md", "2".repeat(32))
        );
        assert!(parse_context_assignments(output.as_bytes(), 1).is_err());
        assert!(parse_context_assignments(b"not-closed\n", 1).is_err());
    }

    #[test]
    fn ordinary_docker_host_path_is_preserved() {
        let path = std::path::Path::new("ordinary/cache/codex");
        assert_eq!(docker_host_path_argument(path).as_deref(), path.to_str());
    }

    #[test]
    fn windows_extended_paths_are_projected_for_docker_cli() {
        assert_eq!(
            docker_host_path_argument(std::path::Path::new(r"\\?\C:\cache\codex")).as_deref(),
            Some(r"C:\cache\codex")
        );
        assert_eq!(
            docker_host_path_argument(std::path::Path::new(r"\\?\UNC\server\share\codex"))
                .as_deref(),
            Some(r"\\server\share\codex")
        );
    }

    struct RecordingRunner(Arc<Mutex<Vec<Vec<String>>>>);

    struct ImageArchitectureRunner {
        calls: Arc<Mutex<Vec<Vec<String>>>>,
        operating_system: &'static str,
        architecture: &'static str,
    }

    impl CommandRunner for ImageArchitectureRunner {
        fn run(&mut self, arguments: &[String]) -> Result<CommandOutput, ()> {
            self.calls.lock().unwrap().push(arguments.to_vec());
            Ok(CommandOutput {
                exit_code: Some(0),
                stdout: serde_json::to_vec(&[self.operating_system, self.architecture])
                    .map_err(|_| ())?,
                stderr: Vec::new(),
            })
        }
    }

    impl CommandRunner for RecordingRunner {
        fn run(&mut self, arguments: &[String]) -> Result<CommandOutput, ()> {
            self.0.lock().unwrap().push(arguments.to_vec());
            Err(())
        }
    }

    struct SshRunner {
        calls: Arc<Mutex<Vec<Vec<String>>>>,
        secret_inputs: Arc<Mutex<Vec<Vec<u8>>>>,
    }

    struct SshRestorePreflightRunner {
        calls: Arc<Mutex<Vec<Vec<String>>>>,
        volume_output: Vec<u8>,
        codex_session_volume_output: Vec<u8>,
        container_output: Vec<u8>,
        network_output: Vec<u8>,
        retained_host_public_key: Option<Vec<u8>>,
    }

    impl CommandRunner for SshRunner {
        fn run(&mut self, arguments: &[String]) -> Result<CommandOutput, ()> {
            self.calls.lock().unwrap().push(arguments.to_vec());
            Ok(CommandOutput {
                exit_code: Some(0),
                stdout: Vec::new(),
                stderr: Vec::new(),
            })
        }

        fn run_with_secret(
            &mut self,
            arguments: &[String],
            input: SecretBytes,
        ) -> Result<CommandOutput, ()> {
            self.calls.lock().unwrap().push(arguments.to_vec());
            self.secret_inputs
                .lock()
                .unwrap()
                .push(input.expose(<[u8]>::to_vec));
            Ok(CommandOutput {
                exit_code: Some(0),
                stdout: Vec::new(),
                stderr: Vec::new(),
            })
        }
    }

    impl CommandRunner for SshRestorePreflightRunner {
        fn run(&mut self, arguments: &[String]) -> Result<CommandOutput, ()> {
            self.calls.lock().unwrap().push(arguments.to_vec());
            let mut exit_code = Some(0);
            let stdout = if arguments.windows(2).any(|pair| pair == ["volume", "ls"])
                || arguments.windows(2).any(|pair| pair == ["network", "ls"])
                || arguments.windows(2).any(|pair| pair == ["container", "ls"])
            {
                let name = arguments
                    .iter()
                    .find_map(|argument| {
                        argument
                            .strip_prefix("name=^/")
                            .or_else(|| argument.strip_prefix("name=^"))
                            .and_then(|value| value.strip_suffix('$'))
                    })
                    .ok_or(())?;
                format!("{}\n", serde_json::to_string(name).map_err(|_| ())?).into_bytes()
            } else if arguments
                .windows(2)
                .any(|pair| pair == ["volume", "inspect"])
            {
                if arguments
                    .last()
                    .is_some_and(|name| name.contains("codex-session"))
                {
                    self.codex_session_volume_output.clone()
                } else {
                    self.volume_output.clone()
                }
            } else if arguments
                .windows(2)
                .any(|pair| pair == ["container", "inspect"])
            {
                self.container_output.clone()
            } else if arguments
                .windows(2)
                .any(|pair| pair == ["network", "inspect"])
            {
                self.network_output.clone()
            } else if arguments.iter().any(|argument| argument == "pid,args") {
                b"  41 /opt/spacesuit/codex-package/bin/codex app-server --listen unix:///tmp/spacesuit-app-server/app-server-1.sock\n"
                    .to_vec()
            } else if arguments.iter().any(|argument| argument == "test")
                && arguments.iter().any(|argument| argument == "-S")
            {
                Vec::new()
            } else if arguments.iter().any(|argument| argument == "cat")
                && arguments
                    .last()
                    .is_some_and(|path| path.ends_with("/host_key.pub"))
            {
                if let Some(public_key) = &self.retained_host_public_key {
                    public_key.clone()
                } else {
                    exit_code = Some(1);
                    Vec::new()
                }
            } else {
                return Err(());
            };
            Ok(CommandOutput {
                exit_code,
                stdout,
                stderr: Vec::new(),
            })
        }
    }

    struct AuthenticationRunner {
        calls: Arc<Mutex<Vec<Vec<String>>>>,
        secret_seen: Arc<Mutex<bool>>,
        volume_output: Vec<u8>,
        codex_session_volume_output: Vec<u8>,
        container_output: Vec<u8>,
        network_output: Vec<u8>,
        expected_secret: Vec<u8>,
        expected_digest: String,
        comparison_stdout: Vec<u8>,
        fail_command: Option<&'static str>,
    }

    struct CleanupRunner {
        calls: Arc<Mutex<Vec<Vec<String>>>>,
        volume_output: Vec<u8>,
        codex_session_volume_output: Vec<u8>,
        container_output: Vec<u8>,
        network_output: Vec<u8>,
        volume_present: bool,
        container_present: bool,
        network_present: bool,
    }

    impl CommandRunner for CleanupRunner {
        fn run(&mut self, arguments: &[String]) -> Result<CommandOutput, ()> {
            self.calls.lock().unwrap().push(arguments.to_vec());
            let name = || {
                arguments.iter().find_map(|argument| {
                    argument
                        .strip_prefix("name=^/")
                        .or_else(|| argument.strip_prefix("name=^"))
                        .and_then(|value| value.strip_suffix('$'))
                })
            };
            let stdout = if arguments.windows(2).any(|pair| pair == ["volume", "ls"]) {
                let present = if name().is_some_and(|name| name.contains("codex-session")) {
                    !self.codex_session_volume_output.is_empty()
                } else {
                    !self.volume_output.is_empty()
                };
                if self.volume_present && present {
                    format!(
                        "{}\n",
                        serde_json::to_string(name().ok_or(())?).map_err(|_| ())?
                    )
                    .into_bytes()
                } else {
                    Vec::new()
                }
            } else if arguments.windows(2).any(|pair| pair == ["container", "ls"]) {
                if self.container_present {
                    format!(
                        "{}\n",
                        serde_json::to_string(name().ok_or(())?).map_err(|_| ())?
                    )
                    .into_bytes()
                } else {
                    Vec::new()
                }
            } else if arguments.windows(2).any(|pair| pair == ["network", "ls"]) {
                if self.network_present {
                    format!(
                        "{}\n",
                        serde_json::to_string(name().ok_or(())?).map_err(|_| ())?
                    )
                    .into_bytes()
                } else {
                    Vec::new()
                }
            } else if arguments
                .windows(2)
                .any(|pair| pair == ["volume", "inspect"])
            {
                if arguments
                    .last()
                    .is_some_and(|name| name.contains("codex-session"))
                {
                    self.codex_session_volume_output.clone()
                } else {
                    self.volume_output.clone()
                }
            } else if arguments
                .windows(2)
                .any(|pair| pair == ["container", "inspect"])
            {
                self.container_output.clone()
            } else if arguments
                .windows(2)
                .any(|pair| pair == ["network", "inspect"])
            {
                self.network_output.clone()
            } else if arguments
                .windows(2)
                .any(|pair| pair == ["container", "stop"])
            {
                let mut observed: serde_json::Value =
                    serde_json::from_slice(&self.container_output).map_err(|_| ())?;
                observed["State"]["Running"] = json!(false);
                if let Some(networks) = observed["NetworkSettings"]["Networks"].as_object_mut() {
                    for endpoint in networks.values_mut() {
                        for field in ["EndpointID", "IPAddress", "GlobalIPv6Address"] {
                            endpoint[field] = json!("");
                        }
                    }
                }
                self.container_output = serde_json::to_vec(&observed).map_err(|_| ())?;
                let mut network: serde_json::Value =
                    serde_json::from_slice(&self.network_output).map_err(|_| ())?;
                network["Containers"] = json!({});
                self.network_output = serde_json::to_vec(&network).map_err(|_| ())?;
                Vec::new()
            } else if arguments.windows(2).any(|pair| pair == ["container", "rm"]) {
                self.container_present = false;
                let mut network: serde_json::Value =
                    serde_json::from_slice(&self.network_output).map_err(|_| ())?;
                network["Containers"] = json!({});
                self.network_output = serde_json::to_vec(&network).map_err(|_| ())?;
                Vec::new()
            } else if arguments.windows(2).any(|pair| pair == ["network", "rm"]) {
                self.network_present = false;
                Vec::new()
            } else if arguments.windows(2).any(|pair| pair == ["volume", "rm"]) {
                if arguments
                    .last()
                    .is_some_and(|name| name.contains("codex-session"))
                {
                    self.codex_session_volume_output.clear();
                } else {
                    self.volume_output.clear();
                }
                Vec::new()
            } else {
                return Err(());
            };
            Ok(CommandOutput {
                exit_code: Some(0),
                stdout,
                stderr: Vec::new(),
            })
        }
    }

    impl CommandRunner for AuthenticationRunner {
        fn run(&mut self, arguments: &[String]) -> Result<CommandOutput, ()> {
            self.calls.lock().unwrap().push(arguments.to_vec());
            if self
                .fail_command
                .is_some_and(|command| arguments.iter().any(|argument| argument == command))
            {
                return Ok(CommandOutput {
                    exit_code: Some(1),
                    stdout: Vec::new(),
                    stderr: Vec::new(),
                });
            }
            let stdout = if arguments.windows(2).any(|pair| pair == ["volume", "ls"])
                || arguments.windows(2).any(|pair| pair == ["network", "ls"])
                || arguments.windows(2).any(|pair| pair == ["container", "ls"])
            {
                let name = arguments
                    .iter()
                    .find_map(|argument| {
                        argument
                            .strip_prefix("name=^/")
                            .or_else(|| argument.strip_prefix("name=^"))
                            .and_then(|value| value.strip_suffix('$'))
                    })
                    .ok_or(())?;
                format!("{}\n", serde_json::to_string(name).map_err(|_| ())?).into_bytes()
            } else if arguments
                .windows(2)
                .any(|pair| pair == ["volume", "inspect"])
            {
                if arguments
                    .last()
                    .is_some_and(|name| name.contains("codex-session"))
                {
                    self.codex_session_volume_output.clone()
                } else {
                    self.volume_output.clone()
                }
            } else if arguments
                .windows(2)
                .any(|pair| pair == ["container", "inspect"])
            {
                self.container_output.clone()
            } else if arguments
                .windows(2)
                .any(|pair| pair == ["network", "inspect"])
            {
                self.network_output.clone()
            } else if arguments.iter().any(|argument| argument == "sha256sum") {
                format!("{}  target\n", self.expected_digest).into_bytes()
            } else if arguments.iter().any(|argument| argument == "stat") {
                b"600\n".to_vec()
            } else {
                Vec::new()
            };
            Ok(CommandOutput {
                exit_code: Some(0),
                stdout,
                stderr: Vec::new(),
            })
        }

        fn run_with_secret(
            &mut self,
            arguments: &[String],
            input: SecretBytes,
        ) -> Result<CommandOutput, ()> {
            self.calls.lock().unwrap().push(arguments.to_vec());
            if !input.expose(|bytes| bytes == self.expected_secret) {
                return Err(());
            }
            *self.secret_seen.lock().unwrap() = true;
            if self
                .fail_command
                .is_some_and(|command| arguments.iter().any(|argument| argument.contains(command)))
            {
                return Ok(CommandOutput {
                    exit_code: Some(1),
                    stdout: Vec::new(),
                    stderr: Vec::new(),
                });
            }
            Ok(CommandOutput {
                exit_code: Some(0),
                stdout: if arguments
                    .iter()
                    .any(|argument| argument == "spacesuit-authentication-compare")
                {
                    self.comparison_stdout.clone()
                } else {
                    Vec::new()
                },
                stderr: Vec::new(),
            })
        }
    }

    fn target() -> DockerTarget {
        DockerTarget::new(DockerProduct::DockerDesktop, "desktop-linux").unwrap()
    }

    fn remote_plan() -> WorkspacePlan {
        serde_json::from_value(json!({
            "workspaceId": "workspace-1",
            "runtimePath": "/workspace",
            "creation": {
                "mode": "remote",
                "repository": {
                    "canonicalRemote": {
                        "kind": "https",
                        "url": "https://example.test/owner/repo.git"
                    }
                },
                "resolvedRef": {
                    "selected": {"kind": "branch", "value": "main"},
                    "commit": "0123456789abcdef0123456789abcdef01234567"
                },
                "refSource": "advertised-default",
                "submodules": false,
                "lfs": false
            },
            "durability": "durable",
            "pushPolicy": "configured-remote"
        }))
        .unwrap()
    }

    fn ensure_request(workspace: PreparedWorkspace) -> EnsureWorkspaceRequest {
        EnsureWorkspaceRequest::new(
            Id::new("owner-1").unwrap(),
            Id::new("environment-1").unwrap(),
            Id::new("nonce-1").unwrap(),
            ContainerImage::new(format!("sha256:{}", "a".repeat(64))).unwrap(),
            "developer",
            workspace,
        )
        .unwrap()
        .with_unrestricted_network()
    }

    // TC-INT-HOST-CONTROL-001 I02/I03: the shared resource phase preserves
    // typed input, phase identity, reuse, and uncertainty without implicit retry.
    #[test]
    fn shared_workspace_launch_preserves_reuse_and_failure_boundaries() {
        use spacesuit_core::{
            backend::{ProviderFailure, ProviderResponse},
            host_control::{HostControlErrorCode, Journal, JournalEvent},
        };
        struct LaunchProvider {
            resources: crate::DockerResourceSet,
            calls: Vec<DockerFoundationRequest>,
            failure: Option<usize>,
            may_have_mutated: bool,
        }
        impl Provider for LaunchProvider {
            type Request = DockerFoundationRequest;
            type Response = DockerFoundationResponse;
            fn invoke(
                &mut self,
                request: ProviderRequest<Self::Request>,
            ) -> Result<ProviderResponse<Self::Response>, ProviderFailure> {
                self.calls.push(request.payload.clone());
                if self.failure == Some(self.calls.len()) {
                    return Err(ProviderFailure {
                        retryable: true,
                        may_have_mutated: self.may_have_mutated,
                    });
                }
                match request.payload {
                    DockerFoundationRequest::EnsureWorkspace(_) => (),
                    DockerFoundationRequest::Start(resources) => {
                        assert_eq!(resources, self.resources);
                        self.resources.running = true;
                    }
                    _ => panic!("unexpected resource phase effect"),
                }
                Ok(ProviderResponse {
                    operation_id: request.operation_id,
                    idempotency_key: request.idempotency_key,
                    status: ProviderStatus::Succeeded,
                    receipt_digest: Some(Digest::of_text("resource-phase-receipt")),
                    payload: DockerFoundationResponse::Workspace(Box::new(self.resources.clone())),
                })
            }
        }
        let plan: WorkspacePlan = serde_json::from_value(json!({
            "workspaceId": "workspace-1", "runtimePath": "/workspace",
            "creation": {"mode": "local-only", "initialBranch": "main"},
            "durability": "durable", "pushPolicy": "disabled-until-user-configures"
        }))
        .unwrap();
        for (delegated, (running, failure, may_have_mutated, foreign, restricted)) in [
            (false, None, false, false, false),
            (true, None, false, false, false),
            (false, Some(1), false, false, false),
            (false, Some(1), true, false, false),
            (false, Some(2), false, false, false),
            (false, Some(2), true, false, false),
            (false, None, false, true, false),
            (false, None, false, false, true),
        ]
        .into_iter()
        .flat_map(|case| [false, true].map(move |delegated| (delegated, case)))
        {
            let mut resources = recorded_resources().0;
            resources.running = running;
            if foreign {
                resources.owner_id = Id::new("other-owner").unwrap();
            }
            let mut provider = LaunchProvider {
                resources,
                calls: Vec::new(),
                failure,
                may_have_mutated,
            };
            let mut request = ensure_request(PreparedWorkspace::Local(plan.clone()));
            if restricted {
                request.network_access = DockerNetworkAccess::Isolated;
            }
            let serial = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let directory = std::env::temp_dir().join(format!(
                "spacesuit-launch-phase-{}-{serial}",
                std::process::id()
            ));
            std::fs::create_dir(&directory).unwrap();
            let journal_path = directory.join("journal.jsonl");
            let mut journal = Journal::open(&journal_path).unwrap();
            let result = if delegated {
                let (mut remote_journal, commits) =
                    crate::RuntimeExecutionJournal::channel(&journal);
                let prepared_request = request.clone();
                let executor = std::thread::spawn(move || {
                    let result = crate::ensure_started_workspace(
                        &mut provider,
                        &mut remote_journal,
                        prepared_request,
                        Digest::of_text("prepared-definition"),
                        &mut |kind, _| Id::new(format!("fixed-{kind}")),
                        &mut || "2026-09-26T00:01:00Z".to_owned(),
                    );
                    (provider, result)
                });
                loop {
                    match commits.recv_timeout(std::time::Duration::from_secs(2)) {
                        Ok(commit) => commit.commit(&mut journal).unwrap(),
                        Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
                        Err(error) => panic!("shared lifecycle stopped making progress: {error}"),
                    }
                }
                let (returned_provider, result) = executor.join().unwrap();
                provider = returned_provider;
                result
            } else {
                crate::ensure_started_workspace(
                    &mut provider,
                    &mut journal,
                    request.clone(),
                    Digest::of_text("prepared-definition"),
                    &mut |kind, _| Id::new(format!("fixed-{kind}")),
                    &mut || "2026-09-26T00:01:00Z".to_owned(),
                )
            };
            let expected_calls = if restricted {
                0
            } else if running || foreign || failure == Some(1) {
                1
            } else {
                2
            };
            assert_eq!(provider.calls.len(), expected_calls);
            if !restricted {
                assert_eq!(
                    provider.calls[0],
                    DockerFoundationRequest::EnsureWorkspace(request)
                );
            }
            if restricted {
                assert_eq!(
                    result.unwrap_err().code,
                    spacesuit_core::host_control::HostControlError::backend_unsupported().code
                );
                assert!(journal.records().is_empty());
            } else if foreign {
                assert_eq!(
                    result.unwrap_err().code,
                    HostControlErrorCode::ProviderContractMismatch
                );
            } else if failure.is_some() {
                assert_eq!(
                    result.unwrap_err().code,
                    if may_have_mutated {
                        HostControlErrorCode::PartialState
                    } else {
                        HostControlErrorCode::BackendFailure
                    }
                );
            } else {
                let result = result.unwrap();
                assert!(result.running);
                assert_eq!(result, provider.resources);
            }
            drop(journal);
            let reopened = Journal::open(&journal_path).unwrap();
            let intents = reopened
                .records()
                .iter()
                .filter_map(|record| match &record.event {
                    JournalEvent::Intent { operation_id, .. } => Some(operation_id.as_str()),
                    _ => None,
                })
                .collect::<Vec<_>>();
            assert_eq!(
                intents,
                ["fixed-ensure-workspace", "fixed-start-workspace"][..expected_calls]
            );
            drop(reopened);
            std::fs::remove_file(&journal_path).unwrap();
            std::fs::remove_dir(&directory).unwrap();
        }
    }

    #[test]
    fn two_environment_instances_of_one_project_compile_disjoint_owned_resources() {
        let plan: WorkspacePlan = serde_json::from_value(json!({
            "workspaceId": "workspace-1",
            "runtimePath": "/workspace",
            "creation": {"mode": "local-only", "initialBranch": "main"},
            "durability": "durable",
            "pushPolicy": "disabled-until-user-configures"
        }))
        .unwrap();
        let first_request = ensure_request(PreparedWorkspace::Local(plan.clone()));
        let mut second_request = first_request.clone();
        second_request.environment_id = Id::new("environment-2").unwrap();
        second_request.environment_instance_id = EnvironmentInstanceId::new("review").unwrap();
        second_request.creation_nonce = Id::new("nonce-2").unwrap();
        let first = ExpectedWorkspace::new(
            &target(),
            &metadata(),
            &first_request,
            Id::new(plan.workspace_id()).unwrap(),
            super::digest_json(&plan).unwrap(),
        )
        .unwrap();
        let second = ExpectedWorkspace::new(
            &target(),
            &metadata(),
            &second_request,
            Id::new(plan.workspace_id()).unwrap(),
            super::digest_json(&plan).unwrap(),
        )
        .unwrap();

        assert_eq!(first.owner_id, second.owner_id);
        assert_eq!(first.workspace_id, second.workspace_id);
        assert_ne!(first.environment_id, second.environment_id);
        assert!(first.container_name.starts_with("spacesuit-owner-1-"));
        assert!(
            second
                .container_name
                .starts_with("spacesuit-owner-1-review-")
        );
        assert_ne!(first.container_name, second.container_name);
        assert_ne!(first.volume_name, second.volume_name);
        assert_ne!(
            first.codex_session_volume_name,
            second.codex_session_volume_name
        );
        let first_network = first.network.as_ref().unwrap();
        let second_network = second.network.as_ref().unwrap();
        assert_ne!(first_network.name, second_network.name);
        assert!(first_network.restricted.is_none());
        assert!(second_network.restricted.is_none());
        assert_ne!(
            owned_network_subnet(&first_network.name, 0),
            owned_network_subnet(&second_network.name, 0)
        );
    }

    #[test]
    fn readable_container_names_are_collision_resistant_and_compose_safe() {
        let default_owner = Id::new("foo-bar").unwrap();
        let named_owner = Id::new("foo").unwrap();
        let default_instance = EnvironmentInstanceId::default();
        let named = EnvironmentInstanceId::new("bar").unwrap();
        let default_name = environment_container_name(&default_owner, &default_instance);
        let named_name = environment_container_name(&named_owner, &named);

        assert!(default_name.starts_with("spacesuit-foo-bar-"));
        assert!(named_name.starts_with("spacesuit-foo-bar-"));
        assert_ne!(default_name, named_name);

        let mixed_owner = Id::new("Acme.Tools_One").unwrap();
        let review = EnvironmentInstanceId::new("review.one").unwrap();
        let mixed_name = environment_container_name(&mixed_owner, &review);
        assert!(mixed_name.starts_with("spacesuit-acme-tools-on-review-one-"));
        assert!(mixed_name.len() <= 63);
        assert!(
            mixed_name
                .bytes()
                .all(|byte| { byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-' })
        );
        assert!(
            mixed_name
                .rsplit_once('-')
                .is_some_and(|(_, suffix)| suffix.len() == 6
                    && suffix.bytes().all(|byte| byte.is_ascii_hexdigit()))
        );

        let long_name = environment_container_name(
            &Id::new("spacesuit-wp021-project-b").unwrap(),
            &EnvironmentInstanceId::new("wp021-qualification").unwrap(),
        );
        assert!(long_name.len() <= 63, "{long_name} ({})", long_name.len());
    }

    #[test]
    fn readable_container_name_extends_only_to_clear_collisions() {
        let owner = Id::new("spacesuit").unwrap();
        let session = EnvironmentInstanceId::default();
        let shortest = environment_container_name(&owner, &session);
        let seven = environment_container_name_with_suffix_length(&owner, &session, 7).unwrap();
        let eight = environment_container_name_with_suffix_length(&owner, &session, 8).unwrap();

        assert_eq!(shortest.rsplit_once('-').unwrap().1.len(), 6);
        assert_eq!(seven.rsplit_once('-').unwrap().1.len(), 7);
        assert_eq!(eight.rsplit_once('-').unwrap().1.len(), 8);
        assert!(seven.starts_with(&shortest));
        assert!(eight.starts_with(&seven));
        assert!(environment_container_name_matches(
            &owner, &session, &shortest
        ));
        assert!(environment_container_name_matches(&owner, &session, &seven));
        assert!(environment_container_name_matches(&owner, &session, &eight));
        assert!(!environment_container_name_matches(
            &owner,
            &session,
            "spacesuit-spacesuit-ffffff"
        ));
        let occupied = BTreeSet::from([shortest, seven]);
        assert_eq!(
            shortest_environment_container_name(&owner, &session, |candidate| {
                Ok::<_, ()>(occupied.contains(candidate))
            })
            .unwrap(),
            Some(eight)
        );
    }

    #[test]
    fn owned_short_name_is_reused_across_creation_operations() {
        let plan: WorkspacePlan = serde_json::from_value(json!({
            "workspaceId": "workspace-1",
            "runtimePath": "/workspace",
            "creation": {"mode": "local-only", "initialBranch": "main"},
            "durability": "durable",
            "pushPolicy": "disabled-until-user-configures"
        }))
        .unwrap();
        let request = ensure_request(PreparedWorkspace::Local(plan.clone()));
        let current_metadata = RequestMetadata {
            operation_id: Id::new("operation-2").unwrap(),
            idempotency_key: Id::new("idempotency-2").unwrap(),
            intent_digest: Digest::of_text("intent"),
        };
        let mut expected = ExpectedWorkspace::new(
            &target(),
            &current_metadata,
            &request,
            Id::new(plan.workspace_id()).unwrap(),
            super::digest_json(&plan).unwrap(),
        )
        .unwrap();
        let expected_name = expected.container_name.clone();
        let (_, volume_output, codex_session_volume_output, container_output, network_output) =
            recorded_resources();
        let calls = Arc::new(Mutex::new(Vec::new()));
        let mut provider = DockerFoundationProvider::with_runner(
            target(),
            Box::new(CleanupRunner {
                calls,
                volume_output,
                codex_session_volume_output,
                container_output,
                network_output,
                volume_present: true,
                container_present: true,
                network_present: true,
            }),
        );

        assert_eq!(
            provider
                .select_environment_container_name(&mut expected, None)
                .unwrap(),
            Some(true)
        );
        assert_eq!(expected.container_name, expected_name);
    }

    #[test]
    fn recorded_container_name_must_match_the_exact_typed_identity() {
        let owner = Id::new("project-one").unwrap();
        let session = EnvironmentInstanceId::new("review").unwrap();
        let exact = environment_container_name(&owner, &session);
        let extended = environment_container_name_with_suffix_length(&owner, &session, 24).unwrap();
        assert!(environment_container_name_matches(&owner, &session, &exact));
        assert!(environment_container_name_matches(
            &owner, &session, &extended
        ));
        let mut wrong = extended;
        let replacement = if wrong.ends_with('0') { '1' } else { '0' };
        wrong.pop();
        wrong.push(replacement);
        assert!(!environment_container_name_matches(
            &owner, &session, &wrong
        ));
        assert!(!environment_container_name_matches(
            &owner,
            &EnvironmentInstanceId::new("other").unwrap(),
            &exact
        ));
    }

    #[test]
    fn primary_container_binds_exact_dev_container_discovery_labels() {
        let plan: WorkspacePlan = serde_json::from_value(json!({
            "workspaceId": "workspace-1",
            "runtimePath": "/workspace",
            "creation": {"mode": "local-only", "initialBranch": "main"},
            "durability": "durable",
            "pushPolicy": "disabled-until-user-configures"
        }))
        .unwrap();
        #[cfg(target_os = "windows")]
        let project_root = std::path::Path::new(r"D:\Projects\Project One");
        #[cfg(not(target_os = "windows"))]
        let project_root = std::path::Path::new("/Users/developer/Project One");
        let identity = DevContainerAttachIdentity::for_project_root(project_root).unwrap();
        let request = ensure_request(PreparedWorkspace::Local(plan.clone()))
            .with_dev_container_attach(identity.clone());
        let expected = ExpectedWorkspace::new(
            &target(),
            &metadata(),
            &request,
            Id::new(plan.workspace_id()).unwrap(),
            super::digest_json(&plan).unwrap(),
        )
        .unwrap();
        let mut labels = expected.container_labels.clone();
        labels.insert(
            super::DEVCONTAINER_LOCAL_FOLDER_LABEL.to_owned(),
            identity.local_folder().to_owned(),
        );
        labels.insert(
            super::DEVCONTAINER_CONFIG_FILE_LABEL.to_owned(),
            identity.config_file().to_owned(),
        );

        assert!(dev_container_attach_matches(
            &labels,
            expected.dev_container_attach.as_ref()
        ));
        assert!(recorded_dev_container_attach_matches(&labels));
        labels.insert(
            super::DEVCONTAINER_CONFIG_FILE_LABEL.to_owned(),
            format!("{}-wrong", identity.config_file()),
        );
        assert!(!dev_container_attach_matches(
            &labels,
            expected.dev_container_attach.as_ref()
        ));
        assert!(!recorded_dev_container_attach_matches(&labels));
    }

    // TC-ACC-HOST-CONTROL-001 / TC-ACC-NETWORK-CONTROL-001: restricted
    // creation must preserve controller-disconnect shutdown and editor reuse.
    #[test]
    fn restricted_creation_keeps_stdin_shutdown_and_project_discovery() {
        let plan: WorkspacePlan = serde_json::from_value(json!({
            "workspaceId": "workspace-1",
            "runtimePath": "/workspace",
            "creation": {"mode": "local-only", "initialBranch": "main"},
            "durability": "durable",
            "pushPolicy": "disabled-until-user-configures"
        }))
        .unwrap();
        #[cfg(target_os = "windows")]
        let project_root = std::path::Path::new(r"D:\Projects\Project One");
        #[cfg(not(target_os = "windows"))]
        let project_root = std::path::Path::new("/Users/developer/Project One");
        let identity = DevContainerAttachIdentity::for_project_root(project_root).unwrap();
        let request = ensure_request(PreparedWorkspace::Local(plan.clone()))
            .with_dev_container_attach(identity.clone());
        let mut expected = ExpectedWorkspace::new(
            &target(),
            &metadata(),
            &request,
            Id::new(plan.workspace_id()).unwrap(),
            super::digest_json(&plan).unwrap(),
        )
        .unwrap();
        expected.network.as_mut().unwrap().restricted = Some(super::ExpectedRestrictedNetwork {
            policy_digest: Digest::of_text("restricted-policy"),
            supervisor_identity_digest: expected.image.admission_supervisor_identity(),
            publications: Vec::new(),
        });
        let calls = Arc::new(Mutex::new(Vec::new()));
        let mut provider = DockerFoundationProvider::with_runner(
            target(),
            Box::new(RecordingRunner(Arc::clone(&calls))),
        );
        let compose_hash = "a".repeat(64);
        assert!(
            provider
                .create_primary_container_direct(&expected, Some(&compose_hash))
                .is_err()
        );
        let calls = calls.lock().unwrap();
        assert_eq!(calls.len(), 1);
        let create = &calls[0];
        for pair in [
            ["container", "create"],
            ["--pull", "never"],
            ["--attach", "stdin"],
            ["--restart", "no"],
            ["--cap-drop", "ALL"],
            ["--security-opt", "no-new-privileges"],
            ["--user", "0"],
        ] {
            assert!(create.windows(2).any(|observed| observed == pair));
        }
        assert!(create.iter().any(|argument| argument == "--interactive"));
        assert_eq!(create.last().unwrap(), super::ADMISSION_SUPERVISOR_PATH);
        for label in [
            format!("com.docker.compose.config-hash={compose_hash}"),
            format!("com.docker.compose.project={}", expected.container_name),
            "com.docker.compose.service=spacesuit".to_owned(),
            format!(
                "{}={}",
                super::DEVCONTAINER_LOCAL_FOLDER_LABEL,
                identity.local_folder()
            ),
            format!(
                "{}={}",
                super::DEVCONTAINER_CONFIG_FILE_LABEL,
                identity.config_file()
            ),
        ] {
            assert!(
                create
                    .windows(2)
                    .any(|pair| pair == ["--label", label.as_str()])
            );
        }
    }

    fn metadata() -> RequestMetadata {
        RequestMetadata {
            operation_id: Id::new("operation-1").unwrap(),
            idempotency_key: Id::new("idempotency-1").unwrap(),
            intent_digest: Digest::of_text("intent"),
        }
    }

    #[test]
    fn compose_discovery_accepts_only_one_exact_service_hash() {
        let hash = "a".repeat(64);
        assert_eq!(
            super::parse_compose_service_hash(format!("spacesuit {hash}\n").as_bytes()).unwrap(),
            hash
        );
        for output in [
            String::new(),
            format!("other-service {hash}\n"),
            format!("spacesuit {hash}\nspacesuit {hash}\n"),
            "spacesuit not-a-service-hash".to_owned(),
            format!("spacesuit {}", "a".repeat(63)),
        ] {
            assert!(super::parse_compose_service_hash(output.as_bytes()).is_err());
        }
        assert!(super::parse_compose_service_hash(&[255]).is_err());
    }

    fn recorded_resources() -> (super::DockerResourceSet, Vec<u8>, Vec<u8>, Vec<u8>, Vec<u8>) {
        let local_plan: WorkspacePlan = serde_json::from_value(json!({
            "workspaceId": "workspace-1",
            "runtimePath": "/workspace",
            "creation": {"mode": "local-only", "initialBranch": "main"},
            "durability": "durable",
            "pushPolicy": "disabled-until-user-configures"
        }))
        .unwrap();
        let request = ensure_request(PreparedWorkspace::Local(local_plan.clone()));
        let expected = ExpectedWorkspace::new(
            &target(),
            &metadata(),
            &request,
            Id::new(local_plan.workspace_id()).unwrap(),
            super::digest_json(&local_plan).unwrap(),
        )
        .unwrap();
        let volume = VolumeObservation {
            name: expected.volume_name.clone(),
            driver: "local".to_owned(),
            labels: expected.volume_labels.clone(),
        };
        let codex_session_volume = VolumeObservation {
            name: expected.codex_session_volume_name.clone(),
            driver: "local".to_owned(),
            labels: expected.codex_session_volume_labels.clone(),
        };
        let expected_network = expected.network.as_ref().unwrap();
        let container = ContainerObservation {
            id: "container-id".to_owned(),
            image_id: expected.image.digest().to_string(),
            name: format!("/{}", expected.container_name),
            config: ContainerConfig {
                image: expected.image.as_str().to_owned(),
                user: expected.runtime_user.to_string(),
                labels: expected.container_labels.clone(),
                ..ContainerConfig::default()
            },
            host_config: ContainerHostConfig {
                network_mode: expected_network.name.clone(),
                cap_drop: vec!["ALL".to_owned()],
                security_opt: vec![
                    "no-new-privileges".to_owned(),
                    format!("seccomp={}", crate::seccomp::DEVELOPMENT_PROFILE),
                ],
                extra_hosts: Vec::new(),
                port_bindings: BTreeMap::from([(
                    "2222/tcp".to_owned(),
                    Some(vec![super::ObservedPortBinding {
                        host_ip: "127.0.0.1".to_owned(),
                        host_port: String::new(),
                    }]),
                )]),
                ..ContainerHostConfig::default()
            },
            mounts: vec![
                ContainerMount {
                    kind: "volume".to_owned(),
                    name: expected.volume_name.clone(),
                    source: expected.volume_name.clone(),
                    destination: "/workspace".to_owned(),
                    read_write: true,
                },
                ContainerMount {
                    kind: "volume".to_owned(),
                    name: expected.codex_session_volume_name.clone(),
                    source: expected.codex_session_volume_name.clone(),
                    destination: codex_home_path(&expected.runtime_user),
                    read_write: true,
                },
            ],
            state: ContainerState {
                running: true,
                health: None,
            },
            network_settings: ContainerNetworkSettings {
                networks: BTreeMap::from([(
                    expected_network.name.clone(),
                    ContainerNetworkEndpoint {
                        network_id: "network-id".to_owned(),
                        endpoint_id: "primary-endpoint-id".to_owned(),
                        ip_address: "198.18.0.2".to_owned(),
                        global_ipv6_address: String::new(),
                        mac_address: "02:00:00:00:00:02".to_owned(),
                        gw_priority: 0,
                        aliases: vec![expected.container_name.clone()],
                    },
                )]),
                ports: BTreeMap::new(),
            },
        };
        let network = NetworkObservation {
            name: expected_network.name.clone(),
            id: "network-id".to_owned(),
            driver: "bridge".to_owned(),
            internal: false,
            ipam: NetworkIpamObservation {
                config: vec![NetworkIpamConfigObservation {
                    subnet: owned_network_subnet(&expected_network.name, 0),
                    gateway: String::new(),
                }],
            },
            labels: expected_network.labels.clone(),
            containers: BTreeMap::from([(
                container.id.clone(),
                NetworkContainerObservation {
                    name: expected.container_name.clone(),
                    endpoint_id: "primary-endpoint-id".to_owned(),
                    ipv4_address: "198.18.0.2/28".to_owned(),
                    ipv6_address: String::new(),
                },
            )]),
        };
        let resources = expected.resource_set(
            Some(&volume),
            Some(&codex_session_volume),
            &container,
            Some(&network),
            None,
        );
        let volume_output = serde_json::to_vec(&json!({
            "Name": volume.name,
            "Driver": volume.driver,
            "Labels": volume.labels,
        }))
        .unwrap();
        let codex_session_volume_output = serde_json::to_vec(&json!({
            "Name": codex_session_volume.name,
            "Driver": codex_session_volume.driver,
            "Labels": codex_session_volume.labels,
        }))
        .unwrap();
        let container_output = serde_json::to_vec(&json!({
            "Id": container.id,
            "Name": container.name,
            "Config": {
                "Image": container.config.image,
                "User": container.config.user,
                "Labels": container.config.labels,
            },
            "HostConfig": {
                "NetworkMode": container.host_config.network_mode,
                "CapDrop": container.host_config.cap_drop,
                "SecurityOpt": container.host_config.security_opt,
                "RestartPolicy": {"Name": "no", "MaximumRetryCount": 0},
                "ExtraHosts": container.host_config.extra_hosts,
                "PortBindings": {
                    "2222/tcp": [{"HostIp": "127.0.0.1", "HostPort": ""}]
                },
            },
            "Mounts": container.mounts.iter().map(|mount| json!({
                "Type": "volume",
                "Name": mount.name,
                "Source": mount.source,
                "Destination": mount.destination,
                "RW": true,
            })).collect::<Vec<_>>(),
            "State": {"Running": true},
            "NetworkSettings": {"Networks": {
                (expected_network.name.clone()): {
                    "NetworkID": "network-id",
                    "EndpointID": "primary-endpoint-id",
                    "IPAddress": "198.18.0.2",
                    "GlobalIPv6Address": "",
                    "Aliases": [expected.container_name.clone()]
                }
            }, "Ports": {}},
        }))
        .unwrap();
        let network_output = serde_json::to_vec(&json!({
            "Name": network.name,
            "Id": network.id,
            "Driver": network.driver,
            "Internal": network.internal,
            "IPAM": {"Config": [{"Subnet": network.ipam.config[0].subnet}]},
            "Labels": network.labels,
            "Containers": {
                (container.id.clone()): {
                    "Name": expected.container_name,
                    "EndpointID": "primary-endpoint-id",
                    "IPv4Address": "198.18.0.2/28",
                    "IPv6Address": ""
                }
            }
        }))
        .unwrap();
        (
            resources,
            volume_output,
            codex_session_volume_output,
            container_output,
            network_output,
        )
    }

    fn interface_inventory_fixture() -> (
        serde_json::Value,
        serde_json::Value,
        serde_json::Value,
        ContainerNetworkEndpoint,
    ) {
        (
            json!([
                {"ifindex": 1, "ifname": "lo", "flags": ["LOOPBACK", "UP", "LOWER_UP"],
                 "link_type": "loopback", "mtu": 65536,
                 "addr_info": [{"family": "inet", "local": "127.0.0.1", "prefixlen": 8},
                               {"family": "inet6", "local": "::1", "prefixlen": 128}]},
                {"ifindex": 5, "ifname": "eth0", "flags": ["BROADCAST", "MULTICAST", "UP", "LOWER_UP"],
                 "link_type": "ether", "address": "02:00:00:00:00:02", "mtu": 1500,
                 "addr_info": [{"family": "inet", "local": "198.18.0.2", "prefixlen": 28,
                                "valid_life_time": 3600, "preferred_life_time": 1800}]},
                {"ifindex": 2, "ifname": "tunl0", "flags": ["NOARP"], "link_type": "ipip", "addr_info": []},
                {"ifindex": 3, "ifname": "sit0", "flags": ["NOARP"], "link_type": "sit", "addr_info": []},
                {"ifindex": 4, "ifname": "ip6tnl0", "flags": ["NOARP"], "link_type": "tunnel6", "addr_info": []}
            ]),
            json!([{"dst": "default", "gateway": "198.18.0.1", "dev": "eth0"},
                   {"type": "local", "dst": "127.0.0.1", "dev": "lo", "table": "local"}]),
            json!([{"type": "local", "dst": "::1", "dev": "lo", "table": "local"}]),
            ContainerNetworkEndpoint {
                network_id: "owned-network".to_owned(),
                endpoint_id: "owned-endpoint".to_owned(),
                ip_address: "198.18.0.2".to_owned(),
                global_ipv6_address: String::new(),
                mac_address: "02:00:00:00:00:02".to_owned(),
                gw_priority: 0,
                aliases: Vec::new(),
            },
        )
    }

    #[test]
    fn interface_inventory_discovers_roles_and_allows_inactive_runtime_links() {
        let (mut interfaces, mut v4, mut v6, endpoint) = interface_inventory_fixture();
        let original =
            super::observed_interface_inventory_digest(&interfaces, &v4, &v6, &endpoint).unwrap();
        assert_ne!(original, super::local_interface_inventory_digest());
        for (old, new) in [("lo", "local0"), ("eth0", "project0")] {
            for interface in interfaces.as_array_mut().unwrap() {
                if interface["ifname"] == old {
                    interface["ifname"] = json!(new);
                }
            }
            for route in v4
                .as_array_mut()
                .unwrap()
                .iter_mut()
                .chain(v6.as_array_mut().unwrap())
            {
                if route["dev"] == old {
                    route["dev"] = json!(new);
                }
            }
        }
        assert!(
            super::observed_interface_inventory_digest(&interfaces, &v4, &v6, &endpoint).is_ok()
        );
        interfaces.as_array_mut().unwrap().truncate(2);
        assert!(
            super::observed_interface_inventory_digest(&interfaces, &v4, &v6, &endpoint).is_ok()
        );
    }

    #[test]
    fn interface_inventory_rejects_ungoverned_or_inconsistent_paths() {
        type Change = fn(
            &mut serde_json::Value,
            &mut serde_json::Value,
            &mut serde_json::Value,
            &mut ContainerNetworkEndpoint,
        );
        let cases: [Change; 13] = [
            |links, _, _, _| links[2]["flags"] = json!(["UP"]),
            |links, _, _, _| {
                links[2]["addr_info"] =
                    json!([{"family": "inet6", "local": "fe80::2", "prefixlen": 64}])
            },
            |_, routes, _, _| {
                routes
                    .as_array_mut()
                    .unwrap()
                    .push(json!({"dst": "default", "dev": "tunl0"}))
            },
            |_, _, routes, _| {
                routes
                    .as_array_mut()
                    .unwrap()
                    .push(json!({"dst": "default", "dev": "sit0"}))
            },
            |_, _, routes, _| {
                routes
                    .as_array_mut()
                    .unwrap()
                    .push(json!({"dst": "default", "nexthops": [{"dev": "ip6tnl0"}]}))
            },
            |links, _, _, _| links[2]["ifindex"] = json!(1),
            |links, _, _, _| links[2]["ifname"] = json!("eth0"),
            |links, _, _, _| links[1]["flags"] = json!(["UP", false]),
            |links, _, _, _| links[1]["addr_info"][0]["family"] = json!("inet6"),
            |links, _, _, _| links[1]["addr_info"][0]["prefixlen"] = json!(33),
            |_, _, _, endpoint| endpoint.mac_address = "02:00:00:00:00:09".to_owned(),
            |_, _, _, endpoint| endpoint.ip_address = "198.18.0.3".to_owned(),
            |_, _, _, endpoint| endpoint.global_ipv6_address = "2001:db8::2".to_owned(),
        ];
        for (index, change) in cases.into_iter().enumerate() {
            let (mut links, mut v4, mut v6, mut endpoint) = interface_inventory_fixture();
            change(&mut links, &mut v4, &mut v6, &mut endpoint);
            assert!(
                super::observed_interface_inventory_digest(&links, &v4, &v6, &endpoint).is_err(),
                "case {index}"
            );
        }
    }

    #[test]
    fn interface_inventory_hash_ignores_order_and_countdowns_but_binds_real_changes() {
        let (mut links, mut v4, v6, mut endpoint) = interface_inventory_fixture();
        let original =
            super::observed_interface_inventory_digest(&links, &v4, &v6, &endpoint).unwrap();
        links[1]["addr_info"][0]["valid_life_time"] = json!(3590);
        links[1]["addr_info"][0]["preferred_life_time"] = json!(1790);
        links[1]["flags"].as_array_mut().unwrap().reverse();
        links.as_array_mut().unwrap().reverse();
        v4.as_array_mut().unwrap().reverse();
        assert_eq!(
            original,
            super::observed_interface_inventory_digest(&links, &v4, &v6, &endpoint).unwrap()
        );
        let baseline = links.clone();
        links[3]["mtu"] = json!(1400);
        assert_ne!(
            original,
            super::observed_interface_inventory_digest(&links, &v4, &v6, &endpoint).unwrap()
        );
        links = baseline;
        v4[1]["gateway"] = json!("198.18.0.4");
        assert_ne!(
            original,
            super::observed_interface_inventory_digest(&links, &v4, &v6, &endpoint).unwrap()
        );
        v4[1]["gateway"] = json!("198.18.0.1");
        endpoint.endpoint_id = "replacement-endpoint".to_owned();
        assert_ne!(
            original,
            super::observed_interface_inventory_digest(&links, &v4, &v6, &endpoint).unwrap()
        );
    }

    #[test]
    fn enforcement_program_binds_the_allowed_interface_policy() {
        let mut policy = restart_policy();
        let original = policy.enforcement_program_digest().unwrap();
        policy.interface_inventory_digest = Digest::of_text("different-allowed-roles");
        assert_ne!(original, policy.enforcement_program_digest().unwrap());
    }

    fn restart_policy() -> spacesuit_core::network_control::NetworkPolicyPlan {
        use spacesuit_core::network_control::*;
        let origin = NetworkId::new("primary-runtime").unwrap();
        NetworkPolicyPlan {
            policy_id: NetworkId::new("launch-policy-1").unwrap(),
            input: EffectiveNetworkInput {
                plan_fingerprint: Digest::of_text("accepted-plan"),
                default_egress: DefaultEgress::Deny,
                routes: Vec::new(),
                dns_mode: DnsMode::HostPolicyResolverOnly,
                dns_servers: Vec::new(),
                requested_publications: vec![RequestedPublication::codex_desktop_ssh().unwrap()],
                governed_origins: vec![GovernedOrigin {
                    origin_id: origin.clone(),
                    class: OriginClass::PrimaryRuntime,
                    provider: NetworkProvider::Docker,
                    ownership_id: NetworkId::new("owner-1").unwrap(),
                    control_handle: NetworkId::new("primary-container").unwrap(),
                }],
                codex_egress: CodexEgressRequirement::active(vec![ManagedCodexRoute::new(
                    NetworkId::new("codex-model").unwrap(),
                    ManagedRoutePurpose::CodexModel,
                    DnsName::new("api.openai.com").unwrap(),
                )])
                .unwrap(),
                containment_eligibility: ContainmentEligibility::new(
                    Digest::of_text("authority-report-1"),
                    std::iter::empty(),
                ),
            },
            provider: NetworkProvider::Docker,
            tls_handling: TlsHandling::EndToEndPassThrough,
            rules: vec![EnforcementRule {
                rule_id: NetworkId::new("launch-deny-1").unwrap(),
                origin_ids: vec![origin],
                action: EnforcementAction::DenyDefault,
                route_id: None,
            }],
            private_control_ingress: Vec::new(),
            probe_plan: vec![NetworkId::new("launch-probe-1").unwrap()],
            interface_inventory_digest: crate::local_interface_inventory_digest(),
            topology: LocalSingleContainerTopology::new(
                Digest::of_text("selected-image"),
                RemoteAppServerTransport::Disabled,
            ),
            admission_gate: AdmissionGatePlan::default(),
            enforcement_placement:
                EnforcementPlacement::PrimaryNetworkNamespaceKernelWorkloadInaccessible,
            unmatched_traffic_disposition:
                UnmatchedTrafficDisposition::DenyBothDirectionsAllIpProtocols,
            origin_identity_binding: OriginIdentityBinding::ProviderObservedAntiSpoof,
            data_plane_failure_mode: DataPlaneFailureMode::DenyOrNoConnectivity,
        }
    }

    #[test]
    fn retained_network_identity_is_stable_across_fresh_launch_provenance() {
        use spacesuit_core::network_control::NetworkId;
        let first = restart_policy();
        first.validate().unwrap();
        let mut next = first.clone();
        next.input.containment_eligibility.authority_report_digest =
            Digest::of_text("authority-report-2");
        next.input.plan_fingerprint = Digest::of_text("fresh-backend-observations-plan");
        next.policy_id = NetworkId::new("launch-policy-2").unwrap();
        next.rules[0].rule_id = NetworkId::new("launch-deny-2").unwrap();
        next.probe_plan[0] = NetworkId::new("launch-probe-2").unwrap();
        next.validate().unwrap();
        assert_ne!(
            Digest::of_json(&json!(first)).unwrap(),
            Digest::of_json(&json!(next)).unwrap()
        );
        assert_eq!(
            super::network_resource_policy_digest(&first).unwrap(),
            super::network_resource_policy_digest(&next).unwrap()
        );
    }

    #[test]
    fn retained_network_identity_distinguishes_effective_intent_changes() {
        use spacesuit_core::network_control::*;
        let baseline = restart_policy();
        let changes: [fn(&mut NetworkPolicyPlan); 9] = [
            |policy| {
                policy.input.containment_eligibility = ContainmentEligibility::new(
                    policy
                        .input
                        .containment_eligibility
                        .authority_report_digest
                        .clone(),
                    [ContainmentDisqualifyingGrant::RawHostEngineEndpoint],
                )
            },
            |policy| policy.input.default_egress = DefaultEgress::Allow,
            |policy| {
                policy.input.dns_servers.push(IpAddress::Ipv4 {
                    address: "1.1.1.1".parse().unwrap(),
                })
            },
            |policy| policy.input.requested_publications[0].environment_port = 3333,
            |policy| {
                policy.input.governed_origins[0].ownership_id =
                    NetworkId::new("other-owner").unwrap()
            },
            |policy| {
                policy.input.codex_egress =
                    CodexEgressRequirement::active(vec![ManagedCodexRoute::new(
                        NetworkId::new("codex-model").unwrap(),
                        ManagedRoutePurpose::CodexModel,
                        DnsName::new("chatgpt.com").unwrap(),
                    )])
                    .unwrap()
            },
            |policy| policy.topology.installer.image_digest = Digest::of_text("different-image"),
            |policy| policy.rules[0].action = EnforcementAction::AllowRoute,
            |policy| {
                policy
                    .input
                    .routes
                    .push(NetworkRoute::Transport(TransportRoute {
                        route_id: NetworkId::new("user-grant").unwrap(),
                        destination: Destination::DnsName {
                            value: DnsName::new("example.com").unwrap(),
                        },
                        protocols: vec![TransportProtocol::Tcp],
                        ports: vec![443],
                        routing_mode: RoutingMode::HostPolicyGateway,
                    }))
            },
        ];
        let expected = super::network_resource_policy_digest(&baseline).unwrap();
        for (index, change) in changes.into_iter().enumerate() {
            let mut changed = baseline.clone();
            change(&mut changed);
            assert_ne!(
                expected,
                super::network_resource_policy_digest(&changed).unwrap(),
                "intent change {index}"
            );
        }
    }

    #[test]
    fn retained_network_reuse_requires_exact_stopped_owned_resources_and_current_intent() {
        let plan: WorkspacePlan = serde_json::from_value(json!({
            "workspaceId": "workspace-1", "runtimePath": "/workspace",
            "creation": {"mode": "local-only", "initialBranch": "main"},
            "durability": "durable", "pushPolicy": "disabled-until-user-configures"
        }))
        .unwrap();
        for case in [
            "exact",
            "running",
            "owner",
            "instance",
            "replacement",
            "unknown-compute",
            "intent",
            "image",
            "network-proof",
            "network-peer",
            "privileged",
        ] {
            let request = ensure_request(PreparedWorkspace::Local(plan.clone()));
            let mut expected = ExpectedWorkspace::new(
                &target(),
                &metadata(),
                &request,
                Id::new(plan.workspace_id()).unwrap(),
                super::digest_json(&plan).unwrap(),
            )
            .unwrap();
            let (
                mut recorded,
                volume_output,
                codex_session_volume_output,
                container_output,
                network_output,
            ) = stopped_recorded_resources();
            let mut container: serde_json::Value =
                serde_json::from_slice(&container_output).unwrap();
            let mut network: serde_json::Value = serde_json::from_slice(&network_output).unwrap();
            recorded.network_access = crate::DockerNetworkAccess::Isolated;
            let creation_policy = Digest::of_text("creation-policy-with-earlier-provenance");
            network["Labels"][super::LABEL_NETWORK_POLICY] = json!(creation_policy);
            let labels = serde_json::from_value(network["Labels"].clone()).unwrap();
            recorded.network_ownership = Some(super::ownership_proof(
                &super::provider_id(&target()).unwrap(),
                recorded.network_name.as_deref().unwrap(),
                &labels,
            ));
            container["Config"]["User"] = json!("0");
            container["Config"]["Entrypoint"] = json!(["/usr/bin/tini", "--"]);
            container["Config"]["Cmd"] = json!([super::ADMISSION_SUPERVISOR_PATH]);
            container["Config"]["Env"] = json!(["PATH=/usr/bin:/bin"]);
            container["Config"]["OpenStdin"] = json!(true);
            container["Config"]["StdinOnce"] = json!(true);
            container["HostConfig"]["Dns"] = json!([super::POLICY_RESOLVER_ADDRESS]);
            container["HostConfig"]["DnsOptions"] = json!(["attempts:1", "timeout:1"]);
            container["HostConfig"]["ExtraHosts"] =
                json!([format!("{}:host-gateway", super::HOST_GATEWAY_NAME)]);
            let current_policy = Digest::of_text("current-policy");
            let expected_network = expected.network.as_mut().unwrap();
            expected_network.labels.insert(
                super::LABEL_NETWORK_POLICY.to_owned(),
                current_policy.to_string(),
            );
            expected_network.restricted = Some(super::ExpectedRestrictedNetwork {
                policy_digest: current_policy,
                supervisor_identity_digest: expected.image.admission_supervisor_identity(),
                publications: vec![
                    spacesuit_core::network_control::RequestedPublication::codex_desktop_ssh()
                        .unwrap(),
                ],
            });
            match case {
                "running" => container["State"]["Running"] = json!(true),
                "owner" => recorded.owner_id = Id::new("other-owner").unwrap(),
                "instance" => {
                    recorded.environment_instance_id = EnvironmentInstanceId::new("other").unwrap()
                }
                "replacement" => container["Id"] = json!("replacement-container"),
                "unknown-compute" => recorded.compute_instance_id = None,
                "intent" => {
                    expected.container_labels.insert(
                        super::LABEL_INTENT.to_owned(),
                        Digest::of_text("changed-intent").to_string(),
                    );
                    expected.network.as_mut().unwrap().labels.insert(
                        super::LABEL_INTENT.to_owned(),
                        Digest::of_text("changed-intent").to_string(),
                    );
                }
                "image" => {
                    expected.image =
                        ContainerImage::new(format!("sha256:{}", "b".repeat(64))).unwrap()
                }
                "network-proof" => {
                    network["Labels"][super::LABEL_NETWORK_POLICY] =
                        json!(Digest::of_text("unrecorded-policy"));
                }
                "network-peer" => {
                    network["Containers"]["peer-id"] = json!({"Name":"peer", "EndpointID":"peer-endpoint", "IPv4Address":"198.18.0.3/28", "IPv6Address":""})
                }
                "privileged" => container["HostConfig"]["Privileged"] = json!(true),
                "exact" => {}
                _ => unreachable!(),
            }
            let calls = Arc::new(Mutex::new(Vec::new()));
            let mut provider = DockerFoundationProvider::with_runner(
                target(),
                Box::new(SshRestorePreflightRunner {
                    calls: Arc::clone(&calls),
                    volume_output,
                    codex_session_volume_output,
                    container_output: serde_json::to_vec(&container).unwrap(),
                    network_output: serde_json::to_vec(&network).unwrap(),
                    retained_host_public_key: None,
                }),
            );
            let result = provider.bind_retained_network(&mut expected, &recorded);
            assert_eq!(
                result.is_ok(),
                matches!(case, "exact" | "intent"),
                "retained case {case}"
            );
            assert!(calls.lock().unwrap().iter().all(|call| {
                call.iter()
                    .any(|argument| matches!(argument.as_str(), "inspect" | "ls"))
            }));
            if case == "exact" {
                assert_eq!(
                    expected.network.unwrap().restricted.unwrap().policy_digest,
                    creation_policy
                );
            }
        }
    }

    fn stopped_recorded_resources() -> (super::DockerResourceSet, Vec<u8>, Vec<u8>, Vec<u8>, Vec<u8>)
    {
        let (
            mut resources,
            volume_output,
            codex_session_volume_output,
            container_output,
            network_output,
        ) = recorded_resources();
        resources.running = false;
        let mut container: serde_json::Value = serde_json::from_slice(&container_output).unwrap();
        container["State"]["Running"] = json!(false);
        let network_name = resources.network_name.as_deref().unwrap();
        for field in ["EndpointID", "IPAddress", "GlobalIPv6Address"] {
            container["NetworkSettings"]["Networks"][network_name][field] = json!("");
        }
        let mut network: serde_json::Value = serde_json::from_slice(&network_output).unwrap();
        network["Containers"] = json!({});
        (
            resources,
            volume_output,
            codex_session_volume_output,
            serde_json::to_vec(&container).unwrap(),
            serde_json::to_vec(&network).unwrap(),
        )
    }

    #[test]
    fn recorded_default_container_requires_exact_loopback_desktop_ssh_publication() {
        let (resources, _, _, container_output, _) = recorded_resources();
        let observed: ContainerObservation = serde_json::from_slice(&container_output).unwrap();
        assert!(super::recorded_matches_container(
            &resources,
            &observed,
            &target(),
        ));

        let mut widened: serde_json::Value = serde_json::from_slice(&container_output).unwrap();
        widened["HostConfig"]["PortBindings"]["2222/tcp"][0]["HostIp"] = json!("0.0.0.0");
        let widened: ContainerObservation = serde_json::from_value(widened).unwrap();
        assert!(!super::recorded_matches_container(
            &resources,
            &widened,
            &target(),
        ));
    }

    #[test]
    fn owned_network_membership_is_exact_and_rejects_a_peer_environment() {
        let (_, _, _, container_output, network_output) = recorded_resources();
        let primary: ContainerObservation = serde_json::from_slice(&container_output).unwrap();
        let mut network: NetworkObservation = serde_json::from_slice(&network_output).unwrap();
        assert_eq!(network.containers.len(), 1);
        assert!(network.has_exact_primary_member(&primary));

        network.containers.insert(
            "other-container-id".to_owned(),
            NetworkContainerObservation {
                name: "other-project-environment".to_owned(),
                endpoint_id: "other-endpoint".to_owned(),
                ipv4_address: "198.18.0.3/28".to_owned(),
                ipv6_address: String::new(),
            },
        );
        assert_ne!(network.containers.len(), 1);

        network.containers.remove("other-container-id");
        network.containers.get_mut(&primary.id).unwrap().name = "wrong-environment".to_owned();
        assert!(!network.has_exact_primary_member(&primary));
    }

    #[test]
    fn stopped_primary_network_shapes_are_closed_and_exact() {
        let (_, _, _, container_output, network_output) = recorded_resources();
        let mut primary_value: serde_json::Value =
            serde_json::from_slice(&container_output).unwrap();
        primary_value["State"]["Running"] = json!(false);
        let network_name = primary_value["HostConfig"]["NetworkMode"]
            .as_str()
            .unwrap()
            .to_owned();
        for field in ["NetworkID", "EndpointID", "IPAddress", "GlobalIPv6Address"] {
            primary_value["NetworkSettings"]["Networks"][&network_name][field] = json!("");
        }
        let mut network: NetworkObservation = serde_json::from_slice(&network_output).unwrap();
        network.containers.clear();
        let primary: ContainerObservation = serde_json::from_value(primary_value.clone()).unwrap();
        assert_eq!(
            network.exact_primary_member_count(&primary, &network_name),
            Some(0)
        );

        primary_value["NetworkSettings"]["Networks"][&network_name]["NetworkID"] =
            json!(network.id);
        let stopped: ContainerObservation = serde_json::from_value(primary_value.clone()).unwrap();
        assert_eq!(
            network.exact_primary_member_count(&stopped, &network_name),
            Some(0)
        );

        let mut no_runtime_networks = primary_value.clone();
        no_runtime_networks["NetworkSettings"]["Networks"] = json!({});
        let no_runtime_networks: ContainerObservation =
            serde_json::from_value(no_runtime_networks).unwrap();
        assert_eq!(
            network.exact_primary_member_count(&no_runtime_networks, &network_name),
            Some(0)
        );

        let mut extra_network = primary_value.clone();
        extra_network["NetworkSettings"]["Networks"]["other-network"] =
            extra_network["NetworkSettings"]["Networks"][&network_name].clone();
        let extra_network: ContainerObservation = serde_json::from_value(extra_network).unwrap();
        assert_eq!(
            network.exact_primary_member_count(&extra_network, &network_name),
            None
        );

        primary_value["State"]["Running"] = json!(true);
        let running: ContainerObservation = serde_json::from_value(primary_value).unwrap();
        assert_eq!(
            network.exact_primary_member_count(&running, &network_name),
            None
        );
    }

    #[test]
    fn lifecycle_observation_retry_stops_at_the_fixed_attempt_bound() {
        let mut observations = 0;
        let mut waits = 0;
        let result = super::bounded_lifecycle_observation(
            || {
                observations += 1;
                Ok::<Option<()>, ()>(None)
            },
            || waits += 1,
        )
        .unwrap();
        assert!(result.is_none());
        assert_eq!(observations, super::LIFECYCLE_OBSERVATION_ATTEMPTS);
        assert_eq!(waits + 1, observations);
    }

    #[test]
    fn radio_hub_address_uses_the_last_usable_owned_network_address() {
        let (_, _, _, _, network_output) = recorded_resources();
        let network: NetworkObservation = serde_json::from_slice(&network_output).unwrap();
        let subnet = network.ipam.config[0].subnet.split_once('/').unwrap().0;
        let mut expected = subnet.parse::<std::net::Ipv4Addr>().unwrap().octets();
        expected[3] += 14;
        assert_eq!(
            super::radio_hub_ipv4(&network).unwrap(),
            std::net::Ipv4Addr::from(expected)
        );
    }

    #[test]
    fn ordinary_network_survives_replaceable_compute_intent_and_image_changes() {
        // TC-CON-NETWORK-CONTROL-001: retained network ownership outlives compute.
        let (mut recorded, _, _, _, network_output) = recorded_resources();
        let network: NetworkObservation = serde_json::from_slice(&network_output).unwrap();
        let mut successor = super::ExpectedNetwork {
            name: network.name.clone(),
            restricted: None,
            labels: network.labels.clone(),
        };
        for (key, value) in [
            (super::LABEL_OPERATION, "successor-operation".to_owned()),
            (super::LABEL_IDEMPOTENCY, "successor-idempotency".to_owned()),
            (
                super::LABEL_INTENT,
                Digest::of_text("successor-intent").to_string(),
            ),
        ] {
            successor.labels.insert(key.to_owned(), value);
        }
        assert!(!successor.structure_matches(&network, true));
        assert!(successor.structure_matches(&network, false));

        recorded.image = ContainerImage::new(format!("sha256:{}", "d".repeat(64))).unwrap();
        successor.labels.insert(
            super::LABEL_IMAGE.to_owned(),
            recorded.image.as_str().to_owned(),
        );
        assert!(!successor.structure_matches(&network, true));
        assert!(successor.structure_matches(&network, false));
        assert!(super::recorded_matches_network(
            &recorded,
            &network,
            &target()
        ));

        recorded.runtime_user = Id::new("another-runtime-user").unwrap();
        assert!(super::recorded_matches_network(
            &recorded,
            &network,
            &target()
        ));

        recorded.network_ownership.as_mut().unwrap().receipt_digest =
            Digest::of_text("different-network-proof");
        assert!(!super::recorded_matches_network(
            &recorded,
            &network,
            &target()
        ));
    }

    #[test]
    fn retained_ordinary_network_checks_ownership_and_structure_independently_of_compute() {
        // TC-CON-NETWORK-CONTROL-001: ordinary ownership is independent of compute.
        let (_, _, _, _, network_output) = recorded_resources();
        let mut network: NetworkObservation = serde_json::from_slice(&network_output).unwrap();
        network.labels.insert(
            super::LABEL_REMOTE_REF.to_owned(),
            r#"{"kind":"branch","value":"main"}"#.to_owned(),
        );
        network
            .labels
            .insert(super::LABEL_REMOTE_COMMIT.to_owned(), "a".repeat(40));
        let expected = super::ExpectedNetwork {
            name: network.name.clone(),
            restricted: None,
            labels: network.labels.clone(),
        };
        assert!(expected.structure_matches(&network, false));
        for key in [
            super::LABEL_OWNER,
            super::LABEL_ENVIRONMENT,
            super::LABEL_WORKSPACE,
            super::LABEL_NONCE,
            super::LABEL_TARGET,
            super::LABEL_RESOURCE_KIND,
        ] {
            let original = network
                .labels
                .insert(key.to_owned(), "different".to_owned())
                .unwrap();
            assert!(
                !expected.structure_matches(&network, false),
                "changed {key}"
            );
            network.labels.remove(key);
            assert!(
                !expected.structure_matches(&network, false),
                "missing {key}"
            );
            network.labels.insert(key.to_owned(), original);
        }
        for key in [
            super::LABEL_OPERATION,
            super::LABEL_IDEMPOTENCY,
            super::LABEL_IMAGE,
            super::LABEL_INTENT,
            super::LABEL_PLAN,
            super::LABEL_RUNTIME_USER,
            super::LABEL_ENGINE_AUTHORITY,
            super::LABEL_PRIVATE_ENGINE_PLAN,
            super::LABEL_RUNTIME_SECURITY,
            super::LABEL_GPUS,
            super::LABEL_REMOTE_REF,
            super::LABEL_REMOTE_COMMIT,
        ] {
            let original = network
                .labels
                .insert(key.to_owned(), "different".to_owned())
                .unwrap();
            assert!(
                expected.structure_matches(&network, false),
                "historical {key}"
            );
            network.labels.remove(key);
            assert!(expected.structure_matches(&network, false), "unused {key}");
            network.labels.insert(key.to_owned(), original);
        }
        network.labels.insert(
            super::LABEL_NETWORK_POLICY.to_owned(),
            Digest::of_text("restricted").to_string(),
        );
        assert!(!expected.structure_matches(&network, false));
        network.labels.remove(super::LABEL_NETWORK_POLICY);
        network.internal = true;
        assert!(!expected.structure_matches(&network, false));
        network.internal = false;
        network.ipam.config[0].subnet = "192.0.2.0/28".to_owned();
        assert!(!expected.structure_matches(&network, false));
    }

    #[test]
    fn restricted_network_reuse_keeps_exact_compute_intent_and_policy_binding() {
        // TC-CON-NETWORK-CONTROL-001: ordinary reuse cannot relax strong mode.
        let (_, _, _, _, network_output) = recorded_resources();
        let mut network: NetworkObservation = serde_json::from_slice(&network_output).unwrap();
        let policy = Digest::of_text("restricted-policy");
        network
            .labels
            .insert(super::LABEL_NETWORK_POLICY.to_owned(), policy.to_string());
        let expected = super::ExpectedNetwork {
            name: network.name.clone(),
            restricted: Some(super::ExpectedRestrictedNetwork {
                policy_digest: policy,
                supervisor_identity_digest: Digest::of_text("supervisor"),
                publications: vec![super::RequestedPublication::codex_desktop_ssh().unwrap()],
            }),
            labels: network.labels.clone(),
        };
        assert!(expected.structure_matches(&network, true));
        for (key, value) in [
            (super::LABEL_IMAGE, format!("sha256:{}", "d".repeat(64))),
            (
                super::LABEL_INTENT,
                Digest::of_text("different-intent").to_string(),
            ),
            (
                super::LABEL_NETWORK_POLICY,
                Digest::of_text("different-policy").to_string(),
            ),
        ] {
            let original = network.labels.insert(key.to_owned(), value).unwrap();
            assert!(
                !expected.structure_matches(&network, false),
                "changed {key}"
            );
            network.labels.insert(key.to_owned(), original);
        }
    }

    #[test]
    fn partial_network_recovery_accepts_only_the_exact_radio_hub_attachment() {
        let (resources, _, _, _, network_output) = recorded_resources();
        let mut network: NetworkObservation = serde_json::from_slice(&network_output).unwrap();
        let mut successor_labels = network.labels.clone();
        successor_labels.insert(
            super::LABEL_OPERATION.to_owned(),
            "successor-operation".to_owned(),
        );
        successor_labels.insert(
            super::LABEL_IDEMPOTENCY.to_owned(),
            "successor-idempotency".to_owned(),
        );
        successor_labels.insert(
            super::LABEL_INTENT.to_owned(),
            Digest::of_text("successor-intent").to_string(),
        );
        let successor = super::ExpectedNetwork {
            name: network.name.clone(),
            restricted: None,
            labels: successor_labels,
        };
        assert!(!successor.structure_matches(&network, true));
        assert!(successor.structure_matches(&network, false));
        let ipv4 = super::radio_hub_ipv4(&network).unwrap();
        let alias = super::radio_hub_alias(
            &resources.owner_id,
            &resources.environment_id,
            &resources.workspace_id,
        );
        let mut hub = ContainerObservation {
            id: "radio-hub-container-id".to_owned(),
            image_id: format!("sha256:{}", "a".repeat(64)),
            name: format!("/{}", super::RADIO_HUB_CONTAINER),
            config: ContainerConfig::default(),
            host_config: ContainerHostConfig::default(),
            mounts: Vec::new(),
            state: ContainerState {
                running: true,
                health: None,
            },
            network_settings: ContainerNetworkSettings {
                networks: BTreeMap::from([(
                    network.name.clone(),
                    ContainerNetworkEndpoint {
                        network_id: network.id.clone(),
                        endpoint_id: "radio-hub-endpoint-id".to_owned(),
                        ip_address: ipv4.to_string(),
                        global_ipv6_address: String::new(),
                        mac_address: "02:00:00:00:00:03".to_owned(),
                        gw_priority: -1,
                        aliases: vec![alias.clone()],
                    },
                )]),
                ports: BTreeMap::new(),
            },
        };
        network.containers.insert(
            hub.id.clone(),
            NetworkContainerObservation {
                name: super::RADIO_HUB_CONTAINER.to_owned(),
                endpoint_id: "radio-hub-endpoint-id".to_owned(),
                ipv4_address: format!("{ipv4}/28"),
                ipv6_address: String::new(),
            },
        );
        let attachment = super::RadioHubAttachment {
            container_id: hub.id.clone(),
            ipv4,
            alias,
        };
        assert!(DockerFoundationProvider::radio_hub_attachment_matches(
            &network,
            &hub,
            &attachment,
        ));
        network
            .containers
            .remove(resources.compute_instance_id.as_ref().unwrap().as_str())
            .unwrap();
        assert!(DockerFoundationProvider::radio_hub_is_only_network_member(
            &network,
            &resources.owner_id,
            &resources.environment_id,
            &resources.workspace_id,
            &hub,
        ));
        network.containers.insert(
            "foreign-container-id".to_owned(),
            NetworkContainerObservation {
                name: "foreign-container".to_owned(),
                endpoint_id: "foreign-endpoint-id".to_owned(),
                ipv4_address: "198.18.0.3/28".to_owned(),
                ipv6_address: String::new(),
            },
        );
        assert!(!DockerFoundationProvider::radio_hub_is_only_network_member(
            &network,
            &resources.owner_id,
            &resources.environment_id,
            &resources.workspace_id,
            &hub,
        ));
        network.containers.remove("foreign-container-id");
        hub.network_settings
            .networks
            .get_mut(&network.name)
            .unwrap()
            .gw_priority = 0;
        assert!(!DockerFoundationProvider::radio_hub_attachment_matches(
            &network,
            &hub,
            &attachment,
        ));
        assert!(!DockerFoundationProvider::radio_hub_is_only_network_member(
            &network,
            &resources.owner_id,
            &resources.environment_id,
            &resources.workspace_id,
            &hub,
        ));
    }

    #[test]
    fn hub_recovery_accepts_only_recorded_radio_control_resources() {
        let (mut resources, _, _, container, network) = recorded_resources();
        let primary: ContainerObservation = serde_json::from_slice(&container).unwrap();
        let network: NetworkObservation = serde_json::from_slice(&network).unwrap();
        resources.private_control_ingress = Some(PrivateControlIngress::radio_hub_ssh().unwrap());
        assert!(super::missing_recorded_radio_control_primary_is_stale(
            &resources,
            &network,
            &target(),
        ));
        assert!(super::recorded_radio_control_resources_match(
            &resources,
            &primary,
            &network,
            &target(),
        ));

        resources.private_control_ingress = None;
        assert!(!super::recorded_radio_control_resources_match(
            &resources,
            &primary,
            &network,
            &target(),
        ));

        let (mut crossed, _, _, _, crossed_network) = recorded_resources();
        crossed.private_control_ingress = Some(PrivateControlIngress::radio_hub_ssh().unwrap());
        crossed.workspace_id = Id::new("crossed-workspace").unwrap();
        assert!(!super::missing_recorded_radio_control_primary_is_stale(
            &crossed,
            &serde_json::from_slice(&crossed_network).unwrap(),
            &target(),
        ));

        let (mut stopped, _, _, primary, network) = stopped_recorded_resources();
        stopped.private_control_ingress = Some(PrivateControlIngress::radio_hub_ssh().unwrap());
        assert!(super::recorded_radio_control_resources_match(
            &stopped,
            &serde_json::from_slice(&primary).unwrap(),
            &serde_json::from_slice(&network).unwrap(),
            &target(),
        ));
    }

    #[test]
    fn private_control_ingress_is_reconcilable_state_not_docker_resource_identity() {
        let local_plan: WorkspacePlan = serde_json::from_value(json!({
            "workspaceId": "workspace-1",
            "runtimePath": "/workspace",
            "creation": {"mode": "local-only", "initialBranch": "main"},
            "durability": "durable",
            "pushPolicy": "disabled-until-user-configures"
        }))
        .unwrap();
        let request = ensure_request(PreparedWorkspace::Local(local_plan.clone()));
        let route = PrivateControlIngress::radio_hub_ssh().unwrap();
        let radio_request = request
            .clone()
            .with_private_control_ingress(route.clone())
            .unwrap();
        let expected = ExpectedWorkspace::new(
            &target(),
            &metadata(),
            &request,
            Id::new(local_plan.workspace_id()).unwrap(),
            super::digest_json(&local_plan).unwrap(),
        )
        .unwrap();
        let radio_expected = ExpectedWorkspace::new(
            &target(),
            &metadata(),
            &radio_request,
            Id::new(local_plan.workspace_id()).unwrap(),
            super::digest_json(&local_plan).unwrap(),
        )
        .unwrap();

        assert_eq!(expected.container_name, radio_expected.container_name);
        assert_eq!(expected.container_labels, radio_expected.container_labels);
        assert_eq!(
            expected.network.as_ref().unwrap().labels,
            radio_expected.network.as_ref().unwrap().labels
        );
        assert!(expected.private_control_ingress.is_none());
        assert_eq!(radio_expected.private_control_ingress, Some(route));
    }

    #[test]
    fn private_hub_and_host_publication_rules_are_source_exact() {
        let route =
            spacesuit_core::network_control::PrivateControlIngress::radio_hub_ssh().unwrap();
        let realized = spacesuit_core::network_control::RealizedPrivateControlIngress {
            route_id: route.route_id.clone(),
            peer: route.peer,
            protocol: route.protocol,
            environment_port: route.environment_port,
            identity_binding: route.identity_binding,
            source_address: spacesuit_core::network_control::IpAddress::Ipv4 {
                address: "198.18.1.14".parse().unwrap(),
            },
            provider_handle: spacesuit_core::network_control::NetworkId::new(
                "docker-private-control-test",
            )
            .unwrap(),
        };
        let desktop =
            spacesuit_core::network_control::RequestedPublication::codex_desktop_ssh().unwrap();
        for bridge_gateway in ["198.18.1.1", "192.168.65.254"] {
            let mut program = String::new();
            super::append_input_filter_rules(
                &mut program,
                "192.168.65.254".parse().unwrap(),
                bridge_gateway.parse().unwrap(),
                std::slice::from_ref(&realized),
                std::slice::from_ref(&desktop),
            )
            .unwrap();
            let expected: BTreeSet<_> = ["198.18.1.14", "192.168.65.254", bridge_gateway]
                .into_iter()
                .map(|source| {
                    format!("add rule inet spacesuit input_filter ip saddr {source} tcp dport 2222 accept")
                })
                .collect();
            assert_eq!(program.lines().count(), expected.len());
            assert_eq!(
                program.lines().map(str::to_owned).collect::<BTreeSet<_>>(),
                expected
            );
        }
        let mut no_publication = String::new();
        super::append_input_filter_rules(
            &mut no_publication,
            "192.168.65.254".parse().unwrap(),
            "198.18.1.1".parse().unwrap(),
            &[],
            &[],
        )
        .unwrap();
        assert!(no_publication.is_empty());
        realized.validate_against(&route).unwrap();
    }

    #[test]
    fn publication_gateway_requires_a_usable_address_on_the_verified_owned_network() {
        let (_, _, _, _, network_output) = recorded_resources();
        let mut network: NetworkObservation = serde_json::from_slice(&network_output).unwrap();
        let expected = super::ExpectedNetwork {
            name: network.name.clone(),
            restricted: None,
            labels: network.labels.clone(),
        };
        // Missing gateway evidence is rejected even though ordinary inspection
        // can read a network that has no publication gateway.
        assert!(expected.bridge_gateway(&network).is_err());
        let subnet = network.ipam.config[0].subnet.split_once('/').unwrap().0;
        let subnet = u32::from(subnet.parse::<std::net::Ipv4Addr>().unwrap());
        for offset in [0, 1, 7, 13, 15, 16] {
            let gateway = std::net::Ipv4Addr::from(subnet + offset);
            network.ipam.config[0].gateway = gateway.to_string();
            let result = expected.bridge_gateway(&network);
            assert_eq!(result.is_ok(), (1..15).contains(&offset), "{gateway}");
            if let Ok(observed) = result {
                assert_eq!(observed, gateway);
            }
        }
        for gateway in ["not-an-address", "::1", "192.168.65.254"] {
            network.ipam.config[0].gateway = gateway.to_owned();
            assert!(expected.bridge_gateway(&network).is_err(), "{gateway}");
        }
        network.ipam.config[0].gateway = std::net::Ipv4Addr::from(subnet + 1).to_string();
        network
            .labels
            .insert(super::LABEL_OWNER.to_owned(), "another-owner".to_owned());
        assert!(expected.bridge_gateway(&network).is_err());
    }

    #[test]
    fn radio_hub_verification_requires_the_product_runtime_identity() {
        let image_id = format!("sha256:{}", "a".repeat(64));
        let compose_content_identity = format!("sha256:{}", "b".repeat(64));
        let hub = json!({
            "Image": image_id,
            "Id": "radio-hub-container-id",
            "Name": "/spacesuit-radio-hub",
            "Config": {
                "Image": "spacesuit-radio-hub:test",
                "User": super::RADIO_HUB_RUNTIME_USER,
                "Env": ["PATH=/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin"],
                "Entrypoint": super::RADIO_HUB_ENTRYPOINT,
                "Cmd": super::RADIO_HUB_COMMAND,
                "Healthcheck": {
                    "Test": [
                        "CMD",
                        "/usr/local/bin/spacesuit-radio-hub",
                        "health",
                        "--socket",
                        "/run/spacesuit-radio-hub.sock"
                    ],
                    "Interval": 10000000000_i64,
                    "Timeout": 3000000000_i64,
                    "Retries": 3,
                    "StartPeriod": 10000000000_i64
                },
                "Labels": {
                    (super::RADIO_HUB_ROLE_LABEL): super::RADIO_HUB_ROLE,
                    (super::RADIO_HUB_CONTRACT_LABEL): super::RADIO_HUB_CONTRACT,
                    (super::RADIO_HUB_COMPOSE_PROJECT_LABEL): "spacesuit-system",
                    (super::RADIO_HUB_COMPOSE_SERVICE_LABEL): super::RADIO_HUB_COMPOSE_SERVICE,
                    (super::RADIO_HUB_COMPOSE_IMAGE_LABEL): compose_content_identity
                }
            },
            "HostConfig": {
                "NetworkMode": "spacesuit-radio-system",
                "Privileged": false,
                "ReadonlyRootfs": true,
                "CapDrop": ["ALL"],
                "SecurityOpt": ["no-new-privileges:true"],
                "RestartPolicy": {"Name": "unless-stopped", "MaximumRetryCount": 0},
                "Binds": [
                    "spacesuit-radio-hub-state:/var/lib/spacesuit/state:rw",
                    "spacesuit-radio-hub-secrets:/var/lib/spacesuit/secrets:rw",
                    "spacesuit-runtime-controller-control:/run/spacesuit/runtime-controller:ro"
                ],
                "Tmpfs": {
                    "/run": "rw,noexec,nosuid,nodev,size=16m,mode=0700,uid=10001,gid=10001",
                    "/tmp": "rw,noexec,nosuid,nodev,size=16m,mode=0700,uid=10001,gid=10001"
                }
            },
            "Mounts": [
                {
                    "Type": "volume",
                    "Name": "spacesuit-radio-hub-state",
                    "Source": "/var/lib/docker/volumes/spacesuit-radio-hub-state/_data",
                    "Destination": "/var/lib/spacesuit/state",
                    "RW": true
                },
                {
                    "Type": "volume",
                    "Name": "spacesuit-radio-hub-secrets",
                    "Source": "/var/lib/docker/volumes/spacesuit-radio-hub-secrets/_data",
                    "Destination": "/var/lib/spacesuit/secrets",
                    "RW": true
                },
                {
                    "Type": "volume",
                    "Name": "spacesuit-runtime-controller-control",
                    "Source": "/var/lib/docker/volumes/spacesuit-runtime-controller-control/_data",
                    "Destination": "/run/spacesuit/runtime-controller",
                    "RW": false
                }
            ],
            "State": {"Running": true, "Health": {"Status": "healthy"}},
            "NetworkSettings": {
                "Networks": {
                    "spacesuit-radio-system": {
                        "NetworkID": "radio-system-network-id",
                        "EndpointID": "radio-system-endpoint-id",
                        "IPAddress": "192.168.144.2",
                        "GlobalIPv6Address": "",
                        "GwPriority": 0,
                        "Aliases": ["spacesuit-radio-hub", "radio-hub"]
                    }
                },
                "Ports": {}
            }
        });
        let accepted: ContainerObservation = serde_json::from_value(hub.clone()).unwrap();
        assert!(super::radio_hub_container_is_verified(&accepted, true));

        let path = "PATH=/usr/local/sbin:/usr/local/bin:/usr/bin:/usr/sbin:/sbin:/bin";
        let certificates = "SSL_CERT_FILE=/etc/ssl/certs/ca-certificates.crt";
        for (environment, accepted) in [
            (vec![path, certificates], true),
            (vec![certificates, path], true),
            (vec![], false),
            (vec![certificates], false),
            (vec![path, path], false),
            (vec![path, certificates, certificates], false),
            (vec![path, "SSL_CERT_FILE=/tmp/foreign-ca.pem"], false),
            (vec![path, "SSL_CERT_FILE="], false),
            (vec![path, "LD_PRELOAD=/tmp/foreign.so"], false),
        ] {
            let mut candidate = hub.clone();
            candidate["Config"]["Env"] = json!(environment);
            let candidate: ContainerObservation = serde_json::from_value(candidate).unwrap();
            assert_eq!(
                super::radio_hub_container_is_verified(&candidate, true),
                accepted,
                "unexpected Hub environment disposition: {environment:?}"
            );
        }

        let mut wrong_image = hub.clone();
        wrong_image["Image"] = json!("sha256:not-a-digest");
        let wrong_image: ContainerObservation = serde_json::from_value(wrong_image).unwrap();
        assert!(!super::radio_hub_container_is_verified(&wrong_image, true));

        let mut wrong_compose_identity = hub.clone();
        wrong_compose_identity["Config"]["Labels"][super::RADIO_HUB_COMPOSE_IMAGE_LABEL] =
            json!("sha256:not-a-digest");
        let wrong_compose_identity: ContainerObservation =
            serde_json::from_value(wrong_compose_identity).unwrap();
        assert!(!super::radio_hub_container_is_verified(
            &wrong_compose_identity,
            true
        ));

        let mut extra_security_option = hub.clone();
        extra_security_option["HostConfig"]["SecurityOpt"] =
            json!(["no-new-privileges:true", "seccomp=unconfined"]);
        let extra_security_option: ContainerObservation =
            serde_json::from_value(extra_security_option).unwrap();
        assert!(!super::radio_hub_container_is_verified(
            &extra_security_option,
            true
        ));

        let mut wrong_identity = hub.clone();
        wrong_identity["Config"]["User"] = json!("10001:10002");
        let wrong_identity: ContainerObservation = serde_json::from_value(wrong_identity).unwrap();
        assert!(!super::radio_hub_container_is_verified(
            &wrong_identity,
            true
        ));

        let mut extra_mount = hub.clone();
        extra_mount["HostConfig"]["Binds"]
            .as_array_mut()
            .unwrap()
            .push(json!("foreign-volume:/foreign:ro"));
        extra_mount["Mounts"].as_array_mut().unwrap().push(json!({
            "Type": "volume",
            "Name": "foreign-volume",
            "Source": "/var/lib/docker/volumes/foreign-volume/_data",
            "Destination": "/foreign",
            "RW": false
        }));
        let extra_mount: ContainerObservation = serde_json::from_value(extra_mount).unwrap();
        assert!(!super::radio_hub_container_is_verified(&extra_mount, true));

        let mut engine_environment = hub.clone();
        engine_environment["Config"]["Env"] = json!([
            "PATH=/usr/local/bin:/usr/bin:/bin",
            "DOCKER_HOST=tcp://engine.example:2375"
        ]);
        let engine_environment: ContainerObservation =
            serde_json::from_value(engine_environment).unwrap();
        assert!(!super::radio_hub_container_is_verified(
            &engine_environment,
            true
        ));

        let mut wrong_command = hub.clone();
        wrong_command["Config"]["Cmd"] = json!(["run", "--state-root", "/tmp/foreign"]);
        let wrong_command: ContainerObservation = serde_json::from_value(wrong_command).unwrap();
        assert!(!super::radio_hub_container_is_verified(
            &wrong_command,
            true
        ));

        let mut missing_system_network = hub.clone();
        missing_system_network["NetworkSettings"]["Networks"] = json!({});
        let missing_system_network: ContainerObservation =
            serde_json::from_value(missing_system_network).unwrap();
        assert!(!super::radio_hub_container_is_verified(
            &missing_system_network,
            true
        ));

        let mut engine_socket = hub.clone();
        engine_socket["HostConfig"]["Binds"][0] =
            json!("/var/run/docker.sock:/var/run/docker.sock:rw");
        engine_socket["Mounts"][0] = json!({
            "Type": "bind",
            "Source": "/var/run/docker.sock",
            "Destination": "/var/run/docker.sock",
            "RW": true
        });
        let engine_socket: ContainerObservation = serde_json::from_value(engine_socket).unwrap();
        assert!(!super::radio_hub_container_is_verified(
            &engine_socket,
            true
        ));

        let mut extra_tmpfs = hub;
        extra_tmpfs["HostConfig"]["Tmpfs"]["/foreign"] = json!("rw,size=1m");
        let extra_tmpfs: ContainerObservation = serde_json::from_value(extra_tmpfs).unwrap();
        assert!(!super::radio_hub_container_is_verified(&extra_tmpfs, true));
    }

    #[test]
    fn recorded_proxy_target_accepts_only_the_running_owned_app_server() {
        let (resources, _, _, _, _) = recorded_resources();
        let process = super::AppServerProcess {
            app_server_instance_id: Id::new("app-server-1").unwrap(),
            process_generation: 1,
            primary_container_id: resources.container_ownership.resource_id.clone(),
            socket_path: format!("{}/app-server-1.sock", super::APP_SERVER_ROOT),
            pid: Some(123),
            running: true,
            runtime_digest: Digest::of_text("runtime"),
        };
        assert!(super::recorded_proxy_target_matches(
            &resources,
            &process,
            &target(),
        ));

        let mut wrong_process = process;
        wrong_process.primary_container_id = Id::new("another-container").unwrap();
        assert!(!super::recorded_proxy_target_matches(
            &resources,
            &wrong_process,
            &target(),
        ));
    }

    #[test]
    fn radio_ssh_key_is_forced_to_one_generation_bound_session() {
        let (resources, _, _, _, _) = recorded_resources();
        let process = super::AppServerProcess {
            app_server_instance_id: Id::new("app-server-1").unwrap(),
            process_generation: 3,
            primary_container_id: resources.container_ownership.resource_id.clone(),
            socket_path: format!("{}/app-server-1.sock", super::APP_SERVER_ROOT),
            pid: Some(123),
            running: true,
            runtime_digest: Digest::of_text("runtime"),
        };
        let mut key_blob = Vec::from([0, 0, 0, 11]);
        key_blob.extend_from_slice(b"ssh-ed25519");
        key_blob.extend_from_slice(&[0, 0, 0, 32]);
        key_blob.extend_from_slice(&[7; 32]);
        let public_key = format!(
            "ssh-ed25519 {}",
            base64::engine::general_purpose::STANDARD.encode(key_blob)
        );
        let hub_source = "198.18.0.14".parse().unwrap();
        let entry =
            restricted_radio_authorized_key(&resources, &process, 9, &public_key, hub_source)
                .unwrap();
        assert!(entry.starts_with("from=\"198.18.0.14\",restrict,command=\""));
        assert!(entry.contains("command=\"/usr/local/bin/spacesuit-agent-session "));
        assert!(entry.contains(&format!("--project-id {}", resources.owner_id)));
        assert!(entry.contains(&format!("--environment-id {}", resources.environment_id)));
        assert!(entry.contains("--app-server-id app-server-1"));
        assert!(entry.contains("--environment-generation 9"));
        assert!(entry.contains("--app-server-socket /tmp/spacesuit-app-server/app-server-1.sock"));
        assert!(entry.contains("--inbox-root /run/spacesuit/radio/inbox"));
        assert!(entry.contains("--outbox-root /run/spacesuit/radio/outbox"));
        assert!(entry.ends_with(&public_key));
        assert!(!entry.contains("permitopen"));
        assert!(
            restricted_radio_authorized_key(&resources, &process, 0, &public_key, hub_source)
                .is_none()
        );

        let mut changed = process;
        changed.socket_path = "/tmp/spacesuit-app-server/app-server-1.sock;sh".to_owned();
        assert!(
            restricted_radio_authorized_key(&resources, &changed, 9, &public_key, hub_source)
                .is_none()
        );
    }

    fn ed25519_public_key(seed: u8) -> String {
        let mut blob = Vec::with_capacity(51);
        blob.extend_from_slice(&11_u32.to_be_bytes());
        blob.extend_from_slice(b"ssh-ed25519");
        blob.extend_from_slice(&32_u32.to_be_bytes());
        blob.extend_from_slice(&[seed; 32]);
        format!(
            "ssh-ed25519 {}",
            base64::engine::general_purpose::STANDARD.encode(blob)
        )
    }

    #[cfg(unix)]
    #[test]
    fn local_ssh_host_probe_recovers_public_key_and_distinguishes_loss_from_unsafe_paths() {
        use std::{fs, os::unix::fs::symlink, process::Command};

        let root =
            std::env::temp_dir().join(format!("spacesuit-ssh-host-probe-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let root = root.canonicalize().unwrap();
        let directory = root.join("ssh");
        fs::create_dir(&directory).unwrap();
        let private = directory.join("host_key");
        let public = directory.join("host_key.pub");
        let probe = || {
            Command::new("/bin/sh")
                .args(["-c", super::DESKTOP_SSH_HOST_KEY_PROBE_SCRIPT, "probe"])
                .args([&directory, &private, &public])
                .output()
                .unwrap()
        };
        assert_eq!(probe().status.code(), Some(42));
        assert!(
            Command::new("/usr/bin/ssh-keygen")
                .args(["-q", "-t", "ed25519", "-N", "", "-f"])
                .arg(&private)
                .status()
                .unwrap()
                .success()
        );
        let original_private = fs::read(&private).unwrap();
        let expected = super::normalize_ed25519_public_key(&fs::read(&public).unwrap()).unwrap();
        fs::remove_file(&public).unwrap();
        let recovered = probe();
        assert!(recovered.status.success());
        assert_eq!(
            super::normalize_ed25519_public_key(&recovered.stdout).as_ref(),
            Some(&expected)
        );
        assert_eq!(fs::read(&private).unwrap(), original_private);
        assert!(!public.exists()); // The observation itself never publishes or rotates keys.
        fs::write(&public, &expected).unwrap();
        fs::remove_file(&private).unwrap();
        assert_eq!(probe().status.code(), Some(42));
        assert_eq!(fs::read_to_string(&public).unwrap(), expected);
        fs::write(&private, b"interrupted-private-key").unwrap();
        assert_eq!(probe().status.code(), Some(42));
        fs::remove_file(&private).unwrap();
        symlink(&public, &private).unwrap();
        assert_eq!(probe().status.code(), Some(41));
        fs::remove_file(&private).unwrap();
        fs::rename(&directory, root.join("retained")).unwrap();
        symlink(root.join("retained"), &directory).unwrap();
        assert_eq!(probe().status.code(), Some(41));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn ssh_restore_rejects_missing_or_changed_host_key_before_any_mutation() {
        let expected_host_public_key = ed25519_public_key(1);
        let desktop_authorized_public_key = ed25519_public_key(2);

        for retained_host_public_key in [None, Some(ed25519_public_key(4).into_bytes())] {
            let (
                resources,
                volume_output,
                codex_session_volume_output,
                container_output,
                network_output,
            ) = recorded_resources();
            let mut observed: serde_json::Value =
                serde_json::from_slice(&container_output).unwrap();
            observed["NetworkSettings"]["Ports"]["2222/tcp"] = json!([{
                "HostIp": "127.0.0.1",
                "HostPort": "22022"
            }]);
            let calls = Arc::new(Mutex::new(Vec::new()));
            let mut provider = DockerFoundationProvider::with_runner(
                target(),
                Box::new(SshRestorePreflightRunner {
                    calls: Arc::clone(&calls),
                    volume_output,
                    codex_session_volume_output,
                    container_output: serde_json::to_vec(&observed).unwrap(),
                    network_output,
                    retained_host_public_key,
                }),
            );
            let process = super::AppServerProcess {
                app_server_instance_id: Id::new("app-server-1").unwrap(),
                process_generation: 4,
                primary_container_id: resources.container_ownership.resource_id.clone(),
                socket_path: format!("{}/app-server-1.sock", super::APP_SERVER_ROOT),
                pid: Some(41),
                running: true,
                runtime_digest: Digest::of_text("runtime"),
            };

            let failure = provider
                .ensure_environment_ssh(
                    &resources,
                    &process,
                    Some(desktop_authorized_public_key.as_bytes()),
                    None,
                    Some(&expected_host_public_key),
                )
                .unwrap_err();
            assert!(!failure.may_have_mutated);
            let calls = calls.lock().unwrap();
            assert!(calls.iter().any(|call| {
                call.iter().any(|argument| argument == "cat")
                    && call
                        .last()
                        .is_some_and(|path| path.ends_with("/host_key.pub"))
            }));
            assert!(calls.iter().all(|call| {
                !call.iter().any(|argument| {
                    matches!(argument.as_str(), "mkdir" | "rm" | "/usr/bin/ssh-keygen")
                })
            }));
        }
    }

    fn authentication_runner(
        canary: &[u8],
        calls: Arc<Mutex<Vec<Vec<String>>>>,
        secret_seen: Arc<Mutex<bool>>,
        volume_output: Vec<u8>,
        codex_session_volume_output: Vec<u8>,
        container_output: Vec<u8>,
        network_output: Vec<u8>,
    ) -> AuthenticationRunner {
        AuthenticationRunner {
            calls,
            secret_seen,
            volume_output,
            codex_session_volume_output,
            container_output,
            network_output,
            expected_secret: canary.to_vec(),
            expected_digest: Digest::of_bytes(canary).as_str()[7..].to_owned(),
            comparison_stdout: Vec::new(),
            fail_command: None,
        }
    }

    fn authentication_snapshot(canary: &[u8]) -> AuthenticationSnapshot {
        AuthenticationSnapshot::new(
            "codex-owner",
            Digest::of_text("accepted-plan"),
            Digest::of_text("authentication-target-claim"),
            "/home/developer/.codex/auth.json",
            None,
            SecretBytes::new(canary.to_vec()).unwrap(),
        )
        .unwrap()
    }

    #[test]
    fn pre_resolved_remote_is_rejected_before_any_docker_call() {
        let calls = Arc::new(Mutex::new(Vec::new()));
        let mut provider = DockerFoundationProvider::with_runner(
            target(),
            Box::new(RecordingRunner(Arc::clone(&calls))),
        );
        let response = provider
            .invoke(ProviderRequest {
                operation_id: Id::new("operation-1").unwrap(),
                idempotency_key: Id::new("idempotency-1").unwrap(),
                intent_digest: Digest::of_text("intent"),
                payload: DockerFoundationRequest::EnsureWorkspace(ensure_request(
                    PreparedWorkspace::Local(remote_plan()),
                )),
            })
            .unwrap();
        assert_eq!(response.status, ProviderStatus::Failed);
        assert!(matches!(
            response.payload,
            DockerFoundationResponse::Rejected(value)
                if value.code == FoundationRejectionCode::DkrContractMismatch
        ));
        assert!(calls.lock().unwrap().is_empty());
    }

    #[test]
    fn remote_acquisition_requires_an_explicit_network_before_any_docker_call() {
        let calls = Arc::new(Mutex::new(Vec::new()));
        let mut provider = DockerFoundationProvider::with_runner(
            target(),
            Box::new(RecordingRunner(Arc::clone(&calls))),
        );
        let intent = RemoteWorkspaceIntent::new(
            "workspace-1",
            GitRemote::parse(GitRemoteKind::Https, "https://example.test/owner/repo.git").unwrap(),
            None,
            Some(WorkspaceRef::new(WorkspaceRefKind::Branch, "main").unwrap()),
            false,
            false,
        )
        .unwrap();
        let mut request = ensure_request(PreparedWorkspace::Remote(intent));
        request.network_access = DockerNetworkAccess::Isolated;
        let response = provider
            .invoke(ProviderRequest {
                operation_id: Id::new("operation-1").unwrap(),
                idempotency_key: Id::new("idempotency-1").unwrap(),
                intent_digest: Digest::of_text("intent"),
                payload: DockerFoundationRequest::EnsureWorkspace(request),
            })
            .unwrap();
        assert_eq!(response.status, ProviderStatus::Unsupported);
        assert!(matches!(
            response.payload,
            DockerFoundationResponse::Rejected(value)
                if value.code == FoundationRejectionCode::DkrCapabilityUnsupported
        ));
        assert!(calls.lock().unwrap().is_empty());
    }

    #[test]
    fn ssh_acquisition_requires_its_projections_before_any_docker_call() {
        let calls = Arc::new(Mutex::new(Vec::new()));
        let mut provider = DockerFoundationProvider::with_runner(
            target(),
            Box::new(RecordingRunner(Arc::clone(&calls))),
        );
        let intent = RemoteWorkspaceIntent::new(
            "workspace-1",
            GitRemote::parse(GitRemoteKind::Ssh, "git@example.test:owner/repo.git").unwrap(),
            None,
            Some(WorkspaceRef::new(WorkspaceRefKind::Branch, "main").unwrap()),
            false,
            false,
        )
        .unwrap();
        let request = ensure_request(PreparedWorkspace::Remote(intent)).with_unrestricted_network();
        let response = provider
            .invoke(ProviderRequest {
                operation_id: Id::new("operation-1").unwrap(),
                idempotency_key: Id::new("idempotency-1").unwrap(),
                intent_digest: Digest::of_text("intent"),
                payload: DockerFoundationRequest::EnsureWorkspace(request),
            })
            .unwrap();
        assert_eq!(response.status, ProviderStatus::Unsupported);
        assert!(matches!(
            response.payload,
            DockerFoundationResponse::Rejected(value)
                if value.code == FoundationRejectionCode::DkrCapabilityUnsupported
        ));
        assert!(calls.lock().unwrap().is_empty());
    }

    #[test]
    fn ssh_acquisition_uses_tmpfs_strict_host_keys_and_stdin_only_secrets() {
        let calls = Arc::new(Mutex::new(Vec::new()));
        let secret_inputs = Arc::new(Mutex::new(Vec::new()));
        let mut provider = DockerFoundationProvider::with_runner(
            target(),
            Box::new(SshRunner {
                calls: Arc::clone(&calls),
                secret_inputs: Arc::clone(&secret_inputs),
            }),
        );
        let private_key = b"private-key-canary";
        let known_hosts = b"known-host-canary";
        provider
            .configure_workspace_ssh_credential(
                Id::new("workspace-ssh").unwrap(),
                "example.test".to_owned(),
                SecretBytes::new(private_key.to_vec()).unwrap(),
                SecretBytes::new(known_hosts.to_vec()).unwrap(),
            )
            .unwrap();
        let intent = RemoteWorkspaceIntent::new(
            "workspace-1",
            GitRemote::parse(GitRemoteKind::Ssh, "git@example.test:owner/repo.git").unwrap(),
            Some("workspace-ssh".to_owned()),
            Some(WorkspaceRef::new(WorkspaceRefKind::Branch, "main").unwrap()),
            false,
            false,
        )
        .unwrap();
        let image = ContainerImage::new(format!("sha256:{}", "a".repeat(64))).unwrap();
        let outcome = provider
            .ssh_remote_git(
                "spacesuit-test-ssh-helper",
                &BTreeMap::new(),
                &image,
                &Id::new("developer").unwrap(),
                intent.repository(),
                "bridge",
                None,
                vec![
                    "ls-remote".to_owned(),
                    "git@example.test:owner/repo.git".to_owned(),
                ],
                false,
            )
            .unwrap();
        assert_eq!(outcome.exit_code, Some(0));
        let calls = calls.lock().unwrap();
        let argv = calls
            .iter()
            .flat_map(|call| call.iter())
            .cloned()
            .collect::<Vec<_>>()
            .join("\n");
        assert!(!argv.contains(std::str::from_utf8(private_key).unwrap()));
        assert!(!argv.contains(std::str::from_utf8(known_hosts).unwrap()));
        assert!(argv.contains("/tmp:rw,noexec,nosuid,nodev,size=67108864"));
        assert!(argv.contains("--read-only"));
        assert!(argv.contains("SSH_AUTH_SOCK="));
        assert!(argv.contains("GIT_SSH_COMMAND=ssh -F /tmp/.ssh/config"));
        drop(calls);
        let secret_inputs = secret_inputs.lock().unwrap();
        assert_eq!(secret_inputs.len(), 3);
        assert_eq!(secret_inputs[0], private_key);
        assert_eq!(secret_inputs[1], known_hosts);
        let config = std::str::from_utf8(&secret_inputs[2]).unwrap();
        assert!(config.contains("Host example.test"));
        assert!(config.contains("StrictHostKeyChecking yes"));
        assert!(config.contains("IdentityAgent none"));
        assert!(config.contains("GlobalKnownHostsFile /dev/null"));
    }

    #[test]
    fn remote_resolution_parsers_require_the_exact_advertised_ref() {
        let default = parse_default_remote_resolution(
            b"ref: refs/heads/main\tHEAD\n0123456789abcdef0123456789abcdef01234567\tHEAD\n",
        )
        .unwrap();
        assert_eq!(default.selected().kind(), WorkspaceRefKind::Branch);
        assert_eq!(default.selected().value(), "main");
        assert_eq!(default.commit(), "0123456789abcdef0123456789abcdef01234567");

        let tag = WorkspaceRef::new(WorkspaceRefKind::Tag, "v1.0.0").unwrap();
        let resolved = parse_explicit_remote_resolution(
            b"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\trefs/tags/v1.0.0\nbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb\trefs/tags/v1.0.0^{}\n",
            &tag,
        )
        .unwrap();
        assert_eq!(
            resolved.commit(),
            "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"
        );
        assert!(
            parse_explicit_remote_resolution(
                b"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\trefs/tags/other\n",
                &tag,
            )
            .is_none()
        );

        let pull_request = WorkspaceRef::new(WorkspaceRefKind::PullRequest, "184").unwrap();
        assert_eq!(
            remote_ref_name(&pull_request).as_deref(),
            Some("refs/pull/184/head")
        );
    }

    #[test]
    // TC-CON-HOST-CONTROL-002: interrupted Fresh reuses the exact owned checkout.
    fn fresh_checkpoint_recovers_retained_compute_or_workspace_without_acquisition() {
        struct Observations {
            container: Option<serde_json::Value>,
            volume: serde_json::Value,
        }
        impl CommandRunner for Observations {
            fn run(&mut self, arguments: &[String]) -> Result<CommandOutput, ()> {
                let container = arguments.iter().any(|argument| argument == "container");
                assert!(container || arguments.iter().any(|argument| argument == "volume"));
                let observed = if container {
                    self.container.as_ref()
                } else {
                    Some(&self.volume)
                };
                let stdout = if arguments.iter().any(|argument| argument == "ls") {
                    match observed {
                        Some(_) => {
                            let name = arguments
                                .iter()
                                .find_map(|argument| {
                                    argument
                                        .strip_prefix("name=^/")
                                        .or_else(|| argument.strip_prefix("name=^"))
                                        .and_then(|name| name.strip_suffix('$'))
                                })
                                .unwrap();
                            serde_json::to_vec(name).unwrap()
                        }
                        None => Vec::new(),
                    }
                } else {
                    assert!(arguments.iter().any(|argument| argument == "inspect"));
                    serde_json::to_vec(observed.unwrap()).unwrap()
                };
                Ok(CommandOutput {
                    exit_code: Some(0),
                    stdout,
                    stderr: Vec::new(),
                })
            }
        }

        for authored in [false, true] {
            let reference = WorkspaceRef::new(WorkspaceRefKind::Branch, "main").unwrap();
            let intent = RemoteWorkspaceIntent::new(
                "workspace-1",
                GitRemote::parse(GitRemoteKind::Https, "https://example.test/owner/repo.git")
                    .unwrap(),
                None,
                authored.then(|| reference.clone()),
                false,
                false,
            )
            .unwrap();
            let commit = "0123456789abcdef0123456789abcdef01234567";
            let plan = intent
                .resolve(
                    super::RemoteRefResolution::new(
                        reference.clone(),
                        commit,
                        if authored {
                            super::RefSource::Authored
                        } else {
                            super::RefSource::AdvertisedDefault
                        },
                    )
                    .unwrap(),
                )
                .unwrap();
            for (compute_present, recorded) in
                [(true, false), (true, true), (false, false), (false, true)]
            {
                for case in ["exact", "changed-source", "changed-plan", "crossed-owner"] {
                    let (mut resources, volume, _, container, _) = recorded_resources();
                    let mut container: serde_json::Value =
                        serde_json::from_slice(&container).unwrap();
                    let mut volume: serde_json::Value = serde_json::from_slice(&volume).unwrap();
                    for labels in [&mut container["Config"]["Labels"], &mut volume["Labels"]] {
                        labels[super::LABEL_PLAN] = json!(if case == "changed-plan" {
                            Digest::of_text("another-workspace-plan")
                        } else {
                            super::digest_json(&plan).unwrap()
                        });
                        labels[super::LABEL_REMOTE_REF] =
                            json!(serde_json::to_string(&reference).unwrap());
                        labels[super::LABEL_REMOTE_COMMIT] = json!(commit);
                    }
                    resources.container_ownership = super::ownership_proof(
                        &resources.container_ownership.provider_id,
                        &resources.container_name,
                        &serde_json::from_value(container["Config"]["Labels"].clone()).unwrap(),
                    );
                    resources.volume_ownership = Some(super::ownership_proof(
                        &resources.container_ownership.provider_id,
                        resources.volume_name.as_ref().unwrap(),
                        &serde_json::from_value(volume["Labels"].clone()).unwrap(),
                    ));
                    if case == "crossed-owner" {
                        container["Config"]["Labels"][super::LABEL_OWNER] = json!("other-owner");
                        volume["Labels"][super::LABEL_OWNER] = json!("other-owner");
                    }
                    let selected = if case == "changed-source" {
                        RemoteWorkspaceIntent::new(
                            "workspace-1",
                            GitRemote::parse(
                                GitRemoteKind::Https,
                                "https://example.test/other/repo.git",
                            )
                            .unwrap(),
                            None,
                            authored.then(|| reference.clone()),
                            false,
                            false,
                        )
                        .unwrap()
                    } else {
                        intent.clone()
                    };
                    let request = ProviderRequest {
                        operation_id: Id::new("fresh-operation").unwrap(),
                        idempotency_key: Id::new("fresh-key").unwrap(),
                        intent_digest: Digest::of_text("fresh"),
                        payload: ensure_request(PreparedWorkspace::Remote(selected))
                            .with_prior_resources(resources),
                    };
                    let mut provider = DockerFoundationProvider::with_runner(
                        target(),
                        Box::new(Observations {
                            container: compute_present.then_some(container),
                            volume,
                        }),
                    );
                    let result = provider.resolve_workspace_checkpoint(
                        &request,
                        recorded.then_some(&plan),
                        false,
                    );
                    if case == "exact" {
                        assert_eq!(result.unwrap(), plan);
                    } else {
                        let rejected = result.unwrap_err();
                        assert!(!rejected.may_have_mutated, "{case}");
                    }
                }
            }
        }
    }

    #[test]
    fn resolver_recovery_reclaims_only_exact_uncheckpointed_helpers() {
        #[derive(Default)]
        struct Engine {
            helper: Option<serde_json::Value>,
            fault: Option<&'static str>,
            removals: Vec<String>,
            resolutions: usize,
        }
        struct Resolver(Arc<Mutex<Engine>>);
        impl CommandRunner for Resolver {
            fn run(&mut self, arguments: &[String]) -> Result<CommandOutput, ()> {
                let mut engine = self.0.lock().unwrap();
                let command = arguments.get(2..4).ok_or(())?;
                let mut stdout = Vec::new();
                if command == ["container", "ls"] {
                    if let Some(helper) = &engine.helper {
                        let name = helper["Name"].as_str().unwrap().trim_start_matches('/');
                        if arguments.contains(&format!("name=^/{name}$")) {
                            stdout = serde_json::to_vec(name).unwrap();
                        }
                    }
                } else if command == ["container", "inspect"] {
                    if engine.fault == Some("inspect") {
                        engine.fault = None;
                        return Err(());
                    }
                    stdout = serde_json::to_vec(engine.helper.as_ref().ok_or(())?).unwrap();
                } else if command == ["container", "rm"] {
                    if engine.fault == Some("remove-before") {
                        engine.fault = None;
                        return Err(());
                    }
                    let helper = engine.helper.as_ref().ok_or(())?;
                    let selected = arguments.last().unwrap();
                    assert!(
                        selected == helper["Id"].as_str().unwrap()
                            || selected == helper["Name"].as_str().unwrap().trim_start_matches('/')
                    );
                    engine.removals.push(selected.clone());
                    engine.helper = None;
                    if engine.fault == Some("remove-after") {
                        engine.fault = None;
                        return Err(());
                    }
                } else if command == ["container", "run"] || command == ["container", "create"] {
                    assert!(engine.helper.is_none(), "never overlap resolver helpers");
                    let argument = |name: &str| {
                        arguments.windows(2).find(|pair| pair[0] == name).unwrap()[1].clone()
                    };
                    let labels: BTreeMap<_, _> = arguments
                        .windows(2)
                        .filter(|pair| pair[0] == "--label")
                        .map(|pair| pair[1].split_once('=').unwrap())
                        .collect();
                    engine.helper = Some(json!({
                        "Id": if engine.removals.is_empty() { "b".repeat(64) } else { "c".repeat(64) }, "Name": format!("/{}", argument("--name")),
                        "Config": {"Image": labels[super::LABEL_IMAGE], "User": argument("--user"), "Labels": labels},
                        "HostConfig": {"NetworkMode": "bridge"}, "State": {"Running": true},
                        "Mounts": [{"Type": "tmpfs", "Destination": "/tmp", "RW": true}],
                        "NetworkSettings": {"Networks": {}}
                    }));
                    if engine.fault == Some("create") {
                        engine.fault = None;
                        return Err(());
                    }
                } else {
                    assert!(
                        command == ["volume", "ls"]
                            || command == ["container", "start"]
                            || command == ["container", "exec"],
                        "{command:?}"
                    );
                }
                if arguments.iter().any(|arg| arg == "ls-remote") {
                    engine.resolutions += 1;
                    stdout = b"ref: refs/heads/main\tHEAD\n0123456789abcdef0123456789abcdef01234567\tHEAD\n".to_vec();
                    if command == ["container", "run"] {
                        engine.helper = None;
                    }
                }
                Ok(CommandOutput {
                    exit_code: Some(0),
                    stdout,
                    stderr: Vec::new(),
                })
            }

            fn run_with_secret(
                &mut self,
                arguments: &[String],
                _input: SecretBytes,
            ) -> Result<CommandOutput, ()> {
                self.run(arguments)
            }
        }
        for ssh in [false, true] {
            for case in [
                "exact",
                "inspect",
                "remove-before",
                "remove-after",
                "foreign-owner",
                "foreign-operation",
                "foreign-nonce",
                "foreign-image",
                "persistent-mount",
                "invalid-id",
            ] {
                let engine = Arc::new(Mutex::new(Engine {
                    fault: Some("create"),
                    ..Engine::default()
                }));
                let provider = || {
                    let mut provider = DockerFoundationProvider::with_runner(
                        target(),
                        Box::new(Resolver(Arc::clone(&engine))),
                    );
                    if ssh {
                        provider
                            .configure_workspace_ssh_credential(
                                Id::new("workspace-ssh").unwrap(),
                                "example.test".to_owned(),
                                SecretBytes::new(b"synthetic-key".to_vec()).unwrap(),
                                SecretBytes::new(b"synthetic-known-host".to_vec()).unwrap(),
                            )
                            .unwrap();
                    }
                    provider
                };
                let intent = RemoteWorkspaceIntent::new(
                    "workspace-1",
                    if ssh {
                        GitRemote::parse(GitRemoteKind::Ssh, "git@example.test:owner/repo.git")
                    } else {
                        GitRemote::parse(
                            GitRemoteKind::Https,
                            "https://example.test/owner/repo.git",
                        )
                    }
                    .unwrap(),
                    ssh.then(|| "workspace-ssh".to_owned()),
                    None,
                    false,
                    false,
                )
                .unwrap();
                let expected = intent.resolve(parse_default_remote_resolution(
                    b"ref: refs/heads/main\tHEAD\n0123456789abcdef0123456789abcdef01234567\tHEAD\n",
                ).unwrap()).unwrap();
                let request = ProviderRequest {
                    operation_id: Id::new("resolve-operation").unwrap(),
                    idempotency_key: Id::new("resolve-key").unwrap(),
                    intent_digest: Digest::of_text("resolve-intent"),
                    payload: ensure_request(PreparedWorkspace::Remote(intent)),
                };
                let failure = provider()
                    .resolve_workspace_checkpoint(&request, None, false)
                    .unwrap_err();
                assert!(
                    failure.may_have_mutated,
                    "lost creation is uncertain ({ssh})"
                );
                {
                    let mut state = engine.lock().unwrap();
                    let helper = state.helper.as_mut().unwrap();
                    match case {
                        "foreign-owner" => {
                            helper["Config"]["Labels"][super::LABEL_OWNER] = json!("other-owner")
                        }
                        "foreign-operation" => {
                            helper["Config"]["Labels"][super::LABEL_OPERATION] =
                                json!("other-operation")
                        }
                        "foreign-nonce" => {
                            helper["Config"]["Labels"][super::LABEL_NONCE] = json!("other-nonce")
                        }
                        "foreign-image" => {
                            helper["Config"]["Image"] = json!(format!("sha256:{}", "c".repeat(64)))
                        }
                        "persistent-mount" => helper["Mounts"][0]["Type"] = json!("volume"),
                        "invalid-id" => helper["Id"] = json!("ambiguous"),
                        "exact" => (),
                        fault => state.fault = Some(fault),
                    }
                }
                let result = provider().resolve_workspace_checkpoint(&request, None, false);
                if case.starts_with("foreign-") || matches!(case, "persistent-mount" | "invalid-id")
                {
                    assert!(result.is_err(), "{case}/{ssh}");
                    let state = engine.lock().unwrap();
                    assert!(state.helper.is_some());
                    assert!(state.removals.is_empty());
                    assert_eq!(state.resolutions, 0);
                    continue;
                }
                let plan = if case == "exact" {
                    result.unwrap()
                } else {
                    let failure = result.unwrap_err();
                    if case.starts_with("remove-") {
                        assert!(failure.may_have_mutated);
                    }
                    provider()
                        .resolve_workspace_checkpoint(&request, None, false)
                        .unwrap()
                };
                assert_eq!(plan, expected);
                let state = engine.lock().unwrap();
                assert!(state.helper.is_none());
                assert_eq!(state.removals[0], "b".repeat(64));
                assert_eq!(state.resolutions, 1);
                assert_eq!(state.removals.len(), if ssh { 2 } else { 1 });
            }
        }
    }

    #[test]
    fn unpublished_acquisition_recovery_requires_exact_staging_ownership() {
        use spacesuit_core::configuration::{StorageConfiguration, StorageMode};
        struct Engine {
            volume: Option<serde_json::Value>,
            helper: Option<serde_json::Value>,
            fault: Option<&'static str>,
            removed: Vec<String>,
        }
        struct Recovery(Arc<Mutex<Engine>>);
        impl CommandRunner for Recovery {
            fn run(&mut self, args: &[String]) -> Result<CommandOutput, ()> {
                let mut state = self.0.lock().unwrap();
                let command = args.get(2..4).ok_or(())?;
                let mut stdout = Vec::new();
                if command == ["volume", "ls"] {
                    if let Some(volume) = &state.volume {
                        stdout = serde_json::to_vec(&volume["Name"]).unwrap();
                    }
                } else if command == ["container", "ls"] {
                    if let Some(helper) = &state.helper {
                        stdout = serde_json::to_vec(
                            helper["Name"].as_str().unwrap().trim_start_matches('/'),
                        )
                        .unwrap();
                    }
                } else if command == ["volume", "inspect"] || command == ["container", "inspect"] {
                    if (command[0] == "volume"
                        && state.fault == Some("volume-reinspect")
                        && !state.removed.is_empty())
                        || state.fault
                            == Some(if command[0] == "volume" {
                                "volume-inspect"
                            } else {
                                "helper-inspect"
                            })
                    {
                        state.fault = None;
                        return Err(());
                    }
                    stdout = serde_json::to_vec(
                        if command[0] == "volume" {
                            state.volume.as_ref()
                        } else {
                            state.helper.as_ref()
                        }
                        .ok_or(())?,
                    )
                    .unwrap();
                } else if command == ["container", "rm"] || command == ["volume", "rm"] {
                    let kind = command[0].as_str();
                    if state.fault
                        == Some(if kind == "container" {
                            "helper-remove-before"
                        } else {
                            "volume-remove-before"
                        })
                    {
                        state.fault = None;
                        return Err(());
                    }
                    let selected = args.last().unwrap();
                    if kind == "container" {
                        assert_eq!(
                            selected,
                            state.helper.as_ref().unwrap()["Id"].as_str().unwrap()
                        );
                        state.helper = None;
                    } else {
                        assert!(
                            state.helper.is_none(),
                            "old writer must be gone before storage removal"
                        );
                        assert_eq!(
                            selected,
                            state.volume.as_ref().unwrap()["Name"].as_str().unwrap()
                        );
                        state.volume = None;
                    }
                    state.removed.push(selected.clone());
                    if state.fault
                        == Some(if kind == "container" {
                            "helper-remove-after"
                        } else {
                            "volume-remove-after"
                        })
                    {
                        state.fault = None;
                        return Err(());
                    }
                } else {
                    panic!("unexpected recovery command: {command:?}");
                }
                Ok(CommandOutput {
                    exit_code: Some(0),
                    stdout,
                    stderr: Vec::new(),
                })
            }
        }
        for mode in [StorageMode::Container, StorageMode::Volume] {
            let request = ensure_request(PreparedWorkspace::Remote(
                RemoteWorkspaceIntent::new(
                    "workspace-1",
                    GitRemote::parse(GitRemoteKind::Https, "https://example.test/owner/repo.git")
                        .unwrap(),
                    None,
                    None,
                    false,
                    false,
                )
                .unwrap(),
            ))
            .with_storage(StorageConfiguration {
                workspace: mode,
                codex_home: mode,
            });
            let expected = ExpectedWorkspace::new_remote(
                &target(),
                &metadata(),
                &request,
                Id::new("workspace-1").unwrap(),
                super::digest_json(&remote_plan()).unwrap(),
                parse_default_remote_resolution(
                    b"ref: refs/heads/main\tHEAD\n0123456789abcdef0123456789abcdef01234567\tHEAD\n",
                )
                .unwrap(),
            )
            .unwrap();
            for case in [
                "running",
                "stopped",
                "no-helper",
                "volume-inspect",
                "volume-reinspect",
                "helper-inspect",
                "helper-remove-before",
                "helper-remove-after",
                "volume-remove-before",
                "volume-remove-after",
                "foreign-volume-operation",
                "foreign-volume-nonce",
                "foreign-volume-driver",
                "foreign-helper-owner",
                "foreign-helper-operation",
                "foreign-helper-image",
                "foreign-helper-user",
                "foreign-helper-id",
                "foreign-helper-mount",
                "foreign-extra-mount",
            ] {
                let mut volume = json!({"Name":expected.volume_name,"Driver":"local","Labels":expected.volume_labels});
                let mut helper = json!({
                    "Id":"b".repeat(64),"Name":format!("/{}",expected.helper_name),
                    "Config":{"Image":expected.image.as_str(),"User":expected.runtime_user.as_str(),"Labels":expected.helper_labels},
                    "HostConfig":{"NetworkMode":"bridge"},"State":{"Running":case != "stopped"},
                    "Mounts":[{"Type":"volume","Name":expected.volume_name,"Destination":"/workspace","RW":true},
                        {"Type":"tmpfs","Destination":"/tmp","RW":true}],"NetworkSettings":{"Networks":{}}
                });
                match case {
                    "foreign-volume-operation" => volume["Labels"][super::LABEL_OPERATION] = json!("other-operation"),
                    "foreign-volume-nonce" => volume["Labels"][super::LABEL_NONCE] = json!("other-nonce"),
                    "foreign-volume-driver" => volume["Driver"] = json!("other"),
                    "foreign-helper-owner" => helper["Config"]["Labels"][super::LABEL_OWNER] = json!("other-owner"),
                    "foreign-helper-operation" => helper["Config"]["Labels"][super::LABEL_OPERATION] = json!("other-operation"),
                    "foreign-helper-image" => helper["Config"]["Image"] = json!("other-image"),
                    "foreign-helper-user" => helper["Config"]["User"] = json!("root"),
                    "foreign-helper-id" => helper["Id"] = json!("not-an-id"),
                    "foreign-helper-mount" => helper["Mounts"][0]["Name"] = json!("other-volume"),
                    "foreign-extra-mount" => helper["Mounts"].as_array_mut().unwrap().push(json!({"Type":"bind","Source":"/private","Destination":"/private","RW":true})),
                    _ => {}
                }
                let engine = Arc::new(Mutex::new(Engine {
                    volume: Some(volume),
                    helper: (case != "no-helper").then_some(helper),
                    fault: Some(case),
                    removed: Vec::new(),
                }));
                let recover = || {
                    DockerFoundationProvider::with_runner(
                        target(),
                        Box::new(Recovery(Arc::clone(&engine))),
                    )
                    .recover_unpublished_remote_acquisition(&expected)
                };
                let first = recover();
                if case.starts_with("foreign-") {
                    assert!(first.is_err(), "{case}");
                    assert!(engine.lock().unwrap().removed.is_empty(), "{case}");
                    continue;
                }
                if case.ends_with("inspect") || case.contains("-remove-") {
                    let failure = first.unwrap_err();
                    if !engine.lock().unwrap().removed.is_empty() {
                        assert!(failure.may_have_mutated, "{case}");
                    }
                    recover().unwrap();
                } else {
                    first.unwrap();
                }
                recover().unwrap();
                let state = engine.lock().unwrap();
                assert!(state.volume.is_none() && state.helper.is_none());
                assert_eq!(
                    state.removed,
                    if case == "no-helper" {
                        vec![expected.volume_name.clone()]
                    } else {
                        vec!["b".repeat(64), expected.volume_name.clone()]
                    }
                );
            }
        }
    }

    #[test]
    fn published_remote_compute_recovery_observes_resources_without_git_or_staging() {
        use spacesuit_core::configuration::{StorageConfiguration, StorageMode};
        for mode in [StorageMode::Container, StorageMode::Volume] {
            let plan = remote_plan();
            let intent = RemoteWorkspaceIntent::new(
                "workspace-1",
                GitRemote::parse(GitRemoteKind::Https, "https://example.test/owner/repo.git")
                    .unwrap(),
                None,
                None,
                false,
                false,
            )
            .unwrap();
            let request = ensure_request(PreparedWorkspace::Remote(intent)).with_storage(
                StorageConfiguration {
                    workspace: mode,
                    codex_home: mode,
                },
            );
            let metadata = metadata();
            let expected = ExpectedWorkspace::new_remote(
                &target(),
                &metadata,
                &request,
                Id::new("workspace-1").unwrap(),
                super::digest_json(&plan).unwrap(),
                parse_default_remote_resolution(
                    b"ref: refs/heads/main\tHEAD\n0123456789abcdef0123456789abcdef01234567\tHEAD\n",
                )
                .unwrap(),
            )
            .unwrap();
            let (_, volume, codex, container, network) = recorded_resources();
            let mut volume: serde_json::Value = serde_json::from_slice(&volume).unwrap();
            let mut codex: serde_json::Value = serde_json::from_slice(&codex).unwrap();
            let mut container: serde_json::Value = serde_json::from_slice(&container).unwrap();
            let mut network: serde_json::Value = serde_json::from_slice(&network).unwrap();
            volume["Labels"] = json!(expected.volume_labels);
            codex["Labels"] = json!(expected.codex_session_volume_labels);
            container["Config"]["Labels"] = json!(expected.container_labels);
            container["HostConfig"]["RestartPolicy"]["Name"] = json!("unless-stopped");
            network["Labels"] = json!(expected.network.as_ref().unwrap().labels);
            if mode == StorageMode::Container {
                container["Mounts"] = json!([]);
            }
            let calls = Arc::new(Mutex::new(Vec::new()));
            let mut provider = DockerFoundationProvider::with_runner(
                target(),
                Box::new(CleanupRunner {
                    calls: Arc::clone(&calls),
                    volume_output: serde_json::to_vec(&volume).unwrap(),
                    codex_session_volume_output: serde_json::to_vec(&codex).unwrap(),
                    container_output: serde_json::to_vec(&container).unwrap(),
                    network_output: serde_json::to_vec(&network).unwrap(),
                    volume_present: mode == StorageMode::Volume,
                    container_present: true,
                    network_present: true,
                }),
            );
            let inspected = provider
                .inspect_prepared_runtime_workspace(
                    &ProviderRequest {
                        operation_id: metadata.operation_id.clone(),
                        idempotency_key: metadata.idempotency_key.clone(),
                        intent_digest: metadata.intent_digest.clone(),
                        payload: request.clone(),
                    },
                    &plan,
                )
                .unwrap();
            assert!(inspected.running);
            provider.retain_workspace_checkpoint(plan);
            let reused = provider.ensure_workspace(&metadata, request).unwrap();
            assert_eq!(reused.status, ProviderStatus::Succeeded);
            let DockerFoundationResponse::Workspace(reused) = reused.payload else {
                panic!("workspace required")
            };
            assert_eq!(*reused, inspected);
            assert!(calls.lock().unwrap().iter().all(|call| matches!(
                call.get(2).map(String::as_str),
                Some("container" | "volume" | "network")
            ) && matches!(
                call.get(3).map(String::as_str),
                Some("ls" | "inspect")
            )));
        }
    }

    #[test]
    fn fresh_checkpoint_survives_worker_restart_and_new_launch_reads_current_source() {
        struct Resolver(Arc<Mutex<Vec<Vec<String>>>>);
        impl CommandRunner for Resolver {
            fn run(&mut self, arguments: &[String]) -> Result<CommandOutput, ()> {
                self.0.lock().unwrap().push(arguments.to_vec());
                let stdout = if arguments.iter().any(|arg| arg == "ls-remote") {
                    let reference = arguments.last().unwrap();
                    let resolutions = self
                        .0
                        .lock()
                        .unwrap()
                        .iter()
                        .filter(|call| call.iter().any(|arg| arg == "ls-remote"))
                        .count();
                    if reference == "HEAD" && resolutions == 1 {
                        b"ref: refs/heads/main\tHEAD\n0123456789abcdef0123456789abcdef01234567\tHEAD\n".to_vec()
                    } else if reference == "HEAD" {
                        format!("ref: refs/heads/main\tHEAD\n{}\tHEAD\n", "b".repeat(40))
                            .into_bytes()
                    } else {
                        format!("{}\t{reference}\n", "b".repeat(40)).into_bytes()
                    }
                } else {
                    assert!(
                        arguments
                            .windows(2)
                            .any(|pair| pair == ["volume", "ls"] || pair == ["container", "ls"])
                    );
                    Vec::new()
                };
                Ok(CommandOutput {
                    exit_code: Some(0),
                    stdout,
                    stderr: Vec::new(),
                })
            }
        }
        let calls = Arc::new(Mutex::new(Vec::new()));
        let mut provider =
            DockerFoundationProvider::with_runner(target(), Box::new(Resolver(Arc::clone(&calls))));
        let intent = RemoteWorkspaceIntent::new(
            "workspace-1",
            GitRemote::parse(GitRemoteKind::Https, "https://example.test/owner/repo.git").unwrap(),
            None,
            None,
            false,
            false,
        )
        .unwrap();
        let request = ProviderRequest {
            operation_id: Id::new("fresh-operation").unwrap(),
            idempotency_key: Id::new("fresh-key").unwrap(),
            intent_digest: Digest::of_bytes(b"fresh"),
            payload: ensure_request(PreparedWorkspace::Remote(intent)),
        };
        let original = remote_plan();
        assert_eq!(
            provider
                .resolve_workspace_checkpoint(&request, None, false)
                .unwrap(),
            original
        );
        assert_eq!(
            provider
                .resolve_workspace_checkpoint(&request, None, false)
                .unwrap(),
            original
        );
        assert_eq!(
            calls
                .lock()
                .unwrap()
                .iter()
                .filter(|call| call.iter().any(|arg| arg == "ls-remote"))
                .count(),
            1
        );
        // The worker persisted this plan before effects. A reopened provider
        // must use that exact commit even after the remote branch advances.
        let recovered: WorkspacePlan =
            serde_json::from_slice(&serde_json::to_vec(&original).unwrap()).unwrap();
        let mut restarted =
            DockerFoundationProvider::with_runner(target(), Box::new(Resolver(Arc::clone(&calls))));
        assert_eq!(
            restarted
                .resolve_workspace_checkpoint(&request, Some(&recovered), false)
                .unwrap(),
            original
        );
        assert_eq!(
            calls
                .lock()
                .unwrap()
                .iter()
                .filter(|call| call.iter().any(|arg| arg == "ls-remote"))
                .count(),
            1
        );
        let changed_intent = RemoteWorkspaceIntent::new(
            "workspace-1",
            GitRemote::parse(GitRemoteKind::Https, "https://example.test/owner/repo.git").unwrap(),
            None,
            Some(WorkspaceRef::new(WorkspaceRefKind::Branch, "updated-config").unwrap()),
            false,
            false,
        )
        .unwrap();
        let changed_request = ProviderRequest {
            payload: ensure_request(PreparedWorkspace::Remote(changed_intent)),
            ..request
        };
        assert!(
            provider
                .resolve_workspace_checkpoint(&changed_request, None, false)
                .is_err()
        );
        let mut new_launch =
            DockerFoundationProvider::with_runner(target(), Box::new(Resolver(Arc::clone(&calls))));
        let updated = new_launch
            .resolve_workspace_checkpoint(&changed_request, None, false)
            .unwrap();
        let spacesuit_core::workspace::ResolvedWorkspaceCreation::Remote { resolved_ref, .. } =
            updated.creation()
        else {
            panic!("remote workspace required")
        };
        assert_eq!(resolved_ref.selected().value(), "updated-config");
        assert_eq!(resolved_ref.commit(), "b".repeat(40));
        assert_eq!(
            calls
                .lock()
                .unwrap()
                .iter()
                .filter(|call| call.iter().any(|arg| arg == "ls-remote"))
                .count(),
            2
        );
    }

    #[test]
    fn fresh_absence_checks_partial_resources_even_when_owner_labels_are_missing() {
        struct PartialResourceRunner(Arc<Mutex<Vec<Vec<String>>>>);
        impl CommandRunner for PartialResourceRunner {
            fn run(&mut self, arguments: &[String]) -> Result<CommandOutput, ()> {
                self.0.lock().unwrap().push(arguments.to_vec());
                let partial = arguments.windows(2).any(|pair| pair == ["volume", "ls"])
                    && !arguments
                        .iter()
                        .any(|argument| argument.starts_with("label=dev.spacesuit.owner="));
                Ok(CommandOutput {
                    exit_code: Some(0),
                    stdout: if partial {
                        b"partial-volume\n".to_vec()
                    } else {
                        Vec::new()
                    },
                    stderr: Vec::new(),
                })
            }
        }
        let calls = Arc::new(Mutex::new(Vec::new()));
        let mut provider = DockerFoundationProvider::with_runner(
            target(),
            Box::new(PartialResourceRunner(Arc::clone(&calls))),
        );
        assert!(
            !provider
                .fresh_resources_absent(
                    &Id::new("owner-1").unwrap(),
                    &Id::new("environment-1").unwrap()
                )
                .unwrap()
        );
        let calls = calls.lock().unwrap();
        assert_eq!(calls.len(), 2);
        assert!(calls.iter().all(|call| {
            call.iter()
                .any(|argument| argument == "label=dev.spacesuit.environment=environment-1")
        }));
        assert!(calls[0].iter().any(|argument| argument == "--all"));
    }

    // TC-ACC-HOST-CONTROL-001: client retirement needs exact absence, never a
    // stopped container, a renamed original, a replacement or a failed query.
    #[test]
    fn primary_absence_requires_success_on_the_recorded_target_id_and_name() {
        struct Presence {
            id: String,
            name: String,
            case: &'static str,
            calls: Arc<Mutex<Vec<Vec<String>>>>,
        }
        impl CommandRunner for Presence {
            fn run(&mut self, arguments: &[String]) -> Result<CommandOutput, ()> {
                self.calls.lock().unwrap().push(arguments.to_vec());
                assert!(arguments.windows(2).any(|pair| pair == ["container", "ls"]));
                assert!(arguments.iter().any(|argument| argument == "--all"));
                if self.case == "unavailable" {
                    return Err(());
                }
                let by_id = arguments
                    .iter()
                    .any(|argument| argument == &format!("id={}", self.id));
                let stdout = match self.case {
                    "stopped" | "renamed" if by_id => serde_json::to_vec(&self.id).unwrap(),
                    "replacement" if !by_id => serde_json::to_vec(&self.name).unwrap(),
                    "malformed" => b"not JSON".to_vec(),
                    _ => Vec::new(),
                };
                Ok(CommandOutput {
                    exit_code: Some(0),
                    stdout,
                    stderr: Vec::new(),
                })
            }
        }
        for case in [
            "absent",
            "stopped",
            "renamed",
            "replacement",
            "unavailable",
            "malformed",
            "other-target",
        ] {
            let (mut resources, ..) = recorded_resources();
            let id = "a".repeat(64);
            resources.compute_instance_id = Some(Id::new(&id).unwrap());
            if case == "other-target" {
                resources.target_fingerprint = Digest::of_text("another target");
            }
            let calls = Arc::new(Mutex::new(Vec::new()));
            let mut provider = DockerFoundationProvider::with_runner(
                target(),
                Box::new(Presence {
                    id,
                    name: resources.container_name.clone(),
                    case,
                    calls: Arc::clone(&calls),
                }),
            );
            let result = provider.primary_container_absent(&resources);
            match case {
                "unavailable" | "malformed" | "other-target" => assert!(result.is_err(), "{case}"),
                _ => assert_eq!(result.unwrap(), case == "absent", "{case}"),
            }
            if case == "other-target" {
                assert!(calls.lock().unwrap().is_empty());
            }
        }
    }

    #[test]
    fn cleanup_is_scope_bounded_ownership_verified_and_dependency_ordered() {
        let (
            resources,
            volume_output,
            codex_session_volume_output,
            container_output,
            network_output,
        ) = stopped_recorded_resources();
        let calls = Arc::new(Mutex::new(Vec::new()));
        let mut provider = DockerFoundationProvider::with_runner(
            target(),
            Box::new(CleanupRunner {
                calls: Arc::clone(&calls),
                volume_output,
                codex_session_volume_output,
                container_output,
                network_output,
                volume_present: true,
                container_present: true,
                network_present: true,
            }),
        );
        let authorization = Id::new("cleanup-authorization-1").unwrap();
        let response = provider
            .invoke(ProviderRequest {
                operation_id: Id::new("cleanup-operation-1").unwrap(),
                idempotency_key: Id::new("cleanup-idempotency-1").unwrap(),
                intent_digest: Digest::of_text("cleanup-intent-1"),
                payload: DockerFoundationRequest::Remove(
                    RemoveWorkspaceRequest::new(
                        resources.clone(),
                        authorization.clone(),
                        [DockerCleanupScope::Compute, DockerCleanupScope::Workspace],
                    )
                    .unwrap(),
                ),
            })
            .unwrap();
        assert_eq!(response.status, ProviderStatus::Succeeded);
        let DockerFoundationResponse::Cleanup(receipt) = response.payload else {
            panic!("provider did not return a cleanup receipt");
        };
        assert_eq!(receipt.destructive_authorization_id, authorization);
        assert_eq!(
            receipt.removed_resources,
            vec![
                resources.container_ownership.clone(),
                resources.network_ownership.clone().unwrap(),
                resources.volume_ownership.clone().unwrap(),
            ]
        );

        let calls = calls.lock().unwrap();
        let container_remove = calls
            .iter()
            .position(|call| call.windows(2).any(|pair| pair == ["container", "rm"]))
            .unwrap();
        let volume_remove = calls
            .iter()
            .position(|call| call.windows(2).any(|pair| pair == ["volume", "rm"]))
            .unwrap();
        assert!(container_remove < volume_remove);
        assert!(
            calls
                .iter()
                .all(|call| !call.iter().any(|value| value == "--force"))
        );
        assert!(calls.iter().all(|call| {
            !call.windows(2).any(|pair| pair == ["volume", "rm"])
                || !call
                    .iter()
                    .any(|value| value == resources.codex_session_volume_name.as_ref().unwrap())
        }));
    }

    #[test]
    fn full_cleanup_reconciles_the_original_set_after_each_removed_subset() {
        for (volume_present, container_present, network_present) in [
            (true, true, true),
            (true, false, true),
            (true, false, false),
            (false, false, false),
        ] {
            let (
                resources,
                volume_output,
                codex_session_volume_output,
                container_output,
                mut network_output,
            ) = stopped_recorded_resources();
            if !container_present {
                let mut network: serde_json::Value =
                    serde_json::from_slice(&network_output).unwrap();
                network["Containers"] = json!({});
                network_output = serde_json::to_vec(&network).unwrap();
            }
            let calls = Arc::new(Mutex::new(Vec::new()));
            let mut provider = DockerFoundationProvider::with_runner(
                target(),
                Box::new(CleanupRunner {
                    calls: Arc::clone(&calls),
                    volume_output,
                    codex_session_volume_output,
                    container_output,
                    network_output,
                    volume_present,
                    container_present,
                    network_present,
                }),
            );
            let request = || ProviderRequest {
                operation_id: Id::new("delete-operation").unwrap(),
                idempotency_key: Id::new("delete-key").unwrap(),
                intent_digest: Digest::of_text("delete-intent"),
                payload: DockerFoundationRequest::Remove(
                    RemoveWorkspaceRequest::new(
                        resources.clone(),
                        Id::new("delete-authorization").unwrap(),
                        [
                            DockerCleanupScope::Compute,
                            DockerCleanupScope::Workspace,
                            DockerCleanupScope::CodexSession,
                        ],
                    )
                    .unwrap(),
                ),
            };
            let first = provider.invoke(request()).unwrap();
            assert_eq!(first.status, ProviderStatus::Succeeded);
            let DockerFoundationResponse::Cleanup(first) = first.payload else {
                panic!("cleanup receipt required")
            };
            assert_eq!(first.removed_resources.len(), 4);
            assert!(
                first
                    .removed_resources
                    .contains(resources.volume_ownership.as_ref().unwrap())
            );
            assert!(
                first
                    .removed_resources
                    .contains(resources.codex_session_volume_ownership.as_ref().unwrap())
            );
            let first_mutations = calls
                .lock()
                .unwrap()
                .iter()
                .filter(|call| call.iter().any(|arg| arg == "rm"))
                .count();
            assert_eq!(
                first_mutations,
                usize::from(container_present)
                    + usize::from(network_present)
                    + 2 * usize::from(volume_present)
            );
            let repeated = provider.invoke(request()).unwrap();
            let DockerFoundationResponse::Cleanup(repeated) = repeated.payload else {
                panic!("cleanup receipt required")
            };
            assert_eq!(repeated, first);
            assert_eq!(
                calls
                    .lock()
                    .unwrap()
                    .iter()
                    .filter(|call| call.iter().any(|arg| arg == "rm"))
                    .count(),
                first_mutations
            );
        }
    }

    // TC-INT-HOST-CONTROL-001 I02/I08: shared cleanup runs the same Docker
    // command effects, including recovery after an effect but before state commit.
    #[test]
    fn shared_cleanup_preserves_provider_effects_and_recovery() {
        use crate::{DockerCleanupOperation, resource_observations};
        use spacesuit_core::{
            host_control::Journal,
            operations::{
                DestructiveOperation, DestructivePreview, DurabilityScope, EnvironmentStateRecord,
                LifecycleState, OperationScope, ResolvedSchemaVersions,
            },
        };

        for (volume_present, container_present, network_present) in [
            (true, true, true),
            (true, false, true),
            (true, false, false),
            (false, false, false),
        ] {
            let (resources, volume_output, codex_output, container_output, mut network_output) =
                stopped_recorded_resources();
            if !container_present {
                let mut network: serde_json::Value =
                    serde_json::from_slice(&network_output).unwrap();
                network["Containers"] = json!({});
                network_output = serde_json::to_vec(&network).unwrap();
            }
            let state = EnvironmentStateRecord::new(
                resources.owner_id.clone(),
                resources.environment_id.clone(),
                LifecycleState::Stopped,
                Some(Digest::of_text("cleanup-plan")),
                ResolvedSchemaVersions::current(),
                None,
                None,
                None,
                None,
                resource_observations(&resources).unwrap(),
                "2026-09-26T00:00:00Z",
            )
            .unwrap();
            let preview = DestructivePreview::new(
                DestructiveOperation::Remove,
                OperationScope::Environment {
                    project_id: state.project_id.clone(),
                    environment_id: state.environment_id.clone(),
                },
                state.plan_fingerprint.clone(),
                vec![
                    DurabilityScope::Compute,
                    DurabilityScope::Workspace,
                    DurabilityScope::CodexSession,
                ],
                &state.resources,
            )
            .unwrap();
            let provider = |calls| {
                DockerFoundationProvider::with_runner(
                    target(),
                    Box::new(CleanupRunner {
                        calls,
                        volume_output: volume_output.clone(),
                        codex_session_volume_output: codex_output.clone(),
                        container_output: container_output.clone(),
                        network_output: network_output.clone(),
                        volume_present,
                        container_present,
                        network_present,
                    }),
                )
            };
            let direct_calls = Arc::new(Mutex::new(Vec::new()));
            let direct = provider(Arc::clone(&direct_calls))
                .invoke(ProviderRequest {
                    operation_id: Id::new("cleanup-equivalence").unwrap(),
                    idempotency_key: Id::new("cleanup-equivalence-key").unwrap(),
                    intent_digest: preview.preview_digest.clone(),
                    payload: DockerFoundationRequest::Remove(
                        RemoveWorkspaceRequest::new(
                            resources.clone(),
                            preview.destructive_authorization_id.clone(),
                            [
                                DockerCleanupScope::Compute,
                                DockerCleanupScope::Workspace,
                                DockerCleanupScope::CodexSession,
                            ],
                        )
                        .unwrap(),
                    ),
                })
                .unwrap();
            let DockerFoundationResponse::Cleanup(direct) = direct.payload else {
                panic!("cleanup receipt")
            };
            let shared_calls = Arc::new(Mutex::new(Vec::new()));
            let mut provider = provider(Arc::clone(&shared_calls));
            let serial = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let directory = std::env::temp_dir().join(format!(
                "spacesuit-cleanup-shared-{}-{serial}",
                std::process::id()
            ));
            std::fs::create_dir(&directory).unwrap();
            let journal_path = directory.join("journal.jsonl");
            let mut journal = Journal::open(&journal_path).unwrap();
            let execute = |provider: &mut DockerFoundationProvider, journal: &mut Journal| {
                DockerCleanupOperation::prepare(
                    &state,
                    &resources,
                    &preview,
                    &preview.destructive_authorization_id,
                )
                .unwrap()
                .execute(
                    provider,
                    journal,
                    Id::new("cleanup-equivalence").unwrap(),
                    &mut || "2026-09-26T00:01:00Z".to_owned(),
                )
                .unwrap()
            };
            let (next, receipt) = execute(&mut provider, &mut journal);
            assert_eq!(receipt, direct);
            assert_eq!(*shared_calls.lock().unwrap(), *direct_calls.lock().unwrap());
            assert_eq!(next.lifecycle, LifecycleState::Absent);
            assert!(next.resources.is_empty());
            let mutations = shared_calls
                .lock()
                .unwrap()
                .iter()
                .filter(|call| call.iter().any(|arg| arg == "rm"))
                .count();
            drop(journal);
            let mut reopened = Journal::open(&journal_path).unwrap();
            let (retried, repeated_receipt) = execute(&mut provider, &mut reopened);
            assert_eq!(retried, next);
            assert_eq!(repeated_receipt, receipt);
            assert_eq!(
                mutations,
                shared_calls
                    .lock()
                    .unwrap()
                    .iter()
                    .filter(|call| call.iter().any(|arg| arg == "rm"))
                    .count()
            );
            drop(reopened);
            std::fs::remove_file(&journal_path).unwrap();
            std::fs::remove_dir(&directory).unwrap();
        }
    }

    // I03/I08: reopen after interruption on either side of every physical
    // removal, preserving the same authority and deleting each object once.
    #[test]
    fn runtime_removal_recovers_each_physical_deletion_boundary() {
        use spacesuit_core::host_control::Journal;
        use std::fs;
        struct InterruptedCleanup {
            engine: Arc<Mutex<CleanupRunner>>,
            boundary: Option<(usize, bool)>,
            removals: usize,
        }
        impl CommandRunner for InterruptedCleanup {
            fn run(&mut self, arguments: &[String]) -> Result<CommandOutput, ()> {
                let removing = arguments.windows(2).any(|pair| {
                    matches!(pair[0].as_str(), "container" | "network" | "volume")
                        && pair[1] == "rm"
                });
                if removing {
                    self.removals += 1;
                    assert_ne!(
                        self.boundary,
                        Some((self.removals, false)),
                        "simulated process exit before removal"
                    );
                }
                let result = self.engine.lock().unwrap().run(arguments);
                if removing {
                    assert_ne!(
                        self.boundary,
                        Some((self.removals, true)),
                        "simulated process exit after removal"
                    );
                }
                result
            }
        }
        for boundary in 1..=4 {
            for after in [false, true] {
                let (resources, volume, codex_volume, container, network) =
                    stopped_recorded_resources();
                let calls = Arc::new(Mutex::new(Vec::new()));
                let engine = Arc::new(Mutex::new(CleanupRunner {
                    calls: Arc::clone(&calls),
                    volume_output: volume,
                    codex_session_volume_output: codex_volume,
                    container_output: container,
                    network_output: network,
                    volume_present: true,
                    container_present: true,
                    network_present: true,
                }));
                let provider = |fault| {
                    DockerFoundationProvider::with_runner(
                        target(),
                        Box::new(InterruptedCleanup {
                            engine: Arc::clone(&engine),
                            boundary: fault,
                            removals: 0,
                        }),
                    )
                };
                let directory = std::env::temp_dir().join(format!(
                    "spacesuit-removal-boundary-{}-{}",
                    std::process::id(),
                    jiff::Timestamp::now().as_nanosecond()
                ));
                fs::create_dir(&directory).unwrap();
                let path = directory.join("journal.jsonl");
                let execute = |provider: &mut DockerFoundationProvider, journal: &mut Journal| {
                    provider.remove_runtime_environment(
                        &resources,
                        None,
                        &Id::new("removal-authority").unwrap(),
                        &Id::new("removal-operation").unwrap(),
                        journal,
                        &mut || "2026-09-27T00:00:00Z".into(),
                    )
                };
                let mut journal = Journal::open(&path).unwrap();
                let interrupted = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    execute(&mut provider(Some((boundary, after))), &mut journal)
                }));
                assert!(
                    interrupted.is_err(),
                    "physical removal boundary was not reached"
                );
                drop(journal);
                let mut journal = Journal::open(&path).unwrap();
                let mut resumed = provider(None);
                let receipt = execute(&mut resumed, &mut journal).unwrap();
                assert_eq!(receipt.creation_nonce, resources.creation_nonce);
                assert_eq!(receipt.environment_id, resources.environment_id);
                assert_eq!(receipt.removed_resources.len(), 4);
                let removed = || {
                    calls
                        .lock()
                        .unwrap()
                        .iter()
                        .filter(|call| call.iter().any(|argument| argument == "rm"))
                        .map(|call| call.last().unwrap().clone())
                        .collect::<Vec<_>>()
                };
                assert_eq!(
                    removed(),
                    [
                        resources.container_name.clone(),
                        resources.network_name.clone().unwrap(),
                        resources.codex_session_volume_name.clone().unwrap(),
                        resources.volume_name.clone().unwrap()
                    ]
                );
                let before_replay = calls.lock().unwrap().len();
                assert_eq!(execute(&mut resumed, &mut journal).unwrap(), receipt);
                assert!(
                    !calls.lock().unwrap()[before_replay..]
                        .iter()
                        .any(|call| call.iter().any(|argument| argument == "rm"))
                );
                drop(journal);
                fs::remove_file(path).unwrap();
                fs::remove_dir(directory).unwrap();
            }
        }
    }

    // I03/I08: the runtime worker uses the native removal graph, including
    // interrupted stop/removal and exact ownership rejection before mutation.
    #[test]
    fn runtime_removal_preserves_scope_and_recovers_lost_acknowledgements() {
        use spacesuit_core::{
            backend::OperationJournal,
            host_control::{HostControlError, Journal, JournalEvent, JournalRecord},
        };
        struct FaultJournal {
            journal: Journal,
            fault: Option<&'static str>,
        }
        impl OperationJournal for FaultJournal {
            fn records(&self) -> &[JournalRecord] {
                self.journal.records()
            }
            fn append(
                &mut self,
                timestamp: &str,
                event: JournalEvent,
            ) -> Result<(), HostControlError> {
                let boundary = match &event {
                    JournalEvent::Intent { operation_id, .. }
                        if operation_id.as_str().ends_with("-stop") =>
                    {
                        "before-stop"
                    }
                    JournalEvent::ProviderObserved { operation_id, .. }
                        if operation_id.as_str().ends_with("-stop") =>
                    {
                        "after-stop"
                    }
                    JournalEvent::ProviderObserved { operation_id, .. }
                        if operation_id.as_str().ends_with("-remove") =>
                    {
                        "after-remove"
                    }
                    JournalEvent::Terminal { operation_id, .. }
                        if operation_id.as_str().ends_with("-remove") =>
                    {
                        "remove-terminal"
                    }
                    _ => "none",
                };
                if self.fault == Some(boundary) {
                    self.fault = None;
                    return Err(HostControlError::invalid("fixture lost acknowledgement"));
                }
                self.journal.append(timestamp, event).map(|_| ())
            }
        }
        for scenario in [
            "running",
            "stopped",
            "compute-absent",
            "absent",
            "foreign",
            "before-stop",
            "after-stop",
            "after-remove",
            "remove-terminal",
        ] {
            let (resources, mut volume, codex_volume, container, network) =
                if scenario == "stopped" || scenario == "compute-absent" || scenario == "absent" {
                    stopped_recorded_resources()
                } else {
                    recorded_resources()
                };
            if scenario == "foreign" {
                let mut observed: serde_json::Value = serde_json::from_slice(&volume).unwrap();
                observed["Labels"][super::LABEL_NONCE] = json!("foreign-nonce");
                volume = serde_json::to_vec(&observed).unwrap();
            }
            let calls = Arc::new(Mutex::new(Vec::new()));
            let mut provider = DockerFoundationProvider::with_runner(
                target(),
                Box::new(CleanupRunner {
                    calls: Arc::clone(&calls),
                    volume_output: volume,
                    codex_session_volume_output: codex_volume,
                    container_output: container,
                    network_output: network,
                    volume_present: scenario != "absent",
                    container_present: !matches!(scenario, "compute-absent" | "absent"),
                    network_present: scenario != "absent",
                }),
            );
            let serial = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let directory = std::env::temp_dir().join(format!(
                "spacesuit-runtime-removal-{}-{serial}",
                std::process::id()
            ));
            std::fs::create_dir(&directory).unwrap();
            let journal_path = directory.join("journal.jsonl");
            let fault = matches!(
                scenario,
                "before-stop" | "after-stop" | "after-remove" | "remove-terminal"
            )
            .then_some(scenario);
            let mut journal = FaultJournal {
                journal: Journal::open(&journal_path).unwrap(),
                fault,
            };
            let execute = |provider: &mut DockerFoundationProvider, journal: &mut FaultJournal| {
                provider.remove_runtime_environment(
                    &resources,
                    None,
                    &Id::new("remove-authority").unwrap(),
                    &Id::new("runtime-remove").unwrap(),
                    journal,
                    &mut || "2026-09-27T00:00:00Z".into(),
                )
            };
            let result = execute(&mut provider, &mut journal);
            if scenario == "foreign" || scenario == "before-stop" {
                assert!(result.is_err(), "{scenario}");
                assert!(
                    !calls
                        .lock()
                        .unwrap()
                        .iter()
                        .any(|call| call.iter().any(|arg| arg == "stop" || arg == "rm"))
                );
            }
            if fault.is_some() {
                assert!(result.is_err(), "{scenario}");
            }
            if scenario != "foreign" {
                if fault.is_none() {
                    result.unwrap_or_else(|error| panic!("{scenario}: {error}"));
                }
                drop(journal);
                let mut reopened = FaultJournal {
                    journal: Journal::open(&journal_path).unwrap(),
                    fault: None,
                };
                let receipt = execute(&mut provider, &mut reopened)
                    .unwrap_or_else(|error| panic!("{scenario}: {error}"));
                assert_eq!(receipt.owner_id, resources.owner_id);
                assert_eq!(receipt.creation_nonce, resources.creation_nonce);
                assert_eq!(receipt.removed_resources.len(), 4);
                let mutation_count = || {
                    calls
                        .lock()
                        .unwrap()
                        .iter()
                        .filter(|call| call.iter().any(|arg| arg == "stop" || arg == "rm"))
                        .count()
                };
                let after = mutation_count();
                assert_eq!(execute(&mut provider, &mut reopened).unwrap(), receipt);
                let mut observed_stopped = resources.clone();
                observed_stopped.running = false;
                assert_eq!(
                    provider
                        .remove_runtime_environment(
                            &observed_stopped,
                            None,
                            &Id::new("remove-authority").unwrap(),
                            &Id::new("runtime-remove").unwrap(),
                            &mut reopened,
                            &mut || "2026-09-27T00:00:00Z".into()
                        )
                        .unwrap(),
                    receipt
                );
                assert_eq!(mutation_count(), after);
                // No start, create, exec or task inspection is part of removal.
                assert!(!calls.lock().unwrap().iter().any(|call| {
                    call.iter()
                        .any(|arg| matches!(arg.as_str(), "start" | "create" | "exec"))
                }));
                drop(reopened);
            } else {
                assert!(journal.records().is_empty());
                drop(journal);
            }
            std::fs::remove_file(journal_path).unwrap();
            std::fs::remove_dir(directory).unwrap();
        }
    }

    #[test]
    fn cleanup_removes_owned_retained_volumes_after_compute_is_absent() {
        for (suffix, scope) in [
            ("workspace", DockerCleanupScope::Workspace),
            ("codex-session", DockerCleanupScope::CodexSession),
        ] {
            let (
                resources,
                volume_output,
                codex_session_volume_output,
                container_output,
                network_output,
            ) = stopped_recorded_resources();
            let expected_name = match scope {
                DockerCleanupScope::Workspace => resources.volume_name.clone().unwrap(),
                DockerCleanupScope::CodexSession => {
                    resources.codex_session_volume_name.clone().unwrap()
                }
                _ => unreachable!("test covers retained volume scopes"),
            };
            let expected_ownership = match scope {
                DockerCleanupScope::Workspace => resources.volume_ownership.clone().unwrap(),
                DockerCleanupScope::CodexSession => {
                    resources.codex_session_volume_ownership.clone().unwrap()
                }
                _ => unreachable!("test covers retained volume scopes"),
            };
            let calls = Arc::new(Mutex::new(Vec::new()));
            let mut provider = DockerFoundationProvider::with_runner(
                target(),
                Box::new(CleanupRunner {
                    calls: Arc::clone(&calls),
                    volume_output,
                    codex_session_volume_output,
                    container_output,
                    network_output,
                    volume_present: true,
                    container_present: false,
                    network_present: false,
                }),
            );
            let response = provider
                .invoke(ProviderRequest {
                    operation_id: Id::new(format!("cleanup-retained-{suffix}-operation")).unwrap(),
                    idempotency_key: Id::new(format!("cleanup-retained-{suffix}-idempotency"))
                        .unwrap(),
                    intent_digest: Digest::of_text(&format!("cleanup-retained-{suffix}-intent")),
                    payload: DockerFoundationRequest::Remove(
                        RemoveWorkspaceRequest::new(
                            resources,
                            Id::new(format!("cleanup-retained-{suffix}-authorization")).unwrap(),
                            [scope],
                        )
                        .unwrap(),
                    ),
                })
                .unwrap();
            assert_eq!(response.status, ProviderStatus::Succeeded);
            let DockerFoundationResponse::Cleanup(receipt) = response.payload else {
                panic!("provider did not return a cleanup receipt");
            };
            assert_eq!(receipt.removed_resources, [expected_ownership]);

            let calls = calls.lock().unwrap();
            assert!(calls.iter().any(|call| {
                call.windows(2).any(|pair| pair == ["volume", "rm"])
                    && call.iter().any(|value| value == &expected_name)
            }));
            assert!(calls.iter().all(|call| {
                !call
                    .windows(2)
                    .any(|pair| pair == ["container", "rm"] || pair == ["network", "rm"])
                    && (!call.windows(2).any(|pair| pair == ["volume", "rm"])
                        || call.iter().any(|value| value == &expected_name))
            }));
        }
    }

    #[test]
    fn cleanup_retained_volume_preflight_rejects_compute_and_ownership_conflicts() {
        for (suffix, forge_ownership, expected_code) in [
            (
                "compute-exists",
                false,
                FoundationRejectionCode::DkrProcessConflict,
            ),
            (
                "ownership-mismatch",
                true,
                FoundationRejectionCode::DkrOwnershipMismatch,
            ),
        ] {
            let (
                mut resources,
                volume_output,
                codex_session_volume_output,
                container_output,
                network_output,
            ) = stopped_recorded_resources();
            if forge_ownership {
                resources.volume_ownership.as_mut().unwrap().creation_nonce =
                    Id::new("forged-retained-volume-nonce").unwrap();
            }
            let calls = Arc::new(Mutex::new(Vec::new()));
            let mut provider = DockerFoundationProvider::with_runner(
                target(),
                Box::new(CleanupRunner {
                    calls: Arc::clone(&calls),
                    volume_output,
                    codex_session_volume_output,
                    container_output,
                    network_output,
                    volume_present: true,
                    container_present: true,
                    network_present: true,
                }),
            );
            let response = provider
                .invoke(ProviderRequest {
                    operation_id: Id::new(format!("cleanup-retained-{suffix}-operation")).unwrap(),
                    idempotency_key: Id::new(format!("cleanup-retained-{suffix}-idempotency"))
                        .unwrap(),
                    intent_digest: Digest::of_text(&format!("cleanup-retained-{suffix}-intent")),
                    payload: DockerFoundationRequest::Remove(
                        RemoveWorkspaceRequest::new(
                            resources,
                            Id::new(format!("cleanup-retained-{suffix}-authorization")).unwrap(),
                            [DockerCleanupScope::Workspace],
                        )
                        .unwrap(),
                    ),
                })
                .unwrap();
            assert_eq!(response.status, ProviderStatus::Failed);
            let DockerFoundationResponse::Rejected(rejection) = response.payload else {
                panic!("provider did not reject unsafe retained-volume cleanup");
            };
            assert_eq!(rejection.code, expected_code);
            assert!(calls.lock().unwrap().iter().all(|call| {
                !call.windows(2).any(|pair| {
                    pair == ["container", "rm"]
                        || pair == ["volume", "rm"]
                        || pair == ["network", "rm"]
                })
            }));
        }
    }

    #[test]
    fn cleanup_rejects_scope_or_ownership_widening_before_mutation() {
        let (
            resources,
            volume_output,
            codex_session_volume_output,
            container_output,
            network_output,
        ) = stopped_recorded_resources();
        let authorization = Id::new("cleanup-authorization-2").unwrap();
        assert!(
            RemoveWorkspaceRequest::new(
                resources.clone(),
                authorization.clone(),
                BTreeSet::<DockerCleanupScope>::new(),
            )
            .is_err()
        );
        assert!(
            RemoveWorkspaceRequest::new(
                resources.clone(),
                authorization.clone(),
                [DockerCleanupScope::Engine],
            )
            .is_err()
        );
        assert!(
            RemoveWorkspaceRequest::new(
                resources.clone(),
                authorization.clone(),
                [DockerCleanupScope::Compute, DockerCleanupScope::Engine],
            )
            .is_err()
        );

        let mut forged = resources;
        forged.volume_ownership.as_mut().unwrap().creation_nonce =
            Id::new("forged-cleanup-nonce").unwrap();
        let calls = Arc::new(Mutex::new(Vec::new()));
        let mut provider = DockerFoundationProvider::with_runner(
            target(),
            Box::new(CleanupRunner {
                calls: Arc::clone(&calls),
                volume_output,
                codex_session_volume_output,
                container_output,
                network_output,
                volume_present: true,
                container_present: true,
                network_present: true,
            }),
        );
        let response = provider
            .invoke(ProviderRequest {
                operation_id: Id::new("cleanup-operation-2").unwrap(),
                idempotency_key: Id::new("cleanup-idempotency-2").unwrap(),
                intent_digest: Digest::of_text("cleanup-intent-2"),
                payload: DockerFoundationRequest::Remove(
                    RemoveWorkspaceRequest::new(
                        forged,
                        authorization,
                        [DockerCleanupScope::Compute, DockerCleanupScope::Workspace],
                    )
                    .unwrap(),
                ),
            })
            .unwrap();
        assert_eq!(response.status, ProviderStatus::Failed);
        assert!(matches!(
            response.payload,
            DockerFoundationResponse::Rejected(value)
                if value.code == FoundationRejectionCode::DkrOwnershipMismatch
        ));
        assert!(calls.lock().unwrap().iter().all(|call| {
            !call.windows(2).any(|pair| {
                pair == ["container", "rm"] || pair == ["volume", "rm"] || pair == ["network", "rm"]
            })
        }));
    }

    #[test]
    fn recorded_private_control_without_hub_accepts_only_exact_primary_membership() {
        let (
            mut resources,
            volume_output,
            codex_session_volume_output,
            container_output,
            network_output,
        ) = recorded_resources();
        resources.private_control_ingress = Some(PrivateControlIngress::radio_hub_ssh().unwrap());
        let calls = Arc::new(Mutex::new(Vec::new()));
        let mut provider = DockerFoundationProvider::with_runner(
            target(),
            Box::new(CleanupRunner {
                calls: Arc::clone(&calls),
                volume_output: volume_output.clone(),
                codex_session_volume_output: codex_session_volume_output.clone(),
                container_output: container_output.clone(),
                network_output: network_output.clone(),
                volume_present: true,
                container_present: true,
                network_present: true,
            }),
        );
        assert!(provider.observe_recorded(&resources).is_ok());
        assert!(calls.lock().unwrap().iter().all(|call| {
            !call
                .iter()
                .any(|argument| argument == super::RADIO_HUB_CONTAINER)
        }));

        let mut widened: serde_json::Value = serde_json::from_slice(&network_output).unwrap();
        widened["Containers"]["foreign-container-id"] = json!({
            "Name": "foreign-container",
            "EndpointID": "foreign-endpoint-id",
            "IPv4Address": "198.18.0.3/28",
            "IPv6Address": ""
        });
        let mut provider = DockerFoundationProvider::with_runner(
            target(),
            Box::new(CleanupRunner {
                calls: Arc::new(Mutex::new(Vec::new())),
                volume_output,
                codex_session_volume_output,
                container_output,
                network_output: serde_json::to_vec(&widened).unwrap(),
                volume_present: true,
                container_present: true,
                network_present: true,
            }),
        );
        assert!(matches!(
            provider.observe_recorded(&resources),
            Err(super::ObservationIssue::Mismatch)
        ));
    }

    #[test]
    fn generated_commands_are_context_explicit_and_restrictive_by_default() {
        let local_plan: WorkspacePlan = serde_json::from_value(json!({
            "workspaceId": "workspace-1",
            "runtimePath": "/workspace",
            "creation": {"mode": "local-only", "initialBranch": "main"},
            "durability": "durable",
            "pushPolicy": "disabled-until-user-configures"
        }))
        .unwrap();
        let request = ensure_request(PreparedWorkspace::Local(local_plan.clone()));
        let expected = ExpectedWorkspace::new(
            &target(),
            &metadata(),
            &request,
            Id::new(local_plan.workspace_id()).unwrap(),
            super::digest_json(&local_plan).unwrap(),
        )
        .unwrap();
        let calls = Arc::new(Mutex::new(Vec::new()));
        let mut provider = DockerFoundationProvider::with_runner(
            target(),
            Box::new(RecordingRunner(Arc::clone(&calls))),
        );
        assert!(provider.initialize_codex_session(&expected).is_err());
        assert!(provider.create_primary_container(&expected, false).is_err());
        let calls = calls.lock().unwrap();
        let session_initializer = &calls[0];
        assert!(
            session_initializer
                .windows(2)
                .any(|pair| pair == ["--cap-add", "CHOWN"])
        );
        assert!(
            session_initializer
                .windows(2)
                .any(|pair| pair == ["--cap-add", "DAC_OVERRIDE"])
        );
        assert!(
            session_initializer
                .windows(2)
                .any(|pair| pair == ["--cap-add", "FOWNER"])
        );
        assert!(session_initializer.iter().any(|value| {
            value
                == &super::codex_session_volume_mount(
                    &expected.codex_session_volume_name,
                    &super::codex_home_path(&expected.runtime_user),
                )
        }));
        let initialize = &calls[1];
        assert_eq!(&initialize[..2], ["--context", "desktop-linux"]);
        assert!(initialize.windows(2).any(|pair| pair
            == [
                "--network",
                expected.network.as_ref().unwrap().name.as_str()
            ]));
        assert_eq!(
            initialize
                .iter()
                .filter(|value| value.starts_with("type=volume,"))
                .count(),
            2
        );
        assert!(
            initialize
                .windows(2)
                .any(|pair| pair == ["--cap-drop", "ALL"])
        );
        assert!(
            initialize
                .windows(2)
                .any(|pair| { pair == ["--security-opt", "no-new-privileges"] })
        );
        assert!(
            initialize
                .windows(2)
                .any(|pair| pair == ["--restart", "unless-stopped"])
        );
        assert!(
            !initialize
                .iter()
                .any(|value| super::is_engine_environment(value))
        );
        assert!(
            !initialize
                .iter()
                .any(|value| value.starts_with("type=bind,"))
        );
        assert!(!initialize.iter().any(|value| value.contains("/host/")));
    }

    #[test]
    fn unrestricted_network_uses_owned_bridge_without_granting_engine_authority() {
        let local_plan: WorkspacePlan = serde_json::from_value(json!({
            "workspaceId": "workspace-1",
            "runtimePath": "/workspace",
            "creation": {"mode": "local-only", "initialBranch": "main"},
            "durability": "durable",
            "pushPolicy": "disabled-until-user-configures"
        }))
        .unwrap();
        let request = ensure_request(PreparedWorkspace::Local(local_plan.clone()))
            .with_unrestricted_network();
        let expected = ExpectedWorkspace::new(
            &target(),
            &metadata(),
            &request,
            Id::new(local_plan.workspace_id()).unwrap(),
            super::digest_json(&local_plan).unwrap(),
        )
        .unwrap();
        let calls = Arc::new(Mutex::new(Vec::new()));
        let mut provider = DockerFoundationProvider::with_runner(
            target(),
            Box::new(RecordingRunner(Arc::clone(&calls))),
        );
        assert!(provider.create_primary_container(&expected, false).is_err());
        let calls = calls.lock().unwrap();
        let create = &calls[0];
        assert!(
            create
                .windows(2)
                .any(|pair| pair == ["--restart", "unless-stopped"])
        );
        let overlay: serde_yaml_ng::Value = serde_yaml_ng::from_slice(
            &super::primary_compose_overlay(
                &expected,
                Some(std::path::Path::new("qualified-policy.json")),
            )
            .unwrap(),
        )
        .unwrap();
        assert_eq!(
            overlay["services"]["spacesuit"]["restart"],
            "unless-stopped"
        );
        assert!(create.windows(2).any(|pair| pair
            == [
                "--network",
                expected.network.as_ref().unwrap().name.as_str()
            ]));
        assert!(
            !create
                .iter()
                .any(|value| super::is_engine_environment(value))
        );
        assert!(
            !create
                .iter()
                .any(|value| value == &super::host_engine_mount())
        );
    }

    #[test]
    fn ordinary_restart_policy_is_adopted_in_place_after_exact_ownership_checks() {
        struct RestartPolicyRunner {
            container: serde_json::Value,
            calls: Arc<Mutex<Vec<Vec<String>>>>,
        }
        impl CommandRunner for RestartPolicyRunner {
            fn run(&mut self, arguments: &[String]) -> Result<CommandOutput, ()> {
                self.calls.lock().unwrap().push(arguments.to_vec());
                let stdout = if arguments.windows(2).any(|pair| pair == ["container", "ls"]) {
                    serde_json::to_vec(
                        self.container["Name"]
                            .as_str()
                            .unwrap()
                            .trim_start_matches('/'),
                    )
                    .unwrap()
                } else if arguments
                    .windows(2)
                    .any(|pair| pair == ["container", "inspect"])
                {
                    serde_json::to_vec(&self.container).unwrap()
                } else if arguments
                    .windows(2)
                    .any(|pair| pair == ["container", "update"])
                {
                    assert_eq!(
                        arguments.last().unwrap(),
                        self.container["Id"].as_str().unwrap()
                    );
                    assert!(
                        arguments
                            .windows(2)
                            .any(|pair| pair == ["--restart", "unless-stopped"])
                    );
                    self.container["HostConfig"]["RestartPolicy"]["Name"] = json!("unless-stopped");
                    Vec::new()
                } else {
                    panic!("unexpected restart-policy command")
                };
                Ok(CommandOutput {
                    exit_code: Some(0),
                    stdout,
                    stderr: Vec::new(),
                })
            }
        }
        let plan: WorkspacePlan = serde_json::from_value(json!({
            "workspaceId": "workspace-1", "runtimePath": "/workspace",
            "creation": {"mode": "local-only", "initialBranch": "main"},
            "durability": "durable", "pushPolicy": "disabled-until-user-configures"
        }))
        .unwrap();
        let request = ensure_request(PreparedWorkspace::Local(plan.clone()));
        let expected = ExpectedWorkspace::new(
            &target(),
            &metadata(),
            &request,
            Id::new(plan.workspace_id()).unwrap(),
            super::digest_json(&plan).unwrap(),
        )
        .unwrap();
        for (policy, foreign) in [
            ("no", false),
            ("unless-stopped", false),
            ("always", false),
            ("no", true),
        ] {
            let (resources, _, _, container, _) = recorded_resources();
            let mut container: serde_json::Value = serde_json::from_slice(&container).unwrap();
            container["HostConfig"]["RestartPolicy"]["Name"] = json!(policy);
            if foreign {
                container["Id"] = json!("other-container");
            }
            let calls = Arc::new(Mutex::new(Vec::new()));
            let mut provider = DockerFoundationProvider::with_runner(
                target(),
                Box::new(RestartPolicyRunner {
                    container,
                    calls: Arc::clone(&calls),
                }),
            );
            let result = provider.ensure_primary_restart_policy(&expected, &resources);
            assert_eq!(result.is_ok(), policy != "always" && !foreign);
            if result.is_ok() {
                provider
                    .ensure_primary_restart_policy(&expected, &resources)
                    .unwrap();
            }
            let calls = calls.lock().unwrap();
            assert_eq!(
                calls
                    .iter()
                    .filter(|call| call.windows(2).any(|pair| pair == ["container", "update"]))
                    .count(),
                usize::from(policy == "no" && !foreign)
            );
            assert!(calls.iter().all(|call| {
                call.windows(2).any(|pair| {
                    pair == ["container", "ls"]
                        || pair == ["container", "inspect"]
                        || pair == ["container", "update"]
                })
            }));
        }
    }

    #[test]
    fn expanded_runtime_security_is_rendered_and_inspected_exactly() {
        let local_plan: WorkspacePlan = serde_json::from_value(json!({
            "workspaceId": "workspace-1",
            "runtimePath": "/workspace",
            "creation": {"mode": "local-only", "initialBranch": "main"},
            "durability": "durable",
            "pushPolicy": "disabled-until-user-configures"
        }))
        .unwrap();
        let runtime_security = DockerRuntimeSecurityIntent {
            privileged: true,
            no_new_privileges: false,
            capability_add: BTreeSet::from(["NET_ADMIN".to_owned()]),
            capability_drop: BTreeSet::from(["ALL".to_owned()]),
            seccomp: DockerSeccompIntent::Unconfined { acknowledged: true },
            user_namespace: DockerUserNamespaceIntent::Host,
            host_namespaces: BTreeSet::from([
                DockerHostNamespace::Pid,
                DockerHostNamespace::Ipc,
                DockerHostNamespace::Uts,
                DockerHostNamespace::Cgroup,
            ]),
            sys_ptrace: true,
        };
        assert!(super::runtime_security_is_supported(&runtime_security));
        let request = ensure_request(PreparedWorkspace::Local(local_plan.clone()))
            .with_runtime_security(runtime_security.clone())
            .unwrap();
        let expected = ExpectedWorkspace::new(
            &target(),
            &metadata(),
            &request,
            Id::new(local_plan.workspace_id()).unwrap(),
            super::digest_json(&local_plan).unwrap(),
        )
        .unwrap();
        let calls = Arc::new(Mutex::new(Vec::new()));
        let mut provider = DockerFoundationProvider::with_runner(
            target(),
            Box::new(RecordingRunner(Arc::clone(&calls))),
        );
        assert!(provider.create_primary_container(&expected, false).is_err());
        let calls = calls.lock().unwrap();
        let create = &calls[0];
        for pair in [
            [
                "--network",
                expected.network.as_ref().unwrap().name.as_str(),
            ],
            ["--cap-drop", "ALL"],
            ["--cap-add", "NET_ADMIN"],
            ["--cap-add", "SYS_PTRACE"],
            ["--security-opt", "seccomp=unconfined"],
            ["--userns", "host"],
            ["--pid", "host"],
            ["--ipc", "host"],
            ["--uts", "host"],
            ["--cgroupns", "host"],
        ] {
            assert!(create.windows(2).any(|actual| actual == pair));
        }
        assert!(create.iter().any(|value| value == "--privileged"));
        assert!(!create.iter().any(|value| value == "no-new-privileges"));

        let mut observed = ContainerHostConfig {
            network_mode: expected.network.as_ref().unwrap().name.clone(),
            privileged: true,
            cap_add: vec!["CAP_NET_ADMIN".to_owned(), "SYS_PTRACE".to_owned()],
            cap_drop: vec!["ALL".to_owned()],
            pid_mode: "host".to_owned(),
            ipc_mode: "host".to_owned(),
            uts_mode: "host".to_owned(),
            userns_mode: "host".to_owned(),
            cgroupns_mode: "host".to_owned(),
            security_opt: vec!["seccomp=unconfined".to_owned(), "label=disable".to_owned()],
            ..ContainerHostConfig::default()
        };
        assert!(observed.runtime_security_matches(
            &runtime_security,
            expected.network.as_ref().unwrap().name.as_str()
        ));
        observed.cap_add.push("SYS_ADMIN".to_owned());
        assert!(!observed.runtime_security_matches(
            &runtime_security,
            expected.network.as_ref().unwrap().name.as_str()
        ));

        let mut unknown_capability = DockerRuntimeSecurityIntent::restrictive();
        unknown_capability
            .capability_add
            .insert("FUTURE_CAP".to_owned());
        assert!(unknown_capability.validate().is_ok());
        assert!(!super::runtime_security_is_supported(&unknown_capability));
        let mut implicit_privileged_widening = DockerRuntimeSecurityIntent::restrictive();
        implicit_privileged_widening.privileged = true;
        assert!(!super::runtime_security_is_supported(
            &implicit_privileged_widening
        ));
    }

    #[test]
    fn runtime_resources_are_rendered_and_inspected_exactly() {
        let local_plan: WorkspacePlan = serde_json::from_value(json!({
            "workspaceId": "workspace-1",
            "runtimePath": "/workspace",
            "creation": {"mode": "local-only", "initialBranch": "main"},
            "durability": "durable",
            "pushPolicy": "disabled-until-user-configures"
        }))
        .unwrap();
        let resources = ResourceLimits {
            cpu_milli: 2250,
            memory_bytes: 3_221_225_472,
            process_limit: 768,
            storage_bytes: 17_179_869_184,
        };
        let request = ensure_request(PreparedWorkspace::Local(local_plan.clone()))
            .with_runtime_resources(resources.clone())
            .unwrap();
        let expected = ExpectedWorkspace::new(
            &target(),
            &metadata(),
            &request,
            Id::new(local_plan.workspace_id()).unwrap(),
            super::digest_json(&local_plan).unwrap(),
        )
        .unwrap();
        let calls = Arc::new(Mutex::new(Vec::new()));
        let mut provider = DockerFoundationProvider::with_runner(
            target(),
            Box::new(RecordingRunner(Arc::clone(&calls))),
        );
        assert!(provider.create_primary_container(&expected, false).is_err());
        let calls = calls.lock().unwrap();
        let create = &calls[0];
        for pair in [
            ["--cpus", "2.250"],
            ["--memory", "3221225472"],
            ["--pids-limit", "768"],
            ["--storage-opt", "size=17179869184"],
        ] {
            assert!(create.windows(2).any(|actual| actual == pair));
        }

        let mut observed = ContainerHostConfig {
            nano_cpus: 2_250_000_000,
            memory: 3_221_225_472,
            pids_limit: Some(768),
            storage_opt: BTreeMap::from([("size".to_owned(), "17179869184".to_owned())]),
            ..ContainerHostConfig::default()
        };
        assert!(observed.runtime_resources_match(Some(&resources)));
        observed.memory -= 1;
        assert!(!observed.runtime_resources_match(Some(&resources)));

        let unsupported = ResourceLimits {
            memory_bytes: 1,
            ..resources
        };
        assert!(
            ensure_request(PreparedWorkspace::Local(local_plan))
                .with_runtime_resources(unsupported)
                .is_err()
        );
    }

    #[test]
    fn nvidia_gpu_requests_are_rendered_and_inspected_exactly() {
        let local_plan: WorkspacePlan = serde_json::from_value(json!({
            "workspaceId": "workspace-1",
            "runtimePath": "/workspace",
            "creation": {"mode": "local-only", "initialBranch": "main"},
            "durability": "durable",
            "pushPolicy": "disabled-until-user-configures"
        }))
        .unwrap();
        let gpus = vec![
            DockerGpuIntent {
                grant_id: Id::new("gpu-all").unwrap(),
                vendor: DockerGpuVendor::Nvidia,
                selection: DockerGpuSelection::All,
                functions: BTreeSet::from([DockerGpuFunction::Compute, DockerGpuFunction::Utility]),
            },
            DockerGpuIntent {
                grant_id: Id::new("gpu-specific").unwrap(),
                vendor: DockerGpuVendor::Nvidia,
                selection: DockerGpuSelection::Specific {
                    device_handles: BTreeSet::from(["0".to_owned(), "2".to_owned()]),
                },
                functions: BTreeSet::from([
                    DockerGpuFunction::Compute,
                    DockerGpuFunction::Graphics,
                ]),
            },
        ];
        let request = ensure_request(PreparedWorkspace::Local(local_plan.clone()))
            .with_gpus(gpus.clone())
            .unwrap();
        let expected = ExpectedWorkspace::new(
            &target(),
            &metadata(),
            &request,
            Id::new(local_plan.workspace_id()).unwrap(),
            super::digest_json(&local_plan).unwrap(),
        )
        .unwrap();
        let calls = Arc::new(Mutex::new(Vec::new()));
        let mut provider = DockerFoundationProvider::with_runner(
            target(),
            Box::new(RecordingRunner(Arc::clone(&calls))),
        );
        assert!(provider.create_primary_container(&expected, false).is_err());
        let calls = calls.lock().unwrap();
        let create = &calls[0];
        assert!(create.windows(2).any(|pair| {
            pair == [
                "--gpus",
                "driver=nvidia,all,\"capabilities=compute,utility\"",
            ]
        }));
        assert!(create.windows(2).any(|pair| {
            pair == [
                "--gpus",
                "driver=nvidia,\"device=0,2\",\"capabilities=compute,graphics\"",
            ]
        }));

        let mut observed: ContainerHostConfig = serde_json::from_value(json!({
            "NetworkMode": "none",
            "DeviceRequests": [
                {
                    "Driver": "nvidia",
                    "Count": -1,
                    "DeviceIDs": null,
                    "Capabilities": [["utility", "gpu", "compute"]],
                    "Options": null
                },
                {
                    "Driver": "nvidia",
                    "Count": 0,
                    "DeviceIDs": ["0", "2"],
                    "Capabilities": [["gpu", "graphics", "compute"]],
                    "Options": {}
                }
            ]
        }))
        .unwrap();
        assert!(observed.gpu_requests_match(&gpus));
        observed.device_requests[1].count = -1;
        assert!(!observed.gpu_requests_match(&gpus));
    }

    #[test]
    fn unsupported_custom_seccomp_and_gpu_fail_before_docker_mutation() {
        let local_plan: WorkspacePlan = serde_json::from_value(json!({
            "workspaceId": "workspace-1",
            "runtimePath": "/workspace",
            "creation": {"mode": "local-only", "initialBranch": "main"},
            "durability": "durable",
            "pushPolicy": "disabled-until-user-configures"
        }))
        .unwrap();

        let mut custom_seccomp = DockerRuntimeSecurityIntent::restrictive();
        custom_seccomp.seccomp = DockerSeccompIntent::Custom {
            profile_digest: Digest::of_text("custom-seccomp"),
        };
        let custom_request = ensure_request(PreparedWorkspace::Local(local_plan.clone()))
            .with_runtime_security(custom_seccomp)
            .unwrap();
        let custom_calls = Arc::new(Mutex::new(Vec::new()));
        let mut custom_provider = DockerFoundationProvider::with_runner(
            target(),
            Box::new(RecordingRunner(Arc::clone(&custom_calls))),
        );
        let custom_response = custom_provider
            .invoke(ProviderRequest {
                operation_id: Id::new("operation-custom-seccomp").unwrap(),
                idempotency_key: Id::new("idempotency-custom-seccomp").unwrap(),
                intent_digest: Digest::of_text("custom-seccomp"),
                payload: DockerFoundationRequest::EnsureWorkspace(custom_request),
            })
            .unwrap();
        assert_eq!(custom_response.status, ProviderStatus::Unsupported);
        assert!(custom_calls.lock().unwrap().is_empty());

        let gpu_request = ensure_request(PreparedWorkspace::Local(local_plan))
            .with_gpus(vec![DockerGpuIntent {
                grant_id: Id::new("gpu-grant-1").unwrap(),
                vendor: DockerGpuVendor::Nvidia,
                selection: DockerGpuSelection::All,
                functions: BTreeSet::from([DockerGpuFunction::Compute]),
            }])
            .unwrap();
        let gpu_calls = Arc::new(Mutex::new(Vec::new()));
        let mut gpu_provider = DockerFoundationProvider::with_runner(
            target(),
            Box::new(RecordingRunner(Arc::clone(&gpu_calls))),
        );
        let gpu_response = gpu_provider
            .invoke(ProviderRequest {
                operation_id: Id::new("operation-gpu").unwrap(),
                idempotency_key: Id::new("idempotency-gpu").unwrap(),
                intent_digest: Digest::of_text("gpu"),
                payload: DockerFoundationRequest::EnsureWorkspace(gpu_request),
            })
            .unwrap();
        assert_eq!(gpu_response.status, ProviderStatus::Unsupported);
        assert!(gpu_calls.lock().unwrap().is_empty());
    }

    #[test]
    fn selected_backend_raw_engine_is_explicit_in_the_container_contract() {
        let local_plan: WorkspacePlan = serde_json::from_value(json!({
            "workspaceId": "workspace-1",
            "runtimePath": "/workspace",
            "creation": {"mode": "local-only", "initialBranch": "main"},
            "durability": "durable",
            "pushPolicy": "disabled-until-user-configures"
        }))
        .unwrap();
        let target = target();
        let authority = DockerEngineAuthorityRequest::new(
            DockerHostEngineRequest::raw(DockerHostEngineEndpointIdentity::selected_backend(
                &target,
            )),
            DockerPrivateEngineRequest::deny(),
            &target,
        )
        .unwrap();
        let request = ensure_request(PreparedWorkspace::Local(local_plan.clone()))
            .with_engine_authority(&target, authority)
            .unwrap();
        let expected = ExpectedWorkspace::new(
            &target,
            &metadata(),
            &request,
            Id::new(local_plan.workspace_id()).unwrap(),
            super::digest_json(&local_plan).unwrap(),
        )
        .unwrap();
        let calls = Arc::new(Mutex::new(Vec::new()));
        let mut provider = DockerFoundationProvider::with_runner(
            target,
            Box::new(RecordingRunner(Arc::clone(&calls))),
        );
        assert!(provider.create_primary_container(&expected, false).is_err());
        let calls = calls.lock().unwrap();
        let create = &calls[0];
        assert!(create.windows(2).any(|pair| pair
            == [
                "--network",
                expected.network.as_ref().unwrap().name.as_str()
            ]));
        assert!(
            create
                .windows(2)
                .any(|pair| { pair == ["--env", super::HOST_ENGINE_ENVIRONMENT] })
        );
        assert!(create.windows(2).any(|pair| pair == ["--group-add", "0"]));
        assert!(
            create
                .iter()
                .any(|argument| { argument == &super::host_engine_mount() })
        );
    }

    #[test]
    fn private_engine_commands_are_exact_and_keep_raw_host_authority_separate() {
        let local_plan: WorkspacePlan = serde_json::from_value(json!({
            "workspaceId": "workspace-1",
            "runtimePath": "/workspace",
            "creation": {"mode": "local-only", "initialBranch": "main"},
            "durability": "durable",
            "pushPolicy": "disabled-until-user-configures"
        }))
        .unwrap();
        let target = target();
        let engine_image = ContainerImage::new(format!(
            "docker.io/library/docker@sha256:{}",
            "b".repeat(64)
        ))
        .unwrap();
        let engine_plan =
            DockerPrivateEnginePlan::docker_desktop_rootless_dind(engine_image, "overlayfs", None)
                .unwrap()
                .with_runtime_resources(ResourceLimits {
                    cpu_milli: 750,
                    memory_bytes: 536_870_912,
                    process_limit: 222,
                    storage_bytes: 1_073_741_824,
                })
                .unwrap();
        let request = ensure_request(PreparedWorkspace::Local(local_plan.clone()))
            .with_private_engine(
                &target,
                DockerHostEngineRequest::raw(DockerHostEngineEndpointIdentity::selected_backend(
                    &target,
                )),
                DockerEngineDurability::Ephemeral,
                engine_plan,
            )
            .unwrap();
        let expected = ExpectedWorkspace::new(
            &target,
            &metadata(),
            &request,
            Id::new(local_plan.workspace_id()).unwrap(),
            super::digest_json(&local_plan).unwrap(),
        )
        .unwrap();
        let engine = expected.private_engine.as_ref().unwrap();

        let primary_calls = Arc::new(Mutex::new(Vec::new()));
        let mut primary_provider = DockerFoundationProvider::with_runner(
            target.clone(),
            Box::new(RecordingRunner(Arc::clone(&primary_calls))),
        );
        assert!(
            primary_provider
                .create_primary_container(&expected, false)
                .is_err()
        );
        let primary_calls = primary_calls.lock().unwrap();
        let primary = &primary_calls[0];
        assert!(
            primary
                .windows(2)
                .any(|pair| pair == ["--env", super::PRIVATE_ENGINE_ENVIRONMENT])
        );
        assert!(primary.iter().any(|argument| {
            argument
                == &super::private_engine_volume_mount(
                    &engine.socket_volume_name,
                    super::PRIVATE_ENGINE_PRIMARY_DIRECTORY,
                )
        }));
        assert!(primary.windows(2).any(|pair| pair == ["--group-add", "0"]));
        assert!(
            primary
                .iter()
                .any(|argument| argument == &super::host_engine_mount())
        );
        assert!(
            !primary
                .iter()
                .any(|argument| argument == super::HOST_ENGINE_ENVIRONMENT)
        );

        let engine_calls = Arc::new(Mutex::new(Vec::new()));
        let mut engine_provider = DockerFoundationProvider::with_runner(
            target,
            Box::new(RecordingRunner(Arc::clone(&engine_calls))),
        );
        assert!(
            engine_provider
                .create_private_engine_container(&expected, engine)
                .is_err()
        );
        let engine_calls = engine_calls.lock().unwrap();
        let create = &engine_calls[0];
        assert!(create.iter().any(|argument| argument == "--privileged"));
        assert!(
            create
                .windows(2)
                .any(|pair| pair == ["--security-opt", "seccomp=unconfined"])
        );
        assert!(create.windows(2).any(|pair| {
            pair == [
                "--network",
                format!("container:{}", expected.container_name).as_str(),
            ]
        }));
        assert!(create.windows(2).any(|pair| pair == ["--pull", "never"]));
        assert!(create.windows(2).any(|pair| pair == ["--cpus", "0.750"]));
        assert!(
            create
                .windows(2)
                .any(|pair| pair == ["--memory", "536870912"])
        );
        assert!(
            create
                .windows(2)
                .any(|pair| pair == ["--pids-limit", "222"])
        );
        assert!(
            create
                .windows(2)
                .any(|pair| pair == ["--storage-opt", "size=1073741824"])
        );
        assert!(!create.iter().any(|argument| argument == "--publish"));
        assert!(
            create
                .iter()
                .any(|argument| argument == engine.plan.image.as_str())
        );
    }

    #[test]
    fn private_engine_allow_without_plan_fails_before_any_docker_call() {
        let local_plan: WorkspacePlan = serde_json::from_value(json!({
            "workspaceId": "workspace-1",
            "runtimePath": "/workspace",
            "creation": {"mode": "local-only", "initialBranch": "main"},
            "durability": "durable",
            "pushPolicy": "disabled-until-user-configures"
        }))
        .unwrap();
        let target = target();
        let authority = DockerEngineAuthorityRequest::new(
            DockerHostEngineRequest::deny(),
            DockerPrivateEngineRequest::allow(DockerEngineDurability::Ephemeral).unwrap(),
            &target,
        )
        .unwrap();
        let mut request = ensure_request(PreparedWorkspace::Local(local_plan));
        request.engine_authority = authority;
        let calls = Arc::new(Mutex::new(Vec::new()));
        let mut provider = DockerFoundationProvider::with_runner(
            target,
            Box::new(RecordingRunner(Arc::clone(&calls))),
        );
        let response = provider
            .invoke(ProviderRequest {
                operation_id: Id::new("operation-1").unwrap(),
                idempotency_key: Id::new("idempotency-1").unwrap(),
                intent_digest: Digest::of_text("intent"),
                payload: DockerFoundationRequest::EnsureWorkspace(request),
            })
            .unwrap();
        assert_eq!(response.status, ProviderStatus::Failed);
        assert!(matches!(
            response.payload,
            DockerFoundationResponse::Rejected(value)
                if value.code == FoundationRejectionCode::DkrContractMismatch
        ));
        assert!(calls.lock().unwrap().is_empty());
    }

    #[test]
    fn runtime_storage_discovery_preserves_active_or_explicit_null_snapshotter() {
        let active = vec![vec![
            "driver-type".to_owned(),
            "io.containerd.snapshotter.v1".to_owned(),
        ]];
        assert_eq!(
            parse_snapshotter(&active).unwrap().as_deref(),
            Some("io.containerd.snapshotter.v1")
        );
        assert_eq!(parse_snapshotter(&[]).unwrap(), None);
        let duplicate = vec![
            vec!["driver-type".to_owned(), "first".to_owned()],
            vec!["driver-type".to_owned(), "second".to_owned()],
        ];
        assert!(parse_snapshotter(&duplicate).is_err());
    }

    #[test]
    fn runtime_discovery_accepts_only_equivalent_engine_platform_facts() {
        assert!(same_engine_platform("linux", "amd64", "linux", "x86_64"));
        assert!(same_engine_platform("linux", "arm64", "linux", "aarch64"));
        assert!(!same_engine_platform("linux", "amd64", "windows", "x86_64"));
        assert!(!same_engine_platform("linux", "amd64", "linux", "mips64"));
    }

    #[test]
    // TC-ACC-BACKEND-DOCKER-001: discovery requires evidence for the explicitly
    // selected runtime; a generic community engine alone cannot select OrbStack.
    fn runtime_discovery_requires_selected_product_evidence() {
        for (product, platform, operating_system, expected) in [
            (DockerProduct::OrbStack, "OrbStack", "OrbStack", true),
            (
                DockerProduct::OrbStack,
                "Docker Engine - Community",
                "OrbStack",
                true,
            ),
            (
                DockerProduct::OrbStack,
                "Docker Engine - Community",
                "Ubuntu 24.04",
                false,
            ),
            (DockerProduct::OrbStack, "unknown", "OrbStack", false),
            (
                DockerProduct::OrbStack,
                "Docker Desktop 4.91.0",
                "OrbStack",
                false,
            ),
            (
                DockerProduct::DockerDesktop,
                "Docker Desktop 4.91.0",
                "Docker Desktop",
                true,
            ),
            (
                DockerProduct::DockerDesktop,
                "Docker Engine - Community",
                "OrbStack",
                false,
            ),
        ] {
            assert_eq!(
                target_product_matches(product, platform, operating_system),
                expected,
                "{product:?}: {platform}, {operating_system}",
            );
        }
    }

    #[test]
    // TC-ACC-HOST-CONTROL-001: only an exact, closed comparison result may
    // suppress activation; credentials and their hashes never enter argv.
    fn authentication_comparison_is_read_only_and_accepts_only_closed_results() {
        for (output, fail, expected) in [
            (b"same\n".as_slice(), false, Some(true)),
            (b"different\n".as_slice(), false, Some(false)),
            (b"".as_slice(), false, None),
            (b"same\nextra\n".as_slice(), false, None),
            (b"same\n".as_slice(), true, None),
        ] {
            let (resources, volume, session_volume, container, network) = recorded_resources();
            let calls = Arc::new(Mutex::new(Vec::new()));
            let secret_seen = Arc::new(Mutex::new(false));
            let canary = b"private-comparison-sentinel";
            let mut runner = authentication_runner(
                canary,
                Arc::clone(&calls),
                Arc::clone(&secret_seen),
                volume,
                session_volume,
                container,
                network,
            );
            runner.comparison_stdout = output.to_vec();
            if fail {
                runner.fail_command = Some("spacesuit-authentication-compare");
            }
            let mut provider = DockerFoundationProvider::with_runner(target(), Box::new(runner));
            let result =
                provider.codex_authentication_matches(&resources, &authentication_snapshot(canary));
            match expected {
                Some(expected) => assert_eq!(result.unwrap(), expected),
                None => assert!(!result.unwrap_err().may_have_mutated),
            }
            assert!(*secret_seen.lock().unwrap());
            let calls = calls.lock().unwrap();
            let comparison = calls
                .iter()
                .find(|call| {
                    call.iter()
                        .any(|arg| arg == "spacesuit-authentication-compare")
                })
                .unwrap();
            assert!(
                comparison
                    .windows(2)
                    .any(|pair| pair == ["--user", "developer"])
            );
            assert!(
                comparison
                    .iter()
                    .any(|arg| arg == "/home/developer/.codex/auth.json")
            );
            let digest = Digest::of_bytes(canary);
            for argument in calls.iter().flatten() {
                assert!(!argument.contains(std::str::from_utf8(canary).unwrap()));
                assert!(!argument.contains(&digest.as_str()[7..]));
                assert_ne!(argument, "spacesuit-authentication-publisher");
            }
        }
    }

    #[test]
    // TC-INT-HOST-CONTROL-001 I03: an interrupted copy can settle only from
    // matching bytes; completed seeding never overwrites a later credential.
    fn interrupted_runtime_authentication_inspects_without_republishing() {
        use spacesuit_core::host_control::{HostControlError, Journal, JournalEvent};

        struct Fixture(std::path::PathBuf);
        impl Drop for Fixture {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
        let root = std::env::temp_dir().join(format!(
            "spacesuit-auth-recovery-{}",
            super::random_suffix().unwrap()
        ));
        std::fs::create_dir(&root).unwrap();
        let fixture = Fixture(root);
        for (name, output, failed, matches) in [
            ("same", b"same\n".as_slice(), false, true),
            ("changed", b"different\n".as_slice(), false, false),
            ("unavailable", b"".as_slice(), true, false),
        ] {
            let (resources, volume, session, container, network) = recorded_resources();
            let calls = Arc::new(Mutex::new(Vec::new()));
            let canary = b"synthetic-auth-recovery";
            let mut runner = authentication_runner(
                canary,
                Arc::clone(&calls),
                Arc::new(Mutex::new(false)),
                volume,
                session,
                container,
                network,
            );
            runner.comparison_stdout = output.to_vec();
            if failed {
                runner.fail_command = Some("spacesuit-authentication-compare");
            }
            let mut provider = DockerFoundationProvider::with_runner(target(), Box::new(runner));
            let request = || ProviderRequest {
                operation_id: Id::new("runtime-1-seed-authentication").unwrap(),
                idempotency_key: Id::new("runtime-1-seed-authentication-key").unwrap(),
                intent_digest: Digest::of_text("retained-auth-and-resources"),
                payload: (),
            };
            let mut clock = || "2026-09-27T00:00:00Z".to_owned();
            let path = fixture.0.join(format!("{name}.jsonl"));
            let mut journal = Journal::open(&path).unwrap();
            journal
                .append(
                    clock(),
                    JournalEvent::Intent {
                        operation_id: request().operation_id,
                        idempotency_key: request().idempotency_key,
                        intent_digest: request().intent_digest,
                    },
                )
                .unwrap();
            drop(journal);
            let mut journal = Journal::open(&path).unwrap();
            let before = std::fs::read(&path).unwrap();
            let result = provider.materialize_runtime_authentication(
                &mut journal,
                &resources,
                authentication_snapshot(canary),
                None,
                request(),
                &mut clock,
            );
            assert!(calls.lock().unwrap().iter().any(|call| {
                call.iter()
                    .any(|arg| arg == "spacesuit-authentication-compare")
            }));
            assert!(!calls.lock().unwrap().iter().any(|call| {
                call.iter()
                    .any(|arg| arg == "spacesuit-authentication-publisher")
            }));
            if matches {
                result.unwrap();
                drop(journal);
                let mut reopened = Journal::open(&path).unwrap();
                let completed = std::fs::read(&path).unwrap();
                calls.lock().unwrap().clear();
                // Reopening after completion must not inspect even if the
                // active credential has changed since its original seeding.
                provider
                    .materialize_runtime_authentication(
                        &mut reopened,
                        &resources,
                        authentication_snapshot(b"later-auth"),
                        None,
                        request(),
                        &mut clock,
                    )
                    .unwrap();
                assert!(calls.lock().unwrap().is_empty());
                assert_eq!(std::fs::read(&path).unwrap(), completed);
            } else {
                assert_eq!(
                    result.unwrap_err().code,
                    HostControlError::partial_state().code
                );
                assert_eq!(std::fs::read(&path).unwrap(), before);
            }
        }
    }

    #[test]
    // TC-ACC-HOST-CONTROL-001: no credential comparison crosses target or
    // immutable compute ownership even when a file path looks familiar.
    fn authentication_comparison_rejects_crossed_target_and_container_before_secret_delivery() {
        for crossed_container in [false, true] {
            let (mut resources, volume, session_volume, container, network) = recorded_resources();
            let calls = Arc::new(Mutex::new(Vec::new()));
            let secret_seen = Arc::new(Mutex::new(false));
            let canary = b"private-comparison-sentinel";
            let runner = authentication_runner(
                canary,
                calls,
                Arc::clone(&secret_seen),
                volume,
                session_volume,
                container,
                network,
            );
            let target_path = if crossed_container {
                resources.container_ownership.resource_id = Id::new("another-container").unwrap();
                "/home/developer/.codex/auth.json"
            } else {
                "/home/another/.codex/auth.json"
            };
            let snapshot = AuthenticationSnapshot::new(
                "codex-owner",
                Digest::of_text("accepted-plan"),
                Digest::of_text("authentication-target-claim"),
                target_path,
                None,
                SecretBytes::new(canary.to_vec()).unwrap(),
            )
            .unwrap();
            let mut provider = DockerFoundationProvider::with_runner(target(), Box::new(runner));
            assert!(
                !provider
                    .codex_authentication_matches(&resources, &snapshot)
                    .unwrap_err()
                    .may_have_mutated
            );
            assert!(!*secret_seen.lock().unwrap());
        }
    }

    #[test]
    fn authentication_launch_preserves_refresh_but_seeds_changed_or_missing_sources() {
        for (same_source, present, publish) in [
            (Some(true), true, false),
            (Some(false), true, true),
            (None, true, true),
            (Some(true), false, true),
        ] {
            let (resources, volume, session_volume, container, network) = recorded_resources();
            let calls = Arc::new(Mutex::new(Vec::new()));
            let secret_seen = Arc::new(Mutex::new(false));
            let canary = b"private-authentication-sentinel";
            let mut runner = authentication_runner(
                canary,
                Arc::clone(&calls),
                Arc::clone(&secret_seen),
                volume,
                session_volume,
                container,
                network,
            );
            if !present {
                runner.fail_command = Some("spacesuit-authentication-present");
            }
            let snapshot = authentication_snapshot(canary);
            let previous = same_source.map(|same| {
                if same {
                    snapshot.source_version().clone()
                } else {
                    super::SourceVersion::parse(format!("auth-source-{}", "0".repeat(32))).unwrap()
                }
            });
            let mut provider = DockerFoundationProvider::with_runner(target(), Box::new(runner));
            assert_eq!(
                provider
                    .seed_codex_authentication(&resources, snapshot, previous.as_ref())
                    .unwrap(),
                publish
            );
            assert_eq!(*secret_seen.lock().unwrap(), publish);
        }
    }

    #[test]
    fn authentication_presence_reads_only_metadata_and_missing_target_requires_seed() {
        for present in [true, false] {
            let (resources, volume, session_volume, container, network) = recorded_resources();
            let calls = Arc::new(Mutex::new(Vec::new()));
            let secret_seen = Arc::new(Mutex::new(false));
            let mut runner = authentication_runner(
                b"private-authentication-sentinel",
                Arc::clone(&calls),
                Arc::clone(&secret_seen),
                volume,
                session_volume,
                container,
                network,
            );
            if !present {
                runner.fail_command = Some("spacesuit-authentication-present");
            }
            let mut provider = DockerFoundationProvider::with_runner(target(), Box::new(runner));
            assert_eq!(
                provider.has_codex_authentication(&resources).unwrap(),
                present
            );
            assert!(!*secret_seen.lock().unwrap());
            assert!(calls.lock().unwrap().iter().any(|call| {
                call.iter()
                    .any(|argument| argument == "spacesuit-authentication-present")
            }));
        }
    }

    #[test]
    fn authentication_uses_only_stdin_and_atomic_target_metadata() {
        let canary = b"private-authentication-sentinel";
        let (
            resources,
            volume_output,
            codex_session_volume_output,
            container_output,
            network_output,
        ) = recorded_resources();
        let calls = Arc::new(Mutex::new(Vec::new()));
        let secret_seen = Arc::new(Mutex::new(false));
        let runner = authentication_runner(
            canary,
            Arc::clone(&calls),
            Arc::clone(&secret_seen),
            volume_output,
            codex_session_volume_output,
            container_output,
            network_output,
        );
        let mut provider = DockerFoundationProvider::with_runner(target(), Box::new(runner));
        let materialization = provider
            .publish_codex_authentication(&resources, authentication_snapshot(canary))
            .unwrap_or_else(|failure| {
                panic!(
                    "authentication publication failed: {failure:?}; calls: {:?}",
                    calls.lock().unwrap()
                )
            });
        assert!(*secret_seen.lock().unwrap());
        let calls = calls.lock().unwrap();
        assert!(calls.iter().flatten().all(|argument| {
            !argument
                .as_bytes()
                .windows(canary.len())
                .any(|window| window == canary)
        }));
        let publication_calls = calls
            .iter()
            .filter(|call| call.iter().any(|argument| argument == "--interactive"))
            .collect::<Vec<_>>();
        assert_eq!(publication_calls.len(), 1);
        assert!(publication_calls.iter().any(|call| {
            call.iter().any(|argument| argument == "--interactive")
                && call.iter().all(|argument| argument != "--tty")
                && call.iter().any(|argument| {
                    argument.contains("dd \"of=$staging\"")
                        && argument.contains("conv=fsync,excl")
                        && argument.contains("oflag=nofollow")
                        && argument.contains("chmod 0600")
                        && argument.contains("sha256sum")
                        && argument.contains("mv --force --no-target-directory")
                        && argument.contains("trap cleanup")
                })
                && call
                    .iter()
                    .any(|argument| argument == "/home/developer/.codex/auth.json")
        }));
        let rendered = serde_json::to_string(&materialization).unwrap();
        assert!(!rendered.contains("private-authentication-sentinel"));
        assert!(!rendered.contains(Digest::of_bytes(canary).as_str()));
        assert!(rendered.contains("\"secretFree\":true"));
        let value = serde_json::to_value(&materialization).unwrap();
        assert_eq!(
            value.pointer("/decision/outcome"),
            Some(&json!("synchronized"))
        );
        assert_eq!(
            value.pointer("/decision/sourceState"),
            Some(&json!("available"))
        );
        assert_eq!(
            value.pointer("/decision/action"),
            Some(&json!("replace-atomically"))
        );
        let receipt = value["receipt"].as_object().unwrap();
        assert_eq!(receipt.len(), 7);
        for field in [
            "receiptId",
            "projectionId",
            "targetId",
            "resultRef",
            "materializedAt",
            "ownershipId",
            "secretFree",
        ] {
            assert!(receipt.contains_key(field));
        }
    }

    #[test]
    fn ownership_mismatch_fails_before_secret_stdin_is_released() {
        let canary = b"must-not-cross-stdin";
        let (
            mut resources,
            volume_output,
            codex_session_volume_output,
            container_output,
            network_output,
        ) = recorded_resources();
        resources.container_ownership.creation_nonce = Id::new("forged-nonce").unwrap();
        let calls = Arc::new(Mutex::new(Vec::new()));
        let secret_seen = Arc::new(Mutex::new(false));
        let runner = authentication_runner(
            canary,
            calls,
            Arc::clone(&secret_seen),
            volume_output,
            codex_session_volume_output,
            container_output,
            network_output,
        );
        let mut provider = DockerFoundationProvider::with_runner(target(), Box::new(runner));
        assert!(
            provider
                .publish_codex_authentication(&resources, authentication_snapshot(canary))
                .is_err()
        );
        assert!(!*secret_seen.lock().unwrap());
    }

    #[test]
    fn authentication_failure_removes_only_staging_and_never_replaces_target() {
        let canary = b"failed-authentication-publication";
        let (
            resources,
            volume_output,
            codex_session_volume_output,
            container_output,
            network_output,
        ) = recorded_resources();
        let calls = Arc::new(Mutex::new(Vec::new()));
        let secret_seen = Arc::new(Mutex::new(false));
        let mut runner = authentication_runner(
            canary,
            Arc::clone(&calls),
            Arc::clone(&secret_seen),
            volume_output,
            codex_session_volume_output,
            container_output,
            network_output,
        );
        runner.fail_command = Some("sha256sum");
        let mut provider = DockerFoundationProvider::with_runner(target(), Box::new(runner));
        let failure = provider
            .publish_codex_authentication(&resources, authentication_snapshot(canary))
            .unwrap_err();
        assert!(!failure.retryable);
        assert!(failure.may_have_mutated);
        assert!(*secret_seen.lock().unwrap());
        let calls = calls.lock().unwrap();
        let publication_calls = calls
            .iter()
            .filter(|call| call.iter().any(|argument| argument == "--interactive"))
            .collect::<Vec<_>>();
        assert_eq!(publication_calls.len(), 1);
        assert!(publication_calls[0].iter().any(|argument| {
            argument.contains("cleanup() { rm -f -- \"$staging\"; }")
                && argument.contains("trap cleanup EXIT HUP INT TERM")
        }));
    }

    #[test]
    fn durable_volume_survives_a_replaceable_container_recovery() {
        let local_plan: WorkspacePlan = serde_json::from_value(json!({
            "workspaceId": "workspace-1",
            "runtimePath": "/workspace",
            "creation": {"mode": "local-only", "initialBranch": "main"},
            "durability": "durable",
            "pushPolicy": "disabled-until-user-configures"
        }))
        .unwrap();
        let request = ensure_request(PreparedWorkspace::Local(local_plan.clone()));
        let original = ExpectedWorkspace::new(
            &target(),
            &metadata(),
            &request,
            Id::new(local_plan.workspace_id()).unwrap(),
            super::digest_json(&local_plan).unwrap(),
        )
        .unwrap();
        let observed = VolumeObservation {
            name: original.volume_name.clone(),
            driver: "local".to_owned(),
            labels: original.volume_labels,
        };
        let observed_codex_session = VolumeObservation {
            name: original.codex_session_volume_name.clone(),
            driver: "local".to_owned(),
            labels: original.codex_session_volume_labels,
        };
        let retry = RequestMetadata {
            operation_id: Id::new("operation-2").unwrap(),
            idempotency_key: Id::new("idempotency-2").unwrap(),
            ..metadata()
        };
        let recovered = ExpectedWorkspace::new(
            &target(),
            &retry,
            &request,
            Id::new(local_plan.workspace_id()).unwrap(),
            super::digest_json(&local_plan).unwrap(),
        )
        .unwrap();

        assert!(!recovered.volume_matches(&observed, true));
        assert!(recovered.volume_matches(&observed, false));
        assert!(!recovered.codex_session_volume_matches(&observed_codex_session, true));
        assert!(recovered.codex_session_volume_matches(&observed_codex_session, false));

        let mut replacement_image_request = request;
        replacement_image_request.image =
            ContainerImage::new(format!("sha256:{}", "d".repeat(64))).unwrap();
        let replacement_image = ExpectedWorkspace::new(
            &target(),
            &retry,
            &replacement_image_request,
            Id::new(local_plan.workspace_id()).unwrap(),
            super::digest_json(&local_plan).unwrap(),
        )
        .unwrap();
        assert!(replacement_image.volume_matches(&observed, false));
        assert!(replacement_image.codex_session_volume_matches(&observed_codex_session, false));

        let changed_intent = RequestMetadata {
            intent_digest: Digest::of_text("changed-intent"),
            ..retry
        };
        let replacement_intent = ExpectedWorkspace::new(
            &target(),
            &changed_intent,
            &replacement_image_request,
            Id::new(local_plan.workspace_id()).unwrap(),
            super::digest_json(&local_plan).unwrap(),
        )
        .unwrap();
        assert!(replacement_intent.volume_matches(&observed, false));
        assert!(replacement_intent.codex_session_volume_matches(&observed_codex_session, false));
    }

    #[test]
    fn exact_recorded_compute_ownership_permits_only_container_replacement() {
        let (
            resources,
            volume_output,
            codex_session_volume_output,
            container_output,
            network_output,
        ) = recorded_resources();
        let local_plan: WorkspacePlan = serde_json::from_value(json!({
            "workspaceId": "workspace-1",
            "runtimePath": "/workspace",
            "creation": {"mode": "local-only", "initialBranch": "main"},
            "durability": "durable",
            "pushPolicy": "disabled-until-user-configures"
        }))
        .unwrap();
        let mut replacement = ensure_request(PreparedWorkspace::Local(local_plan.clone()));
        replacement.image = ContainerImage::new(format!("sha256:{}", "d".repeat(64))).unwrap();
        let expected = ExpectedWorkspace::new(
            &target(),
            &metadata(),
            &replacement,
            Id::new(local_plan.workspace_id()).unwrap(),
            super::digest_json(&local_plan).unwrap(),
        )
        .unwrap();
        let calls = Arc::new(Mutex::new(Vec::new()));
        let mut provider = DockerFoundationProvider::with_runner(
            target(),
            Box::new(CleanupRunner {
                calls: Arc::clone(&calls),
                volume_output,
                codex_session_volume_output,
                container_output,
                network_output,
                volume_present: true,
                container_present: true,
                network_present: true,
            }),
        );

        assert!(
            provider
                .replace_recorded_primary_container(
                    &expected,
                    Some(&resources.container_ownership),
                )
                .unwrap()
        );
        let calls = calls.lock().unwrap();
        assert!(
            calls
                .iter()
                .any(|call| call.windows(2).any(|pair| pair == ["container", "stop"]))
        );
        assert!(
            calls
                .iter()
                .any(|call| call.windows(2).any(|pair| pair == ["container", "rm"]))
        );
        assert!(
            calls
                .iter()
                .all(|call| !call.windows(2).any(|pair| pair == ["volume", "rm"]))
        );
    }

    #[test]
    fn explicit_restart_replaces_even_a_healthy_owned_primary_compute() {
        let (
            resources,
            volume_output,
            codex_session_volume_output,
            container_output,
            network_output,
        ) = recorded_resources();
        let local_plan: WorkspacePlan = serde_json::from_value(json!({
            "workspaceId": "workspace-1",
            "runtimePath": "/workspace",
            "creation": {"mode": "local-only", "initialBranch": "main"},
            "durability": "durable",
            "pushPolicy": "disabled-until-user-configures"
        }))
        .unwrap();
        let request = ensure_request(PreparedWorkspace::Local(local_plan))
            .with_prior_replaceable_compute_ownership(resources.container_ownership.clone());
        let calls = Arc::new(Mutex::new(Vec::new()));
        let mut provider = DockerFoundationProvider::with_runner(
            target(),
            Box::new(CleanupRunner {
                calls: Arc::clone(&calls),
                volume_output,
                codex_session_volume_output,
                container_output,
                network_output,
                volume_present: true,
                container_present: true,
                network_present: true,
            }),
        );

        // The runner deliberately refuses successor setup after removal. The
        // resulting uncertain failure proves the old healthy compute was
        // stopped and removed only after its ownership and durable volumes
        // matched, and that the retained network allowed recreation to begin.
        let failure = provider
            .invoke(ProviderRequest {
                operation_id: Id::new("operation-restart-2").unwrap(),
                idempotency_key: Id::new("idempotency-restart-2").unwrap(),
                intent_digest: Digest::of_text("restart-2"),
                payload: DockerFoundationRequest::EnsureWorkspace(request),
            })
            .err()
            .expect("the test runner refuses successor setup");
        assert!(failure.may_have_mutated);
        let calls = calls.lock().unwrap();
        assert!(
            calls
                .iter()
                .any(|call| call.windows(2).any(|pair| pair == ["container", "stop"]))
        );
        assert!(
            calls
                .iter()
                .any(|call| call.windows(2).any(|pair| pair == ["container", "rm"]))
        );
        assert!(calls.iter().all(|call| {
            !call
                .windows(2)
                .any(|pair| pair == ["volume", "rm"] || pair == ["network", "rm"])
        }));
    }

    #[test]
    fn mismatched_recorded_compute_ownership_blocks_mutation() {
        let (
            resources,
            volume_output,
            codex_session_volume_output,
            container_output,
            network_output,
        ) = recorded_resources();
        let local_plan: WorkspacePlan = serde_json::from_value(json!({
            "workspaceId": "workspace-1",
            "runtimePath": "/workspace",
            "creation": {"mode": "local-only", "initialBranch": "main"},
            "durability": "durable",
            "pushPolicy": "disabled-until-user-configures"
        }))
        .unwrap();
        let mut replacement = ensure_request(PreparedWorkspace::Local(local_plan.clone()));
        replacement.image = ContainerImage::new(format!("sha256:{}", "d".repeat(64))).unwrap();
        let expected = ExpectedWorkspace::new(
            &target(),
            &metadata(),
            &replacement,
            Id::new(local_plan.workspace_id()).unwrap(),
            super::digest_json(&local_plan).unwrap(),
        )
        .unwrap();
        let mut forged = resources.container_ownership;
        forged.creation_nonce = Id::new("different-nonce").unwrap();
        let calls = Arc::new(Mutex::new(Vec::new()));
        let mut provider = DockerFoundationProvider::with_runner(
            target(),
            Box::new(CleanupRunner {
                calls: Arc::clone(&calls),
                volume_output,
                codex_session_volume_output,
                container_output,
                network_output,
                volume_present: true,
                container_present: true,
                network_present: true,
            }),
        );

        assert!(
            !provider
                .replace_recorded_primary_container(&expected, Some(&forged))
                .unwrap()
        );
        assert!(calls.lock().unwrap().iter().all(|call| {
            !call.windows(2).any(|pair| {
                pair == ["container", "stop"]
                    || pair == ["container", "rm"]
                    || pair == ["volume", "rm"]
            })
        }));
    }

    #[test]
    fn an_ownership_label_mismatch_is_never_accepted_by_name() {
        let local_plan: WorkspacePlan = serde_json::from_value(json!({
            "workspaceId": "workspace-1",
            "runtimePath": "/workspace",
            "creation": {"mode": "local-only", "initialBranch": "main"},
            "durability": "durable",
            "pushPolicy": "disabled-until-user-configures"
        }))
        .unwrap();
        let request = ensure_request(PreparedWorkspace::Local(local_plan.clone()));
        let expected = ExpectedWorkspace::new(
            &target(),
            &metadata(),
            &request,
            Id::new(local_plan.workspace_id()).unwrap(),
            super::digest_json(&local_plan).unwrap(),
        )
        .unwrap();
        let mut labels = expected.volume_labels.clone();
        labels.insert(super::LABEL_OWNER.to_owned(), "different-owner".to_owned());
        let observed = VolumeObservation {
            name: expected.volume_name.clone(),
            driver: "local".to_owned(),
            labels,
        };
        assert!(!expected.volume_matches(&observed, true));
        assert!(!expected.volume_matches(&observed, false));

        let unlabeled: VolumeObservation = serde_json::from_value(json!({
            "Name": expected.volume_name,
            "Driver": "local",
            "Labels": null
        }))
        .unwrap();
        assert!(unlabeled.labels.is_empty());
        assert!(!expected.volume_matches(&unlabeled, false));
    }

    #[test]
    fn discovered_socket_generation_rejects_crossed_and_noncanonical_endpoints() {
        let instance = Id::new("app-server-environment-1").unwrap();
        let request = super::AppServerRequest::new(
            recorded_resources().0,
            instance.clone(),
            41,
            Digest::of_text("runtime"),
        )
        .unwrap();
        let socket = super::app_server_socket(&request);
        assert_eq!(
            super::app_server_socket_generation(&instance, &socket),
            Some(41)
        );
        for invalid in [
            socket.replace("-41.sock", "-0.sock"),
            socket.replace("-41.sock", "-041.sock"),
            socket.replace("-41.sock", "-+41.sock"),
            socket.replace("-41.sock", "-18446744073709551616.sock"),
            socket.replace("-41.sock", "-41.sock/extra"),
            socket.replace("/tmp/", "/tmp/other/"),
            super::app_server_socket(
                &super::AppServerRequest::new(
                    recorded_resources().0,
                    Id::new("app-server-other-environment").unwrap(),
                    41,
                    Digest::of_text("runtime"),
                )
                .unwrap(),
            ),
        ] {
            assert_eq!(
                super::app_server_socket_generation(&instance, &invalid),
                None,
                "{invalid}"
            );
        }
    }

    // TC-CON-HOST-CONTROL-002: read-only qualification against an owned running
    // environment, independent of any Controller or Hub process/registration.
    #[test]
    #[ignore = "requires SPACESUIT_RUNTIME_DISCOVERY_FIXTURE and the mounted Docker engine"]
    fn mounted_engine_discovers_the_existing_process_without_runtime_registration() {
        let fixture: serde_json::Value = serde_json::from_slice(
            &std::fs::read(std::env::var("SPACESUIT_RUNTIME_DISCOVERY_FIXTURE").unwrap()).unwrap(),
        )
        .unwrap();
        let target: DockerTarget = serde_json::from_value(fixture["target"].clone()).unwrap();
        let resources: super::DockerResourceSet =
            serde_json::from_value(fixture["resources"].clone()).unwrap();
        let instance: Id = serde_json::from_value(fixture["instanceId"].clone()).unwrap();
        let digest: Digest = serde_json::from_value(fixture["runtimeDigest"].clone()).unwrap();
        let generation = fixture["processGeneration"].as_u64().unwrap();
        let mut original = None;
        for _ in 0..2 {
            let mut provider = DockerFoundationProvider::new_for_mounted_engine(target.clone());
            let process = provider
                .discover_app_server(&resources, &instance, &digest)
                .unwrap()
                .unwrap();
            assert_eq!(process.process_generation, generation);
            assert_eq!(
                process.primary_container_id,
                resources.container_ownership.resource_id
            );
            assert!(process.running && process.pid.is_some());
            let responses = crate::app_server_requests(
                &mut provider,
                &resources,
                &process,
                &[("thread/list", serde_json::json!({"limit": 1}))],
            )
            .unwrap();
            assert!(responses[0]["data"].is_array());
            if let Some(original) = &original {
                assert_eq!(&process, original);
            }
            original = Some(process);
        }
        let mut provider = DockerFoundationProvider::new_for_mounted_engine(target);
        assert!(
            provider
                .discover_app_server(&resources, &Id::new("app-server-crossed").unwrap(), &digest)
                .is_err()
        );
        assert!(
            provider
                .discover_app_server(&resources, &instance, &Digest::of_text("untrusted-runtime"))
                .is_err()
        );
        let mut crossed = resources.clone();
        crossed.container_ownership.resource_id = Id::new("unowned-container").unwrap();
        assert!(
            provider
                .discover_app_server(&crossed, &instance, &digest)
                .is_err()
        );
        assert_eq!(
            provider
                .discover_app_server(&resources, &instance, &digest)
                .unwrap(),
            original
        );
    }

    #[test]
    fn app_server_inspection_accepts_only_exact_owned_socket_processes() {
        let observed = parse_app_servers(
            b"  41 /opt/spacesuit/codex-package/bin/codex app-server --listen unix:///tmp/spacesuit-app-server/abc-1.sock\n  52 sleep infinity\n",
        )
        .unwrap();
        assert_eq!(
            observed.0,
            vec![ObservedAppServer {
                pid: 41,
                socket_path: "/tmp/spacesuit-app-server/abc-1.sock".to_owned(),
            }]
        );
        assert!(
            parse_app_servers(
                b"41 /opt/spacesuit/codex-package/bin/codex app-server --listen ws://0.0.0.0:4500\n"
            )
            .is_err()
        );
        assert!(
            parse_app_servers(b"41 /opt/spacesuit/codex-package/bin/codex app-server\n").is_err()
        );
        assert!(
            parse_app_servers(
                b"41 /opt/spacesuit/codex-package/bin/codex app-server --listen unix:///tmp/foreign/app-server.sock\n"
            )
            .is_err()
        );
    }

    #[test]
    fn app_server_inspection_ignores_exact_proxy_processes() {
        for output in [
            b"  41 /opt/spacesuit/codex-package/bin/codex app-server --listen unix:///tmp/spacesuit-app-server/abc-1.sock\n  52 /opt/spacesuit/codex-package/bin/codex app-server proxy --sock /tmp/spacesuit-app-server/abc-1.sock\n".as_slice(),
            b"  41 /opt/spacesuit/codex-package/bin/codex app-server --listen unix:///tmp/spacesuit-app-server/abc-1.sock\n  52 /opt/spacesuit/codex-package/bin/codex app-server proxy --sock /tmp/spacesuit-app-server/abc-1.sock\n  53 /opt/spacesuit/codex-package/bin/codex app-server proxy --sock /tmp/spacesuit-app-server/abc-1.sock\n".as_slice(),
        ] {
            assert_eq!(
                parse_app_servers(output).unwrap().0,
                vec![ObservedAppServer {
                    pid: 41,
                    socket_path: "/tmp/spacesuit-app-server/abc-1.sock".to_owned(),
                }]
            );
        }
        for output in [
            b"41 /opt/spacesuit/codex-package/bin/codex app-server proxy --sock /tmp/foreign/app-server.sock\n".as_slice(),
            b"41 /opt/spacesuit/codex-package/bin/codex app-server proxy --sock /tmp/spacesuit-app-server2/abc-1.sock\n".as_slice(),
            b"41 /tmp/fake/codex app-server proxy --sock /tmp/spacesuit-app-server/abc-1.sock\n".as_slice(),
            b"41 /bin/sh -c /opt/spacesuit/codex-package/bin/codex app-server proxy --sock /tmp/spacesuit-app-server/abc-1.sock\n".as_slice(),
        ] {
            assert!(parse_app_servers(output).is_err());
        }
    }

    #[test]
    fn app_server_inspection_preserves_additional_listener_conflicts() {
        assert_eq!(
            parse_app_servers(
                b"41 /opt/spacesuit/codex-package/bin/codex app-server --listen unix:///tmp/spacesuit-app-server/abc-1.sock\n42 /opt/spacesuit/codex-package/bin/codex app-server --listen unix:///tmp/spacesuit-app-server/other-1.sock\n"
            )
            .unwrap().0,
            vec![
                ObservedAppServer {
                    pid: 41,
                    socket_path: "/tmp/spacesuit-app-server/abc-1.sock".to_owned(),
                },
                ObservedAppServer {
                    pid: 42,
                    socket_path: "/tmp/spacesuit-app-server/other-1.sock".to_owned(),
                },
            ]
        );
    }

    // TC-CON-HOST-CONTROL-001 / TC-ACC-RADIO-003: an official client proxy
    // may coexist with the owned listener without supplying lifecycle authority.
    #[test]
    fn short_app_server_proxy_requires_kernel_executable_and_exact_peer_proof() {
        struct ProxyRunner {
            processes: Vec<u8>,
            metadata: Option<Vec<u8>>,
            calls: Arc<Mutex<Vec<Vec<String>>>>,
        }
        impl CommandRunner for ProxyRunner {
            fn run(&mut self, arguments: &[String]) -> Result<CommandOutput, ()> {
                self.calls.lock().unwrap().push(arguments.to_vec());
                let stdout = if arguments.iter().any(|argument| argument == "pid,args") {
                    self.processes.clone()
                } else {
                    assert!(arguments.iter().any(|argument| {
                        argument == super::APP_SERVER_PROXY_OBSERVATION_SCRIPT
                    }));
                    self.metadata.take().ok_or(())?
                };
                Ok(CommandOutput {
                    exit_code: Some(0),
                    stdout,
                    stderr: Vec::new(),
                })
            }
        }

        let listener = "41 /opt/spacesuit/codex-package/bin/codex app-server --listen unix:///tmp/spacesuit-app-server/abc-1.sock\n";
        let peers = "/tmp/spacesuit-app-server/abc-1.sock\nu_str ESTAB 0 0 * 200 * 300 users:((\"codex\",pid=52,fd=10))\nu_str ESTAB 0 0 /tmp/spacesuit-app-server/abc-1.sock 300 * 200 users:((\"codex\",pid=41,fd=22))\n";
        for (metadata, valid) in [
            (Some(peers.as_bytes().to_vec()), true),
            (
                Some(
                    peers
                        .replace(
                            "/tmp/spacesuit-app-server/abc-1.sock",
                            "/tmp/codex-daemon-1000/owned-socket",
                        )
                        .into_bytes(),
                ),
                true,
            ),
            (None, false), // Missing /proc, wrong executable/UID, or PID churn.
            (Some(Vec::new()), false), // Proxy has not connected or has exited.
            (
                Some(peers.replace("300 * 200", "300 * 201").into_bytes()),
                false,
            ),
            (Some(peers.replace("pid=41", "pid=42").into_bytes()), false),
            (
                Some(peers.replacen("abc-1.sock", "other-1.sock", 1).into_bytes()),
                false,
            ),
            (Some(peers.replace("ESTAB", "LISTEN").into_bytes()), false),
            (
                Some(peers.replace("pid=52", "pid=0520").into_bytes()),
                false,
            ),
            (Some(peers.replace("fd=10", "fd=-1").into_bytes()), false),
        ] {
            let calls = Arc::new(Mutex::new(Vec::new()));
            let runner = ProxyRunner {
                processes: format!("{listener}52 codex app-server proxy\n").into_bytes(),
                metadata,
                calls: calls.clone(),
            };
            let (resources, ..) = recorded_resources();
            let mut provider = DockerFoundationProvider::with_runner(target(), Box::new(runner));
            let result = provider.observe_codex_processes(&resources);
            if valid {
                assert_eq!(
                    result.unwrap(),
                    vec![ObservedAppServer {
                        pid: 41,
                        socket_path: "/tmp/spacesuit-app-server/abc-1.sock".to_owned(),
                    }]
                );
            } else {
                assert!(!result.unwrap_err().may_have_mutated);
            }
            let calls = calls.lock().unwrap();
            assert_eq!(calls.len(), 2);
            assert!(calls[1].ends_with(&[
                super::CODEX_INSTALL_PATH.to_owned(),
                "52".to_owned(),
                "41".to_owned(),
                "/tmp/spacesuit-app-server/abc-1.sock".to_owned(),
            ]));
        }

        for processes in [
            "52 codex app-server proxy\n".to_owned(),
            format!("{listener}52 /tmp/codex app-server proxy\n"),
            format!("{listener}52 /bin/sh -c codex app-server proxy\n"),
            format!(
                "{listener}52 codex app-server proxy\n53 /opt/spacesuit/codex-package/bin/codex app-server --listen unix:///tmp/spacesuit-app-server/other-1.sock\n"
            ),
        ] {
            let calls = Arc::new(Mutex::new(Vec::new()));
            let runner = ProxyRunner {
                processes: processes.into_bytes(),
                metadata: None,
                calls: calls.clone(),
            };
            let (resources, ..) = recorded_resources();
            let mut provider = DockerFoundationProvider::with_runner(target(), Box::new(runner));
            assert!(provider.observe_codex_processes(&resources).is_err());
            assert_eq!(calls.lock().unwrap().len(), 1);
        }
    }

    // TC-CON-HOST-CONTROL-001: a lost readiness observation after detached
    // dispatch must retain the attempted generation for recovery inspection.
    #[test]
    fn app_server_readiness_probe_failures_after_start_are_uncertain() {
        struct ReadinessFailureRunner(Option<Vec<u8>>);

        impl CommandRunner for ReadinessFailureRunner {
            fn run(&mut self, arguments: &[String]) -> Result<CommandOutput, ()> {
                if arguments.iter().any(|argument| argument == "pid,args") {
                    return self.0.take().map_or(Err(()), |stdout| {
                        Ok(CommandOutput {
                            exit_code: Some(0),
                            stdout,
                            stderr: Vec::new(),
                        })
                    });
                }
                assert!(arguments.windows(2).any(|pair| pair == ["test", "-S"]));
                Err(())
            }
        }

        let (resources, ..) = recorded_resources();
        let request = super::AppServerRequest::new(
            resources.clone(),
            Id::new(format!("app-server-{}", resources.environment_id)).unwrap(),
            2,
            Digest::of_text("runtime"),
        )
        .unwrap();
        let socket = super::app_server_socket(&request);
        let process = format!(
            "41 /opt/spacesuit/codex-package/bin/codex app-server --listen unix://{socket}\n"
        );
        for process_output in [None, Some(process.into_bytes())] {
            let mut provider = DockerFoundationProvider::with_runner(
                target(),
                Box::new(ReadinessFailureRunner(process_output)),
            );
            let failure = provider
                .wait_for_started_app_server(&resources, &request, &socket)
                .err()
                .expect("the failed process or socket probe must fail readiness");
            assert!(failure.may_have_mutated);
            assert!(!failure.retryable);
        }

        let mut provider =
            DockerFoundationProvider::with_runner(target(), Box::new(ReadinessFailureRunner(None)));
        let failure = provider.observe_codex_processes(&resources).unwrap_err();
        assert!(!failure.may_have_mutated);
    }

    // TC-ACC-HOST-CONTROL-001: stop may outlive its listener while attached
    // official proxies disconnect; only a verified inventory allows refresh.
    #[test]
    fn app_server_shutdown_waits_for_verified_proxy_disconnection() {
        struct ShutdownRunner(std::collections::VecDeque<Option<Vec<u8>>>);

        impl CommandRunner for ShutdownRunner {
            fn run(&mut self, arguments: &[String]) -> Result<CommandOutput, ()> {
                assert!(arguments.iter().any(|argument| argument == "pid,args"));
                self.0.pop_front().flatten().map_or(Err(()), |stdout| {
                    Ok(CommandOutput {
                        exit_code: Some(0),
                        stdout,
                        stderr: Vec::new(),
                    })
                })
            }
        }

        let (resources, ..) = recorded_resources();
        let expected = ObservedAppServer {
            pid: 41,
            socket_path: "/tmp/spacesuit-app-server/current-1.sock".to_owned(),
        };
        let crossed = ObservedAppServer {
            pid: 61,
            socket_path: "/tmp/spacesuit-app-server/other-2.sock".to_owned(),
        };
        for (last_observation, expected_result) in [
            (Vec::new(), Vec::new()),
            (
                format!(
                    "{} {} app-server --listen unix://{}\n",
                    crossed.pid,
                    super::CODEX_INSTALL_PATH,
                    crossed.socket_path
                )
                .into_bytes(),
                vec![crossed],
            ),
        ] {
            let runner = ShutdownRunner(
                [
                    Some(b"52 codex app-server proxy\n".to_vec()),
                    None,
                    Some(last_observation),
                ]
                .into(),
            );
            let mut provider = DockerFoundationProvider::with_runner(target(), Box::new(runner));
            assert_eq!(
                provider
                    .wait_for_app_server_exit(&resources, &expected)
                    .unwrap(),
                expected_result
            );
        }

        let mut provider = DockerFoundationProvider::with_runner(
            target(),
            Box::new(ShutdownRunner(Default::default())),
        );
        let failure = provider
            .wait_for_app_server_exit(&resources, &expected)
            .unwrap_err();
        assert!(failure.may_have_mutated);
        assert!(!failure.retryable);
    }

    // TC-ACC-HOST-CONTROL-001: a proxy may be signaled only after current
    // executable/lifetime checks and exact listener-peer proof succeed.
    #[test]
    fn app_server_proxy_stop_requires_current_exact_peer_proof() {
        struct ProxyStopRunner {
            metadata: Option<Vec<u8>>,
            signal_succeeds: bool,
            signals: Arc<Mutex<Vec<Vec<String>>>>,
        }
        impl CommandRunner for ProxyStopRunner {
            fn run(&mut self, arguments: &[String]) -> Result<CommandOutput, ()> {
                let stdout = if arguments
                    .iter()
                    .any(|argument| argument == super::APP_SERVER_PROXY_OBSERVATION_SCRIPT)
                {
                    self.metadata.take().ok_or(())?
                } else {
                    assert!(arguments.ends_with(&[
                        "kill".to_owned(),
                        "-TERM".to_owned(),
                        "52".to_owned()
                    ]));
                    self.signals.lock().unwrap().push(arguments.to_vec());
                    if !self.signal_succeeds {
                        return Err(());
                    }
                    Vec::new()
                };
                Ok(CommandOutput {
                    exit_code: Some(0),
                    stdout,
                    stderr: Vec::new(),
                })
            }
        }

        let (resources, ..) = recorded_resources();
        let listener = ObservedAppServer {
            pid: 41,
            socket_path: "/tmp/spacesuit-app-server/abc-1.sock".to_owned(),
        };
        let peers = concat!(
            "/tmp/spacesuit-app-server/abc-1.sock\n",
            "u_str ESTAB 0 0 * 200 * 300 users:((\"codex\",pid=52,fd=10))\n",
            "u_str ESTAB 0 0 /tmp/spacesuit-app-server/abc-1.sock 300 * 200 users:((\"codex\",pid=41,fd=30))\n",
        );
        for (metadata, signal_succeeds, permitted) in [
            (Some(peers.as_bytes().to_vec()), true, true),
            (Some(peers.as_bytes().to_vec()), false, true),
            (None, true, false),
            (Some(Vec::new()), true, false),
            (
                Some(peers.replace("pid=41", "pid=61").into_bytes()),
                true,
                false,
            ),
            (
                Some(peers.replacen("abc-1.sock", "other-2.sock", 1).into_bytes()),
                true,
                false,
            ),
        ] {
            let signals = Arc::new(Mutex::new(Vec::new()));
            let runner = ProxyStopRunner {
                metadata,
                signal_succeeds,
                signals: signals.clone(),
            };
            let mut provider = DockerFoundationProvider::with_runner(target(), Box::new(runner));
            let result = provider.stop_verified_app_server_proxy(&resources, 52, &listener);
            assert_eq!(signals.lock().unwrap().len(), usize::from(permitted));
            assert_eq!(result.is_ok(), permitted && signal_succeeds);
            if let Err(failure) = result {
                assert!(failure.may_have_mutated);
            }
        }
    }

    #[test]
    fn admission_supervisor_allows_image_environment_but_requires_one_runtime_path() {
        let mut config = ContainerConfig {
            user: "0".to_owned(),
            env: vec![
                "DOCKER_HOST=unix:///run/spacesuit/private-engine/docker.sock".to_owned(),
                "PATH=/usr/local/bin:/usr/bin:/bin".to_owned(),
            ],
            entrypoint: vec!["/usr/bin/tini".to_owned(), "--".to_owned()],
            cmd: vec![super::ADMISSION_SUPERVISOR_PATH.to_owned()],
            open_stdin: true,
            stdin_once: true,
            ..ContainerConfig::default()
        };
        assert!(config.is_bound_admission_supervisor());

        config.env.push("UNEXPECTED=value".to_owned());
        assert!(config.is_bound_admission_supervisor());
        config.env.push("PATH=/duplicate".to_owned());
        assert!(!config.is_bound_admission_supervisor());

        config.env.pop();
        config.stdin_once = false;
        assert!(!config.is_bound_admission_supervisor());
    }

    #[test]
    fn restrictive_baseline_leaves_mount_authorization_to_exact_mount_validation() {
        let observed = ContainerHostConfig {
            cap_drop: vec!["ALL".to_owned()],
            binds: vec![
                "workspace-volume:/workspace:rw".to_owned(),
                "codex-volume:/home/developer/.codex:rw".to_owned(),
            ],
            security_opt: vec!["no-new-privileges".to_owned()],
            ..ContainerHostConfig::default()
        };

        assert!(observed.is_restrictive_baseline(&[], &DockerSeccompIntent::RuntimeDefault));
    }

    // TC-CON-BACKEND-DOCKER-001: inspect the installed policy, not the host filename.
    #[test]
    fn development_policy_inspection_requires_exact_profile_and_outer_controls() {
        let intent = DockerRuntimeSecurityIntent::development();
        let mut observed = ContainerHostConfig {
            network_mode: "owned-network".to_owned(),
            cap_drop: vec!["ALL".to_owned()],
            security_opt: vec![
                "no-new-privileges:true".to_owned(),
                format!("seccomp={}", crate::seccomp::DEVELOPMENT_PROFILE),
            ],
            ..ContainerHostConfig::default()
        };
        assert!(observed.runtime_security_matches(&intent, "owned-network"));
        assert!(observed.is_restrictive_baseline(&[], &intent.seccomp));
        let mut substituted: serde_json::Value =
            serde_json::from_str(crate::seccomp::DEVELOPMENT_PROFILE).unwrap();
        substituted["defaultAction"] = json!("SCMP_ACT_ALLOW");
        observed.security_opt[1] = format!("seccomp={substituted}");
        assert!(!observed.runtime_security_matches(&intent, "owned-network"));
        assert!(!observed.is_restrictive_baseline(&[], &intent.seccomp));
        observed.security_opt[1] = "seccomp=unconfined".to_owned();
        assert!(!observed.runtime_security_matches(&intent, "owned-network"));
        observed.security_opt.pop();
        assert!(!observed.runtime_security_matches(&intent, "owned-network"));
        assert!(observed.runtime_security_matches(
            &DockerRuntimeSecurityIntent::restrictive(),
            "owned-network"
        ));
    }
}
