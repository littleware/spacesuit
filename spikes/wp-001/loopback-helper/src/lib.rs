use std::ffi::{OsStr, OsString};
use std::fmt;
use std::io::{self, Write};
use std::net::{Shutdown, SocketAddr, TcpStream};
use std::str::FromStr;
use std::sync::mpsc;
use std::thread::{self, JoinHandle};

pub const USAGE: &str = "usage: loopback-helper <literal-loopback-ip:port>";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum UsageError {
    ArgumentCount,
    NonUtf8Endpoint,
    InvalidEndpoint,
    NonLoopbackAddress,
    ZeroPort,
}

impl fmt::Display for UsageError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let message = match self {
            Self::ArgumentCount => "expected exactly one endpoint argument",
            Self::NonUtf8Endpoint => "endpoint must be a UTF-8 literal IP address and port",
            Self::InvalidEndpoint => "endpoint must be a literal IP address and port",
            Self::NonLoopbackAddress => "endpoint IP address must be loopback",
            Self::ZeroPort => "endpoint port must be nonzero",
        };
        formatter.write_str(message)
    }
}

impl std::error::Error for UsageError {}

pub fn parse_endpoint_args<I, S>(args: I) -> Result<SocketAddr, UsageError>
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    let mut args = args.into_iter();
    let endpoint = args.next().ok_or(UsageError::ArgumentCount)?;
    if args.next().is_some() {
        return Err(UsageError::ArgumentCount);
    }
    parse_endpoint(endpoint.as_ref())
}

fn parse_endpoint(endpoint: &OsStr) -> Result<SocketAddr, UsageError> {
    let endpoint = endpoint.to_str().ok_or(UsageError::NonUtf8Endpoint)?;
    let address = SocketAddr::from_str(endpoint).map_err(|_| UsageError::InvalidEndpoint)?;
    if address.port() == 0 {
        return Err(UsageError::ZeroPort);
    }
    if !address.ip().is_loopback() {
        return Err(UsageError::NonLoopbackAddress);
    }
    Ok(address)
}

enum Completion {
    Upload(io::Result<u64>),
    Download(io::Result<u64>),
}

pub fn connect_and_relay(endpoint: SocketAddr) -> io::Result<()> {
    if !endpoint.ip().is_loopback() || endpoint.port() == 0 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "connector endpoint must be loopback with a nonzero port",
        ));
    }

    let control = TcpStream::connect(endpoint)?;
    relay_stdio(control)
}

fn relay_stdio(control: TcpStream) -> io::Result<()> {
    let mut upload_stream = control.try_clone()?;
    let mut download_stream = control.try_clone()?;
    let (sender, receiver) = mpsc::channel();

    let upload_sender = sender.clone();
    let upload = thread::Builder::new()
        .name("loopback-upload".into())
        .spawn(move || {
            let result = copy_stdin(&mut upload_stream);
            let _ = upload_sender.send(Completion::Upload(result));
        })?;

    let download = match thread::Builder::new()
        .name("loopback-download".into())
        .spawn(move || {
            let result = copy_stdout(&mut download_stream);
            let _ = sender.send(Completion::Download(result));
        }) {
        Ok(handle) => handle,
        Err(error) => {
            let _ = control.shutdown(Shutdown::Both);
            return Err(error);
        }
    };

    let first = receiver
        .recv()
        .map_err(|_| io::Error::other("relay workers terminated unexpectedly"))?;

    match first {
        Completion::Upload(upload_result) => {
            join_worker(upload)?;
            if let Err(error) = upload_result {
                let _ = control.shutdown(Shutdown::Both);
                join_worker(download)?;
                return Err(error);
            }

            let second = receiver
                .recv()
                .map_err(|_| io::Error::other("download worker terminated unexpectedly"))?;
            let _ = control.shutdown(Shutdown::Both);
            join_worker(download)?;
            match second {
                Completion::Download(result) => result.map(|_| ()),
                Completion::Upload(_) => Err(io::Error::other("duplicate upload completion")),
            }
        }
        Completion::Download(download_result) => {
            join_worker(download)?;
            let _ = control.shutdown(Shutdown::Both);

            // A terminal may keep stdin open after the peer has closed. Do not
            // wait forever for that blocking read. Shutting down the shared
            // socket makes any later write fail without retaining a connection.
            if upload.is_finished() {
                join_worker(upload)?;
            } else {
                drop(upload);
            }
            download_result.map(|_| ())
        }
    }
}

fn copy_stdin(stream: &mut TcpStream) -> io::Result<u64> {
    let result = {
        let stdin = io::stdin();
        let mut input = stdin.lock();
        io::copy(&mut input, stream)
    };
    let shutdown = stream.shutdown(Shutdown::Write);
    match result {
        Ok(bytes) => {
            shutdown?;
            Ok(bytes)
        }
        Err(error) => Err(error),
    }
}

fn copy_stdout(stream: &mut TcpStream) -> io::Result<u64> {
    let stdout = io::stdout();
    let mut output = stdout.lock();
    let bytes = io::copy(stream, &mut output)?;
    output.flush()?;
    Ok(bytes)
}

fn join_worker(worker: JoinHandle<()>) -> io::Result<()> {
    worker
        .join()
        .map_err(|_| io::Error::other("relay worker terminated unexpectedly"))
}

pub fn args_without_program() -> impl Iterator<Item = OsString> {
    std::env::args_os().skip(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_literal_ipv4_and_ipv6_loopback_endpoints() {
        assert_eq!(
            parse_endpoint_args(["127.0.0.1:4500"]).unwrap(),
            "127.0.0.1:4500".parse().unwrap()
        );
        assert_eq!(
            parse_endpoint_args(["127.42.7.9:65535"]).unwrap(),
            "127.42.7.9:65535".parse().unwrap()
        );
        assert_eq!(
            parse_endpoint_args(["[::1]:4500"]).unwrap(),
            "[::1]:4500".parse().unwrap()
        );
    }

    #[test]
    fn rejects_missing_and_extra_arguments() {
        assert_eq!(
            parse_endpoint_args::<[&str; 0], &str>([]),
            Err(UsageError::ArgumentCount)
        );
        assert_eq!(
            parse_endpoint_args(["127.0.0.1:4500", "extra"]),
            Err(UsageError::ArgumentCount)
        );
    }

    #[test]
    fn rejects_names_and_non_loopback_addresses() {
        assert_eq!(
            parse_endpoint_args(["localhost:4500"]),
            Err(UsageError::InvalidEndpoint)
        );
        assert_eq!(
            parse_endpoint_args(["0.0.0.0:4500"]),
            Err(UsageError::NonLoopbackAddress)
        );
        assert_eq!(
            parse_endpoint_args(["192.0.2.10:4500"]),
            Err(UsageError::NonLoopbackAddress)
        );
        assert_eq!(
            parse_endpoint_args(["[2001:db8::1]:4500"]),
            Err(UsageError::NonLoopbackAddress)
        );
    }

    #[test]
    fn rejects_zero_or_missing_ports_and_non_endpoint_syntax() {
        assert_eq!(
            parse_endpoint_args(["127.0.0.1:0"]),
            Err(UsageError::ZeroPort)
        );
        assert_eq!(
            parse_endpoint_args(["127.0.0.1"]),
            Err(UsageError::InvalidEndpoint)
        );
        assert_eq!(
            parse_endpoint_args(["ws://127.0.0.1:4500"]),
            Err(UsageError::InvalidEndpoint)
        );
    }

    #[test]
    fn connection_boundary_rechecks_loopback_invariant() {
        let non_loopback: SocketAddr = "192.0.2.10:4500".parse().unwrap();
        let zero_port: SocketAddr = "127.0.0.1:0".parse().unwrap();

        assert_eq!(
            connect_and_relay(non_loopback).unwrap_err().kind(),
            io::ErrorKind::InvalidInput
        );
        assert_eq!(
            connect_and_relay(zero_port).unwrap_err().kind(),
            io::ErrorKind::InvalidInput
        );
    }
}
