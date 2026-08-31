mod connect;
mod controller;
mod desktop_ssh;
mod init;
mod launch;

use std::path::{Path, PathBuf};

use clap::Args;
use spacesuit_core::{
    configuration::ProjectConfigurationOverrides, environment::EnvironmentInstanceId,
};

pub use connect::ConnectCommand;
pub(crate) use controller::{NetworkControllerCommand, ensure as ensure_network_controller};
pub use init::InitCommand;
pub use launch::LaunchCommand;
pub(crate) use launch::{
    LaunchedProject, PreparedProject, RadioLaunchStatus, activate_prepared_project, prepare_project,
};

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
pub(crate) struct EnvironmentInstanceArguments {
    /// Select an isolated environment instance with its own workspace and Codex state.
    /// Omit this to use primary-v1; use Codex new/fork/resume for another shared thread.
    #[arg(
        long = "environment",
        visible_alias = "environment-instance",
        value_name = "INSTANCE",
        default_value_t = EnvironmentInstanceId::default()
    )]
    environment: EnvironmentInstanceId,
}

impl EnvironmentInstanceArguments {
    pub(crate) fn selected(&self) -> &EnvironmentInstanceId {
        &self.environment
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
pub use connect::ConnectRequest;
#[cfg(test)]
pub use launch::LaunchRequest;

#[cfg(test)]
mod tests {
    use std::{fs, path::PathBuf};

    use clap::Parser;
    use spacesuit_core::host_control::InitSource;

    use super::{super::Cli, init::apply_resolved};

    struct TestDirectory(PathBuf);

    impl TestDirectory {
        fn new() -> Self {
            let path = std::env::temp_dir()
                .join(format!("spacesuit-cli-wp003-test-{}", std::process::id()));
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
    fn bare_and_explicit_connect_normalize_identically() {
        let bare = Cli::try_parse_from(["spacesuit"])
            .unwrap()
            .into_connect_request()
            .unwrap();
        let explicit = Cli::try_parse_from(["spacesuit", "connect"])
            .unwrap()
            .into_connect_request()
            .unwrap();
        assert_eq!(bare, explicit);

        let bare_override = Cli::try_parse_from(["spacesuit", "--branch", "feature/work"])
            .unwrap()
            .into_connect_request()
            .unwrap();
        let explicit_override =
            Cli::try_parse_from(["spacesuit", "connect", "--branch", "feature/work"])
                .unwrap()
                .into_connect_request()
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
        let request = Cli::try_parse_from([
            "spacesuit",
            "launch",
            "--project-root",
            root.to_str().unwrap(),
        ])
        .unwrap()
        .into_launch_request()
        .unwrap();

        assert_eq!(request.project_root, root);
        assert!(!request.rebuild);
        assert_eq!(
            Cli::try_parse_from(["spacesuit", "launch"])
                .unwrap()
                .into_launch_request()
                .unwrap()
                .project_root,
            PathBuf::from(".")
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
    fn primary_is_default_and_named_environment_selection_is_shared() {
        let default_launch = Cli::try_parse_from(["spacesuit", "launch"])
            .unwrap()
            .into_launch_request()
            .unwrap();
        assert_eq!(default_launch.environment_instance.as_str(), "primary-v1");

        let launch = Cli::try_parse_from(["spacesuit", "launch", "--environment", "review-a"])
            .unwrap()
            .into_launch_request()
            .unwrap();
        let connect = Cli::try_parse_from(["spacesuit", "connect", "--environment", "review-a"])
            .unwrap()
            .into_connect_request()
            .unwrap();
        assert_eq!(launch.environment_instance.as_str(), "review-a");
        assert_eq!(launch.environment_instance, connect.environment_instance);
        assert!(
            Cli::try_parse_from(["spacesuit", "launch", "--environment", "not portable"]).is_err()
        );
    }

    #[test]
    fn launch_and_connect_share_typed_project_overrides() {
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
        let connect = Cli::try_parse_from([
            "spacesuit",
            "connect",
            "--repo",
            "https://github.com/example/project.git",
            "--branch",
            "feature/work",
            "--set",
            "network.mode=default-deny",
        ])
        .unwrap()
        .into_connect_request()
        .unwrap();

        assert_eq!(launch.overrides, connect.overrides);
        assert_eq!(
            launch.overrides.repository.as_deref(),
            Some("https://github.com/example/project.git")
        );
        assert_eq!(
            launch.overrides.repository_ref.as_deref(),
            Some("branch:feature/work")
        );
        assert_eq!(launch.overrides.assignments, ["network.mode=default-deny"]);
    }
}
