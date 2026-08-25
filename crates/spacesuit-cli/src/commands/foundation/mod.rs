mod init;
mod open;
mod start;

pub use init::InitCommand;
pub use open::OpenCommand;
pub use start::StartCommand;

#[cfg(test)]
pub use open::OpenRequest;
#[cfg(test)]
pub use start::StartRequest;

#[cfg(test)]
mod tests {
    use std::{fs, path::PathBuf};

    use clap::Parser;
    use spacesuit_core::host_control::{InitSource, VerifiedImage};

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
    fn bare_and_explicit_open_normalize_identically() {
        let bare = Cli::try_parse_from(["spacesuit"])
            .unwrap()
            .into_open_request()
            .unwrap();
        let explicit = Cli::try_parse_from(["spacesuit", "open"])
            .unwrap()
            .into_open_request()
            .unwrap();
        assert_eq!(bare, explicit);
    }

    #[test]
    fn resolved_init_uses_the_core_preview_and_atomic_apply_path() {
        let directory = TestDirectory::new();
        let image = VerifiedImage::new(
            "ghcr.io/example/spacesuit",
            "sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
            true,
        )
        .unwrap();
        let result = apply_resolved(directory.path(), InitSource::LocalOnly, image).unwrap();
        assert!(result.applied);
        assert!(directory.path().join("spacesuit.yaml").is_file());
        assert_eq!(
            fs::read_to_string(directory.path().join("spacesuit.yaml")).unwrap(),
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
            result.manifest.files[1].content
        );
    }

    #[test]
    fn start_normalizes_the_exact_project_root_from_the_adapter() {
        let root = PathBuf::from(r"D:\projects\example project");
        let request = Cli::try_parse_from([
            "spacesuit",
            "start",
            "--project-root",
            root.to_str().unwrap(),
        ])
        .unwrap()
        .into_start_request()
        .unwrap();

        assert_eq!(request.project_root, root);
        assert_eq!(
            Cli::try_parse_from(["spacesuit", "start"])
                .unwrap()
                .into_start_request()
                .unwrap()
                .project_root,
            PathBuf::from(".")
        );
    }
}
