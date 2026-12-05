use super::*;

impl WidgetTree {
    pub fn raw_paste(&mut self, text: &str) -> Vec<DispatchEvent> {
        vec![DispatchEvent::Raw(RawUiEvent::at(
            self.event_target(),
            RawEvent::paste(text.to_owned()),
        ))]
    }

    pub fn raw_ime(&mut self, kind: ImeKind) -> Vec<DispatchEvent> {
        self.focused().map_or_else(Vec::new, |id| {
            vec![DispatchEvent::raw(id, RawEvent::ime(kind))]
        })
    }
}
