//! Implements TC-CON-RADIO-004 and TC-SEC-RADIO-005.
use spacesuit_collaboration_protocol::*;

fn request() -> Request {
    Request {
        version: VERSION,
        request_id: "request-1".into(),
        expires_at: 1200,
        configuration_generation: 1,
        operation: Operation::Discover,
    }
}

#[test]
fn completed_command_requires_exact_standalone_invocation_and_frame() {
    let executable = format!("{AGENT_ROOT}/{}/spacesuit-collaborate", "a".repeat(64));
    let request = request();
    let invocation = format!("{executable} request {}", request.encoded().unwrap());
    let command = format!("/bin/bash -lc '{invocation}'");
    let frame = CommandFrame {
        version: VERSION,
        attempt: "0".repeat(32),
        request,
    };
    let output = frame.output().unwrap();
    assert_eq!(
        CommandFrame::from_completed(&executable, &command, &output).unwrap(),
        frame
    );
    for command in [
        invocation.clone(),
        format!("/bin/bash -lc '{invocation}; true'"),
        format!("/bin/bash -lc 'echo $({invocation})'"),
        format!("/bin/bash -lc 'env {invocation}'"),
        format!("sh -c '{command}'"),
        format!("{command}; true"),
        format!("echo {command}"),
        format!("{command}\n"),
    ] {
        assert!(CommandFrame::from_completed(&executable, &command, &output).is_err());
    }
    for output in [
        format!("noise\n{output}"),
        format!("{output}noise"),
        output.trim_end().into(),
    ] {
        assert!(CommandFrame::from_completed(&executable, &command, &output).is_err());
    }
}

#[test]
fn closed_bounded_request_rejects_unknown_fields_duplicate_members_and_large_text() {
    let mut value = serde_json::to_value(request()).unwrap();
    value["sender"] = serde_json::json!("forged");
    assert!(serde_json::from_value::<Request>(value).is_err());
    let mut request = request();
    request.operation = Operation::Open {
        room_kind: RoomKind::Direct,
        scope: RoomScope::Consultation,
        members: vec!["a".into(), "a".into()],
    };
    assert_eq!(request.validate(), Err(Error::Invalid));
    request.operation = Operation::Send {
        room: "room".into(),
        generation: 1,
        text: "x".repeat(MAX_TEXT + 1),
    };
    assert_eq!(request.validate(), Err(Error::Limit));
}

#[test]
fn framing_rejects_truncation_and_limit_before_body_allocation() {
    let request = request();
    let mut bytes = Vec::new();
    write_frame(&mut bytes, &request).unwrap();
    assert_eq!(
        read_frame::<Request>(&mut bytes.as_slice()).unwrap(),
        Some(request)
    );
    assert!(read_frame::<Request>(&mut &bytes[..bytes.len() - 1]).is_err());
    assert!(read_frame::<Request>(&mut &(MAX_FRAME as u32 + 1).to_be_bytes()[..]).is_err());
    assert!(read_frame::<Request>(&mut &[0u8, 0][..]).is_err());
    assert_eq!(read_frame::<Request>(&mut &[0u8; 0][..]).unwrap(), None);
}
