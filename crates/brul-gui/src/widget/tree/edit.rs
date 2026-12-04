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

    pub fn input_text(&self, id: WidgetId) -> Option<String> {
        let Content::Input { edit, .. } = &self.node(id)?.data else {
            return None;
        };
        Some(edit.text().to_owned())
    }

    pub fn set_input_text(&mut self, id: WidgetId, text: String) -> bool {
        let Some(&slot) = self.index.get(&id) else {
            return false;
        };
        let Content::Input { edit, .. } = &mut self.nodes[slot.index()].data else {
            return false;
        };
        if edit.text() == text {
            return false;
        }
        edit.set_text(text);
        edit.set_anchor(edit.caret());
        self.stale.insert(slot);
        self.invalidate_layout();
        true
    }

    pub fn set_selection_range(&mut self, id: WidgetId, anchor: usize, caret: usize) -> bool {
        let Some(slot) = self.index.get(&id).copied() else {
            return false;
        };
        let changed = {
            let Content::Input { edit, .. } = &mut self.nodes[slot.index()].data else {
                return false;
            };
            let len = edit.text().len();
            if anchor > len
                || caret > len
                || !edit.text().is_char_boundary(anchor)
                || !edit.text().is_char_boundary(caret)
            {
                return false;
            }
            let before = (edit.anchor(), edit.caret());
            edit.set_selection(anchor, caret);
            before != (edit.anchor(), edit.caret())
        };
        if !changed {
            return false;
        }
        self.stale.insert(slot);
        self.reveal_caret();
        self.invalidate_snapshot();
        true
    }

    pub fn set_input_preedit(&mut self, id: WidgetId, text: String) -> bool {
        let Some(slot) = self.index.get(&id).copied() else {
            return false;
        };
        let changed = {
            let Content::Input { edit, .. } = &mut self.nodes[slot.index()].data else {
                return false;
            };
            if edit.preedit() == text {
                return false;
            }
            edit.set_preedit(text);
            true
        };
        self.stale.insert(slot);
        self.invalidate_layout();
        changed
    }
}
