use std::sync::mpsc::{self, Receiver, SyncSender};
use std::sync::{Arc, Mutex, PoisonError};

use brul_window::{Waker, WindowCommand, WindowKey};

use crate::{RunError, StateId, Value};

type Reply = SyncSender<Option<RunError>>;

pub enum Message {
    Set(String, Value),
    Call(String, Vec<Value>),
    Invoke(Box<dyn std::any::Any + Send>),
    Widget {
        state: StateId,
        event: String,
        arguments: Vec<Value>,
    },
    Tracked {
        message: Box<Message>,
        reply: Reply,
    },
}

impl std::fmt::Debug for Message {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Set(name, value) => formatter
                .debug_tuple("Set")
                .field(name)
                .field(value)
                .finish(),
            Self::Call(name, arguments) => formatter
                .debug_tuple("Call")
                .field(name)
                .field(arguments)
                .finish(),
            Self::Invoke(_) => formatter.write_str("Invoke(..)"),
            Self::Widget {
                state,
                event,
                arguments,
            } => formatter
                .debug_struct("Widget")
                .field("state", state)
                .field("event", event)
                .field("arguments", arguments)
                .finish(),
            Self::Tracked { message, .. } => {
                formatter.debug_tuple("Tracked").field(message).finish()
            }
        }
    }
}

pub struct Receipt {
    reply: Receiver<Option<RunError>>,
    cached: Option<Option<RunError>>,
}

fn finish(received: Result<Option<RunError>, mpsc::RecvError>) -> Result<(), RunError> {
    match received {
        Ok(None) => Ok(()),
        Ok(Some(error)) => Err(error),
        Err(_) => Err(RunError::WorkerGone),
    }
}

impl Receipt {
    pub fn wait(mut self) -> Result<(), RunError> {
        match self.cached.take() {
            Some(result) => finish(Ok(result)),
            None => finish(self.reply.recv()),
        }
    }

    pub fn try_result(&mut self) -> Option<Result<(), RunError>> {
        if let Some(result) = self.cached.take() {
            return Some(finish(Ok(result)));
        }
        match self.reply.try_recv() {
            Ok(result) => Some(finish(Ok(result))),
            Err(mpsc::TryRecvError::Empty) => None,
            Err(mpsc::TryRecvError::Disconnected) => Some(Err(RunError::WorkerGone)),
        }
    }
}

#[derive(Debug)]
pub struct ScopedMessage {
    pub(crate) window: WindowKey,
    pub(crate) message: Message,
}

/// A path from a background thread into the DSL: `Handle` is addressed to a
/// window, cloneable, outlives the thread and is safe after the event loop
/// exits.
#[derive(Clone)]
pub struct Handle {
    queue: Arc<Mutex<Vec<ScopedMessage>>>,
    waker: Waker,
    window: WindowKey,
}

impl Handle {
    pub(crate) fn new(
        queue: Arc<Mutex<Vec<ScopedMessage>>>,
        waker: Waker,
        window: WindowKey,
    ) -> Self {
        Self {
            queue,
            waker,
            window,
        }
    }

    pub fn window(&self, window: WindowKey) -> Self {
        Self {
            window,
            ..self.clone()
        }
    }

    pub fn set(&self, name: &str, value: impl Into<Value>) {
        self.push(Message::Set(name.to_owned(), value.into()));
    }

    pub fn capture_state(&self, state: impl Into<String>, after_frames: u32) {
        self.waker.command(
            self.window,
            WindowCommand::CaptureFrame {
                label: state.into(),
                after_frames,
            },
        );
    }

    pub fn call(&self, function: &str) {
        self.call_with(function, Vec::new());
    }

    /// Calls a script function with `arguments` and wakes the event loop.
    pub fn call_with(&self, function: &str, arguments: Vec<Value>) {
        self.push(Message::Call(function.to_owned(), arguments));
    }

    pub fn try_set(&self, name: &str, value: impl Into<Value>) -> Receipt {
        self.tracked(Message::Set(name.to_owned(), value.into()))
    }

    pub fn try_call(&self, function: &str, arguments: Vec<Value>) -> Receipt {
        self.tracked(Message::Call(function.to_owned(), arguments))
    }

    fn tracked(&self, message: Message) -> Receipt {
        let (reply, receiver) = mpsc::sync_channel(1);
        self.push(Message::Tracked {
            message: Box::new(message),
            reply,
        });
        Receipt {
            reply: receiver,
            cached: None,
        }
    }

    pub fn widget(&self, state: StateId, event: impl Into<String>, arguments: Vec<Value>) {
        self.push(Message::Widget {
            state,
            event: event.into(),
            arguments,
        });
    }

    pub fn send<M: Into<Message> + Send + 'static>(&self, message: M) {
        self.push(message.into());
    }

    fn push(&self, message: Message) {
        self.queue
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(ScopedMessage {
                window: self.window,
                message,
            });
        self.waker.wake();
    }
}

pub(crate) fn take(queue: &Mutex<Vec<ScopedMessage>>) -> Vec<ScopedMessage> {
    let mut queue = queue.lock().unwrap_or_else(PoisonError::into_inner);
    std::mem::take(&mut queue)
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use brul_window::WindowKey;

    use super::{Message, Receipt, RunError, ScopedMessage, mpsc, take};

    #[test]
    fn a_message_crosses_threads() {
        fn assert_send<T: Send>() {}
        assert_send::<ScopedMessage>();
    }

    #[test]
    fn a_receipt_waits_for_one_result() {
        let (reply, receiver) = mpsc::sync_channel(1);
        let mut receipt = Receipt {
            reply: receiver,
            cached: None,
        };
        assert!(receipt.try_result().is_none());
        reply.send(None).expect("reply");
        assert!(receipt.wait().is_ok());
    }

    #[test]
    fn a_receipt_keeps_the_error_type() {
        let (reply, receiver) = mpsc::sync_channel(1);
        let mut receipt = Receipt {
            reply: receiver,
            cached: None,
        };
        reply.send(Some(RunError::EventDepth)).expect("reply");
        assert!(matches!(
            receipt.try_result(),
            Some(Err(RunError::EventDepth))
        ));
    }

    #[test]
    fn taking_drains_the_queue() {
        let queue = Mutex::new(vec![ScopedMessage {
            window: WindowKey(1),
            message: Message::Call("refresh".to_owned(), Vec::new()),
        }]);

        let messages = take(&queue);
        assert_eq!(messages.len(), 1);
        assert_eq!(messages[0].window, WindowKey(1));
        assert!(
            matches!(&messages[0].message, Message::Call(name, arguments) if name == "refresh" && arguments.is_empty())
        );
        assert!(take(&queue).is_empty());
    }

    #[test]
    fn message_debug_covers_every_variant() {
        use crate::{StateId, Value};

        let (reply, _receiver) = mpsc::sync_channel(1);
        let messages = [
            Message::Set("name".to_owned(), Value::String("x".into())),
            Message::Call("refresh".to_owned(), vec![Value::Bool(true)]),
            Message::Invoke(Box::new(7_u32)),
            Message::Widget {
                state: StateId::source("test", "widget"),
                event: "click".to_owned(),
                arguments: vec![Value::Number(1.0)],
            },
            Message::Tracked {
                message: Box::new(Message::Call("inner".to_owned(), Vec::new())),
                reply,
            },
        ];

        for message in messages {
            let rendered = format!("{message:?}");
            assert!(!rendered.is_empty());
        }
    }
}
