//! Fixed release payload inventory, shared by packaging, Controller and Hub.
use super::{Error, canonical, digest};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde::{Deserialize, Serialize};

pub const BUNDLE_NAME: &str = "collaboration.bundle.json";
pub const VERSION: u32 = 1;
pub const MAX_BUNDLE_BYTES: usize = 16 * 1024 * 1024;
pub const WORKER_NAME: &str = "spacesuit-collaboration-worker";
pub const COMMAND_NAME: &str = "spacesuit-collaborate";
pub const SKILL_NAME: &str = "SKILL.md";

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Architecture {
    X86_64,
    Aarch64,
}
impl Architecture {
    pub fn current() -> Result<Self, Error> {
        match std::env::consts::ARCH {
            "x86_64" => Ok(Self::X86_64),
            "aarch64" => Ok(Self::Aarch64),
            _ => Err(Error::Unavailable),
        }
    }
}
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Artifact {
    pub name: String,
    pub sha256: String,
    pub bytes: u64,
    pub mode: u32,
}
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Target {
    pub architecture: Architecture,
    pub artifacts: Vec<Artifact>,
}
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub version: u32,
    pub release_version: String,
    pub targets: Vec<Target>,
}
#[derive(Clone, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct File {
    pub architecture: Architecture,
    pub name: String,
    pub data: String,
}
#[derive(Clone, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Bundle {
    pub manifest: Manifest,
    pub files: Vec<File>,
}
impl std::fmt::Debug for Bundle {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Bundle")
            .field("manifest", &self.manifest)
            .field("files", &self.files.len())
            .finish()
    }
}
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Descriptor {
    pub version: u32,
    pub release: String,
    pub target: Target,
}

impl Target {
    pub fn validate(&self) -> Result<(), Error> {
        if self.artifacts.len() != 3 {
            return Err(Error::Invalid);
        }
        for (name, mode, maximum) in [
            (WORKER_NAME, 0o500, MAX_BUNDLE_BYTES as u64),
            (COMMAND_NAME, 0o555, 2 * 1024 * 1024),
            (SKILL_NAME, 0o444, 32 * 1024),
        ] {
            let entries = self
                .artifacts
                .iter()
                .filter(|a| a.name == name)
                .collect::<Vec<_>>();
            if entries.len() != 1 {
                return Err(Error::Invalid);
            }
            let a = entries[0];
            if a.mode != mode || a.bytes == 0 || a.bytes > maximum || !is_digest(&a.sha256) {
                return Err(Error::Invalid);
            }
        }
        Ok(())
    }
    pub fn artifact(&self, name: &str) -> Result<&Artifact, Error> {
        self.artifacts
            .iter()
            .find(|a| a.name == name)
            .ok_or(Error::Invalid)
    }
}
impl Descriptor {
    pub fn validate(&self) -> Result<(), Error> {
        if self.version != VERSION || !is_digest(&self.release) {
            return Err(Error::Invalid);
        }
        self.target.validate()
    }
    pub fn command_path(&self) -> String {
        format!("{}/{}/{}", super::AGENT_ROOT, self.release, COMMAND_NAME)
    }
}
impl Bundle {
    pub fn validate(&self) -> Result<(), Error> {
        if self.manifest.release_version != env!("CARGO_PKG_VERSION") {
            return Err(Error::Unavailable);
        }
        self.validate_contents()
    }

    /// Retained releases remain verifiable for compatible recovery/removal
    /// after a native package upgrade. Incoming installs additionally call
    /// `validate`, binding their release to the current package version.
    pub fn validate_contents(&self) -> Result<(), Error> {
        if self.manifest.version != VERSION
            || self.manifest.release_version.is_empty()
            || self.manifest.release_version.len() > 64
            || !self
                .manifest
                .release_version
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b".-+".contains(&b))
            || self.manifest.targets.len() != 2
            || self.files.len() != 6
            || canonical(self)?.len() > MAX_BUNDLE_BYTES
        {
            return Err(Error::Invalid);
        }
        for architecture in [Architecture::X86_64, Architecture::Aarch64] {
            let targets = self
                .manifest
                .targets
                .iter()
                .filter(|t| t.architecture == architecture)
                .collect::<Vec<_>>();
            if targets.len() != 1 {
                return Err(Error::Invalid);
            }
            targets[0].validate()?;
            for artifact in &targets[0].artifacts {
                let bytes = self.file(architecture, &artifact.name)?;
                if bytes.len() as u64 != artifact.bytes || digest(&bytes) != artifact.sha256 {
                    return Err(Error::Conflict);
                }
                if artifact.name != SKILL_NAME {
                    // Static Linux ELF, class 64, little endian; exact machine.
                    let machine = match architecture {
                        Architecture::X86_64 => 62,
                        Architecture::Aarch64 => 183,
                    };
                    if bytes.len() < 64
                        || &bytes[..4] != b"\x7fELF"
                        || bytes[4] != 2
                        || bytes[5] != 1
                        || u16::from_le_bytes([bytes[18], bytes[19]]) != machine
                    {
                        return Err(Error::Invalid);
                    }
                    // A matching architecture alone does not establish a
                    // self-contained payload. Reject an ELF interpreter and
                    // malformed program headers before staging executable bytes.
                    let kind = u16::from_le_bytes([bytes[16], bytes[17]]);
                    let offset =
                        u64::from_le_bytes(bytes[32..40].try_into().map_err(|_| Error::Invalid)?);
                    let size = u16::from_le_bytes([bytes[54], bytes[55]]) as usize;
                    let count = u16::from_le_bytes([bytes[56], bytes[57]]) as usize;
                    let offset = usize::try_from(offset).map_err(|_| Error::Invalid)?;
                    if !matches!(kind, 2 | 3)
                        || size != 56
                        || !(1..=128).contains(&count)
                        || offset
                            .checked_add(size * count)
                            .is_none_or(|end| end > bytes.len())
                    {
                        return Err(Error::Invalid);
                    }
                    if (0..count).any(|index| {
                        let start = offset + index * size;
                        u32::from_le_bytes(
                            bytes[start..start + 4]
                                .try_into()
                                .expect("checked ELF header"),
                        ) == 3
                    }) {
                        return Err(Error::Invalid);
                    }
                } else if std::str::from_utf8(&bytes).is_err() {
                    return Err(Error::Invalid);
                }
            }
        }
        Ok(())
    }
    pub fn file(&self, architecture: Architecture, name: &str) -> Result<Vec<u8>, Error> {
        let files = self
            .files
            .iter()
            .filter(|f| f.architecture == architecture && f.name == name)
            .collect::<Vec<_>>();
        if files.len() != 1 || files[0].data.len() > 16 * 1024 * 1024 {
            return Err(Error::Invalid);
        }
        STANDARD.decode(&files[0].data).map_err(|_| Error::Invalid)
    }
    pub fn descriptor(&self, architecture: Architecture) -> Result<Descriptor, Error> {
        self.validate_contents()?;
        let target = self
            .manifest
            .targets
            .iter()
            .find(|t| t.architecture == architecture)
            .ok_or(Error::Unavailable)?
            .clone();
        Ok(Descriptor {
            version: VERSION,
            release: digest(&canonical(&self.manifest)?),
            target,
        })
    }
}
pub fn is_digest(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
