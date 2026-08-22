use std::{fs, path::Path};

use super::{EnvironmentError, EnvironmentErrorCode};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ContextRelativePath(String);

impl ContextRelativePath {
    pub fn parse(value: impl Into<String>) -> Result<Self, EnvironmentError> {
        let value = value.into();
        let mut segments = value.split('/');
        let first = segments.next().unwrap_or_default();
        let invalid = value.is_empty()
            || value.starts_with('/')
            || value.contains(['\\', ':'])
            || value.chars().any(char::is_control)
            || first == ".."
            || segments.any(|segment| segment == "..");
        if invalid {
            return Err(EnvironmentError::build(
                "/environment/image/dockerfile",
                "Dockerfile must be a forward-slash context-relative path without traversal",
            ));
        }
        Ok(Self(value))
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn prove_contained(&self, context_root: &Path) -> Result<(), EnvironmentError> {
        let root = fs::canonicalize(context_root).map_err(|_| {
            EnvironmentError::build(
                "/environment/image/context",
                "build context is unavailable or cannot be resolved",
            )
        })?;
        if !root.is_dir() {
            return Err(EnvironmentError::build(
                "/environment/image/context",
                "build context must resolve to a directory",
            ));
        }

        let mut current = root.clone();
        for segment in self.0.split('/') {
            current.push(segment);
            current = fs::canonicalize(&current).map_err(|_| {
                EnvironmentError::build(
                    "/environment/image/dockerfile",
                    "Dockerfile path is unavailable or cannot be resolved",
                )
            })?;
            if !current.starts_with(&root) {
                return Err(EnvironmentError::new(
                    EnvironmentErrorCode::BuildFailed,
                    "/environment/image/dockerfile",
                    "Dockerfile path escapes the selected build context",
                ));
            }
        }
        if !current.is_file() {
            return Err(EnvironmentError::build(
                "/environment/image/dockerfile",
                "Dockerfile path must resolve to a regular file",
            ));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::ContextRelativePath;
    use crate::{environment::EnvironmentErrorCode, host_control::test_support::TestDirectory};

    #[test]
    fn lexical_forms_are_closed_before_filesystem_access() {
        for invalid in [
            "/Dockerfile",
            "C:/Dockerfile",
            r"C:\Dockerfile",
            r"\\server\share\Dockerfile",
            r"\\?\C:\Dockerfile",
            "../Dockerfile",
            "dir/../Dockerfile",
        ] {
            let error = ContextRelativePath::parse(invalid).unwrap_err();
            assert_eq!(error.code, EnvironmentErrorCode::BuildFailed, "{invalid}");
        }
        assert!(ContextRelativePath::parse("Dockerfile").is_ok());
        assert!(ContextRelativePath::parse(".devcontainer/Dockerfile").is_ok());
    }

    #[test]
    fn ordinary_nested_file_is_contained() {
        let directory = TestDirectory::new();
        let nested = directory.path().join("nested");
        fs::create_dir(&nested).unwrap();
        fs::write(nested.join("Dockerfile"), b"FROM scratch\n").unwrap();
        ContextRelativePath::parse("nested/Dockerfile")
            .unwrap()
            .prove_contained(directory.path())
            .unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn symlink_escape_is_rejected_even_when_the_final_file_exists() {
        use std::os::unix::fs::symlink;

        let context = TestDirectory::new();
        let outside = TestDirectory::new();
        fs::write(outside.path().join("Dockerfile"), b"FROM scratch\n").unwrap();
        symlink(outside.path(), context.path().join("linked")).unwrap();
        let error = ContextRelativePath::parse("linked/Dockerfile")
            .unwrap()
            .prove_contained(context.path())
            .unwrap_err();
        assert_eq!(error.code, EnvironmentErrorCode::BuildFailed);
    }
}
