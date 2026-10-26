use super::{ControlTlsIdentity, ControlTlsMaterial, ControlTlsRole};
use crate::configuration::Digest;
use rustls::{ServerConfig, ServerConnection, StreamOwned};
use std::{
    io::{self, Read, Write},
    net::{Shutdown, TcpStream},
    sync::{
        Arc, Mutex, Weak,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

/// Shared by each endpoint's bounded connection workers and credential renewal.
/// Admission and retirement use the same lock, including sockets mid-handshake.
#[derive(Clone, Default)]
pub struct ControlTlsAcceptor(Arc<Mutex<Option<Generation>>>);

struct Generation {
    authority: Digest,
    certificate: Digest,
    config: Arc<ServerConfig>,
    admitted: Arc<AtomicBool>,
    peer_confirmed: Arc<AtomicBool>,
    connections: Vec<Weak<TcpStream>>,
}

impl ControlTlsAcceptor {
    /// Invalid replacement material closes this endpoint. Administration and
    /// admitted environment work are independent of this transport's liveness.
    pub fn install(
        &self,
        material: &ControlTlsMaterial,
        identity: &ControlTlsIdentity,
        role: ControlTlsRole,
    ) -> io::Result<()> {
        let config = match material.server_config(identity, role) {
            Ok(config) => config,
            Err(error) => {
                self.close()?;
                return Err(error);
            }
        };
        let mut current = self.0.lock().map_err(|_| closed())?;
        let authority = material.generation();
        let certificate = Digest::of_bytes(material.certificate.as_ref());
        if current.as_ref().is_some_and(|current| {
            current.authority == authority && current.certificate == certificate
        }) {
            return Ok(());
        }
        retire(current.take())?;
        *current = Some(Generation {
            authority,
            certificate,
            config,
            admitted: Arc::new(AtomicBool::new(true)),
            peer_confirmed: Arc::new(AtomicBool::new(false)),
            connections: Vec::new(),
        });
        Ok(())
    }

    pub fn close(&self) -> io::Result<()> {
        let mut current = self.0.lock().map_err(|_| closed())?;
        retire(current.take())
    }

    pub fn generation(&self) -> io::Result<Option<Digest>> {
        Ok(self
            .0
            .lock()
            .map_err(|_| closed())?
            .as_ref()
            .map(|current| current.authority.clone()))
    }

    /// A confirmed protocol response proves a fresh authenticated request used
    /// this generation. Retiring a generation also retires this confirmation.
    pub fn confirmed_generation(&self) -> io::Result<Option<Digest>> {
        Ok(self
            .0
            .lock()
            .map_err(|_| closed())?
            .as_ref()
            .filter(|current| current.peer_confirmed.load(Ordering::Acquire))
            .map(|current| current.authority.clone()))
    }

    /// Call only after acquiring the service's existing bounded connection quota.
    pub fn accept(&self, socket: TcpStream, timeout: Duration) -> io::Result<ControlTlsStream> {
        // Accepted sockets inherit nonblocking mode on macOS. This transport
        // uses blocking I/O bounded by the existing read/write timeouts.
        socket.set_nonblocking(false)?;
        socket.set_read_timeout(Some(timeout))?;
        socket.set_write_timeout(Some(timeout))?;
        let handle = Arc::new(socket.try_clone()?);
        let (config, admitted, confirmed) = {
            let mut current = self.0.lock().map_err(|_| closed())?;
            let current = current.as_mut().ok_or_else(closed)?;
            current
                .connections
                .retain(|stream| stream.strong_count() > 0);
            current.connections.push(Arc::downgrade(&handle));
            (
                current.config.clone(),
                current.admitted.clone(),
                current.peer_confirmed.clone(),
            )
        };
        let connection = ServerConnection::new(config).map_err(|_| closed())?;
        let mut stream = ControlTlsStream {
            tls: StreamOwned::new(connection, socket),
            admitted,
            confirmed,
            _handle: handle,
        };
        while stream.tls.conn.is_handshaking() {
            stream.check()?;
            stream.tls.conn.complete_io(&mut stream.tls.sock)?;
        }
        stream.check()?;
        Ok(stream)
    }
}

fn retire(generation: Option<Generation>) -> io::Result<()> {
    let Some(generation) = generation else {
        return Ok(());
    };
    generation.admitted.store(false, Ordering::Release);
    let mut failed = false;
    for stream in generation
        .connections
        .into_iter()
        .filter_map(|stream| stream.upgrade())
    {
        if let Err(error) = stream.shutdown(Shutdown::Both) {
            failed |= error.kind() != io::ErrorKind::NotConnected;
        }
    }
    if failed { Err(closed()) } else { Ok(()) }
}

pub struct ControlTlsStream {
    tls: StreamOwned<ServerConnection, TcpStream>,
    admitted: Arc<AtomicBool>,
    confirmed: Arc<AtomicBool>,
    _handle: Arc<TcpStream>,
}

impl ControlTlsStream {
    /// Called only after writing the endpoint's valid health response.
    pub fn confirm_request(&self) -> io::Result<()> {
        self.check()?;
        self.confirmed.store(true, Ordering::Release);
        self.check()
    }

    fn check(&self) -> io::Result<()> {
        if self.admitted.load(Ordering::Acquire) {
            Ok(())
        } else {
            Err(closed())
        }
    }
}

impl Read for ControlTlsStream {
    fn read(&mut self, bytes: &mut [u8]) -> io::Result<usize> {
        self.check()?;
        let count = self.tls.read(bytes)?;
        self.check()?;
        Ok(count)
    }
}

impl Write for ControlTlsStream {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.check()?;
        self.tls.write(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.check()?;
        self.tls.flush()
    }
}

fn closed() -> io::Error {
    io::Error::new(
        io::ErrorKind::ConnectionAborted,
        "private control generation is closed",
    )
}
