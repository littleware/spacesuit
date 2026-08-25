use std::path::Path;

use spacesuit_radio::{RadioError, RadioErrorCode};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LoginAutostartState {
    Absent,
    #[cfg(any(target_os = "windows", target_os = "macos"))]
    Installed,
}

impl LoginAutostartState {
    pub fn is_installed(self) -> bool {
        #[cfg(any(target_os = "windows", target_os = "macos"))]
        {
            self == Self::Installed
        }
        #[cfg(not(any(target_os = "windows", target_os = "macos")))]
        {
            false
        }
    }
}

pub fn inspect(executable: &Path) -> Result<LoginAutostartState, RadioError> {
    platform::inspect(executable)
}

pub fn install(executable: &Path) -> Result<(), RadioError> {
    platform::install(executable)
}

pub fn remove(executable: &Path) -> Result<(), RadioError> {
    platform::remove(executable)
}

#[cfg(any(target_os = "windows", target_os = "macos"))]
fn storage(message: &'static str) -> RadioError {
    RadioError::new(RadioErrorCode::Storage, true, message)
}

#[cfg(any(target_os = "windows", target_os = "macos"))]
fn integrity(message: &'static str) -> RadioError {
    RadioError::new(RadioErrorCode::Integrity, false, message)
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
fn unsupported() -> RadioError {
    RadioError::new(
        RadioErrorCode::Unsupported,
        false,
        "Radio login autostart is unavailable on this host",
    )
}

#[cfg(target_os = "windows")]
mod platform {
    use std::{io::ErrorKind, path::Path};

    use winreg::{
        RegKey,
        enums::{HKEY_CURRENT_USER, KEY_READ, KEY_WRITE},
    };

    use super::{LoginAutostartState, integrity, storage};
    use spacesuit_radio::RadioError;

    const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    const VALUE_NAME: &str = "SpacesuitRadio";

    pub fn inspect(executable: &Path) -> Result<LoginAutostartState, RadioError> {
        let expected = command(executable)?;
        let current_user = RegKey::predef(HKEY_CURRENT_USER);
        let key = match current_user.open_subkey_with_flags(RUN_KEY, KEY_READ) {
            Ok(key) => key,
            Err(error) if error.kind() == ErrorKind::NotFound => {
                return Ok(LoginAutostartState::Absent);
            }
            Err(_) => return Err(storage("Radio login autostart could not be inspected")),
        };
        match key.get_value::<String, _>(VALUE_NAME) {
            Ok(value) if value == expected => Ok(LoginAutostartState::Installed),
            Ok(_) => Err(integrity(
                "Radio login autostart identity is occupied by different content",
            )),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(LoginAutostartState::Absent),
            Err(_) => Err(storage("Radio login autostart could not be inspected")),
        }
    }

    pub fn install(executable: &Path) -> Result<(), RadioError> {
        match inspect(executable)? {
            LoginAutostartState::Installed => return Ok(()),
            LoginAutostartState::Absent => {}
        }
        let expected = command(executable)?;
        let current_user = RegKey::predef(HKEY_CURRENT_USER);
        let (key, _) = current_user
            .create_subkey(RUN_KEY)
            .map_err(|_| storage("Radio login autostart registry key could not be opened"))?;
        match key.get_value::<String, _>(VALUE_NAME) {
            Ok(value) if value == expected => return Ok(()),
            Ok(_) => {
                return Err(integrity(
                    "Radio login autostart identity is occupied by different content",
                ));
            }
            Err(error) if error.kind() == ErrorKind::NotFound => {}
            Err(_) => return Err(storage("Radio login autostart could not be inspected")),
        }
        key.set_value(VALUE_NAME, &expected)
            .map_err(|_| storage("Radio login autostart could not be installed"))
    }

    pub fn remove(executable: &Path) -> Result<(), RadioError> {
        match inspect(executable)? {
            LoginAutostartState::Absent => return Ok(()),
            LoginAutostartState::Installed => {}
        }
        let current_user = RegKey::predef(HKEY_CURRENT_USER);
        let key = current_user
            .open_subkey_with_flags(RUN_KEY, KEY_READ | KEY_WRITE)
            .map_err(|_| storage("Radio login autostart registry key could not be opened"))?;
        match key.delete_value(VALUE_NAME) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
            Err(_) => Err(storage("Radio login autostart could not be removed")),
        }
    }

    fn command(executable: &Path) -> Result<String, RadioError> {
        if !executable.is_absolute() {
            return Err(integrity(
                "Radio login autostart executable must be absolute",
            ));
        }
        let executable = executable
            .to_str()
            .filter(|value| !value.contains(['\0', '"']))
            .ok_or_else(|| integrity("Radio login autostart executable path is invalid"))?;
        Ok(format!("\"{executable}\" radio start"))
    }

    #[cfg(test)]
    mod tests {
        use std::path::Path;

        use super::command;

        #[test]
        fn command_quotes_the_exact_native_executable() {
            assert_eq!(
                command(Path::new(r"C:\Program Files\Spacesuit\spacesuit.exe")).unwrap(),
                r#""C:\Program Files\Spacesuit\spacesuit.exe" radio start"#
            );
            assert!(command(Path::new("relative.exe")).is_err());
        }
    }
}

#[cfg(target_os = "macos")]
mod platform {
    use std::{
        fs::{self, OpenOptions},
        io::Write as _,
        os::unix::fs::PermissionsExt as _,
        path::{Path, PathBuf},
    };

    use super::{LoginAutostartState, integrity, storage};
    use spacesuit_radio::RadioError;

    const LABEL: &str = "dev.spacesuit.radio";
    const MAX_PLIST_BYTES: u64 = 64 * 1024;

    pub fn inspect(executable: &Path) -> Result<LoginAutostartState, RadioError> {
        let path = launch_agent_path()?;
        let expected = render(executable)?;
        let metadata = match fs::symlink_metadata(&path) {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(LoginAutostartState::Absent);
            }
            Err(_) => return Err(storage("Radio login autostart could not be inspected")),
        };
        if metadata.file_type().is_symlink()
            || !metadata.is_file()
            || metadata.len() > MAX_PLIST_BYTES
        {
            return Err(integrity("Radio login autostart file is invalid"));
        }
        let observed =
            fs::read(path).map_err(|_| storage("Radio login autostart could not be inspected"))?;
        if observed == expected {
            Ok(LoginAutostartState::Installed)
        } else {
            Err(integrity(
                "Radio login autostart identity is occupied by different content",
            ))
        }
    }

    pub fn install(executable: &Path) -> Result<(), RadioError> {
        match inspect(executable)? {
            LoginAutostartState::Installed => return Ok(()),
            LoginAutostartState::Absent => {}
        }
        let path = launch_agent_path()?;
        let parent = path
            .parent()
            .ok_or_else(|| integrity("Radio login autostart path has no parent"))?;
        fs::create_dir_all(parent)
            .map_err(|_| storage("Radio LaunchAgents directory could not be created"))?;
        let stage = path.with_extension("plist.new");
        if fs::symlink_metadata(&stage).is_ok() {
            return Err(integrity(
                "Radio login autostart staging identity already exists",
            ));
        }
        let mut output = OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&stage)
            .map_err(|_| storage("Radio login autostart staging file could not be created"))?;
        let result = (|| {
            output
                .set_permissions(fs::Permissions::from_mode(0o600))
                .map_err(|_| storage("Radio login autostart permissions could not be set"))?;
            output
                .write_all(&render(executable)?)
                .and_then(|()| output.sync_all())
                .map_err(|_| storage("Radio login autostart could not be written"))?;
            drop(output);
            fs::hard_link(&stage, &path)
                .map_err(|_| storage("Radio login autostart could not be installed"))?;
            fs::remove_file(&stage)
                .map_err(|_| storage("Radio login autostart staging file could not be removed"))
        })();
        if result.is_err() {
            let _ = fs::remove_file(stage);
        }
        result
    }

    pub fn remove(executable: &Path) -> Result<(), RadioError> {
        match inspect(executable)? {
            LoginAutostartState::Absent => Ok(()),
            LoginAutostartState::Installed => fs::remove_file(launch_agent_path()?)
                .map_err(|_| storage("Radio login autostart could not be removed")),
        }
    }

    fn launch_agent_path() -> Result<PathBuf, RadioError> {
        dirs::home_dir()
            .map(|home| {
                home.join("Library/LaunchAgents")
                    .join(format!("{LABEL}.plist"))
            })
            .ok_or_else(|| storage("Radio login autostart home directory is unavailable"))
    }

    fn render(executable: &Path) -> Result<Vec<u8>, RadioError> {
        if !executable.is_absolute() {
            return Err(integrity(
                "Radio login autostart executable must be absolute",
            ));
        }
        let executable = executable
            .to_str()
            .ok_or_else(|| integrity("Radio login autostart executable path is invalid"))?;
        let executable = xml_escape(executable);
        Ok(format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n<plist version=\"1.0\">\n<dict>\n  <key>Label</key><string>{LABEL}</string>\n  <key>ProgramArguments</key>\n  <array><string>{executable}</string><string>radio</string><string>start</string></array>\n  <key>RunAtLoad</key><true/>\n</dict>\n</plist>\n"
        )
        .into_bytes())
    }

    fn xml_escape(value: &str) -> String {
        value
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
            .replace('"', "&quot;")
            .replace('\'', "&apos;")
    }
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
mod platform {
    use std::path::Path;

    use super::{LoginAutostartState, unsupported};
    use spacesuit_radio::RadioError;

    pub fn inspect(_executable: &Path) -> Result<LoginAutostartState, RadioError> {
        Ok(LoginAutostartState::Absent)
    }

    pub fn install(_executable: &Path) -> Result<(), RadioError> {
        Err(unsupported())
    }

    pub fn remove(_executable: &Path) -> Result<(), RadioError> {
        Ok(())
    }
}
