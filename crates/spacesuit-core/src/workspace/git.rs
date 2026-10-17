//! One repository-local Git acquisition sequence. Providers supply only the
//! physical command execution and selected credential transport.
use super::{
    RefSource, RemoteRefResolution, RemoteWorkspaceIntent, RepositoryIdentity, WorkspaceRef,
    WorkspaceRefKind,
};

#[derive(Clone)]
pub struct RemoteAcquisition {
    pub repository: RepositoryIdentity,
    pub resolution: RemoteRefResolution,
    pub shallow: bool,
    pub depth: u32,
    pub submodules: bool,
    pub lfs: bool,
}

/// A Git invocation within provider-owned acquisition storage. Network and
/// mutation flags preserve the provider's existing isolation/error semantics.
pub struct GitCommand {
    pub argv: Vec<String>,
    pub networked: bool,
    pub mutates: bool,
}

fn command(argv: Vec<String>, networked: bool, mutates: bool) -> GitCommand {
    GitCommand {
        argv,
        networked,
        mutates,
    }
}

fn strings<const N: usize>(values: [&str; N]) -> Vec<String> {
    values.into_iter().map(str::to_owned).collect()
}

pub fn remote_ref_name(reference: &WorkspaceRef) -> Option<String> {
    match reference.kind() {
        WorkspaceRefKind::Branch => Some(format!("refs/heads/{}", reference.value())),
        WorkspaceRefKind::Tag => Some(format!("refs/tags/{}", reference.value())),
        WorkspaceRefKind::RemoteRef if reference.value().starts_with("refs/") => {
            Some(reference.value().to_owned())
        }
        WorkspaceRefKind::PullRequest => Some(format!("refs/pull/{}/head", reference.value())),
        WorkspaceRefKind::Commit | WorkspaceRefKind::RemoteRef => None,
    }
}

pub fn remote_resolution_arguments(intent: &RemoteWorkspaceIntent) -> Option<Vec<String>> {
    let remote = intent.repository().canonical_remote().url();
    let mut argv = strings(["-c", "http.followRedirects=false", "ls-remote"]);
    if let Some(reference) = intent.requested_ref() {
        argv.extend(strings(["--exit-code", remote]));
        let name = remote_ref_name(reference)?;
        argv.push(name.clone());
        if reference.kind() == WorkspaceRefKind::Tag {
            argv.push(format!("{name}^{{}}"));
        }
    } else {
        argv.extend(strings(["--symref", "--exit-code", remote, "HEAD"]));
    }
    Some(argv)
}

pub fn parse_default_remote_resolution(output: &[u8]) -> Option<RemoteRefResolution> {
    let mut branch = None;
    let mut commit = None;
    for (value, name) in git_remote_records(output)? {
        if name != "HEAD" {
            continue;
        }
        if let Some(reference) = value.strip_prefix("ref: refs/heads/") {
            if branch.replace(reference.to_owned()).is_some() {
                return None;
            }
        } else if commit.replace(value.to_owned()).is_some() {
            return None;
        }
    }
    RemoteRefResolution::new(
        WorkspaceRef::new(WorkspaceRefKind::Branch, branch?).ok()?,
        commit?,
        RefSource::AdvertisedDefault,
    )
    .ok()
}

pub fn parse_explicit_remote_resolution(
    output: &[u8],
    selected: &WorkspaceRef,
) -> Option<RemoteRefResolution> {
    let remote_ref = remote_ref_name(selected)?;
    let peeled = format!("{remote_ref}^{{}}");
    let mut direct = None;
    let mut dereferenced = None;
    for (value, name) in git_remote_records(output)? {
        if name == remote_ref {
            if direct.replace(value.to_owned()).is_some() {
                return None;
            }
        } else if name == peeled && dereferenced.replace(value.to_owned()).is_some() {
            return None;
        }
    }
    let commit = if selected.kind() == WorkspaceRefKind::Tag {
        dereferenced.or(direct)?
    } else {
        direct?
    };
    RemoteRefResolution::new(selected.clone(), commit, RefSource::Authored).ok()
}

fn git_remote_records(output: &[u8]) -> Option<Vec<(&str, &str)>> {
    std::str::from_utf8(output)
        .ok()?
        .lines()
        .filter(|line| !line.is_empty())
        .map(|line| line.trim_end_matches('\r').split_once('\t'))
        .collect()
}

/// Initialize only an empty, owned acquisition target. False means the fetched
/// objects or final checkout differ from the recorded resolution; callers must
/// not publish it. A retained ready workspace never enters this function.
pub fn initialize_remote_git<E>(
    remote: &RemoteAcquisition,
    path: &str,
    mut run: impl FnMut(GitCommand) -> Result<Vec<u8>, E>,
) -> Result<bool, E> {
    let selected = remote.resolution.selected();
    let mut clone = strings([
        "clone",
        "--no-local",
        "--origin",
        "origin",
        "--no-checkout",
        "--no-recurse-submodules",
    ]);
    if selected.kind() == WorkspaceRefKind::Branch {
        clone.push(format!("--branch={}", selected.value()));
    }
    if remote.shallow {
        clone.push(format!("--depth={}", remote.depth));
    }
    clone.extend([
        remote.repository.canonical_remote().url().to_owned(),
        path.to_owned(),
    ]);
    run(command(clone, true, true))?;
    let (source, destination) = match selected.kind() {
        WorkspaceRefKind::Commit => (selected.value().to_owned(), None),
        WorkspaceRefKind::Branch => (
            format!("refs/heads/{}", selected.value()),
            Some(format!("refs/remotes/origin/{}", selected.value())),
        ),
        WorkspaceRefKind::Tag => (
            format!("refs/tags/{}", selected.value()),
            Some(format!("refs/tags/{}", selected.value())),
        ),
        WorkspaceRefKind::RemoteRef | WorkspaceRefKind::PullRequest => {
            let Some(source) = remote_ref_name(selected) else {
                return Ok(false);
            };
            (source, Some("refs/spacesuit/acquired".to_owned()))
        }
    };
    let fetch_spec = destination.as_ref().map_or_else(
        || source.clone(),
        |destination| format!("+{source}:{destination}"),
    );
    let mut fetch = strings(["-C", path, "fetch", "--force", "--no-recurse-submodules"]);
    if remote.shallow {
        fetch.push(format!("--depth={}", remote.depth));
    }
    fetch.extend(["origin".to_owned(), fetch_spec]);
    run(command(fetch, true, true))?;
    let fetched = destination.as_deref().unwrap_or("FETCH_HEAD");
    let commit = run(command(
        strings([
            "-C",
            path,
            "rev-parse",
            "--verify",
            &format!("{fetched}^{{commit}}"),
        ]),
        false,
        false,
    ))?;
    if commit.trim_ascii() != remote.resolution.commit().as_bytes() {
        return Ok(false);
    }
    if selected.kind() == WorkspaceRefKind::Branch {
        run(command(
            strings([
                "-C",
                path,
                "checkout",
                "--force",
                "-B",
                selected.value(),
                remote.resolution.commit(),
            ]),
            false,
            true,
        ))?;
        run(command(
            strings([
                "-C",
                path,
                "branch",
                &format!("--set-upstream-to=origin/{}", selected.value()),
                selected.value(),
            ]),
            false,
            true,
        ))?;
    } else {
        run(command(
            strings([
                "-C",
                path,
                "checkout",
                "--detach",
                "--force",
                remote.resolution.commit(),
            ]),
            false,
            true,
        ))?;
    }
    if matches!(
        selected.kind(),
        WorkspaceRefKind::RemoteRef | WorkspaceRefKind::PullRequest
    ) {
        run(command(
            strings(["-C", path, "update-ref", "-d", "refs/spacesuit/acquired"]),
            false,
            true,
        ))?;
    }
    if remote.submodules {
        run(command(
            strings([
                "-c",
                "protocol.file.allow=never",
                "-C",
                path,
                "submodule",
                "sync",
                "--recursive",
            ]),
            false,
            true,
        ))?;
        run(command(
            strings([
                "-c",
                "protocol.file.allow=never",
                "-C",
                path,
                "submodule",
                "update",
                "--init",
                "--recursive",
                "--force",
            ]),
            true,
            true,
        ))?;
    }
    if remote.lfs {
        run(command(
            strings([
                "-C",
                path,
                "lfs",
                "fetch",
                "origin",
                remote.resolution.commit(),
            ]),
            true,
            true,
        ))?;
        run(command(
            lfs_git_arguments(["-C", path, "lfs", "checkout"]),
            false,
            true,
        ))?;
    }
    Ok(remote_workspace_matches(remote, path, run))
}

pub fn remote_workspace_matches<E>(
    remote: &RemoteAcquisition,
    path: &str,
    mut run: impl FnMut(GitCommand) -> Result<Vec<u8>, E>,
) -> bool {
    let mut read = |argv| run(command(argv, false, false));
    let head = read(strings([
        "-C",
        path,
        "rev-parse",
        "--verify",
        "HEAD^{commit}",
    ]));
    if !head.is_ok_and(|out| out.trim_ascii() == remote.resolution.commit().as_bytes()) {
        return false;
    }
    let origin = read(strings(["-C", path, "remote", "get-url", "origin"]));
    if !origin
        .is_ok_and(|out| out.trim_ascii() == remote.repository.canonical_remote().url().as_bytes())
    {
        return false;
    }
    if remote.resolution.selected().kind() == WorkspaceRefKind::Branch {
        let branch = read(strings(["-C", path, "symbolic-ref", "--short", "HEAD"]));
        if !branch
            .is_ok_and(|out| out.trim_ascii() == remote.resolution.selected().value().as_bytes())
        {
            return false;
        }
    }
    if remote.submodules {
        let status = read(strings(["-C", path, "submodule", "status", "--recursive"]));
        if !status.is_ok_and(|out| {
            !out.split(|byte| *byte == b'\n').any(|line| {
                line.trim_ascii()
                    .first()
                    .is_some_and(|byte| matches!(byte, b'-' | b'+' | b'U'))
            })
        }) {
            return false;
        }
    }
    if remote.lfs && read(strings(["-C", path, "lfs", "fsck"])).is_err() {
        return false;
    }
    let args = ["-C", path, "status", "--porcelain", "--untracked-files=all"];
    read(if remote.lfs {
        lfs_git_arguments(args)
    } else {
        strings(args)
    })
    .is_ok_and(|out| out.trim_ascii().is_empty())
}

pub fn lfs_git_arguments<const N: usize>(arguments: [&str; N]) -> Vec<String> {
    let mut result = strings([
        "-c",
        "filter.lfs.process=git-lfs filter-process",
        "-c",
        "filter.lfs.required=true",
        "-c",
        "filter.lfs.clean=git-lfs clean -- %f",
        "-c",
        "filter.lfs.smudge=git-lfs smudge --skip -- %f",
    ]);
    result.extend(strings(arguments));
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workspace::{GitRemote, GitRemoteKind};

    #[test]
    fn acquisition_never_checks_out_a_force_pushed_ref() {
        // FR-WORKSPACE-002-REFS: a ref changed between resolution and fetch.
        let remote = RemoteAcquisition {
            repository: RepositoryIdentity::new(
                GitRemote::parse(GitRemoteKind::Https, "https://example.test/repository.git")
                    .unwrap(),
                None,
            )
            .unwrap(),
            resolution: RemoteRefResolution::new(
                WorkspaceRef::new(WorkspaceRefKind::Branch, "main").unwrap(),
                "a".repeat(40),
                RefSource::Authored,
            )
            .unwrap(),
            shallow: false,
            depth: 1,
            submodules: false,
            lfs: false,
        };
        let mut commands = Vec::new();
        let matches = initialize_remote_git(&remote, "/owned/staging", |command| {
            let output = if command.argv.contains(&"rev-parse".into()) {
                "b".repeat(40).into_bytes()
            } else {
                Vec::new()
            };
            commands.push(command.argv);
            Ok::<_, ()>(output)
        })
        .unwrap();
        assert!(!matches);
        assert!(
            commands
                .iter()
                .any(|command| command.contains(&"fetch".into()))
        );
        assert!(
            !commands
                .iter()
                .any(|command| command.contains(&"checkout".into()))
        );
    }

    #[test]
    fn ambiguous_remote_advertisements_are_not_resolutions() {
        let selected = WorkspaceRef::new(WorkspaceRefKind::Branch, "main").unwrap();
        let duplicate = format!(
            "{}\trefs/heads/main\n{}\trefs/heads/main\n",
            "a".repeat(40),
            "b".repeat(40)
        );
        assert!(parse_explicit_remote_resolution(duplicate.as_bytes(), &selected).is_none());
        let duplicate = format!(
            "ref: refs/heads/main\tHEAD\n{}\tHEAD\n{}\tHEAD\n",
            "a".repeat(40),
            "b".repeat(40)
        );
        assert!(parse_default_remote_resolution(duplicate.as_bytes()).is_none());
    }

    #[test]
    fn remote_resolution_parsers_require_the_exact_advertised_ref() {
        let default = parse_default_remote_resolution(
            b"ref: refs/heads/main\tHEAD\n0123456789abcdef0123456789abcdef01234567\tHEAD\n",
        )
        .unwrap();
        assert_eq!(default.selected().kind(), WorkspaceRefKind::Branch);
        assert_eq!(default.selected().value(), "main");
        assert_eq!(default.commit(), "0123456789abcdef0123456789abcdef01234567");

        let tag = WorkspaceRef::new(WorkspaceRefKind::Tag, "v1.0.0").unwrap();
        let resolved = parse_explicit_remote_resolution(
            b"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\trefs/tags/v1.0.0\nbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb\trefs/tags/v1.0.0^{}\n",
            &tag,
        )
        .unwrap();
        assert_eq!(
            resolved.commit(),
            "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"
        );
        assert!(
            parse_explicit_remote_resolution(
                b"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\trefs/tags/other\n",
                &tag,
            )
            .is_none()
        );

        let pull_request = WorkspaceRef::new(WorkspaceRefKind::PullRequest, "184").unwrap();
        assert_eq!(
            remote_ref_name(&pull_request).as_deref(),
            Some("refs/pull/184/head")
        );
    }
}
