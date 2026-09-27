use std::io::{self, Read, Write};

use serde::{Serialize, de::DeserializeOwned};
use zeroize::Zeroizing;

pub const MAX_RUNTIME_CONTROLLER_FRAME_BYTES: usize = 1024 * 1024;
pub const MAX_RUNTIME_CONTROLLER_REQUEST_BYTES: usize = 16 * 1024;

/// Reads one bounded, length-prefixed JSON value from the private controller
/// channel. The four-byte length is encoded in network byte order.
pub fn read_runtime_controller_frame<T: DeserializeOwned>(reader: impl Read) -> io::Result<T> {
    read_runtime_controller_frame_with_limit(reader, MAX_RUNTIME_CONTROLLER_FRAME_BYTES)
}

/// The public control channel has a smaller bound than private input uploads.
/// Reject its declared length before allocating or waiting for a payload.
pub fn read_runtime_controller_frame_with_limit<T: DeserializeOwned>(
    mut reader: impl Read,
    limit: usize,
) -> io::Result<T> {
    let mut length = [0_u8; 4];
    reader.read_exact(&mut length)?;
    let length = u32::from_be_bytes(length) as usize;
    if length == 0 || length > limit.min(MAX_RUNTIME_CONTROLLER_FRAME_BYTES) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "runtime controller frame is outside its bound",
        ));
    }
    let mut bytes = Zeroizing::new(vec![0_u8; length]);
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
    let bytes = Zeroizing::new(serde_json::to_vec(value).map_err(|_| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            "runtime controller response cannot serialize",
        )
    })?);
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
    reader: impl Read,
) -> io::Result<T> {
    read_runtime_controller_json_with_limit(reader, MAX_RUNTIME_CONTROLLER_FRAME_BYTES)
}

pub fn read_runtime_controller_json_with_limit<T: DeserializeOwned>(
    mut reader: impl Read,
    limit: usize,
) -> io::Result<T> {
    let limit = limit.min(MAX_RUNTIME_CONTROLLER_FRAME_BYTES);
    let mut bytes = Zeroizing::new(Vec::new());
    reader
        .by_ref()
        .take((limit + 1) as u64)
        .read_to_end(&mut bytes)?;
    if bytes.is_empty() || bytes.len() > limit {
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

    // TC-CON-HOST-CONTROL-003 C09: public bytes, including whitespace, obey
    // their smaller limit without reducing private administrative capacity.
    #[test]
    fn public_request_limits_reject_before_payload_and_bound_local_json() {
        let limit = MAX_RUNTIME_CONTROLLER_REQUEST_BYTES;
        let payload = br#"{"kind":"health"}"#;
        let mut exact = payload.to_vec();
        exact.resize(limit, b' ');
        let mut frame = (limit as u32).to_be_bytes().to_vec();
        frame.extend_from_slice(&exact);
        assert_eq!(
            read_runtime_controller_frame_with_limit::<RuntimeControllerControlRequest>(
                frame.as_slice(),
                limit
            )
            .unwrap(),
            RuntimeControllerControlRequest::Health
        );
        assert!(
            read_runtime_controller_json_with_limit::<RuntimeControllerControlRequest>(
                exact.as_slice(),
                limit
            )
            .is_ok()
        );
        exact.push(b' ');
        assert!(
            read_runtime_controller_json_with_limit::<RuntimeControllerControlRequest>(
                exact.as_slice(),
                limit
            )
            .is_err()
        );
        assert!(
            read_bounded_runtime_controller_json::<RuntimeControllerControlRequest>(
                exact.as_slice()
            )
            .is_ok()
        );
        let mut header = Cursor::new(((limit + 1) as u32).to_be_bytes());
        assert_eq!(
            read_runtime_controller_frame_with_limit::<RuntimeControllerControlRequest>(
                &mut header,
                limit
            )
            .unwrap_err()
            .kind(),
            io::ErrorKind::InvalidData
        );
        assert_eq!(header.position(), 4);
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

    #[test]
    fn retained_frames_preserve_v1_and_v2_request_versions_and_digests() {
        for version in ["1.0.0", "2.0.0"] {
            let value = serde_json::json!({"kind":"runtime", "request": {
                "contractVersion":version, "operation":"stop-environment", "runtimeId":"runtime-1",
                "projectId":"project-1", "environmentId":"environment-1", "registrationGeneration":1,
                "expectedEnvironmentGeneration":1, "idempotencyKey":"stop-1", "retainState":true
            }});
            let mut frame = Vec::new();
            write_runtime_controller_frame(&mut frame, &value).unwrap();
            let decoded: RuntimeControllerControlRequest =
                read_runtime_controller_frame(Cursor::new(frame)).unwrap();
            let RuntimeControllerControlRequest::Runtime { request } = &decoded else {
                panic!("expected runtime request");
            };
            request.validate().unwrap();
            assert_eq!(serde_json::to_value(&decoded).unwrap(), value);
            assert_eq!(
                request.digest().unwrap(),
                crate::configuration::Digest::of_json(&value["request"]).unwrap()
            );
        }
    }

    #[test]
    fn fresh_frames_round_trip_the_closed_union_without_new_envelopes() {
        let create = serde_json::json!({"contractVersion":"2.0.0", "operation":"create-fresh-environment", "runtimeId":"runtime-1", "hostId":"host-1", "hostGeneration":1, "projectId":"project-1", "templateId":"template-1", "templateRevision":crate::configuration::Digest::of_text("template"), "idempotencyKey":"create-1", "sourceRef":{"kind":"branch", "value":"main"}});
        let retry = serde_json::json!({"contractVersion":"2.0.0", "operation":"retry-fresh-environment", "runtimeId":"runtime-1", "creationIdempotencyKey":"create-1", "idempotencyKey":"retry-1"});
        let mut cancel = retry.clone();
        cancel["operation"] = serde_json::json!("cancel-fresh-environment");
        cancel["idempotencyKey"] = serde_json::json!("cancel-1");
        for request in [create.clone(), retry, cancel] {
            let value = serde_json::json!({"kind":"runtime", "request":request});
            let mut frame = Vec::new();
            write_runtime_controller_frame(&mut frame, &value).unwrap();
            let decoded: RuntimeControllerControlRequest =
                read_runtime_controller_frame(Cursor::new(frame)).unwrap();
            let RuntimeControllerControlRequest::Runtime { request } = &decoded else {
                panic!("expected runtime request");
            };
            request.validate().unwrap();
            assert_eq!(serde_json::to_value(&decoded).unwrap(), value);
        }
        for field in [
            "prompt",
            "environmentInstanceId",
            "repositoryUrl",
            "command",
        ] {
            let mut request = create.clone();
            request[field] = serde_json::json!("forbidden");
            let mut frame = Vec::new();
            write_runtime_controller_frame(
                &mut frame,
                &serde_json::json!({"kind":"runtime", "request":request}),
            )
            .unwrap();
            assert!(
                read_runtime_controller_frame::<RuntimeControllerControlRequest>(Cursor::new(
                    frame
                ))
                .is_err(),
                "{field}"
            );
        }
        let mut request = create;
        request["contractVersion"] = serde_json::json!("1.0.0");
        let decoded: RuntimeControllerControlRequest =
            serde_json::from_value(serde_json::json!({"kind":"runtime", "request":request}))
                .unwrap();
        let RuntimeControllerControlRequest::Runtime { request } = decoded else {
            panic!("expected runtime request");
        };
        assert!(request.validate().is_err());
    }
}
