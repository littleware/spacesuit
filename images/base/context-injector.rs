use std::{
    collections::{BTreeMap, BTreeSet},
    env, fs,
    fs::{File, OpenOptions},
    io::{self, Read, Write},
    os::unix::fs::{OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

const MAGIC: &[u8; 8] = b"SPCTX01\0";
// An older helper must reject inspection input rather than apply it.
const INSPECT_MAGIC: &[u8; 8] = b"SPCTXR1\0";
const MAX_FILES: usize = 64;
const MAX_FILE_BYTES: usize = 16 * 1024 * 1024;
const MAX_TOTAL_BYTES: usize = 32 * 1024 * 1024;
const MAX_AGENTS_BYTES: usize = 4 * 1024 * 1024;
const STATE_NAME: &str = "spacesuit-context.state";
const LOCK_NAME: &str = "spacesuit-context.lock";

struct InputFile {
    key: String,
    preferred_name: String,
    content: Vec<u8>,
}

#[derive(Clone)]
struct StateFile {
    order: usize,
    key: String,
    target: String,
    content_hash: String,
}

struct State {
    nonce: String,
    agents_existed: bool,
    agents_tracked: bool,
    agents_skip_before: bool,
    agents_mode: u32,
    authored_hash: String,
    files: Vec<StateFile>,
}

struct LockGuard {
    path: PathBuf,
}

impl Drop for LockGuard {
    fn drop(&mut self) {
        let _ = fs::remove_file(self.path.join("owner"));
        let _ = fs::remove_dir(&self.path);
    }
}

fn main() {
    if run().is_err() {
        eprintln!("spacesuit context injection failed");
        std::process::exit(74);
    }
}

fn run() -> io::Result<()> {
    let mut args = env::args_os().skip(1);
    let first = args.next().ok_or_else(invalid)?;
    let inspect_only = first == "--inspect";
    let workspace = PathBuf::from(if inspect_only {
        args.next().ok_or_else(invalid)?
    } else {
        first
    });
    if args.next().is_some() {
        return Err(invalid());
    }
    let workspace = fs::canonicalize(workspace)?;
    require_directory(&workspace)?;
    let git_dir = discover_git_dir(&workspace)?;
    let info = git_dir.join("info");
    if inspect_only {
        let input = read_input(io::stdin().lock(), INSPECT_MAGIC)?;
        return inspect(&workspace, &info, &input);
    }
    if info.exists() {
        require_directory(&info)?;
    } else {
        fs::create_dir(&info)?;
        fs::set_permissions(&info, fs::Permissions::from_mode(0o700))?;
    }
    let _lock = acquire_lock(&info)?;
    let input = read_input(io::stdin().lock(), MAGIC)?;
    apply(&workspace, &info, input)
}

/// Observe the existing transaction state and its exact outputs without a lock,
/// staging file, Git index update or republishing generated content.
fn inspect(workspace: &Path, info: &Path, input: &[InputFile]) -> io::Result<()> {
    if !info.exists() {
        reject_link(info)?;
        return if input.is_empty() {
            Ok(())
        } else {
            Err(invalid())
        };
    }
    require_directory(info)?;
    let lock = info.join(LOCK_NAME);
    reject_link(&lock)?;
    if lock.exists() {
        return Err(io::Error::new(io::ErrorKind::WouldBlock, "busy"));
    }
    let state_path = info.join(STATE_NAME);
    if !state_path.exists() {
        reject_link(&state_path)?;
        return if input.is_empty() {
            Ok(())
        } else {
            Err(invalid())
        };
    }
    let bytes = read_bounded_or_empty(&state_path, 64 * 1024)?;
    let state = parse_state(std::str::from_utf8(&bytes).map_err(|_| invalid())?)?;
    if input.len() != state.files.len() {
        return Err(invalid());
    }
    validate_old_targets(workspace, &state)?;
    let mut keys = BTreeSet::new();
    for (selected, recorded) in input.iter().zip(&state.files) {
        if !keys.insert(&selected.key)
            || selected.key != recorded.key
            || git_hash_bytes(workspace, &selected.content)? != recorded.content_hash
            || fs::symlink_metadata(workspace.join(&recorded.target))?
                .permissions()
                .mode()
                & 0o777
                != 0o600
        {
            return Err(invalid());
        }
    }
    let agents = read_bounded_or_empty(&workspace.join("AGENTS.md"), MAX_AGENTS_BYTES)?;
    if !agents.starts_with(&reference_prefix(&state.files))
        || (state.agents_tracked && !git_path_is_skip_worktree(workspace, "AGENTS.md")?)
    {
        return Err(invalid());
    }
    let exclude = read_bounded_or_empty(&info.join("exclude"), 1024 * 1024)?;
    find_once(&exclude, &append_exclude_block(Vec::new(), &state))?;
    for file in &state.files {
        println!("{}\t{}\t{}", file.key, file.target, file.content_hash);
    }
    Ok(())
}

fn apply(workspace: &Path, info: &Path, input: Vec<InputFile>) -> io::Result<()> {
    let state_path = info.join(STATE_NAME);
    let old_state = if state_path.exists() {
        require_regular(&state_path)?;
        Some(parse_state(&fs::read_to_string(&state_path)?)?)
    } else {
        None
    };
    if input.is_empty() && old_state.is_none() {
        return Ok(());
    }
    let agents_path = workspace.join("AGENTS.md");
    reject_link(&agents_path)?;

    let (mut authored, agents_existed, agents_tracked, agents_skip_before, agents_mode, nonce) =
        if let Some(state) = old_state.as_ref() {
            validate_old_targets(workspace, state)?;
            let current = read_bounded_or_empty(&agents_path, MAX_AGENTS_BYTES)?;
            let prefix = reference_prefix(&state.files);
            let authored = if current.starts_with(&prefix) {
                current[prefix.len()..].to_vec()
            } else if git_hash_bytes(workspace, &current)? == state.authored_hash {
                current
            } else {
                return Err(invalid());
            };
            (
                authored,
                state.agents_existed,
                state.agents_tracked,
                state.agents_skip_before,
                state.agents_mode,
                state.nonce.clone(),
            )
        } else {
            let existed = agents_path.exists();
            let authored = read_bounded_or_empty(&agents_path, MAX_AGENTS_BYTES)?;
            let tracked = git_path_is_tracked(workspace, "AGENTS.md")?;
            let skip = tracked && git_path_is_skip_worktree(workspace, "AGENTS.md")?;
            let mode = if existed {
                fs::symlink_metadata(&agents_path)?.permissions().mode() & 0o777
            } else {
                0o644
            };
            (authored, existed, tracked, skip, mode, random_hex(16)?)
        };

    let mut keys = BTreeSet::new();
    if input.iter().any(|file| !keys.insert(file.key.clone())) {
        return Err(invalid());
    }

    let old_by_key = old_state
        .as_ref()
        .map(|state| {
            state
                .files
                .iter()
                .map(|file| (file.key.clone(), file.clone()))
                .collect::<BTreeMap<_, _>>()
        })
        .unwrap_or_default();
    let stage = create_stage(info)?;
    let mut reserved = Vec::new();
    let result = (|| {
        let mut files = Vec::with_capacity(input.len());
        for (order, selected) in input.iter().enumerate() {
            let target = if let Some(existing) = old_by_key.get(&selected.key) {
                existing.target.clone()
            } else {
                let target = reserve_target(workspace, &selected.preferred_name)?;
                reserved.push(target.clone());
                target
            };
            let staged = stage.join(order.to_string());
            write_new_file(&staged, &selected.content, 0o600)?;
            files.push(StateFile {
                order,
                key: selected.key.clone(),
                target,
                content_hash: git_hash_bytes(workspace, &selected.content)?,
            });
        }

        let authored_hash = git_hash_bytes(workspace, &authored)?;
        let new_state = State {
            nonce: nonce.clone(),
            agents_existed,
            agents_tracked,
            agents_skip_before,
            agents_mode,
            authored_hash,
            files,
        };
        let exclude_path = info.join("exclude");
        reject_link(&exclude_path)?;
        let current_exclude = read_bounded_or_empty(&exclude_path, 1024 * 1024)?;
        let without_old_block = match old_state.as_ref() {
            Some(state) => remove_exclude_block(&current_exclude, &state.nonce)?,
            None => current_exclude,
        };
        let new_exclude = if new_state.files.is_empty() {
            without_old_block
        } else {
            append_exclude_block(without_old_block, &new_state)
        };

        for file in &new_state.files {
            let staged = stage.join(file.order.to_string());
            let target = workspace.join(&file.target);
            reject_link(&target)?;
            fs::rename(staged, target)?;
        }

        let new_prefix = reference_prefix(&new_state.files);
        let mut effective_agents = Vec::with_capacity(new_prefix.len() + authored.len());
        effective_agents.extend_from_slice(&new_prefix);
        effective_agents.append(&mut authored);
        if new_state.files.is_empty() && !agents_existed && effective_agents.is_empty() {
            if agents_path.exists() {
                require_regular(&agents_path)?;
                fs::remove_file(&agents_path)?;
            }
        } else {
            write_atomic(&agents_path, &effective_agents, agents_mode, &nonce)?;
        }
        write_atomic(&exclude_path, &new_exclude, 0o600, &nonce)?;

        if agents_tracked && !agents_skip_before && !new_state.files.is_empty() {
            git_update_skip(workspace, true)?;
        }

        if let Some(state) = old_state.as_ref() {
            let retained = new_state
                .files
                .iter()
                .map(|file| file.target.as_str())
                .collect::<BTreeSet<_>>();
            for file in &state.files {
                if !retained.contains(file.target.as_str()) {
                    remove_owned_target(workspace, file)?;
                }
            }
        }

        if new_state.files.is_empty() {
            if agents_tracked && !agents_skip_before {
                git_update_skip(workspace, false)?;
            }
            if state_path.exists() {
                require_regular(&state_path)?;
                fs::remove_file(&state_path)?;
            }
        } else {
            write_atomic(
                &state_path,
                serialize_state(&new_state).as_bytes(),
                0o600,
                &nonce,
            )?;
            for file in &new_state.files {
                println!("{}\t{}\t{}", file.key, file.target, file.content_hash);
            }
        }
        Ok(())
    })();

    if result.is_err() {
        for target in reserved {
            let path = workspace.join(target);
            if path.exists()
                && require_regular(&path).is_ok()
                && fs::metadata(&path).is_ok_and(|m| m.len() == 0)
            {
                let _ = fs::remove_file(path);
            }
        }
    }
    let _ = fs::remove_dir_all(stage);
    result
}

fn discover_git_dir(workspace: &Path) -> io::Result<PathBuf> {
    let output = git(workspace, &["rev-parse", "--absolute-git-dir"], None)?;
    let text = std::str::from_utf8(&output).map_err(|_| invalid())?.trim();
    let discovered = fs::canonicalize(text)?;
    let expected = fs::canonicalize(workspace.join(".git"))?;
    if discovered != expected {
        return Err(invalid());
    }
    require_directory(&discovered)?;
    Ok(discovered)
}

fn acquire_lock(info: &Path) -> io::Result<LockGuard> {
    let path = info.join(LOCK_NAME);
    for _ in 0..2 {
        match fs::create_dir(&path) {
            Ok(()) => {
                fs::set_permissions(&path, fs::Permissions::from_mode(0o700))?;
                fs::write(path.join("owner"), std::process::id().to_string())?;
                return Ok(LockGuard { path });
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                let owner_path = path.join("owner");
                let owner = fs::read_to_string(&owner_path)?;
                let pid = owner.trim().parse::<u32>().map_err(|_| invalid())?;
                if Path::new("/proc").join(pid.to_string()).exists() {
                    return Err(io::Error::new(io::ErrorKind::WouldBlock, "busy"));
                }
                fs::remove_file(owner_path)?;
                fs::remove_dir(&path)?;
            }
            Err(error) => return Err(error),
        }
    }
    Err(io::Error::new(io::ErrorKind::WouldBlock, "busy"))
}

fn read_input(mut reader: impl Read, expected_magic: &[u8; 8]) -> io::Result<Vec<InputFile>> {
    let mut magic = [0_u8; 8];
    reader.read_exact(&mut magic)?;
    if &magic != expected_magic {
        return Err(invalid());
    }
    let count = read_u32(&mut reader)? as usize;
    if count > MAX_FILES {
        return Err(invalid());
    }
    let mut total = 0_usize;
    let mut files = Vec::with_capacity(count);
    for _ in 0..count {
        let key = read_text(&mut reader, 64)?;
        let preferred_name = read_text(&mut reader, 128)?;
        let length = read_u32(&mut reader)? as usize;
        if length > MAX_FILE_BYTES || total.saturating_add(length) > MAX_TOTAL_BYTES {
            return Err(invalid());
        }
        let mut content = vec![0_u8; length];
        reader.read_exact(&mut content)?;
        total += length;
        if !valid_hex(&key, 64) || !safe_component(&preferred_name) {
            return Err(invalid());
        }
        files.push(InputFile {
            key,
            preferred_name,
            content,
        });
    }
    let mut trailing = [0_u8; 1];
    if reader.read(&mut trailing)? != 0 {
        return Err(invalid());
    }
    Ok(files)
}

fn read_u32(reader: &mut impl Read) -> io::Result<u32> {
    let mut bytes = [0_u8; 4];
    reader.read_exact(&mut bytes)?;
    Ok(u32::from_be_bytes(bytes))
}

fn read_text(reader: &mut impl Read, maximum: usize) -> io::Result<String> {
    let length = read_u32(reader)? as usize;
    if length == 0 || length > maximum {
        return Err(invalid());
    }
    let mut bytes = vec![0_u8; length];
    reader.read_exact(&mut bytes)?;
    String::from_utf8(bytes).map_err(|_| invalid())
}

fn parse_state(text: &str) -> io::Result<State> {
    let mut lines = text.lines();
    if lines.next() != Some("version\t1") {
        return Err(invalid());
    }
    let nonce = field(lines.next(), "nonce")?;
    if !valid_hex(&nonce, 32) {
        return Err(invalid());
    }
    let agents = lines.next().ok_or_else(invalid)?;
    let fields = agents.split('\t').collect::<Vec<_>>();
    if fields.len() != 7 || fields[0] != "agents" {
        return Err(invalid());
    }
    let agents_existed = parse_bool(fields[1])?;
    let agents_tracked = parse_bool(fields[2])?;
    let agents_skip_before = parse_bool(fields[3])?;
    let agents_mode = u32::from_str_radix(fields[4], 8).map_err(|_| invalid())?;
    if agents_mode > 0o777 || !valid_git_hash(fields[5]) || fields[6] != "reserved" {
        return Err(invalid());
    }
    let authored_hash = fields[5].to_owned();
    let mut files = Vec::new();
    for line in lines {
        let fields = line.split('\t').collect::<Vec<_>>();
        if fields.len() != 6 || fields[0] != "file" {
            return Err(invalid());
        }
        let order = fields[1].parse::<usize>().map_err(|_| invalid())?;
        if order != files.len()
            || !valid_hex(fields[2], 64)
            || !safe_component(fields[3])
            || !valid_git_hash(fields[4])
            || fields[5] != "owned"
        {
            return Err(invalid());
        }
        files.push(StateFile {
            order,
            key: fields[2].to_owned(),
            target: fields[3].to_owned(),
            content_hash: fields[4].to_owned(),
        });
    }
    if files.is_empty() || files.len() > MAX_FILES {
        return Err(invalid());
    }
    Ok(State {
        nonce,
        agents_existed,
        agents_tracked,
        agents_skip_before,
        agents_mode,
        authored_hash,
        files,
    })
}

fn serialize_state(state: &State) -> String {
    let mut text = format!(
        "version\t1\nnonce\t{}\nagents\t{}\t{}\t{}\t{:o}\t{}\treserved\n",
        state.nonce,
        u8::from(state.agents_existed),
        u8::from(state.agents_tracked),
        u8::from(state.agents_skip_before),
        state.agents_mode,
        state.authored_hash,
    );
    for file in &state.files {
        text.push_str(&format!(
            "file\t{}\t{}\t{}\t{}\towned\n",
            file.order, file.key, file.target, file.content_hash
        ));
    }
    text
}

fn validate_old_targets(workspace: &Path, state: &State) -> io::Result<()> {
    let mut names = BTreeSet::new();
    for file in &state.files {
        if !names.insert(file.target.as_str()) {
            return Err(invalid());
        }
        let path = workspace.join(&file.target);
        require_regular(&path)?;
        if git_path_is_tracked(workspace, &file.target)?
            || git_hash_file(workspace, &file.target)? != file.content_hash
        {
            return Err(invalid());
        }
    }
    Ok(())
}

fn reserve_target(workspace: &Path, preferred_name: &str) -> io::Result<String> {
    let (stem, extension) = split_name(preferred_name);
    for _ in 0..128 {
        let suffix = random_hex(16)?;
        let candidate = if extension.is_empty() {
            format!("{stem}-{suffix}")
        } else {
            format!("{stem}-{suffix}.{extension}")
        };
        if candidate.len() > 240 || git_path_is_tracked(workspace, &candidate)? {
            continue;
        }
        let path = workspace.join(&candidate);
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&path)
        {
            Ok(file) => {
                file.sync_all()?;
                return Ok(candidate);
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    }
    Err(io::Error::new(io::ErrorKind::AlreadyExists, "collision"))
}

fn split_name(name: &str) -> (&str, &str) {
    name.rsplit_once('.')
        .filter(|(stem, extension)| !stem.is_empty() && !extension.is_empty())
        .unwrap_or((name, ""))
}

fn reference_prefix(files: &[StateFile]) -> Vec<u8> {
    if files.is_empty() {
        return Vec::new();
    }
    let mut prefix = Vec::new();
    for file in files {
        prefix.extend_from_slice(b"@");
        prefix.extend_from_slice(file.target.as_bytes());
        prefix.push(b'\n');
    }
    prefix.push(b'\n');
    prefix
}

fn append_exclude_block(mut existing: Vec<u8>, state: &State) -> Vec<u8> {
    if !existing.is_empty() && !existing.ends_with(b"\n") {
        existing.push(b'\n');
    }
    existing.extend_from_slice(format!("# spacesuit-context:{}:begin\n", state.nonce).as_bytes());
    existing.extend_from_slice(b"/AGENTS.md\n");
    for file in &state.files {
        existing.extend_from_slice(format!("/{}\n", file.target).as_bytes());
    }
    existing.extend_from_slice(format!("# spacesuit-context:{}:end\n", state.nonce).as_bytes());
    existing
}

fn remove_exclude_block(existing: &[u8], nonce: &str) -> io::Result<Vec<u8>> {
    let begin = format!("# spacesuit-context:{nonce}:begin\n").into_bytes();
    let end = format!("# spacesuit-context:{nonce}:end\n").into_bytes();
    let start = find_once(existing, &begin)?;
    let end_relative = find_once(&existing[start + begin.len()..], &end)?;
    let finish = start + begin.len() + end_relative + end.len();
    let mut output = Vec::with_capacity(existing.len() - (finish - start));
    output.extend_from_slice(&existing[..start]);
    output.extend_from_slice(&existing[finish..]);
    Ok(output)
}

fn find_once(haystack: &[u8], needle: &[u8]) -> io::Result<usize> {
    let matches = haystack
        .windows(needle.len())
        .enumerate()
        .filter_map(|(index, value)| (value == needle).then_some(index))
        .collect::<Vec<_>>();
    if matches.len() == 1 {
        Ok(matches[0])
    } else {
        Err(invalid())
    }
}

fn remove_owned_target(workspace: &Path, file: &StateFile) -> io::Result<()> {
    let path = workspace.join(&file.target);
    require_regular(&path)?;
    if git_path_is_tracked(workspace, &file.target)?
        || git_hash_file(workspace, &file.target)? != file.content_hash
    {
        return Err(invalid());
    }
    fs::remove_file(path)
}

fn git_path_is_tracked(workspace: &Path, path: &str) -> io::Result<bool> {
    let status = Command::new("git")
        .current_dir(workspace)
        .args(["ls-files", "--error-unmatch", "--", path])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()?;
    match status.code() {
        Some(0) => Ok(true),
        Some(1) => Ok(false),
        _ => Err(invalid()),
    }
}

fn git_path_is_skip_worktree(workspace: &Path, path: &str) -> io::Result<bool> {
    let output = git(workspace, &["ls-files", "-v", "--", path], None)?;
    Ok(output.starts_with(b"S "))
}

fn git_update_skip(workspace: &Path, skip: bool) -> io::Result<()> {
    let option = if skip {
        "--skip-worktree"
    } else {
        "--no-skip-worktree"
    };
    let _ = git(
        workspace,
        &["update-index", option, "--", "AGENTS.md"],
        None,
    )?;
    Ok(())
}

fn git_hash_bytes(workspace: &Path, bytes: &[u8]) -> io::Result<String> {
    let output = git(workspace, &["hash-object", "--stdin"], Some(bytes))?;
    parse_git_hash(&output)
}

fn git_hash_file(workspace: &Path, path: &str) -> io::Result<String> {
    let output = git(
        workspace,
        &["hash-object", "--no-filters", "--", path],
        None,
    )?;
    parse_git_hash(&output)
}

fn parse_git_hash(bytes: &[u8]) -> io::Result<String> {
    let text = std::str::from_utf8(bytes).map_err(|_| invalid())?.trim();
    if valid_git_hash(text) {
        Ok(text.to_owned())
    } else {
        Err(invalid())
    }
}

fn git(workspace: &Path, arguments: &[&str], input: Option<&[u8]>) -> io::Result<Vec<u8>> {
    let mut child = Command::new("git")
        .current_dir(workspace)
        .args(arguments)
        .stdin(if input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    if let Some(input) = input {
        child.stdin.take().ok_or_else(invalid)?.write_all(input)?;
    }
    let output = child.wait_with_output()?;
    if output.status.success() {
        Ok(output.stdout)
    } else {
        Err(invalid())
    }
}

fn create_stage(info: &Path) -> io::Result<PathBuf> {
    for _ in 0..32 {
        let stage = info.join(format!(".spacesuit-context-stage-{}", random_hex(8)?));
        match fs::create_dir(&stage) {
            Ok(()) => {
                fs::set_permissions(&stage, fs::Permissions::from_mode(0o700))?;
                return Ok(stage);
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    }
    Err(io::Error::new(io::ErrorKind::AlreadyExists, "collision"))
}

fn write_atomic(path: &Path, bytes: &[u8], mode: u32, nonce: &str) -> io::Result<()> {
    reject_link(path)?;
    let parent = path.parent().ok_or_else(invalid)?;
    require_directory(parent)?;
    let stage = parent.join(format!(".spacesuit-write-{nonce}-{}", random_hex(8)?));
    let result = (|| {
        write_new_file(&stage, bytes, mode)?;
        fs::rename(&stage, path)?;
        Ok(())
    })();
    let _ = fs::remove_file(stage);
    result
}

fn write_new_file(path: &Path, bytes: &[u8], mode: u32) -> io::Result<()> {
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(mode)
        .open(path)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    fs::set_permissions(path, fs::Permissions::from_mode(mode))
}

fn read_bounded_or_empty(path: &Path, maximum: usize) -> io::Result<Vec<u8>> {
    match fs::symlink_metadata(path) {
        Ok(metadata) => {
            if !metadata.is_file() || metadata.len() > maximum as u64 {
                return Err(invalid());
            }
            let mut bytes = Vec::with_capacity(metadata.len() as usize);
            File::open(path)?
                .take(maximum as u64 + 1)
                .read_to_end(&mut bytes)?;
            if bytes.len() > maximum {
                Err(invalid())
            } else {
                Ok(bytes)
            }
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(error) => Err(error),
    }
}

fn require_directory(path: &Path) -> io::Result<()> {
    let metadata = fs::symlink_metadata(path)?;
    if metadata.is_dir() && !metadata.file_type().is_symlink() {
        Ok(())
    } else {
        Err(invalid())
    }
}

fn require_regular(path: &Path) -> io::Result<()> {
    let metadata = fs::symlink_metadata(path)?;
    if metadata.is_file() && !metadata.file_type().is_symlink() {
        Ok(())
    } else {
        Err(invalid())
    }
}

fn reject_link(path: &Path) -> io::Result<()> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.file_type().is_symlink() => Err(invalid()),
        Ok(_) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
    }
}

fn random_hex(bytes: usize) -> io::Result<String> {
    let mut random = vec![0_u8; bytes];
    File::open("/dev/urandom")?.read_exact(&mut random)?;
    let mut text = String::with_capacity(bytes * 2);
    for byte in random {
        use std::fmt::Write as _;
        write!(&mut text, "{byte:02x}").map_err(|_| invalid())?;
    }
    Ok(text)
}

fn safe_component(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 240
        && value != "."
        && value != ".."
        && !value.starts_with('.')
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
}

fn valid_hex(value: &str, length: usize) -> bool {
    value.len() == length
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

fn valid_git_hash(value: &str) -> bool {
    matches!(value.len(), 40 | 64)
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

fn parse_bool(value: &str) -> io::Result<bool> {
    match value {
        "0" => Ok(false),
        "1" => Ok(true),
        _ => Err(invalid()),
    }
}

fn field(line: Option<&str>, name: &str) -> io::Result<String> {
    let line = line.ok_or_else(invalid)?;
    line.strip_prefix(name)
        .and_then(|value| value.strip_prefix('\t'))
        .filter(|value| !value.contains('\t'))
        .map(str::to_owned)
        .ok_or_else(invalid)
}

fn invalid() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "invalid context state")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::MetadataExt;

    // TC-INT-HOST-CONTROL-001 I03: inspection cannot become another write when
    // the prior provider result was lost or the user subsequently edited files.
    #[test]
    fn inspection_preserves_outputs_and_rejects_incomplete_or_changed_state() {
        struct Fixture(PathBuf);
        impl Drop for Fixture {
            fn drop(&mut self) {
                let _ = fs::remove_dir_all(&self.0);
            }
        }
        let root = env::temp_dir().join(format!(
            "spacesuit-context-inspect-{}",
            random_hex(16).unwrap()
        ));
        fs::create_dir(&root).unwrap();
        let fixture = Fixture(root);
        let workspace = &fixture.0;
        git(workspace, &["init", "--quiet"], None).unwrap();
        fs::write(workspace.join("AGENTS.md"), b"Authored instructions\n").unwrap();
        git(workspace, &["add", "AGENTS.md"], None).unwrap();
        let info = workspace.join(".git/info");
        let input = || {
            vec![InputFile {
                key: "a".repeat(64),
                preferred_name: "context.md".into(),
                content: b"Selected context\n".to_vec(),
            }]
        };
        let absent = info.join("not-created");
        assert!(inspect(workspace, &absent, &[]).is_ok());
        assert!(!absent.exists());
        assert!(inspect(workspace, &info, &input()).is_err());
        apply(workspace, &info, input()).unwrap();
        let state_path = info.join(STATE_NAME);
        let state = parse_state(&fs::read_to_string(&state_path).unwrap()).unwrap();
        let target = workspace.join(&state.files[0].target);
        let agents_path = workspace.join("AGENTS.md");
        let mut authored = fs::read(&agents_path).unwrap();
        authored.extend_from_slice(b"Later authored edit\n");
        fs::write(&agents_path, &authored).unwrap();
        let paths = [&state_path, &target, &agents_path, &info.join("exclude")];
        let snapshot = || {
            paths
                .iter()
                .map(|path| (fs::read(path).unwrap(), fs::metadata(path).unwrap().ino()))
                .collect::<Vec<_>>()
        };
        let before = snapshot();
        inspect(workspace, &info, &input()).unwrap();
        assert_eq!(snapshot(), before);
        let mut changed = input();
        changed[0].content = b"Different publication".to_vec();
        assert!(inspect(workspace, &info, &changed).is_err());
        assert_eq!(snapshot(), before);

        fs::write(&target, b"User edit").unwrap();
        let edited = snapshot();
        assert!(inspect(workspace, &info, &input()).is_err());
        assert_eq!(snapshot(), edited);
        fs::write(&target, b"Selected context\n").unwrap();
        let saved_state = info.join("saved-state");
        fs::rename(&state_path, &saved_state).unwrap();
        assert!(inspect(workspace, &info, &input()).is_err());
        assert!(!state_path.exists());
        fs::write(&state_path, b"").unwrap();
        assert!(inspect(workspace, &info, &[]).is_err());
        fs::remove_file(&state_path).unwrap();
        fs::rename(saved_state, &state_path).unwrap();
        fs::create_dir(info.join(LOCK_NAME)).unwrap();
        assert!(inspect(workspace, &info, &input()).is_err());
        assert!(info.join(LOCK_NAME).exists());
    }

    #[test]
    fn inspection_input_cannot_be_accepted_as_publication() {
        let mut input = INSPECT_MAGIC.to_vec();
        input.extend_from_slice(&0_u32.to_be_bytes());
        assert!(read_input(input.as_slice(), INSPECT_MAGIC)
            .unwrap()
            .is_empty());
        assert!(read_input(input.as_slice(), MAGIC).is_err());
    }
}
