//! One disposable authenticated Git source outside the protected node subnet.
//! Docker Desktop exposes its temporary loopback port through the host gateway.
use super::{command, command_with_input, fixture_command, setting};
use spacesuit_core::process::{CancellationToken, SupervisionLimits};
use std::{fs, path::PathBuf, time::Duration};
use zeroize::Zeroizing;

pub(super) struct GitRemote {
    pub root: PathBuf,
    pub host: &'static str,
    pub commit: String,
    port: u16,
    container: String,
}

impl GitRemote {
    pub fn start() -> Self {
        let root =
            std::env::temp_dir().join(super::unique_id("spacesuit-git-source").unwrap().as_str());
        fs::create_dir(&root).unwrap();
        let mut remote = Self {
            root,
            host: "host.docker.internal",
            commit: String::new(),
            port: 0,
            container: String::new(),
        };
        let compose = remote.root.join(".devcontainer");
        fs::create_dir(&compose).unwrap();
        crate::project::write(
            &compose.join("spacesuit.compose.yaml"),
            &serde_json::json!({"services":{"spacesuit":{"image":setting("SPACESUIT_K8S_NETWORK_TEST_IMAGE")}}}),
        ).unwrap();
        for name in ["identity", "host"] {
            command(
                "ssh-keygen",
                &[
                    "-q",
                    "-t",
                    "ed25519",
                    "-N",
                    "",
                    "-f",
                    remote.root.join(name).to_str().unwrap(),
                ],
                true,
            );
        }
        let context = setting("SPACESUIT_K8S_DOCKER_CONTEXT");
        let image = setting("SPACESUIT_K8S_GIT_IMAGE");
        remote.container = String::from_utf8(command(
            "docker",
            &[
                "--context",
                &context,
                "run",
                "--detach",
                "--pull",
                "never",
                "--network",
                "bridge",
                "--publish",
                "127.0.0.1::2223",
                "--read-only",
                "--cap-drop",
                "ALL",
                "--user",
                "1000:1000",
                "--tmpfs",
                "/tmp:size=32m",
                "--entrypoint",
                "/bin/sleep",
                &image,
                "3600",
            ],
            true,
        ))
        .unwrap()
        .trim()
        .to_owned();
        let output = command(
            "docker",
            &["--context", &context, "inspect", &remote.container],
            true,
        );
        let inspected: serde_json::Value = serde_json::from_slice(&output).unwrap();
        let ports = inspected[0]["NetworkSettings"]["Ports"]["2223/tcp"]
            .as_array()
            .unwrap();
        assert_eq!(ports.len(), 1);
        assert_eq!(ports[0]["HostIp"], "127.0.0.1");
        remote.port = ports[0]["HostPort"].as_str().unwrap().parse().unwrap();
        assert_ne!(remote.port, 0);
        fs::write(
            remote.root.join("known_hosts"),
            format!(
                "[{}]:{} {}",
                remote.host,
                remote.port,
                fs::read_to_string(remote.root.join("host.pub")).unwrap(),
            ),
        )
        .unwrap();
        let input = Zeroizing::new(
            serde_json::to_vec(&serde_json::json!({
                "key": fs::read_to_string(remote.root.join("host")).unwrap(),
                "authorized": fs::read_to_string(remote.root.join("identity.pub")).unwrap(),
            }))
            .unwrap(),
        );
        remote.commit = String::from_utf8(command_with_input(
            "docker",
            &[
                "--context",
                &context,
                "exec",
                "--interactive",
                &remote.container,
                "/bin/bash",
                "--noprofile",
                "--norc",
                "-c",
                SETUP,
            ],
            true,
            input,
        ))
        .unwrap()
        .trim()
        .to_owned();
        assert_eq!(remote.commit.len(), 40);
        assert!(remote.commit.bytes().all(|byte| byte.is_ascii_hexdigit()));
        remote
    }

    pub fn url(&self) -> String {
        format!(
            "ssh://developer@{}:{}/tmp/spacesuit-git-fixture/repository.git",
            self.host, self.port
        )
    }

    pub fn allow_authentication(&self, allowed: bool) {
        // The immutable fixture container owns both names; rename keeps the
        // original synthetic authorization bytes for exact restoration.
        command(
            "docker",
            &[
                "--context",
                &setting("SPACESUIT_K8S_DOCKER_CONTEXT"),
                "exec",
                &self.container,
                "/bin/sh",
                "-ec",
                if allowed {
                    "test ! -e /tmp/spacesuit-git-fixture/authorized_keys; mv /tmp/spacesuit-git-fixture/authorized_keys.held /tmp/spacesuit-git-fixture/authorized_keys"
                } else {
                    "test ! -e /tmp/spacesuit-git-fixture/authorized_keys.held; : > /tmp/spacesuit-git-fixture/sshd.log; mv /tmp/spacesuit-git-fixture/authorized_keys /tmp/spacesuit-git-fixture/authorized_keys.held"
                },
            ],
            true,
        );
    }

    pub fn assert_authentication_refused(&self) {
        command(
            "docker",
            &[
                "--context",
                &setting("SPACESUIT_K8S_DOCKER_CONTEXT"),
                "exec",
                &self.container,
                "/bin/sh",
                "-ec",
                "test -f /tmp/spacesuit-git-fixture/authorized_keys.held; grep -q 'Failed publickey for developer' /tmp/spacesuit-git-fixture/sshd.log",
            ],
            true,
        );
    }

    pub fn stop(&mut self) {
        let context = setting("SPACESUIT_K8S_DOCKER_CONTEXT");
        command(
            "docker",
            &["--context", &context, "rm", "--force", &self.container],
            true,
        );
        assert!(
            command(
                "docker",
                &[
                    "--context",
                    &context,
                    "ps",
                    "--all",
                    "--filter",
                    &format!("id={}", self.container),
                    "--format",
                    "{{.ID}}",
                ],
                true
            )
            .is_empty()
        );
        self.container.clear();
    }
}

impl Drop for GitRemote {
    fn drop(&mut self) {
        if !self.container.is_empty() {
            // Only the immutable container ID returned by this fixture is removed.
            let _ = fixture_command(
                "docker",
                &[
                    "--context",
                    &setting("SPACESUIT_K8S_DOCKER_CONTEXT"),
                    "rm",
                    "--force",
                    &self.container,
                ],
            )
            .run_supervised(
                None,
                SupervisionLimits::new(4096, 4096, Duration::from_secs(30)).unwrap(),
                CancellationToken::default(),
            );
        }
        for name in [
            "identity",
            "identity.pub",
            "host",
            "host.pub",
            "known_hosts",
        ] {
            let _ = fs::remove_file(self.root.join(name));
        }
        let _ = fs::remove_file(self.root.join(".devcontainer/spacesuit.compose.yaml"));
        let _ = fs::remove_dir(self.root.join(".devcontainer"));
        let _ = fs::remove_dir(&self.root);
    }
}

#[test]
#[ignore = "requires the explicit Docker context and local synthetic Git image"]
fn synthetic_source_records_authentication_refusal() {
    let mut remote = GitRemote::start();
    let check = |success| {
        command_with_input(
            "docker",
            &[
                "--context",
                &setting("SPACESUIT_K8S_DOCKER_CONTEXT"),
                "exec",
                "--interactive",
                &remote.container,
                "/bin/sh",
                "-ec",
                "key=$(mktemp /tmp/git-auth-check-XXXXXXXX); trap 'rm -f \"$key\"' EXIT; cat > \"$key\"; chmod 0600 \"$key\"; ssh -F /dev/null -o BatchMode=yes -o IdentitiesOnly=yes -o IdentityAgent=none -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o GlobalKnownHostsFile=/dev/null -o ConnectTimeout=5 -i \"$key\" -p 2223 developer@127.0.0.1 true",
            ],
            success,
            Zeroizing::new(fs::read(remote.root.join("identity")).unwrap()),
        );
    };
    check(true);
    remote.allow_authentication(false);
    check(false);
    remote.assert_authentication_refused();
    remote.allow_authentication(true);
    check(true);
    remote.stop();
}

const SETUP: &str = r#"
set -euo pipefail
root=/tmp/spacesuit-git-fixture
mkdir -m 0755 "$root"
input=$(cat)
printf '%s' "$input" | jq -j '.key' > "$root/host"
chmod 0400 "$root/host"
printf '%s' "$input" | jq -j '.authorized' > "$root/authorized_keys"
unset input
mkdir "$root/source"
export GIT_CONFIG_NOSYSTEM=1 GIT_CONFIG_GLOBAL=/dev/null
git_fixture() { git -c user.name=Fixture -c user.email=fixture@example.invalid -C "$root/source" "$@" 2>/dev/null; }
git_fixture init --initial-branch=main >/dev/null
printf 'synthetic remote workspace\n' > "$root/source/tracked"
git_fixture add .
git_fixture commit -m synthetic >/dev/null
git_fixture clone --bare "$root/source" "$root/repository.git" >/dev/null
printf 'Port 2223\nListenAddress 0.0.0.0\nHostKey %s/host\nPidFile %s/pid\nAuthorizedKeysFile %s/authorized_keys\nAllowUsers developer\nStrictModes no\nPasswordAuthentication no\nKbdInteractiveAuthentication no\nPermitRootLogin no\nUsePAM no\nLogLevel VERBOSE\n' "$root" "$root" "$root" > "$root/sshd_config"
/usr/sbin/sshd -f "$root/sshd_config" -E "$root/sshd.log" </dev/null >/dev/null 2>/dev/null
git_fixture rev-parse HEAD
"#;
