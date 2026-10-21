use super::super::tests::{file, ownership, result};
use super::*;
use crate::projections::SourceVersion;
use std::{
    io::Write,
    process::{Command, Stdio},
};

fn inputs(auth: &[u8], changed: bool) -> LaunchInputs {
    LaunchInputs {
        previous: Vec::new(),
        files: Vec::new(),
        context: Vec::new(),
        requirements: None,
        authentication: Some(
            AuthenticationSnapshot::new(
                "codex-owner",
                Digest::of_text("plan"),
                Digest::of_text("auth-target"),
                "/home/developer/.codex/auth.json",
                None,
                SecretBytes::new(auth.to_vec()).unwrap(),
            )
            .unwrap(),
        ),
        authentication_source_changed: changed,
    }
}

#[test]
fn launch_batch_keeps_credentials_private_and_unknown_completion_partial() {
    let mut calls = 0;
    let error =
        publish_launch_inputs(
            &ownership(),
            &Id::new("developer").unwrap(),
            &Id::new("workspace-1").unwrap(),
            inputs(b"synthetic-private-authentication", true),
            &mut |command_budgets, argv, input| {
                calls += 1;
                assert!(
                    command_budgets > 1,
                    "a batch must retain multiple command budgets"
                );
                assert!(!argv.join(" ").contains("synthetic-private-authentication"));
                assert!(!argv.join(" ").contains(
                    &Digest::of_bytes(b"synthetic-private-authentication").as_str()[7..]
                ));
                assert!(input.is_some());
                Ok(result(None, b""))
            },
        )
        .unwrap_err();
    assert_eq!(calls, 1);
    assert!(error.may_have_mutated && !error.retryable);
}

struct Fixture {
    context: String,
    id: String,
}

impl Fixture {
    fn new() -> Self {
        let context = std::env::var("SPACESUIT_WP026_DOCKER_CONTEXT").unwrap();
        let image = std::env::var("SPACESUIT_WP026_BASE_IMAGE").unwrap();
        let output = Command::new("docker")
            .args([
                "--context",
                &context,
                "run",
                "--rm",
                "--detach",
                "--network",
                "none",
                "--user",
                "1000:1000",
                "--tmpfs",
                "/workspace:uid=1000,gid=1000,size=64m",
                "--entrypoint",
                "/bin/sleep",
                &image,
                "300",
            ])
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let id = String::from_utf8(output.stdout).unwrap().trim().to_owned();
        assert!(valid_lower_hex(&id, 64));
        let fixture = Self { context, id };
        fixture.shell("git -C /workspace init -q --initial-branch=main; git -C /workspace config user.name Fixture; git -C /workspace config user.email fixture@example.invalid");
        fixture
    }

    fn exec(&self, argv: &[String], input: Option<SecretBytes>) -> CapturedExecResult {
        let mut child = Command::new("docker")
            .args([
                "--context",
                &self.context,
                "exec",
                "--interactive",
                &self.id,
            ])
            .args(argv)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        if let Some(input) = input {
            input
                .expose(|bytes| child.stdin.as_mut().unwrap().write_all(bytes))
                .unwrap();
        }
        drop(child.stdin.take());
        let output = child.wait_with_output().unwrap();
        CapturedExecResult {
            exit_code: output.status.code(),
            stdout_digest: Digest::of_bytes(&output.stdout),
            stderr_digest: Digest::of_bytes(&output.stderr),
            stdout: output.stdout,
            stderr: output.stderr,
        }
    }

    fn shell(&self, script: &str) {
        let outcome = self.exec(&strings(["/bin/sh", "-ec", script]), None);
        assert_eq!(
            outcome.exit_code,
            Some(0),
            "{}",
            String::from_utf8_lossy(&outcome.stderr)
        );
    }

    fn publish(&self, inputs: LaunchInputs) -> Result<Vec<ProjectionFileRecord>, ProviderFailure> {
        let mut calls = 0;
        let outcome = publish_launch_inputs(
            &ownership(),
            &Id::new("developer").unwrap(),
            &Id::new("workspace-1").unwrap(),
            inputs,
            &mut |_, argv, input| {
                calls += 1;
                Ok(self.exec(&argv, input))
            },
        );
        assert_eq!(calls, 1);
        outcome
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        assert!(
            Command::new("docker")
                .args([
                    "--context",
                    &self.context,
                    "rm",
                    "--force",
                    "--volumes",
                    &self.id
                ])
                .stdout(Stdio::null())
                .status()
                .unwrap()
                .success()
        );
    }
}

#[test]
#[ignore = "requires explicit Docker context and the Spacesuit base image; uses one owned disposable container"]
fn launch_batch_preserves_credentials_and_rejects_unsafe_publication() {
    let fixture = Fixture::new();
    let mut initial = inputs(b"host-original", true);
    initial.files = vec![file(0, b"owned-file".to_vec())];
    initial.context = vec![ContextInjectionFile {
        projection_id: Id::new("context-1").unwrap(),
        source_identity: Digest::of_text("context-source"),
        preferred_name: "GUIDE.md".into(),
        source_version: SourceVersion::random().unwrap(),
        integrity_digest: Digest::of_bytes(b"context-guidance"),
        content: SecretBytes::new(b"context-guidance".to_vec()).unwrap(),
    }];
    let managed = PreparedManagedCodexRequirements {
        integrity_digest: Digest::of_bytes(b"features.hooks = true\n"),
        content: SecretBytes::new(b"features.hooks = true\n".to_vec()).unwrap(),
    };
    initial.requirements = Some(managed.clone());
    let records = fixture.publish(initial).unwrap();
    fixture.shell("test \"$(cat /workspace/input-0)\" = owned-file; test \"$(stat -c %u:%a /workspace/input-0)\" = 1000:640; test \"$(cat /home/developer/.codex/auth.json)\" = host-original; test \"$(stat -c %u:%a /home/developer/.codex/auth.json)\" = 1000:600; test \"$(stat -c %u:%a /etc/codex/requirements.toml)\" = 0:444; test \"$(cat /workspace/GUIDE-*.md)\" = context-guidance");
    fixture.shell("printf environment-renewed > /home/developer/.codex/auth.json");
    let mut retained = inputs(b"host-original", false);
    retained.previous = records;
    fixture.publish(retained).unwrap();
    fixture.shell("test \"$(cat /home/developer/.codex/auth.json)\" = environment-renewed; test ! -e /workspace/input-0; test ! -e /etc/codex/requirements.toml; test \"$(find /workspace -maxdepth 1 -name 'GUIDE-*.md' | wc -l)\" -eq 0");
    fixture.publish(inputs(b"host-updated", true)).unwrap();
    fixture.shell("test \"$(cat /home/developer/.codex/auth.json)\" = host-updated");

    fixture.shell("mkdir /tmp/foreign; ln -s /tmp/foreign /workspace/linked");
    let mut unsafe_input = inputs(b"must-not-publish", true);
    let mut linked = file(1, b"cannot-write".to_vec());
    linked.target_path = "/workspace/linked/input".into();
    unsafe_input.files.push(linked);
    assert!(fixture.publish(unsafe_input).unwrap_err().may_have_mutated);
    fixture.shell("test ! -e /tmp/foreign/input; test \"$(cat /home/developer/.codex/auth.json)\" = host-updated");

    fixture.shell("printf unowned-personal > /home/developer/.codex/AGENTS.override.md");
    let mut collision = inputs(b"must-not-publish", true);
    let mut personal = file(2, b"personal-guidance".to_vec());
    personal.projection_id = Id::new("codex-personal-agents").unwrap();
    personal.target_path = "/home/developer/.codex/AGENTS.md".into();
    collision.files.push(personal);
    assert!(fixture.publish(collision).unwrap_err().may_have_mutated);
    fixture.shell("test ! -e /home/developer/.codex/AGENTS.md; test \"$(cat /home/developer/.codex/AGENTS.override.md)\" = unowned-personal");

    fixture.shell("sudo /bin/sh -c 'printf foreign-requirements > /etc/codex/requirements.toml'");
    fixture.publish(inputs(b"host-original", false)).unwrap();
    fixture.shell("test \"$(cat /etc/codex/requirements.toml)\" = foreign-requirements");
    let mut foreign = inputs(b"must-not-publish", true);
    foreign.requirements = Some(managed);
    assert!(fixture.publish(foreign).unwrap_err().may_have_mutated);
    fixture.shell("test \"$(cat /etc/codex/requirements.toml)\" = foreign-requirements; test \"$(cat /home/developer/.codex/auth.json)\" = host-updated; test \"$(find /tmp -maxdepth 1 -name 'spacesuit-launch-*' -o -name 'spacesuit-auth-*' | wc -l)\" -eq 0");
}
