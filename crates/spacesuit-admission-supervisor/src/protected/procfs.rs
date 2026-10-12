//! Kernel identity of the supervisor's registered app-server child. Never read
//! other processes, process argv/environ, executable bytes or workspace files.
use spacesuit_admission_supervisor::{ProcessObservation, invalid};
use std::{
    fs::{self, File},
    io::{self, Read},
    os::unix::fs::MetadataExt,
    path::Path,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct Executable {
    pub device: u64,
    pub inode: u64,
}

impl Executable {
    pub(super) fn read(path: &Path) -> io::Result<Self> {
        let metadata = fs::metadata(path)?;
        if !metadata.is_file() {
            return Err(invalid());
        }
        Ok(Self {
            device: metadata.dev(),
            inode: metadata.ino(),
        })
    }
}

pub(super) struct RuntimeProcess {
    pub pid: u32,
    pub start_time_ticks: u64,
    pub executable: Executable,
    pub artifact: String,
    pub running: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Process {
    start: u64,
    zombie: bool,
}

fn bounded(path: &Path, maximum: usize) -> io::Result<String> {
    let mut contents = String::new();
    File::open(path)?
        .take(maximum as u64 + 1)
        .read_to_string(&mut contents)?;
    if contents.len() > maximum {
        return Err(invalid());
    }
    Ok(contents)
}

pub(super) use spacesuit_admission_supervisor::security_facts as security;

fn parse_stat(contents: &str, pid: u32) -> io::Result<Process> {
    let (number, _) = contents.split_once(" (").ok_or_else(invalid)?;
    let (_, tail) = contents.rsplit_once(") ").ok_or_else(invalid)?;
    let fields = tail.split_ascii_whitespace().collect::<Vec<_>>();
    let start = fields
        .get(19)
        .ok_or_else(invalid)?
        .parse::<u64>()
        .map_err(|_| invalid())?;
    if number.parse::<u32>().ok() != Some(pid) || start == 0 {
        return Err(invalid());
    }
    Ok(Process {
        start,
        zombie: fields.first() == Some(&"Z"),
    })
}

fn process(root: &Path, pid: u32) -> io::Result<Process> {
    parse_stat(
        &bounded(&root.join(pid.to_string()).join("stat"), 4096)?,
        pid,
    )
}

pub(super) fn process_start(root: &Path, pid: u32) -> io::Result<u64> {
    Ok(process(root, pid)?.start)
}

pub(super) fn inspect(
    root: &Path,
    runtime: Option<&RuntimeProcess>,
) -> (bool, Vec<ProcessObservation>) {
    let Some(runtime) = runtime.filter(|runtime| runtime.running) else {
        // The supervisor records absence only before spawning its child or
        // after receiving that child's exit event.
        return (true, Vec::new());
    };
    let result = (|| -> io::Result<ProcessObservation> {
        let before = process(root, runtime.pid)?;
        let executable = root.join(runtime.pid.to_string()).join("exe");
        if before.zombie
            || before.start != runtime.start_time_ticks
            || Executable::read(&executable)? != runtime.executable
            || process(root, runtime.pid)? != before
            || Executable::read(&executable)? != runtime.executable
        {
            return Err(invalid());
        }
        Ok(ProcessObservation {
            pid: runtime.pid,
            start_time_ticks: runtime.start_time_ticks,
            runtime_artifact_digest: runtime.artifact.clone(),
        })
    })();
    match result {
        Ok(process) => (true, vec![process]),
        Err(_) => (false, Vec::new()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use spacesuit_admission_supervisor::digest;
    use std::{os::unix::fs::symlink, path::PathBuf};

    struct Fixture(PathBuf);

    impl Fixture {
        fn new() -> Self {
            let mut nonce = [0; 16];
            getrandom::getrandom(&mut nonce).unwrap();
            let root =
                std::env::temp_dir().join(format!("spacesuit-proc-{}", &digest(&nonce)[7..39]));
            fs::create_dir(&root).unwrap();
            fs::write(root.join("runtime"), b"not executable content").unwrap();
            Self(root)
        }

        fn add(&self, pid: u32, start: u64, state: &str) {
            let root = self.0.join(pid.to_string());
            fs::create_dir(&root).unwrap();
            fs::write(root.join("stat"), stat(pid, start, state)).unwrap();
            symlink(self.0.join("runtime"), root.join("exe")).unwrap();
            // No argv/environ/content files exist. Reading them fails this
            // valid fixture instead of inadvertently supplying an answer.
        }

        fn runtime(&self) -> RuntimeProcess {
            RuntimeProcess {
                pid: 1,
                start_time_ticks: 41,
                executable: Executable::read(&self.0.join("runtime")).unwrap(),
                artifact: digest(b"qualified runtime"),
                running: true,
            }
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.0).unwrap();
        }
    }

    fn stat(pid: u32, start: u64, state: &str) -> String {
        let mut fields = vec![state.to_owned()];
        fields.extend(std::iter::repeat_n("0".to_owned(), 18));
        fields.push(start.to_string());
        format!("{pid} (a name (with) spaces)) {}\n", fields.join(" "))
    }

    #[test]
    fn process_identity_rejects_malformed_stat() {
        assert_eq!(parse_stat(&stat(41, 73, "R"), 41).unwrap().start, 73);
        assert!(parse_stat(&stat(41, 73, "R"), 42).is_err());
        assert!(parse_stat("41 (name) S 0 1", 41).is_err());
    }

    // TC-CON-BACKEND-KUBERNETES-001: only the registered child supplies identity.
    #[test]
    fn registered_process_observation_ignores_unrelated_executables() {
        let fixture = Fixture::new();
        fixture.add(1, 41, "S");
        fixture.add(2, 42, "S");
        fixture.add(3, 43, "S");
        fs::remove_file(fixture.0.join("3/exe")).unwrap();
        let runtime = fixture.runtime();
        assert_eq!(
            inspect(&fixture.0, Some(&runtime)),
            (
                true,
                vec![ProcessObservation {
                    pid: 1,
                    start_time_ticks: 41,
                    runtime_artifact_digest: runtime.artifact,
                }]
            )
        );
    }

    #[test]
    fn changed_or_unavailable_registered_process_is_incomplete() {
        let fixture = Fixture::new();
        fixture.add(1, 41, "S");
        let runtime = fixture.runtime();
        fs::write(fixture.0.join("1/stat"), stat(1, 42, "S")).unwrap();
        assert_eq!(inspect(&fixture.0, Some(&runtime)), (false, Vec::new()));
        fs::write(fixture.0.join("1/stat"), stat(1, 41, "Z")).unwrap();
        assert_eq!(inspect(&fixture.0, Some(&runtime)), (false, Vec::new()));
        fs::write(fixture.0.join("1/stat"), stat(1, 41, "S")).unwrap();
        fs::remove_file(fixture.0.join("1/exe")).unwrap();
        assert_eq!(inspect(&fixture.0, Some(&runtime)), (false, Vec::new()));
        fs::write(fixture.0.join("replacement"), b"different executable").unwrap();
        symlink(fixture.0.join("replacement"), fixture.0.join("1/exe")).unwrap();
        assert_eq!(inspect(&fixture.0, Some(&runtime)), (false, Vec::new()));
        fs::remove_file(fixture.0.join("1/stat")).unwrap();
        assert_eq!(inspect(&fixture.0, Some(&runtime)), (false, Vec::new()));
    }

    #[test]
    fn confirmed_exit_or_unstarted_runtime_reports_no_managed_process() {
        let fixture = Fixture::new();
        fixture.add(2, 42, "S");
        assert_eq!(inspect(&fixture.0, None), (true, Vec::new()));
        let mut runtime = fixture.runtime();
        runtime.running = false;
        assert_eq!(inspect(&fixture.0, Some(&runtime)), (true, Vec::new()));
    }

    #[test]
    fn security_observation_uses_kernel_identity_and_root_mapping() {
        let fixture = Fixture::new();
        let status = "Uid:\t1000\t1000\t1000\t1000\nGid:\t1000\t1000\t1000\t1000\nNoNewPrivs:\t0\nSeccomp:\t2\nCapEff:\t0\nCapPrm:\t0\nCapBnd:\t80000000\n";
        fs::write(fixture.0.join("status"), status).unwrap();
        fs::write(fixture.0.join("uid_map"), "0 1048576 65536\n").unwrap();
        let facts = security(&fixture.0).unwrap();
        assert!(facts.root_is_mapped);
        assert!(!facts.no_new_privileges);
        assert_eq!((facts.uid, facts.gid, facts.seccomp_mode), (1000, 1000, 2));
        assert_eq!(facts.bounding_capabilities, 1 << 31);
        fs::write(fixture.0.join("uid_map"), "0 0 4294967295\n").unwrap();
        assert!(!security(&fixture.0).unwrap().root_is_mapped);
        fs::write(
            fixture.0.join("status"),
            status.replace("Uid:\t1000", "Uid:\t0"),
        )
        .unwrap();
        assert!(security(&fixture.0).is_err());
    }
}
