use crate::SessionError;

/// Result of one non-blocking poll of the exact existing app-server.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum AppServerPoll {
    Message(Vec<u8>),
    Idle,
    Closed,
}

/// The only upstream capability available to a session engine.
pub trait AppServerPort {
    fn send(&mut self, frame: &[u8]) -> Result<(), SessionError>;
    fn poll(&mut self) -> Result<AppServerPoll, SessionError>;
}
