//! Fixed Controller-to-Hub operations over the existing bounded Hub frames.
//! IFC-BACKEND-KUBERNETES-PROVIDER-001. Body and result contracts remain owned
//! by the Hub handlers; this transport grants no owner administration authority.
use std::{
    io::{self, Read, Write},
    time::Duration,
};

use serde::{Deserialize, Serialize};

pub const MAX_HEADER_BYTES: usize = 512;
pub const MAX_BODY_BYTES: usize = 16 * 1024;
pub const MAX_RESPONSE_BYTES: usize = 16 * 1024;
pub const IO_TIMEOUT: Duration = Duration::from_secs(2);
pub const UNREGISTER_READ_TIMEOUT: Duration = Duration::from_secs(110);

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum HubControlAction {
    Status,
    EnsureEnvironmentCredential,
    GetEnvironment,
    RegisterEnvironment,
    SetDefaultEnvironment,
    MarkEnvironmentUnavailable,
    UnregisterEnvironment,
    SetCollaborationPayload,
    ConfigureCollaboration,
    RegisterCollaborationEnvironment,
    GetCollaboration,
}

impl HubControlAction {
    pub fn parse(action: &str) -> Option<Self> {
        Self::deserialize(serde::de::value::StrDeserializer::<serde::de::value::Error>::new(action))
            .ok()
    }

    pub const fn read_only(self) -> bool {
        matches!(
            self,
            Self::Status | Self::GetEnvironment | Self::GetCollaboration
        )
    }

    pub const fn expects_body(self) -> bool {
        !matches!(self, Self::Status)
    }

    pub const fn read_timeout(self) -> Duration {
        if matches!(self, Self::UnregisterEnvironment) {
            UNREGISTER_READ_TIMEOUT
        } else {
            IO_TIMEOUT
        }
    }
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct HubControlHeader {
    pub action: HubControlAction,
}

pub fn write_frame(stream: &mut impl Write, bytes: &[u8], maximum: usize) -> io::Result<()> {
    if bytes.len() > maximum || bytes.len() > u32::MAX as usize {
        return Err(frame_limit());
    }
    stream.write_all(&(bytes.len() as u32).to_be_bytes())?;
    stream.write_all(bytes)?;
    stream.flush()
}

pub fn read_frame(stream: &mut impl Read, maximum: usize) -> io::Result<Vec<u8>> {
    let mut length = [0_u8; 4];
    stream.read_exact(&mut length)?;
    let length = u32::from_be_bytes(length) as usize;
    if length > maximum {
        return Err(frame_limit());
    }
    let mut bytes = vec![0_u8; length];
    stream.read_exact(&mut bytes)?;
    Ok(bytes)
}

fn frame_limit() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "Hub protocol frame exceeds its bound",
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn frames_preserve_bytes_at_each_bound_and_reject_declared_overflow() {
        // TC-CON-BACKEND-KUBERNETES-001: all three Hub frame boundaries.
        for maximum in [MAX_HEADER_BYTES, MAX_BODY_BYTES, MAX_RESPONSE_BYTES] {
            for length in [0, maximum - 1, maximum] {
                let bytes = (0_u8..=255).cycle().take(length).collect::<Vec<_>>();
                let mut wire = Vec::new();
                write_frame(&mut wire, &bytes, maximum).unwrap();
                assert_eq!(&wire[..4], &(length as u32).to_be_bytes());
                assert_eq!(read_frame(&mut Cursor::new(wire), maximum).unwrap(), bytes);
            }
            let mut output = Vec::new();
            assert!(write_frame(&mut output, &vec![0; maximum + 1], maximum).is_err());
            assert!(output.is_empty());
            let mut oversized = Cursor::new(((maximum + 1) as u32).to_be_bytes());
            assert_eq!(
                read_frame(&mut oversized, maximum).unwrap_err().kind(),
                io::ErrorKind::InvalidData
            );
            let mut truncated = Cursor::new((maximum as u32).to_be_bytes());
            assert_eq!(
                read_frame(&mut truncated, maximum).unwrap_err().kind(),
                io::ErrorKind::UnexpectedEof
            );
        }
    }
}
