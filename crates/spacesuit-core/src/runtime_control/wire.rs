use std::io::{self, Read, Write};

use serde::{Serialize, de::DeserializeOwned};

pub const MAX_RUNTIME_CONTROLLER_FRAME_BYTES: usize = 1024 * 1024;

/// Reads one bounded, length-prefixed JSON value from the private controller
/// channel. The four-byte length is encoded in network byte order.
pub fn read_runtime_controller_frame<T: DeserializeOwned>(mut reader: impl Read) -> io::Result<T> {
    let mut length = [0_u8; 4];
    reader.read_exact(&mut length)?;
    let length = u32::from_be_bytes(length) as usize;
    if length == 0 || length > MAX_RUNTIME_CONTROLLER_FRAME_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "runtime controller frame is outside its bound",
        ));
    }
    let mut bytes = vec![0_u8; length];
    reader.read_exact(&mut bytes)?;
    serde_json::from_slice(&bytes).map_err(|_| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            "runtime controller frame is not valid JSON",
        )
    })
}

/// Writes one bounded, length-prefixed JSON value to the private controller
/// channel.
pub fn write_runtime_controller_frame(
    mut writer: impl Write,
    value: &impl Serialize,
) -> io::Result<()> {
    let bytes = serde_json::to_vec(value).map_err(|_| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            "runtime controller response cannot serialize",
        )
    })?;
    let length = u32::try_from(bytes.len())
        .ok()
        .filter(|length| *length > 0 && *length as usize <= MAX_RUNTIME_CONTROLLER_FRAME_BYTES)
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                "runtime controller response exceeds its bound",
            )
        })?;
    writer.write_all(&length.to_be_bytes())?;
    writer.write_all(&bytes)?;
    writer.flush()
}

/// Reads one unframed JSON value from a bounded local input stream. This is
/// used only by the controller's local command-line adapter.
pub fn read_bounded_runtime_controller_json<T: DeserializeOwned>(
    mut reader: impl Read,
) -> io::Result<T> {
    let mut bytes = Vec::new();
    reader
        .by_ref()
        .take((MAX_RUNTIME_CONTROLLER_FRAME_BYTES + 1) as u64)
        .read_to_end(&mut bytes)?;
    if bytes.is_empty() || bytes.len() > MAX_RUNTIME_CONTROLLER_FRAME_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "runtime controller input is outside its bound",
        ));
    }
    serde_json::from_slice(&bytes).map_err(|_| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            "runtime controller input is not valid JSON",
        )
    })
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use super::*;
    use crate::runtime_control::RuntimeControllerControlRequest;

    #[test]
    fn bounded_frame_round_trips_closed_control_request() {
        let mut bytes = Vec::new();
        write_runtime_controller_frame(&mut bytes, &RuntimeControllerControlRequest::Health)
            .unwrap();
        let request: RuntimeControllerControlRequest =
            read_runtime_controller_frame(Cursor::new(bytes)).unwrap();
        assert_eq!(request, RuntimeControllerControlRequest::Health);
    }

    #[test]
    fn frame_rejects_empty_oversized_and_malformed_payloads() {
        assert!(
            read_runtime_controller_frame::<RuntimeControllerControlRequest>(Cursor::new(
                0_u32.to_be_bytes()
            ))
            .is_err()
        );
        assert!(
            read_runtime_controller_frame::<RuntimeControllerControlRequest>(Cursor::new(
                (MAX_RUNTIME_CONTROLLER_FRAME_BYTES as u32 + 1).to_be_bytes()
            ))
            .is_err()
        );

        let mut malformed = Vec::from(1_u32.to_be_bytes());
        malformed.push(b'{');
        assert!(
            read_runtime_controller_frame::<RuntimeControllerControlRequest>(Cursor::new(
                malformed
            ))
            .is_err()
        );
    }

    #[test]
    fn local_json_input_is_bounded() {
        let request: RuntimeControllerControlRequest =
            read_bounded_runtime_controller_json(Cursor::new(br#"{"kind":"health"}"#)).unwrap();
        assert_eq!(request, RuntimeControllerControlRequest::Health);
        assert!(
            read_bounded_runtime_controller_json::<RuntimeControllerControlRequest>(Cursor::new(
                Vec::<u8>::new()
            ))
            .is_err()
        );
    }
}
