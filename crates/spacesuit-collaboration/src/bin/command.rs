use spacesuit_collaboration_protocol::*;
use std::{env, fs, io::Read};

fn main() {
    if let Err(error) = run() {
        eprintln!("{error}");
        std::process::exit(1);
    }
}
fn run() -> Result<(), Error> {
    let args = env::args().skip(1).take(5).collect::<Vec<_>>();
    match args.as_slice() {
        [operation, value] if operation == "encode" => {
            if value.len() > MAX_REQUEST {
                return Err(Error::Limit);
            }
            let request: Request = serde_json::from_str(value).map_err(|_| Error::Invalid)?;
            println!("{}", request.encoded()?);
        }
        [operation, value] if operation == "request" => {
            let request = Request::decode(value)?;
            let mut bytes = [0_u8; 16];
            getrandom::getrandom(&mut bytes).map_err(|_| Error::Unavailable)?;
            let attempt = bytes.iter().map(|v| format!("{v:02x}")).collect();
            print!(
                "{}",
                CommandFrame {
                    version: VERSION,
                    attempt,
                    request
                }
                .output()?
            );
        }
        [operation, encoded] if operation == "receipt" => {
            let frame = CommandFrame::decode(encoded)?;
            let attempt = frame.attempt;
            let request_id = frame.request.request_id.clone();
            let expected_digest = frame.request.content_digest()?;
            let name = format!(
                "attachment-{}",
                digest(format!("collaboration-{attempt}").as_bytes())
            );
            let path = std::path::Path::new(RECEIPT_ROOT).join(name);
            let before = fs::symlink_metadata(&path).map_err(|_| Error::Unavailable)?;
            if !before.is_file() || before.len() > MAX_RECEIPT as u64 {
                return Err(Error::Invalid);
            }
            let file = fs::File::open(&path).map_err(|_| Error::Unavailable)?;
            let opened = file.metadata().map_err(|_| Error::Unavailable)?;
            if !opened.is_file() || opened.len() != before.len() {
                return Err(Error::Conflict);
            }
            #[cfg(unix)]
            {
                use std::os::unix::fs::MetadataExt;
                if before.dev() != opened.dev() || before.ino() != opened.ino() {
                    return Err(Error::Conflict);
                }
            }
            let mut bytes = Vec::new();
            file.take(MAX_RECEIPT as u64 + 1)
                .read_to_end(&mut bytes)
                .map_err(|_| Error::Unavailable)?;
            if bytes.len() > MAX_RECEIPT {
                return Err(Error::Limit);
            }
            let receipt: Receipt = serde_json::from_slice(&bytes).map_err(|_| Error::Invalid)?;
            if receipt.attempt != attempt
                || receipt.request_id != request_id
                || receipt.digest != expected_digest
                || receipt.bytes()? != bytes
            {
                return Err(Error::Conflict);
            }
            println!("{}", String::from_utf8(bytes).map_err(|_| Error::Invalid)?);
        }
        _ => return Err(Error::Invalid),
    }
    Ok(())
}
