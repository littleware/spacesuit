use std::{
    fs::{self, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
    sync::OnceLock,
};

use spacesuit_core::configuration::Digest;

use crate::DockerSeccompIntent;

pub(crate) const DEVELOPMENT_PROFILE: &str = include_str!("../policies/development-seccomp.json");

pub(crate) fn development_digest() -> &'static Digest {
    static DIGEST: OnceLock<Digest> = OnceLock::new();
    DIGEST.get_or_init(|| {
        profile_digest(DEVELOPMENT_PROFILE).expect("embedded development seccomp is valid JSON")
    })
}

pub(crate) fn profile_digest(profile: &str) -> Option<Digest> {
    Digest::of_json(&serde_json::from_str::<serde_json::Value>(profile).ok()?).ok()
}

pub(crate) fn is_development(intent: &DockerSeccompIntent) -> bool {
    matches!(intent, DockerSeccompIntent::Custom { profile_digest } if profile_digest == development_digest())
}

/// Docker and Compose read seccomp from a host file during container creation.
/// The daemon retains the JSON, so the file need not outlive that command.
pub(crate) struct ProfileFile(PathBuf);

impl ProfileFile {
    pub(crate) fn for_intent(intent: &DockerSeccompIntent) -> io::Result<Option<Self>> {
        if !matches!(intent, DockerSeccompIntent::Custom { .. }) {
            return Ok(None);
        }
        if !is_development(intent) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "unknown seccomp profile",
            ));
        }
        let mut random = [0u8; 16];
        getrandom::getrandom(&mut random)
            .map_err(|_| io::Error::other("seccomp temporary-file randomness unavailable"))?;
        let nonce = u128::from_be_bytes(random);
        let path = std::env::temp_dir().join(format!("spacesuit-seccomp-{nonce:032x}.json"));
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt as _;
            options.mode(0o600);
        }
        let mut file = options.open(&path)?;
        let profile = Self(path);
        let result = file.write_all(DEVELOPMENT_PROFILE.as_bytes());
        drop(file);
        result?;
        Ok(Some(profile))
    }

    pub(crate) fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for ProfileFile {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profile_is_available_for_the_command_and_removed_afterward() {
        let intent = DockerSeccompIntent::Custom {
            profile_digest: development_digest().clone(),
        };
        let profile = ProfileFile::for_intent(&intent).unwrap().unwrap();
        let path = profile.path().to_owned();
        assert_eq!(
            profile_digest(&fs::read_to_string(&path).unwrap()),
            Some(development_digest().clone())
        );
        drop(profile);
        assert!(!path.exists());
        assert!(
            ProfileFile::for_intent(&DockerSeccompIntent::RuntimeDefault)
                .unwrap()
                .is_none()
        );
        assert!(
            ProfileFile::for_intent(&DockerSeccompIntent::Custom {
                profile_digest: Digest::of_text("unapproved")
            })
            .is_err()
        );
    }
}
