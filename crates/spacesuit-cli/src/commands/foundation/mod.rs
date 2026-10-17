mod controller;
mod desktop_project;
mod desktop_ssh;
mod init;
mod launch;
mod native_client;
mod ssh_prepare;

use std::{
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};

use clap::Args;
use spacesuit_core::{
    configuration::ProjectConfigurationOverrides,
    environment::EnvironmentInstanceId,
    operations::{EnvironmentSetGuard, OperationsStore},
};

use super::CommandError;

pub(crate) use controller::enforcement_observation;
pub(crate) use controller::existing as existing_network_controller;
pub(crate) use controller::unregister_removed as unregister_removed_network_controller;
pub(crate) use controller::{NetworkControllerCommand, ensure as ensure_network_controller};
pub(crate) use desktop_ssh::reconcile as reconcile_desktop_registrations;
pub(crate) use desktop_ssh::saved_kubernetes_resources;
pub(crate) use desktop_ssh::unregister as unregister_desktop;
pub(crate) use desktop_ssh::unregister_kubernetes_runtime as unregister_kubernetes_desktop;
pub use init::InitCommand;
pub(crate) use launch::{
    CodexClientConnections, LaunchedProject, PreparedProject, RadioLaunchStatus, activate_clients,
    activate_prepared_project, activate_prepared_project_locked, launch_kubernetes_environment,
    launch_registered_environment, launch_runtime_environment, prepare_project,
    resolve_project_root,
};
pub use launch::{LaunchCommand, LaunchOutputFormat};
pub(crate) use ssh_prepare::SshPrepareCommand;

pub(crate) fn lock_environment_set(
    store: &OperationsStore,
) -> Result<EnvironmentSetGuard, CommandError> {
    lock_environment_set_until(store, Instant::now() + Duration::from_secs(45))
}

fn lock_environment_set_until(
    store: &OperationsStore,
    deadline: Instant,
) -> Result<EnvironmentSetGuard, CommandError> {
    loop {
        match store.lock_environment_set() {
            Ok(guard) => return Ok(guard),
            Err(error)
                if error.message == "environment state is being changed by another operation"
                    && Instant::now() < deadline =>
            {
                thread::sleep(Duration::from_millis(50));
            }
            Err(error) => return Err(error.into()),
        }
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Args)]
pub(crate) struct ProjectOverrideArguments {
    /// Override the configured repository URL for this invocation.
    #[arg(long, value_name = "URL")]
    repo: Option<String>,

    /// Override the exact repository ref as KIND:VALUE.
    #[arg(long = "ref", value_name = "KIND:VALUE", conflicts_with = "branch")]
    repository_ref: Option<String>,

    /// Convenience override equivalent to --ref branch:NAME.
    #[arg(long, value_name = "NAME")]
    branch: Option<String>,

    /// Merge one partial YAML project overlay for this invocation.
    #[arg(long = "config-overlay", value_name = "PATH", value_parser = super::native_path::parse)]
    overlay_path: Option<PathBuf>,

    /// Override any public setting with a dot-path YAML value; repeatable.
    #[arg(long = "set", value_name = "PATH=VALUE")]
    assignments: Vec<String>,
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Args)]
pub(crate) struct SessionArguments {
    /// Select a named session with its own workspace and Codex state.
    /// Omit this to use the project's default session.
    #[arg(long = "session", value_name = "NAME")]
    session: Option<EnvironmentInstanceId>,
}

impl SessionArguments {
    pub(crate) fn selected(&self) -> EnvironmentInstanceId {
        self.session.clone().unwrap_or_default()
    }
}

impl ProjectOverrideArguments {
    pub(crate) fn resolve(&self, project_root: &Path) -> ProjectConfigurationOverrides {
        let overlay_path = self.overlay_path.as_ref().map(|path| {
            if path.is_absolute() {
                path.clone()
            } else {
                let root = if project_root.is_absolute() {
                    project_root.to_path_buf()
                } else {
                    std::env::current_dir()
                        .unwrap_or_else(|_| PathBuf::from("."))
                        .join(project_root)
                };
                root.join(path)
            }
        });
        ProjectConfigurationOverrides {
            overlay_path,
            assignments: self.assignments.clone(),
            repository: self.repo.clone(),
            repository_ref: self.repository_ref.clone().or_else(|| {
                self.branch
                    .as_ref()
                    .map(|branch| format!("branch:{branch}"))
            }),
        }
    }
}

#[cfg(test)]
pub use launch::LaunchRequest;

#[cfg(test)]
mod tests {
    use std::{
        fs,
        path::PathBuf,
        sync::atomic::{AtomicU64, Ordering},
    };

    use clap::Parser;
    use spacesuit_core::host_control::InitSource;

    use super::{super::Cli, init::apply_resolved};

    struct TestDirectory(PathBuf);

    impl TestDirectory {
        fn new() -> Self {
            static NEXT_DIRECTORY: AtomicU64 = AtomicU64::new(0);
            let path = std::env::temp_dir().join(format!(
                "spacesuit-cli-wp003-test-{}-{}",
                std::process::id(),
                NEXT_DIRECTORY.fetch_add(1, Ordering::Relaxed)
            ));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir(&path).unwrap();
            Self(path)
        }

        fn path(&self) -> &std::path::Path {
            &self.0
        }
    }

    impl Drop for TestDirectory {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn launch_waits_for_an_existing_activation_lock_then_holds_its_own() {
        use std::sync::mpsc;

        let directory = TestDirectory::new();
        let store = super::OperationsStore::open(directory.path().join("state")).unwrap();
        let reconnect = store.lock_environment_set().unwrap();
        let (started_tx, started_rx) = mpsc::channel();
        let (result_tx, result_rx) = mpsc::channel();
        std::thread::scope(|scope| {
            scope.spawn(|| {
                started_tx.send(()).unwrap();
                result_tx.send(super::lock_environment_set(&store)).unwrap();
            });
            started_rx
                .recv_timeout(super::Duration::from_secs(5))
                .unwrap();
            assert!(matches!(
                result_rx.recv_timeout(super::Duration::from_millis(150)),
                Err(mpsc::RecvTimeoutError::Timeout)
            ));
            drop(reconnect);
            let launch = result_rx
                .recv_timeout(super::Duration::from_secs(5))
                .unwrap()
                .unwrap();
            assert!(store.lock_environment_set().is_err());
            drop(launch);
        });
        assert!(store.lock_environment_set().is_ok());
    }

    #[test]
    fn activation_lock_wait_is_bounded_and_preserves_the_existing_holder() {
        let directory = TestDirectory::new();
        let store = super::OperationsStore::open(directory.path().join("state")).unwrap();
        let holder = store.lock_environment_set().unwrap();
        assert!(
            super::lock_environment_set_until(
                &store,
                super::Instant::now() + super::Duration::from_millis(75),
            )
            .is_err()
        );
        assert!(store.lock_environment_set().is_err());
        drop(holder);
        assert!(super::lock_environment_set_until(&store, super::Instant::now()).is_ok());
    }

    #[test]
    fn bare_and_explicit_launch_normalize_identically() {
        let bare = Cli::try_parse_from(["spacesuit"])
            .unwrap()
            .into_launch_request()
            .unwrap();
        let explicit = Cli::try_parse_from(["spacesuit", "launch"])
            .unwrap()
            .into_launch_request()
            .unwrap();
        assert_eq!(bare, explicit);
        assert!(!bare.connect);

        let bare_override = Cli::try_parse_from(["spacesuit", "--branch", "feature/work"])
            .unwrap()
            .into_launch_request()
            .unwrap();
        let explicit_override =
            Cli::try_parse_from(["spacesuit", "launch", "--branch", "feature/work"])
                .unwrap()
                .into_launch_request()
                .unwrap();
        assert_eq!(bare_override, explicit_override);
    }

    #[test]
    fn resolved_init_uses_the_core_preview_and_atomic_apply_path() {
        let directory = TestDirectory::new();
        let result = apply_resolved(directory.path(), InitSource::LocalOnly).unwrap();
        assert!(result.applied);
        assert!(
            directory
                .path()
                .join(".devcontainer")
                .join("spacesuit.yaml")
                .is_file()
        );
        assert_eq!(
            fs::read_to_string(
                directory
                    .path()
                    .join(".devcontainer")
                    .join("spacesuit.yaml")
            )
            .unwrap(),
            result.manifest.files[0].content
        );
        assert_eq!(
            fs::read_to_string(
                directory
                    .path()
                    .join(".devcontainer")
                    .join("devcontainer.json")
            )
            .unwrap(),
            result
                .manifest
                .files
                .iter()
                .find(|file| file.path == ".devcontainer/devcontainer.json")
                .expect("the init manifest contains the Dev Containers adapter")
                .content
        );
    }

    #[test]
    fn launch_normalizes_the_exact_project_root_from_the_adapter() {
        let root = PathBuf::from(r"D:\projects\example project");
        let request =
            Cli::try_parse_from(["spacesuit", "launch", "--project", root.to_str().unwrap()])
                .unwrap()
                .into_launch_request()
                .unwrap();

        assert_eq!(request.project_root, Some(root));
        assert!(!request.rebuild);
        assert!(!request.connect);
        assert_eq!(
            Cli::try_parse_from(["spacesuit", "launch"])
                .unwrap()
                .into_launch_request()
                .unwrap()
                .project_root,
            None
        );
    }

    #[test]
    fn explicit_launch_project_path_never_climbs_to_an_ancestor() {
        let root = TestDirectory::new();
        apply_resolved(root.path(), InitSource::LocalOnly).unwrap();
        let child = root.path().join("child");
        fs::create_dir(&child).unwrap();

        assert_eq!(
            super::resolve_project_root(Some(root.path())).unwrap(),
            fs::canonicalize(root.path()).unwrap()
        );
        assert!(super::resolve_project_root(Some(&child)).is_err());
        assert_eq!(
            super::launch::resolve_project_root_from(None, &child).unwrap(),
            fs::canonicalize(root.path()).unwrap()
        );
    }

    #[test]
    fn launch_rebuild_is_an_explicit_one_shot_switch() {
        let request = Cli::try_parse_from(["spacesuit", "launch", "--rebuild"])
            .unwrap()
            .into_launch_request()
            .unwrap();

        assert!(request.rebuild);
    }

    #[test]
    fn launch_pair_is_explicit_and_never_mixed_with_json() {
        let request = Cli::try_parse_from(["spacesuit", "launch", "--pair", "--session", "review"])
            .unwrap()
            .into_launch_request()
            .unwrap();
        assert!(request.pair);
        assert_eq!(request.environment_instance.as_str(), "review");
        assert!(
            Cli::try_parse_from(["spacesuit", "launch", "--pair", "--format", "json"]).is_err()
        );
    }

    #[test]
    fn launch_connect_is_an_explicit_switch_with_native_arguments() {
        let short = Cli::try_parse_from(["spacesuit", "launch", "-c", "--", "--model", "gpt-test"])
            .unwrap()
            .into_launch_request()
            .unwrap();
        assert!(short.connect);
        assert_eq!(short.codex_arguments, ["--model", "gpt-test"]);

        let long = Cli::try_parse_from(["spacesuit", "launch", "--connect"])
            .unwrap()
            .into_launch_request()
            .unwrap();
        assert!(long.connect);
        assert!(long.codex_arguments.is_empty());
        assert!(
            Cli::try_parse_from(["spacesuit", "launch", "--connect", "--format", "json",]).is_err()
        );
    }

    #[test]
    fn launch_defaults_to_human_output_and_json_is_explicit() {
        let human = Cli::try_parse_from(["spacesuit", "launch"])
            .unwrap()
            .into_launch_request()
            .unwrap();
        assert_eq!(human.output_format, super::LaunchOutputFormat::Human);

        let json = Cli::try_parse_from(["spacesuit", "launch", "--format", "json"])
            .unwrap()
            .into_launch_request()
            .unwrap();
        assert_eq!(json.output_format, super::LaunchOutputFormat::Json);
    }

    #[test]
    fn omitted_session_is_literal_default_and_named_selection_is_shared() {
        let default_launch = Cli::try_parse_from(["spacesuit", "launch"])
            .unwrap()
            .into_launch_request()
            .unwrap();
        assert_eq!(default_launch.environment_instance.as_str(), "default");

        let launch = Cli::try_parse_from(["spacesuit", "launch", "--session", "review-a"])
            .unwrap()
            .into_launch_request()
            .unwrap();
        assert_eq!(launch.environment_instance.as_str(), "review-a");
        assert!(Cli::try_parse_from(["spacesuit", "launch", "--session", "not portable"]).is_err());
    }

    #[test]
    fn launch_uses_typed_project_overrides() {
        let launch = Cli::try_parse_from([
            "spacesuit",
            "launch",
            "--repo",
            "https://github.com/example/project.git",
            "--branch",
            "feature/work",
            "--set",
            "network.mode=default-deny",
        ])
        .unwrap()
        .into_launch_request()
        .unwrap();

        let overrides = launch.overrides.resolve(std::path::Path::new("."));
        assert_eq!(
            overrides.repository.as_deref(),
            Some("https://github.com/example/project.git")
        );
        assert_eq!(
            overrides.repository_ref.as_deref(),
            Some("branch:feature/work")
        );
        assert_eq!(overrides.assignments, ["network.mode=default-deny"]);
    }
}
