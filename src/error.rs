use std::env::VarError;

use brul_window::{UnknownBackend, WindowError, WindowKey};

use crate::{StateId, ViewError};

#[derive(Debug, thiserror::Error)]
pub enum RunError {
    #[error(transparent)]
    Script(#[from] crate::Error),
    #[error(transparent)]
    View(#[from] ViewError),
    #[error(transparent)]
    Window(#[from] WindowError),
    #[error("no window declarations")]
    NoWindows,
    #[error("{0} is not declared")]
    UnknownWindow(WindowKey),
    #[error("event chain is too deep")]
    EventDepth,
    #[error("widget {0:?} is unknown")]
    UnknownWidget(StateId),
    #[error(transparent)]
    Env(#[from] VarError),
    #[error(transparent)]
    Backend(#[from] UnknownBackend),
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error("the event loop exited before the operation was applied")]
    WorkerGone,
    #[cfg(debug_assertions)]
    #[error("screenshot request: {0}")]
    Capture(String),
}
