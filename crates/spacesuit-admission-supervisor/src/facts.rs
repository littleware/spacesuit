//! Read-only kernel facts shared by protected primary and policy entrypoints.
use crate::invalid;
use std::{
    fs::File,
    io::{self, Read},
    path::Path,
};

fn bounded(path: &Path, maximum: usize) -> io::Result<String> {
    let mut value = String::new();
    File::open(path)?
        .take(maximum as u64 + 1)
        .read_to_string(&mut value)?;
    if value.len() > maximum {
        return Err(invalid());
    }
    Ok(value)
}

pub fn security_facts(root: &Path) -> io::Result<crate::SecurityFacts> {
    let status = bounded(&root.join("status"), 16 * 1024)?;
    let field = |name: &str| -> io::Result<&str> {
        let mut values = status.lines().filter_map(|line| line.strip_prefix(name));
        let value = values.next().ok_or_else(invalid)?.trim();
        if values.next().is_some() {
            return Err(invalid());
        }
        Ok(value)
    };
    let identity = |name: &str| -> io::Result<u32> {
        let values = field(name)?
            .split_ascii_whitespace()
            .map(str::parse::<u32>)
            .collect::<Result<Vec<_>, _>>()
            .map_err(|_| invalid())?;
        if values.len() != 4 || values.iter().any(|value| *value != values[0]) {
            return Err(invalid());
        }
        Ok(values[0])
    };
    let capability = |name| u64::from_str_radix(field(name)?, 16).map_err(|_| invalid());
    let mapping = bounded(&root.join("uid_map"), 4096)?;
    let mut mapped_root = false;
    for line in mapping.lines() {
        let fields = line
            .split_ascii_whitespace()
            .map(str::parse::<u64>)
            .collect::<Result<Vec<_>, _>>()
            .map_err(|_| invalid())?;
        let [inside, outside, count] = fields.as_slice() else {
            return Err(invalid());
        };
        if *inside == 0 && *count > 1000 {
            mapped_root = *outside > 0;
        }
    }
    Ok(crate::SecurityFacts {
        uid: identity("Uid:")?,
        gid: identity("Gid:")?,
        root_is_mapped: mapped_root,
        no_new_privileges: match field("NoNewPrivs:")? {
            "0" => false,
            "1" => true,
            _ => return Err(invalid()),
        },
        seccomp_mode: field("Seccomp:")?.parse().map_err(|_| invalid())?,
        effective_capabilities: capability("CapEff:")?,
        permitted_capabilities: capability("CapPrm:")?,
        bounding_capabilities: capability("CapBnd:")?,
    })
}

#[cfg(target_os = "linux")]
pub fn network_facts() -> io::Result<serde_json::Value> {
    use std::{io::Read, os::unix::fs::MetadataExt};
    fn invalid() -> io::Error {
        io::Error::new(
            io::ErrorKind::InvalidData,
            "network namespace inventory is invalid",
        )
    }
    fn bounded(path: &Path, limit: usize) -> io::Result<String> {
        let mut value = String::new();
        File::open(path)?
            .take(limit as u64 + 1)
            .read_to_string(&mut value)?;
        if value.len() > limit {
            return Err(invalid());
        }
        Ok(value.trim().to_owned())
    }
    let namespace = std::fs::metadata("/proc/self/ns/net")?;
    let devices = bounded(Path::new("/proc/self/net/dev"), 16384)?;
    let mut interfaces = Vec::new();
    for line in devices.lines().skip(2) {
        let name = line.split_once(':').ok_or_else(invalid)?.0.trim();
        if name.is_empty()
            || name.len() > 15
            || !name
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'))
            || interfaces.len() >= 16
        {
            return Err(invalid());
        }
        let root = Path::new("/sys/class/net").join(name);
        let number = |field: &str| -> io::Result<u64> {
            bounded(&root.join(field), 32)?
                .parse()
                .map_err(|_| invalid())
        };
        let mac = bounded(&root.join("address"), 64)?;
        // Linux tunnel links expose four- or sixteen-byte addresses in sysfs.
        // Report every link; the provider validates its type and disposition.
        if !matches!(mac.len(), 11 | 17 | 47)
            || !mac.bytes().enumerate().all(|(index, byte)| {
                if index % 3 == 2 {
                    byte == b':'
                } else {
                    byte.is_ascii_hexdigit()
                }
            })
        {
            return Err(invalid());
        }
        interfaces.push(format!(
            "{{\"name\":\"{name}\",\"index\":{},\"mtu\":{},\"mac\":\"{mac}\",\"linkType\":{}}}",
            number("ifindex")?,
            number("mtu")?,
            number("type")?
        ));
    }
    interfaces.sort();
    if interfaces.is_empty() {
        return Err(invalid());
    }
    let value = format!(
        "{{\"namespaceDevice\":{},\"namespaceInode\":{},\"interfaces\":[{}]}}",
        namespace.dev(),
        namespace.ino(),
        interfaces.join(",")
    );
    serde_json::from_str(&value).map_err(|_| invalid())
}
