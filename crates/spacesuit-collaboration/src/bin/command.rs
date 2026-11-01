use spacesuit_collaboration_protocol::communication::*;
use spacesuit_collaboration_protocol::{Error, nonce};
use std::{
    env, fs,
    io::{self, Read, Write},
    path::Path,
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

fn main() {
    if let Err(error) = run() {
        eprintln!("{error}");
        std::process::exit(1);
    }
}
fn run() -> Result<(), Error> {
    let args: Vec<_> = env::args().skip(1).take(3).collect();
    match args.as_slice() {
        [operation, token] if operation == "request" => request(token),
        [operation, call] if operation == "result" && nonce(call) => result(call),
        _ => Err(Error::Invalid),
    }
}
fn now() -> Result<u64, Error> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .map_err(|_| Error::Unavailable)
}
fn line(value: &str) -> Result<(), Error> {
    let mut output = io::stdout().lock();
    writeln!(output, "{value}")
        .and_then(|()| output.flush())
        .map_err(|_| Error::Unavailable)
}
fn record(value: &impl serde::Serialize) -> Result<(), Error> {
    line(&String::from_utf8(canonical(value)?).map_err(|_| Error::Invalid)?)
}
fn request(token: &str) -> Result<(), Error> {
    let request = Request::decode(token)?;
    let request_digest = request.digest()?;
    let mut random = [0_u8; 16];
    getrandom::getrandom(&mut random).map_err(|_| Error::Unavailable)?;
    let call_id: String = random.iter().map(|v| format!("{v:02x}")).collect();
    let path = owned_file_path(&call_id, false)?;
    let ready = readiness(&call_id, &request_digest)?;
    let deadline = Instant::now() + Duration::from_secs(10);
    for _ in 0..40 {
        if Instant::now() >= deadline {
            break;
        }
        line(&ready)?;
        if let Some(bytes) = read_owned(&path, 1024)? {
            let challenge: Challenge =
                serde_json::from_slice(&bytes).map_err(|_| Error::Invalid)?;
            challenge.validate()?;
            let current = now()?;
            if challenge.call_id != call_id
                || challenge.request_digest != request_digest
                || challenge.expires_at <= current
                || challenge.expires_at > current.saturating_add(MAX_CONTEXT_SECONDS)
                || canonical(&challenge)? != bytes
            {
                return Err(Error::Conflict);
            }
            line(&challenge.confirmation()?)?;
            return record(&challenge.ticket());
        }
        thread::sleep(
            Duration::from_millis(250).min(deadline.saturating_duration_since(Instant::now())),
        );
    }
    Err(Error::Unavailable)
}
fn result(call_id: &str) -> Result<(), Error> {
    let path = owned_file_path(call_id, true)?;
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        if let Some(bytes) = read_owned(&path, MAX_RESULT)? {
            let result: ToolResult = serde_json::from_slice(&bytes).map_err(|_| Error::Invalid)?;
            result.validate(call_id, now()?)?;
            if canonical(&result)? != bytes {
                return Err(Error::Conflict);
            }
            return record(&result);
        }
        if Instant::now() >= deadline {
            return record(&ToolResult {
                kind: RecordKind::ToolResult,
                version: VERSION,
                call_id: call_id.to_owned(),
                expires_at: now()?.saturating_add(1),
                result: Outcome::error(ErrorCode::OutcomeUnknown),
            });
        }
        thread::sleep(
            Duration::from_millis(100).min(deadline.saturating_duration_since(Instant::now())),
        );
    }
}
fn read_owned(path: &Path, maximum: usize) -> Result<Option<Vec<u8>>, Error> {
    let root = path.parent().ok_or(Error::Invalid)?;
    // Validate every ancestor before trusting the controller-derived inbox.
    for ancestor in root.ancestors() {
        let metadata = match fs::symlink_metadata(ancestor) {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(_) => return Err(Error::Unavailable),
        };
        if !metadata.is_dir() || metadata.file_type().is_symlink() {
            return Err(Error::Authority);
        }
    }
    let owner = fs::metadata(root).map_err(|_| Error::Unavailable)?;
    let before = match fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err(Error::Unavailable),
    };
    if !before.is_file()
        || before.file_type().is_symlink()
        || before.len() == 0
        || before.len() > maximum as u64
    {
        return Err(Error::Invalid);
    }
    let mut file = fs::File::open(path).map_err(|_| Error::Unavailable)?;
    let opened = file.metadata().map_err(|_| Error::Unavailable)?;
    if !same_file(&before, &opened, &owner) {
        return Err(Error::Conflict);
    }
    let mut bytes = Vec::with_capacity(before.len() as usize);
    (&mut file)
        .take(maximum as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| Error::Unavailable)?;
    let after = file.metadata().map_err(|_| Error::Unavailable)?;
    let current = fs::symlink_metadata(path).map_err(|_| Error::Unavailable)?;
    if bytes.len() as u64 != before.len()
        || !same_file(&before, &after, &owner)
        || !same_file(&before, &current, &owner)
    {
        return Err(Error::Conflict);
    }
    Ok(Some(bytes))
}
fn same_file(first: &fs::Metadata, second: &fs::Metadata, owner: &fs::Metadata) -> bool {
    if !second.is_file()
        || second.file_type().is_symlink()
        || first.len() != second.len()
        || first.modified().ok() != second.modified().ok()
    {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        first.dev() == second.dev()
            && first.ino() == second.ino()
            && first.uid() == owner.uid()
            && second.uid() == owner.uid()
            && first.nlink() == 1
            && second.nlink() == 1
            && first.mode() & 0o777 == 0o400
            && second.mode() & 0o777 == 0o400
    }
    #[cfg(not(unix))]
    {
        let _ = owner;
        false
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::{PermissionsExt, symlink};

    struct Fixture(std::path::PathBuf);
    impl Fixture {
        fn new() -> Self {
            let mut random = [0u8; 16];
            getrandom::getrandom(&mut random).unwrap();
            let name: String = random.iter().map(|v| format!("{v:02x}")).collect();
            let root = std::env::temp_dir().join(format!("spacesuit-helper-{name}"));
            fs::create_dir(&root).unwrap();
            fs::set_permissions(&root, fs::Permissions::from_mode(0o700)).unwrap();
            Self(fs::canonicalize(root).unwrap())
        }
        fn write(&self, name: &str, content: &[u8]) -> std::path::PathBuf {
            let path = self.0.join(name);
            fs::write(&path, content).unwrap();
            fs::set_permissions(&path, fs::Permissions::from_mode(0o400)).unwrap();
            path
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.0).unwrap();
        }
    }

    #[test]
    fn challenge_can_arrive_later_but_owned_files_must_be_private_and_bounded() {
        let fixture = Fixture::new();
        assert_eq!(
            read_owned(&fixture.0.join("not-created").join("challenge"), 1024).unwrap(),
            None
        );
        let path = fixture.write("challenge", b"confirmed");
        assert_eq!(read_owned(&path, 1024).unwrap().unwrap(), b"confirmed");
        assert_eq!(read_owned(&path, 4), Err(Error::Invalid));
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
        assert_eq!(read_owned(&path, 1024), Err(Error::Conflict));
    }

    #[test]
    fn linked_file_or_ancestor_cannot_supply_a_challenge_or_result() {
        let fixture = Fixture::new();
        let path = fixture.write("result", b"confirmed");
        let linked = fixture.0.join("linked");
        fs::hard_link(&path, &linked).unwrap();
        assert_eq!(read_owned(&path, 1024), Err(Error::Conflict));
        fs::remove_file(&linked).unwrap();
        symlink(&path, &linked).unwrap();
        assert_eq!(read_owned(&linked, 1024), Err(Error::Invalid));
        fs::remove_file(&linked).unwrap();
        symlink(&fixture.0, &linked).unwrap();
        assert_eq!(
            read_owned(&linked.join("result"), 1024),
            Err(Error::Authority)
        );
    }

    #[test]
    fn typed_results_reject_wrong_calls_expiry_and_extra_fields() {
        let current = now().unwrap();
        let result = ToolResult {
            kind: RecordKind::ToolResult,
            version: VERSION,
            call_id: "1".repeat(32),
            expires_at: current + MAX_CONTEXT_SECONDS,
            result: Outcome::error(ErrorCode::OutcomeUnknown),
        };
        result.validate(&"1".repeat(32), current).unwrap();
        assert!(result.validate(&"2".repeat(32), current).is_err());
        assert!(result.validate(&"1".repeat(32), result.expires_at).is_err());
        let mut value = serde_json::to_value(result).unwrap();
        value["input"] = serde_json::json!("unauthorized");
        assert!(serde_json::from_value::<ToolResult>(value).is_err());
    }
}
