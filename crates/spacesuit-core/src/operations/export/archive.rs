use crate::{configuration::Digest, host_control::HostControlError};
use sha2::{Digest as _, Sha256};
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
};

/// Host-local archive publication shared by physical export transports.
/// Only a completed stream is published, and existing files are never replaced.
pub struct WorkspaceArchive {
    destination: PathBuf,
}

impl WorkspaceArchive {
    pub fn new(destination: impl AsRef<Path>) -> Result<Self, HostControlError> {
        let destination = destination.as_ref();
        let invalid = || {
            HostControlError::invalid(
                "export requires a new absolute archive path with an existing parent directory",
            )
        };
        if !destination.is_absolute() {
            return Err(invalid());
        }
        let name = destination.file_name().ok_or_else(invalid)?;
        let parent =
            fs::canonicalize(destination.parent().ok_or_else(invalid)?).map_err(|_| invalid())?;
        if !parent.is_dir() {
            return Err(invalid());
        }
        let destination = parent.join(name);
        match fs::symlink_metadata(&destination) {
            Ok(_) => {
                return Err(HostControlError::invalid(
                    "export destination already exists",
                ));
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(_) => return Err(invalid()),
        }
        Ok(Self { destination })
    }

    pub fn write(
        &self,
        stream: impl FnOnce(&mut dyn Write) -> Result<(), HostControlError>,
    ) -> Result<Digest, HostControlError> {
        let mut name = self
            .destination
            .file_name()
            .expect("validated archive name")
            .to_os_string();
        name.push(format!(".spacesuit-partial-{}", std::process::id()));
        let stage = self.destination.with_file_name(name);
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt as _;
            options.mode(0o600);
        }
        let file = options
            .open(&stage)
            .map_err(|_| HostControlError::invalid("export staging file is unavailable"))?;
        let mut writer = ArchiveWriter {
            file,
            hash: Sha256::new(),
        };
        let result = stream(&mut writer).and_then(|()| {
            writer
                .file
                .sync_all()
                .map_err(|_| HostControlError::backend_failure(false))
        });
        let ArchiveWriter { file, hash } = writer;
        drop(file);
        if let Err(error) = result {
            return match fs::remove_file(&stage) {
                Ok(()) => Err(error),
                Err(_) => Err(HostControlError::partial_state()),
            };
        }
        let published = fs::hard_link(&stage, &self.destination);
        fs::remove_file(&stage).map_err(|_| HostControlError::partial_state())?;
        published.map_err(|_| {
            HostControlError::invalid("export destination could not be published without overwrite")
        })?;
        let encoded: String = hash
            .finalize()
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        Digest::try_from(format!("sha256:{encoded}"))
            .map_err(|_| HostControlError::provider_contract_mismatch())
    }
}

struct ArchiveWriter {
    file: File,
    hash: Sha256,
}

impl Write for ArchiveWriter {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let written = self.file.write(bytes)?;
        self.hash.update(&bytes[..written]);
        Ok(written)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.file.flush()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host_control::test_support::TestDirectory;

    #[test]
    fn workspace_archive_publishes_complete_bytes_without_overwriting_a_race() {
        let directory = TestDirectory::new();
        let path = directory.path().join("workspace.tar");
        let archive = WorkspaceArchive::new(&path).unwrap();
        let digest = archive
            .write(|writer| {
                writer.write_all(b"workspace bytes").unwrap();
                Ok(())
            })
            .unwrap();
        assert_eq!(digest, Digest::of_text("workspace bytes"));
        assert_eq!(fs::read(&path).unwrap(), b"workspace bytes");
        assert!(WorkspaceArchive::new(&path).is_err());
        assert!(
            archive
                .write(|writer| {
                    writer.write_all(b"replacement").unwrap();
                    Ok(())
                })
                .is_err()
        );
        assert_eq!(fs::read(&path).unwrap(), b"workspace bytes");
    }

    #[test]
    fn workspace_archive_does_not_publish_an_interrupted_stream() {
        let directory = TestDirectory::new();
        let path = directory.path().join("workspace.tar");
        let archive = WorkspaceArchive::new(&path).unwrap();
        assert!(
            archive
                .write(|writer| {
                    writer.write_all(b"incomplete").unwrap();
                    Err(HostControlError::provider_unavailable())
                })
                .is_err()
        );
        assert!(!path.exists());
        assert_eq!(fs::read_dir(directory.path()).unwrap().count(), 0);
    }
}
