use std::path::PathBuf;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum NativePathPlatform {
    MacOs,
    Other,
}

pub(crate) fn parse(value: &str) -> Result<PathBuf, String> {
    parse_for(
        value,
        if cfg!(target_os = "macos") {
            NativePathPlatform::MacOs
        } else {
            NativePathPlatform::Other
        },
    )
}

fn parse_for(value: &str, platform: NativePathPlatform) -> Result<PathBuf, String> {
    if platform != NativePathPlatform::MacOs || !value.starts_with("file://") {
        return Ok(PathBuf::from(value));
    }
    let encoded = value
        .strip_prefix("file://")
        .expect("the file URL prefix was checked");
    let encoded = if let Some(path) = encoded.strip_prefix("localhost/") {
        format!("/{path}")
    } else if encoded.starts_with('/') {
        encoded.to_owned()
    } else {
        return Err("Finder file URLs must identify the local Mac".to_owned());
    };
    if encoded.contains(['?', '#']) {
        return Err("Finder file URL query and fragment text must be percent encoded".to_owned());
    }
    let decoded = percent_decode(encoded.as_bytes())?;
    let decoded = String::from_utf8(decoded)
        .map_err(|_| "Finder file URLs must contain valid UTF-8 path text".to_owned())?;
    if decoded.contains('\0') || !decoded.starts_with('/') || decoded.starts_with("//") {
        return Err("Finder file URLs must contain one absolute local path".to_owned());
    }
    Ok(PathBuf::from(decoded))
}

fn percent_decode(encoded: &[u8]) -> Result<Vec<u8>, String> {
    let mut decoded = Vec::with_capacity(encoded.len());
    let mut index = 0;
    while index < encoded.len() {
        if encoded[index] != b'%' {
            decoded.push(encoded[index]);
            index += 1;
            continue;
        }
        if index + 2 >= encoded.len() {
            return Err("Finder file URL contains an incomplete percent escape".to_owned());
        }
        let high = hex(encoded[index + 1])
            .ok_or_else(|| "Finder file URL contains an invalid percent escape".to_owned())?;
        let low = hex(encoded[index + 2])
            .ok_or_else(|| "Finder file URL contains an invalid percent escape".to_owned())?;
        decoded.push((high << 4) | low);
        index += 3;
    }
    Ok(decoded)
}

fn hex(value: u8) -> Option<u8> {
    match value {
        b'0'..=b'9' => Some(value - b'0'),
        b'a'..=b'f' => Some(value - b'a' + 10),
        b'A'..=b'F' => Some(value - b'A' + 10),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::{NativePathPlatform, parse_for};

    #[test]
    fn finder_file_url_decodes_to_the_exact_local_path() {
        assert_eq!(
            parse_for(
                "file:///Users/developer/Project%20One/%E2%9C%93.txt",
                NativePathPlatform::MacOs,
            )
            .unwrap(),
            PathBuf::from("/Users/developer/Project One/✓.txt")
        );
        assert_eq!(
            parse_for(
                "file://localhost/Users/developer/project",
                NativePathPlatform::MacOs,
            )
            .unwrap(),
            PathBuf::from("/Users/developer/project")
        );
    }

    #[test]
    fn typed_and_shell_decoded_paths_remain_byte_exact() {
        for value in [
            "/Users/developer/Project One",
            "/Users/developer/Cafe\u{301}",
            "/Users/developer/symlink",
        ] {
            assert_eq!(
                parse_for(value, NativePathPlatform::MacOs).unwrap(),
                PathBuf::from(value)
            );
        }
    }

    #[test]
    fn remote_or_malformed_file_urls_fail_closed() {
        for value in [
            "file://remote.example/Users/developer/project",
            "file:///Users/developer/%",
            "file:///Users/developer/%GG",
            "file:////remote.example/Users/developer/project",
            "file:///%2Fremote.example/Users/developer/project",
            "file:///Users/developer/project?query",
            "file:///Users/developer/project%00suffix",
        ] {
            assert!(parse_for(value, NativePathPlatform::MacOs).is_err());
        }
    }

    #[test]
    fn other_platforms_do_not_reinterpret_file_url_text() {
        let value = "file:///Users/developer/Project%20One";
        assert_eq!(
            parse_for(value, NativePathPlatform::Other).unwrap(),
            PathBuf::from(value)
        );
    }
}
