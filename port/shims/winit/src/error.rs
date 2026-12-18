//! Error types matching winit 0.30.

use std::{error, fmt, io};

/// An error that may be generated when requesting winit state.
#[derive(Debug)]
pub enum ExternalError {
    NotSupported(NotSupportedError),
    Ignored,
    Os(OsError),
}

/// The requested operation is not supported by the backend.
#[derive(Clone)]
pub struct NotSupportedError {
    _marker: (),
}

impl NotSupportedError {
    pub(crate) fn new() -> Self {
        Self { _marker: () }
    }
}

/// The OS cannot perform the requested operation.
#[derive(Debug)]
pub struct OsError {
    message: String,
}

impl OsError {
    pub(crate) fn new(message: impl Into<String>) -> Self {
        Self { message: message.into() }
    }
}

/// A general error that may occur while running the event loop.
#[derive(Debug)]
pub enum EventLoopError {
    NotSupported(NotSupportedError),
    Os(OsError),
    RecreationAttempt,
    ExitFailure(i32),
}

impl From<OsError> for EventLoopError {
    fn from(value: OsError) -> Self {
        Self::Os(value)
    }
}

impl fmt::Debug for NotSupportedError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("NotSupportedError").finish()
    }
}

impl fmt::Display for NotSupportedError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.pad("the requested operation is not supported by Winit")
    }
}

impl fmt::Display for OsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.pad(&self.message)
    }
}

impl fmt::Display for ExternalError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotSupported(e) => e.fmt(f),
            Self::Ignored => write!(f, "Operation was ignored"),
            Self::Os(e) => e.fmt(f),
        }
    }
}

impl fmt::Display for EventLoopError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotSupported(e) => e.fmt(f),
            Self::Os(e) => e.fmt(f),
            Self::RecreationAttempt => write!(f, "EventLoop can't be recreated"),
            Self::ExitFailure(status) => write!(f, "Exit Failure: {status}"),
        }
    }
}

impl error::Error for NotSupportedError {}
impl error::Error for ExternalError {}
impl error::Error for OsError {}
impl error::Error for EventLoopError {}

impl From<io::Error> for OsError {
    fn from(error: io::Error) -> Self {
        Self::new(error.to_string())
    }
}
