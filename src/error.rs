use brul_window::{Backend, UnknownBackend, WindowError, WindowKey};

use crate::{StateId, ViewError};

#[derive(Debug, thiserror::Error)]
pub enum RunError {
    #[error(transparent)]
    Core(#[from] crate::CoreError),
    #[error(transparent)]
    View(#[from] ViewError),
    #[error(transparent)]
    Window(#[from] WindowError),
    #[error("no window declarations")]
    NoWindows,
    #[error("{0} is not declared")]
    UnknownWindow(WindowKey),
    #[error("window {0} is not declared")]
    UnknownWindowName(String),
    #[error("window {0} declares a widget tree")]
    TreeExpected(&'static str),
    #[error("window {0} declares a raw gpu surface")]
    RawExpected(&'static str),
    #[error("command {0} is not declared")]
    UnknownCommand(&'static str),
    #[error("event chain is too deep")]
    EventDepth,
    #[error("widget {0:?} is unknown")]
    UnknownWidget(StateId),
    #[error(transparent)]
    Backend(#[from] UnknownBackend),
    #[error("expected a backend after --backend")]
    BackendArgument,
    #[error(
        "window {window}: {requested} backend was selected, but shader effects require gpu; declare Backend::Gpu or run with --backend gpu"
    )]
    BackendConflict {
        window: &'static str,
        requested: Backend,
    },
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error("the event loop exited before the operation was applied")]
    WorkerGone,
    #[cfg(debug_assertions)]
    #[error("screenshot request: {0}")]
    Capture(String),
}
