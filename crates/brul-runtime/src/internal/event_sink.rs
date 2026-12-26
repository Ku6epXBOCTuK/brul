use std::sync::Arc;

use super::StateId;

pub trait EventSink: Send + Sync + 'static {
    fn widget(&self, state: StateId, event: &'static str);
}

pub fn emit(sink: &Option<Arc<dyn EventSink>>, state: StateId, event: &'static str) {
    if let Some(sink) = sink {
        sink.widget(state, event);
    }
}
