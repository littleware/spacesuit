//! The private Controller endpoint feeds the Hub's existing owner queue.
use super::{ADMIN_IO_TIMEOUT, HubOwnerEvent, HubRuntimeError};
use spacesuit_core::runtime_control::private_tls::{
    ControlTlsAcceptor, ControlTlsIdentity, ControlTlsMaterial, ControlTlsRole, ControlTlsStream,
};
use std::{
    io::{self, Read, Write},
    net::TcpListener,
    os::unix::net::UnixStream,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::SyncSender,
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

pub(super) enum AdminConnection {
    Local(UnixStream),
    Controller(Box<ControlTlsStream>),
}

impl AdminConnection {
    pub(super) fn controller_only(&self) -> bool {
        matches!(self, Self::Controller(_))
    }

    pub(super) fn configure_io(&self) {
        // TLS sockets already carry this bound from authentication.
        if let Self::Local(stream) = self {
            stream.set_read_timeout(Some(ADMIN_IO_TIMEOUT)).ok();
            stream.set_write_timeout(Some(ADMIN_IO_TIMEOUT)).ok();
        }
    }
}

impl Read for AdminConnection {
    fn read(&mut self, bytes: &mut [u8]) -> io::Result<usize> {
        match self {
            Self::Local(stream) => stream.read(bytes),
            Self::Controller(stream) => stream.read(bytes),
        }
    }
}

impl Write for AdminConnection {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        match self {
            Self::Local(stream) => stream.write(bytes),
            Self::Controller(stream) => stream.write(bytes),
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        match self {
            Self::Local(stream) => stream.flush(),
            Self::Controller(stream) => stream.flush(),
        }
    }
}

pub(super) struct HubControlListener {
    stopping: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
}

impl HubControlListener {
    pub(super) fn start(
        config: super::HubControlConfig,
        controller: super::RuntimeControllerClient,
        requests: SyncSender<HubOwnerEvent>,
    ) -> Result<Self, HubRuntimeError> {
        let listener = TcpListener::bind(config.address).map_err(|_| unavailable())?;
        listener.set_nonblocking(true).map_err(|_| unavailable())?;
        let stopping = Arc::new(AtomicBool::new(false));
        let stopped = stopping.clone();
        let worker = thread::Builder::new()
            .name("spacesuit-hub-control".into())
            .spawn(move || {
                let acceptor = ControlTlsAcceptor::default();
                let identity = ControlTlsIdentity::new(&config.installation);
                let mut workers = Vec::<JoinHandle<()>>::new();
                let mut reload_at = Instant::now();
                let mut checked_generation = None;
                let mut health_at = Instant::now();
                while !stopped.load(Ordering::Acquire) {
                    if Instant::now() >= reload_at {
                        let installed = ControlTlsMaterial::load_projected(&config.tls_directory)
                            .and_then(|material| {
                                acceptor.install(&material, &identity, ControlTlsRole::Hub)?;
                                Ok(material.generation())
                            });
                        match installed {
                            Ok(generation) => {
                                // Renewal must progress even when the Hub is
                                // disabled and has no Slack or lifecycle work.
                                // A periodic fresh request also confirms a
                                // restarted Controller with unchanged trust.
                                if checked_generation.as_ref() != Some(&generation)
                                    || Instant::now() >= health_at
                                {
                                    let _ = controller.health();
                                    checked_generation = Some(generation);
                                    health_at = Instant::now() + Duration::from_secs(5);
                                }
                            }
                            Err(_) => {
                                checked_generation = None;
                                if acceptor.close().is_err() {
                                    break;
                                }
                            }
                        }
                        reload_at = Instant::now() + Duration::from_secs(1);
                    }
                    let mut index = 0;
                    while index < workers.len() {
                        if workers[index].is_finished() {
                            let _ = workers.swap_remove(index).join();
                        } else {
                            index += 1;
                        }
                    }
                    match listener.accept() {
                        Ok((socket, _)) if workers.len() < 8 => {
                            let acceptor = acceptor.clone();
                            let requests = requests.clone();
                            let Ok(worker) = thread::Builder::new()
                                .name("spacesuit-hub-control-auth".into())
                                .spawn(move || {
                                    if let Ok(stream) = acceptor.accept(socket, ADMIN_IO_TIMEOUT) {
                                        // No second queue or wait behind a full owner queue.
                                        let _ = requests.try_send(HubOwnerEvent::Admin(
                                            AdminConnection::Controller(Box::new(stream)),
                                        ));
                                    }
                                })
                            else {
                                break;
                            };
                            workers.push(worker);
                        }
                        Ok(_) => {}
                        Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                            thread::park_timeout(Duration::from_millis(100));
                        }
                        Err(_) => break,
                    }
                }
                let _ = acceptor.close();
                for worker in workers {
                    let _ = worker.join();
                }
            })
            .map_err(|_| unavailable())?;
        Ok(Self {
            stopping,
            worker: Some(worker),
        })
    }
}

impl Drop for HubControlListener {
    fn drop(&mut self) {
        self.stopping.store(true, Ordering::Release);
        if let Some(worker) = self.worker.take() {
            worker.thread().unpark();
            let _ = worker.join();
        }
    }
}

fn unavailable() -> HubRuntimeError {
    HubRuntimeError::new("HUB_IO", "private Hub control listener cannot be started")
}
