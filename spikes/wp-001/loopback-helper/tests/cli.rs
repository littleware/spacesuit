use std::io::{self, Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::thread;
use std::time::{Duration, Instant};

const TIMEOUT: Duration = Duration::from_secs(5);

fn binary() -> &'static str {
    env!("CARGO_BIN_EXE_loopback-helper")
}

fn run_rejected(args: &[&str]) {
    let output = Command::new(binary()).args(args).output().unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty());
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(stderr.contains("usage: loopback-helper"));
}

fn accept_bounded(listener: &TcpListener) -> io::Result<TcpStream> {
    listener.set_nonblocking(true)?;
    let deadline = Instant::now() + TIMEOUT;
    loop {
        match listener.accept() {
            Ok((stream, _)) => {
                stream.set_nonblocking(false)?;
                return Ok(stream);
            }
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                if Instant::now() >= deadline {
                    return Err(io::Error::new(io::ErrorKind::TimedOut, "accept timed out"));
                }
                thread::sleep(Duration::from_millis(5));
            }
            Err(error) => return Err(error),
        }
    }
}

fn wait_bounded(child: &mut Child) -> io::Result<ExitStatus> {
    let deadline = Instant::now() + TIMEOUT;
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(status);
        }
        if Instant::now() >= deadline {
            child.kill()?;
            let _ = child.wait();
            return Err(io::Error::new(io::ErrorKind::TimedOut, "child timed out"));
        }
        thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn cli_rejects_unsafe_or_ambiguous_endpoints() {
    run_rejected(&[]);
    run_rejected(&["127.0.0.1:4500", "extra"]);
    run_rejected(&["localhost:4500"]);
    run_rejected(&["0.0.0.0:4500"]);
    run_rejected(&["192.0.2.10:4500"]);
    run_rejected(&["127.0.0.1:0"]);
    run_rejected(&["127.0.0.1"]);
}

#[test]
fn relays_unmodified_binary_bytes_in_both_directions_and_half_closes() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let endpoint = listener.local_addr().unwrap();
    let request = b"\0\xffraw\r\n{not-json}\x80".to_vec();
    let greeting = b"\xfepeer-first\0".to_vec();
    let response = b"\x81peer-last\xff".to_vec();

    let expected_request = request.clone();
    let expected_greeting = greeting.clone();
    let expected_response = response.clone();
    let server = thread::spawn(move || -> io::Result<Vec<u8>> {
        let mut stream = accept_bounded(&listener)?;
        stream.set_read_timeout(Some(TIMEOUT))?;
        stream.set_write_timeout(Some(TIMEOUT))?;
        stream.write_all(&expected_greeting)?;
        stream.flush()?;

        let mut received = Vec::new();
        stream.read_to_end(&mut received)?;
        stream.write_all(&expected_response)?;
        stream.flush()?;
        stream.shutdown(Shutdown::Write)?;
        Ok(received)
    });

    let mut child = Command::new(binary())
        .arg(endpoint.to_string())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();

    let mut child_stdin = child.stdin.take().unwrap();
    child_stdin.write_all(&request).unwrap();
    drop(child_stdin);

    let status = wait_bounded(&mut child).unwrap();
    let mut stdout = Vec::new();
    child
        .stdout
        .take()
        .unwrap()
        .read_to_end(&mut stdout)
        .unwrap();
    let mut stderr = Vec::new();
    child
        .stderr
        .take()
        .unwrap()
        .read_to_end(&mut stderr)
        .unwrap();
    let received = server.join().unwrap().unwrap();

    assert!(status.success());
    assert_eq!(stdout, [greeting, response].concat());
    assert!(stderr.is_empty());
    assert_eq!(received, expected_request);
}
