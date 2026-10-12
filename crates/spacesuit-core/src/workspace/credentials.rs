//! Select acquisition credentials only from the explicitly prepared inputs.
use super::{GitRemoteKind, PreparedWorkspace, RepositoryIdentity};
use crate::{
    host_control::{HostControlError, Id},
    projections::{ForwardedSecret, ProjectionError, ProjectionFile, SecretBytes},
};
use base64::{Engine as _, engine::general_purpose};
use zeroize::Zeroizing;

#[derive(Debug)]
pub enum WorkspaceCredential {
    Https {
        handle: Id,
        authority: String,
        token: SecretBytes,
    },
    Ssh {
        handle: Id,
        host: String,
        key: SecretBytes,
        known_hosts: SecretBytes,
    },
}

pub fn select_workspace_credential(
    workspace: &PreparedWorkspace,
    files: &[ProjectionFile],
    forwarded: &mut Vec<ForwardedSecret>,
) -> Result<Option<WorkspaceCredential>, HostControlError> {
    workspace
        .validate_source()
        .map_err(|error| HostControlError::invalid(error.to_string()))?;
    let Some(intent) = workspace.remote_intent() else {
        return Ok(None);
    };
    let repository = intent.repository();
    match repository.canonical_remote().kind() {
        GitRemoteKind::Https => {
            let Some(handle) = repository.credential_handle() else {
                return Ok(None);
            };
            let index = forwarded
                .iter()
                .position(|secret| secret.projection_id().as_str() == handle)
                .ok_or_else(|| {
                    HostControlError::invalid("the selected workspace credential is unavailable")
                })?;
            let (handle, _, host, token) = forwarded.remove(index).into_parts();
            let authority = https_remote_authority(repository)
                .ok_or_else(|| HostControlError::invalid("the selected HTTPS remote is invalid"))?;
            let remote_host = authority
                .split_once(':')
                .map_or(authority, |(host, _)| host);
            if !remote_host.eq_ignore_ascii_case(&host) || !valid_git_credential_host(&host) {
                return Err(HostControlError::invalid(
                    "the selected workspace credential names a different remote host",
                ));
            }
            Ok(Some(WorkspaceCredential::Https {
                handle,
                authority: authority.to_owned(),
                token,
            }))
        }
        GitRemoteKind::Ssh => {
            let handle = repository.credential_handle().ok_or_else(|| {
                HostControlError::invalid(
                    "an SSH workspace requires an explicit selected SSH context",
                )
            })?;
            let (key, known_hosts) = selected_workspace_ssh_material(files, handle)
                .map_err(|error| HostControlError::invalid(error.to_string()))?;
            let host = ssh_remote_authority(repository)
                .filter(|host| valid_git_credential_host(host))
                .ok_or_else(|| HostControlError::invalid("an SSH workspace remote is invalid"))?;
            Ok(Some(WorkspaceCredential::Ssh {
                handle: Id::new(handle)?,
                host: host.to_owned(),
                key,
                known_hosts,
            }))
        }
    }
}

pub fn https_authorization_header(token: SecretBytes) -> Result<SecretBytes, HostControlError> {
    let token = token.into_zeroizing();
    let mut basic = Zeroizing::new(b"x-access-token:".to_vec());
    basic.extend_from_slice(&token);
    let encoded = Zeroizing::new(general_purpose::STANDARD.encode(&basic));
    let mut header = Zeroizing::new(b"Authorization: Basic ".to_vec());
    header.extend_from_slice(encoded.as_bytes());
    SecretBytes::new(header.to_vec()).map_err(|_| {
        HostControlError::invalid("the workspace HTTPS credential is outside its bounded contract")
    })
}

fn selected_workspace_ssh_material(
    files: &[ProjectionFile],
    handle: &str,
) -> Result<(SecretBytes, SecretBytes), ProjectionError> {
    let selected = files
        .iter()
        .filter(|file| file.projection_id().as_str() == handle)
        .collect::<Vec<_>>();
    if selected.is_empty() || selected.iter().any(|file| file.permissions() != 0o400) {
        return Err(ProjectionError::context(
            "the selected SSH context must contain read-only files",
        ));
    }
    let known_hosts = selected
        .iter()
        .copied()
        .filter(|file| file.target_path().ends_with("/.ssh/known_hosts"))
        .collect::<Vec<_>>();
    let keys = selected
        .iter()
        .copied()
        .filter(|file| {
            let Some((parent, name)) = file.target_path().rsplit_once('/') else {
                return false;
            };
            parent.ends_with("/.ssh")
                && name != "known_hosts"
                && name != "config"
                && !name.ends_with(".pub")
        })
        .collect::<Vec<_>>();
    if known_hosts.len() != 1 || keys.len() != 1 {
        return Err(ProjectionError::context(
            "the selected SSH context must contain one key and one known_hosts file",
        ));
    }
    Ok((
        keys[0].try_clone_content()?,
        known_hosts[0].try_clone_content()?,
    ))
}

pub fn https_remote_authority(repository: &RepositoryIdentity) -> Option<&str> {
    if repository.canonical_remote().kind() != GitRemoteKind::Https {
        return None;
    }
    repository
        .canonical_remote()
        .url()
        .strip_prefix("https://")?
        .split_once('/')
        .map(|(authority, _)| authority)
}

pub fn ssh_remote_authority(repository: &RepositoryIdentity) -> Option<&str> {
    if repository.canonical_remote().kind() != GitRemoteKind::Ssh {
        return None;
    }
    let remote = repository.canonical_remote().url();
    if let Some(authority) = remote.strip_prefix("ssh://") {
        let authority = authority.split_once('/')?.0;
        let authority = authority
            .rsplit_once('@')
            .map_or(authority, |(_, host)| host);
        return Some(
            authority
                .split_once(':')
                .map_or(authority, |(host, _)| host),
        );
    }
    let authority = remote.split_once(':')?.0;
    Some(
        authority
            .rsplit_once('@')
            .map_or(authority, |(_, host)| host),
    )
}

pub fn valid_git_credential_host(host: &str) -> bool {
    host.len() <= 255 && super::contract::valid_host(host)
}

pub fn valid_git_credential_authority(authority: &str) -> bool {
    valid_git_credential_host(
        authority
            .split_once(':')
            .map_or(authority, |(host, _)| host),
    ) && super::contract::valid_host_port(authority)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        configuration::Digest,
        workspace::{GitRemote, RemoteWorkspaceIntent},
    };

    #[test]
    fn selected_credentials_are_host_scoped_and_invalid_sources_consume_nothing() {
        // TC-CON-WORKSPACE-001: revalidate captured input before credential I/O.
        let intent = RemoteWorkspaceIntent::new(
            "workspace-1",
            GitRemote::parse(GitRemoteKind::Https, "https://example.test/repository.git").unwrap(),
            Some("git-token".into()),
            None,
            false,
            false,
        )
        .unwrap();
        let secret = |host: &str| ForwardedSecret {
            projection_id: Id::new("git-token").unwrap(),
            target_claim_id_digest: Digest::of_text("credential claim"),
            consumer: host.into(),
            value: SecretBytes::new(b"synthetic-test-token".to_vec()).unwrap(),
        };
        let mut value = serde_json::to_value(&intent).unwrap();
        value["repository"]["canonicalRemote"]["url"] = "file:///private/repository".into();
        let invalid = PreparedWorkspace::Remote(serde_json::from_value(value).unwrap());
        let mut forwarded = vec![secret("example.test")];
        assert!(select_workspace_credential(&invalid, &[], &mut forwarded).is_err());
        assert_eq!(forwarded.len(), 1);
        let workspace = PreparedWorkspace::Remote(intent);
        assert!(
            select_workspace_credential(&workspace, &[], &mut vec![secret("other.test")]).is_err()
        );
        let selected = select_workspace_credential(&workspace, &[], &mut forwarded)
            .unwrap()
            .unwrap();
        assert!(forwarded.is_empty());
        assert!(!format!("{selected:?}").contains("synthetic-test-token"));
    }

    #[test]
    fn https_credentials_keep_the_selected_port_and_dns_case_semantics() {
        let workspace = PreparedWorkspace::Remote(
            RemoteWorkspaceIntent::new(
                "workspace-1",
                GitRemote::parse(
                    GitRemoteKind::Https,
                    "https://EXAMPLE.test:8443/repository.git",
                )
                .unwrap(),
                Some("git-token".into()),
                None,
                false,
                false,
            )
            .unwrap(),
        );
        let mut forwarded = vec![ForwardedSecret {
            projection_id: Id::new("git-token").unwrap(),
            target_claim_id_digest: Digest::of_text("credential claim"),
            consumer: "example.test".into(),
            value: SecretBytes::new(b"synthetic-test-token".to_vec()).unwrap(),
        }];
        let Some(WorkspaceCredential::Https { authority, .. }) =
            select_workspace_credential(&workspace, &[], &mut forwarded).unwrap()
        else {
            panic!("selected HTTPS credential");
        };
        assert_eq!(authority, "EXAMPLE.test:8443");
        assert!(valid_git_credential_authority(&authority));
        assert!(!valid_git_credential_authority(
            "example.test/another-repository"
        ));
        assert!(forwarded.is_empty());
    }
}
