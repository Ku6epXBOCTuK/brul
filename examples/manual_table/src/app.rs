use std::rc::Rc;

use brul::gui::{
    CaretArea, ClipboardData, EventTarget, KeyCode, KeyModifiers, KeyPress, NamedKey, RawEvent,
    RawUiEvent, VerticalAlign, WidgetId,
};
use brul::kit::InputChange;
use brul::{CapabilityContext, Dispatch, HookResult, PainterGuard, Value, ViewError};

use crate::editor::{Editor, FieldDecor, InputSnapshot, TextContent, TextPainter};
use crate::layout::*;
use crate::model::{Column, RowId, TableModel};
use crate::view::{DEFAULT_NOTE, DEFAULT_TITLE, body_text_style};

type ActiveEditor<'a> = Option<(&'a Editor, TextKind)>;

struct PainterSlot {
    key: TextContent,
    decor: Option<FieldDecor>,
    _guard: PainterGuard,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Focus {
    Title,
    Note,
    Cell { row: RowId, column: Column },
    Button(Button),
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum TextKind {
    Title,
    Note,
    Cell(RowId, Column),
}

pub struct TableApp {
    model: TableModel,
    title: Editor,
    note: Editor,
    cell_editor: Option<(RowId, Column, Editor)>,
    focus: Focus,
    last_editor: TextKind,
    hover: Option<Control>,
    pressed: Option<Button>,
    pointer: Option<(i32, i32)>,
    title_painter: Option<PainterSlot>,
    note_painter: Option<PainterSlot>,
    cell_painters: Vec<Option<PainterSlot>>,
}

pub fn attach(context: &CapabilityContext) -> Result<(), ViewError> {
    let rows = *context.component().borrow_mut().state::<usize>();
    let app = TableApp::new(rows, context.scale());
    context.set_state(app);
    context
        .get_state::<TableApp>()
        .expect("table state")
        .borrow_mut()
        .project(context)
}

pub fn raw_event(context: &CapabilityContext, event: &RawUiEvent) -> HookResult {
    let wheel = matches!(event.event, RawEvent::Wheel { .. });
    if let Some(state) = context.get_state::<TableApp>() {
        state.borrow_mut().handle(context, event);
    }
    Ok(if wheel {
        Dispatch::CONTINUE
    } else {
        Dispatch::stop()
    })
}

pub fn cleanup(context: &CapabilityContext) {
    context.remove_state();
}

impl TableApp {
    pub fn new(rows: usize, scale: f32) -> Self {
        let style = body_text_style();
        let title_width = text_max_width(TITLE_WIDTH - 2, TITLE_TEXT_ORIGIN.0);
        let note_width = text_max_width(USABLE_WIDTH, NOTE_TEXT_ORIGIN.0);
        Self {
            model: TableModel::generate(rows),
            title: Editor::new(
                DEFAULT_TITLE,
                style.clone(),
                false,
                Some(title_width),
                scale,
            ),
            note: Editor::new(DEFAULT_NOTE, style, true, Some(note_width), scale),
            cell_editor: None,
            focus: Focus::Note,
            last_editor: TextKind::Note,
            hover: None,
            pressed: None,
            pointer: None,
            title_painter: None,
            note_painter: None,
            cell_painters: (0..SLOTS * Column::ALL.len()).map(|_| None).collect(),
        }
    }

    fn editing_editor(&self) -> Option<&Editor> {
        self.cell_editor.as_ref().map(|(_, _, editor)| editor)
    }

    fn editing_editor_mut(&mut self) -> Option<&mut Editor> {
        self.cell_editor.as_mut().map(|(_, _, editor)| editor)
    }

    fn active_editor(&self) -> ActiveEditor<'_> {
        match self.focus {
            Focus::Title => Some((&self.title, TextKind::Title)),
            Focus::Note => Some((&self.note, TextKind::Note)),
            Focus::Cell { row, column } if self.cell_editor.is_some() => Some((
                self.editing_editor().expect("editor"),
                TextKind::Cell(row, column),
            )),
            _ => None,
        }
    }

    fn text_origin(&self) -> Option<((i32, i32), VerticalAlign)> {
        match self.focus {
            Focus::Title => Some((TITLE_TEXT_ORIGIN, CANVAS_TEXT_ALIGN)),
            Focus::Note => Some((NOTE_TEXT_ORIGIN, CANVAS_TEXT_ALIGN)),
            Focus::Cell { .. } if self.cell_editor.is_some() => {
                Some((CELL_TEXT_ORIGIN, VERTICAL_ALIGN))
            }
            _ => None,
        }
    }

    fn active_editor_mut(&mut self) -> Option<&mut Editor> {
        match self.focus {
            Focus::Title => Some(&mut self.title),
            Focus::Note => Some(&mut self.note),
            Focus::Cell { .. } => self.editing_editor_mut(),
            Focus::Button(_) => None,
        }
    }

    fn can_undo(&self) -> bool {
        match self.last_editor {
            TextKind::Title => !self.title.undo.is_empty(),
            TextKind::Note => !self.note.undo.is_empty(),
            TextKind::Cell(_, _) => self
                .cell_editor
                .as_ref()
                .is_some_and(|(_, _, editor)| !editor.undo.is_empty()),
        }
    }

    fn can_redo(&self) -> bool {
        match self.last_editor {
            TextKind::Title => !self.title.redo.is_empty(),
            TextKind::Note => !self.note.redo.is_empty(),
            TextKind::Cell(_, _) => self
                .cell_editor
                .as_ref()
                .is_some_and(|(_, _, editor)| !editor.redo.is_empty()),
        }
    }

    fn button_enabled(&self, button: Button) -> bool {
        match button {
            Button::Add | Button::Sort => true,
            Button::Delete => match self.focus {
                Focus::Cell { row, .. } => self.model.has_row(row),
                _ => false,
            },
            Button::Undo => self.can_undo(),
            Button::Redo => self.can_redo(),
        }
    }

    fn body_scroll(context: &CapabilityContext) -> i32 {
        context.element_for(ID_BODY).expect("body").scroll_offset()
    }

    fn focus_order(&self, scroll: i32) -> Vec<Focus> {
        let mut order = vec![Focus::Title, Focus::Note];
        if let Some(row) = self.model.row_at_view(Self::first_row(scroll)) {
            order.push(Focus::Cell {
                row,
                column: Column::Title,
            });
        }
        for button in Button::ALL {
            if self.button_enabled(button) {
                order.push(Focus::Button(button));
            }
        }
        order
    }

    fn focus_widget(&self, scroll: i32) -> Option<WidgetId> {
        match self.focus {
            Focus::Title => Some(ID_TITLE),
            Focus::Note => Some(ID_NOTE),
            Focus::Cell { row, column } => self
                .cell_slot(row, scroll)
                .map(|slot| cell_id(slot, column.index())),
            Focus::Button(button) => self
                .button_enabled(button)
                .then(|| button_id(button.index())),
        }
    }

    fn first_row(scroll: i32) -> usize {
        (scroll / ROW_HEIGHT as i32).max(0) as usize
    }

    fn cell_slot(&self, row: RowId, scroll: i32) -> Option<usize> {
        let view = self.model.view_index(row)?;
        let slot = view.checked_sub(Self::first_row(scroll))?;
        (slot < SLOTS).then_some(slot)
    }

    fn commit_editor(&mut self) {
        if let Some((row, column, editor)) = self.cell_editor.take() {
            self.model
                .set_cell(row, column, editor.state.text().to_owned());
        }
    }

    fn start_editor(&mut self, row: RowId, column: Column) -> bool {
        if !column.editable() {
            return false;
        }
        let Some(text) = self.model.cell(row, column) else {
            return false;
        };
        self.focus = Focus::Cell { row, column };
        self.last_editor = TextKind::Cell(row, column);
        let width = text_max_width(cell_content_width(column), CELL_TEXT_ORIGIN.0);
        self.cell_editor = Some((
            row,
            column,
            Editor::new(&text, body_text_style(), false, Some(width), 1.0),
        ));
        true
    }

    fn set_focus(&mut self, focus: Focus) {
        self.commit_editor();
        self.focus = focus;
        match focus {
            Focus::Title => self.last_editor = TextKind::Title,
            Focus::Note => self.last_editor = TextKind::Note,
            Focus::Cell { row, column } => self.last_editor = TextKind::Cell(row, column),
            Focus::Button(_) => {}
        }
    }

    fn move_focus(&mut self, context: &CapabilityContext, forward: bool) {
        self.commit_editor();
        let order = self.focus_order(Self::body_scroll(context));
        let current = order
            .iter()
            .position(|item| *item == self.focus)
            .unwrap_or(0);
        let next = if forward {
            (current + 1) % order.len()
        } else {
            (current + order.len() - 1) % order.len()
        };
        self.set_focus(order[next]);
    }

    fn move_cell_focus(&mut self, context: &CapabilityContext, key: &KeyCode) -> bool {
        let Focus::Cell { row, column } = self.focus else {
            return false;
        };
        let Some(current) = self.model.view_index(row) else {
            return false;
        };
        let last = self.model.row_count().saturating_sub(1);
        let page = (BODY_HEIGHT / ROW_HEIGHT) as usize;
        let (index, column) = match key {
            KeyCode::Named(NamedKey::ArrowLeft) => (
                current,
                Column::ALL[column.index().checked_sub(1).unwrap_or(3)],
            ),
            KeyCode::Named(NamedKey::ArrowRight) => {
                (current, Column::ALL[(column.index() + 1) % 4])
            }
            KeyCode::Named(NamedKey::ArrowUp) => (current.saturating_sub(1), column),
            KeyCode::Named(NamedKey::ArrowDown) => ((current + 1).min(last), column),
            KeyCode::Named(NamedKey::Home) => (0, column),
            KeyCode::Named(NamedKey::End) => (last, column),
            KeyCode::Named(NamedKey::PageUp) => (current.saturating_sub(page), column),
            KeyCode::Named(NamedKey::PageDown) => ((current + page).min(last), column),
            _ => return false,
        };
        let Some(next) = self.model.row_at_view(index) else {
            return false;
        };
        self.set_focus(Focus::Cell { row: next, column });
        self.scroll_row_into_view(context, next);
        true
    }

    fn scroll_row_into_view(&self, context: &CapabilityContext, row: RowId) {
        let Some(view) = self.model.view_index(row) else {
            return;
        };
        let top = view as i32 * ROW_HEIGHT as i32;
        let bottom = top + ROW_HEIGHT as i32;
        let body = context.element_for(ID_BODY).expect("body");
        let current = body.scroll_offset();
        let delta = if top < current {
            top - current
        } else if bottom > current + BODY_HEIGHT as i32 {
            bottom - BODY_HEIGHT as i32 - current
        } else {
            return;
        };
        body.scroll_by(delta);
    }

    fn activate_button(&mut self, context: &CapabilityContext, button: Button) {
        if !self.button_enabled(button) {
            return;
        }
        match button {
            Button::Add => {
                self.commit_editor();
                let row = self.model.add_row();
                self.set_focus(Focus::Cell {
                    row,
                    column: Column::Title,
                });
                self.scroll_row_into_view(context, row);
            }
            Button::Delete => {
                self.commit_editor();
                let Focus::Cell { row, column } = self.focus else {
                    return;
                };
                let Some(view) = self.model.view_index(row) else {
                    return;
                };
                if !self.model.delete_row(row) {
                    return;
                }
                if self.model.row_count() == 0 {
                    self.set_focus(Focus::Note);
                } else {
                    let index = view.min(self.model.row_count() - 1);
                    let next = self.model.row_at_view(index).unwrap_or(RowId(0));
                    self.set_focus(Focus::Cell { row: next, column });
                    self.scroll_row_into_view(context, next);
                }
            }
            Button::Sort => {
                let column = match self.focus {
                    Focus::Cell { column, .. } => column,
                    _ => self
                        .model
                        .sort_order()
                        .map_or(Column::Title, |(column, _)| column),
                };
                self.model.sort_by(column);
                if let Focus::Cell { row, .. } = self.focus {
                    self.scroll_row_into_view(context, row);
                }
            }
            Button::Undo => {
                self.undo_last();
            }
            Button::Redo => {
                self.redo_last();
            }
        }
    }

    fn undo_last(&mut self) {
        match self.last_editor {
            TextKind::Title => {
                self.title.undo();
            }
            TextKind::Note => {
                self.note.undo();
            }
            TextKind::Cell(row, column) => {
                if let Some((_, _, editor)) = self.cell_editor.as_mut()
                    && editor.undo()
                {
                    self.model
                        .set_cell(row, column, editor.state.text().to_owned());
                }
            }
        }
    }

    fn redo_last(&mut self) {
        match self.last_editor {
            TextKind::Title => {
                self.title.redo();
            }
            TextKind::Note => {
                self.note.redo();
            }
            TextKind::Cell(row, column) => {
                if let Some((_, _, editor)) = self.cell_editor.as_mut()
                    && editor.redo()
                {
                    self.model
                        .set_cell(row, column, editor.state.text().to_owned());
                }
            }
        }
    }

    fn handle(&mut self, context: &CapabilityContext, event: &RawUiEvent) {
        let scroll = Self::body_scroll(context);
        match &event.event {
            RawEvent::PointerMove { x, y, .. } => {
                self.pointer = Some((*x, *y));
                self.hover = self.hovered_control(scroll, *x, *y);
                self.pressed = self.hover.and_then(|control| match control {
                    Control::Button(button) => Some(button),
                    _ => None,
                });
            }
            RawEvent::PointerEnter {} => {
                let control = match event.target {
                    brul::gui::EventTarget::Widget(id) => control_of(id),
                    _ => Control::None,
                };
                self.hover = match control {
                    Control::Button(button) if !self.button_enabled(button) => None,
                    Control::None => self.hover,
                    other => Some(other),
                };
                self.pointer = self.control_point(scroll, self.hover);
            }
            RawEvent::Press { x, y, .. } => {
                self.pointer = Some((*x, *y));
                let control = self.hovered_control(scroll, *x, *y);
                self.hover = control;
                self.pressed = match control {
                    Some(Control::Button(button)) if self.button_enabled(button) => Some(button),
                    _ => None,
                };
                match control {
                    Some(Control::Title) | Some(Control::Note) => {
                        self.commit_editor();
                        self.set_focus(if control == Some(Control::Title) {
                            Focus::Title
                        } else {
                            Focus::Note
                        });
                        let id = if control == Some(Control::Title) {
                            ID_TITLE
                        } else {
                            ID_NOTE
                        };
                        self.pointer_caret(context, id, *x, *y);
                    }
                    Some(Control::Header(column)) => {
                        self.commit_editor();
                        self.model.sort_by(column);
                    }
                    Some(Control::Cell { slot, column }) => {
                        if let Some(row) = self.model.row_at_view(Self::first_row(scroll) + slot) {
                            let editing = self
                                .cell_editor
                                .as_ref()
                                .is_some_and(|(current, col, _)| *current == row && *col == column);
                            if editing {
                                if column.editable() {
                                    self.last_editor = TextKind::Cell(row, column);
                                    self.pointer_caret(
                                        context,
                                        cell_id(slot, column.index()),
                                        *x,
                                        *y,
                                    );
                                }
                            } else {
                                self.commit_editor();
                                let was_focused = self.focus == Focus::Cell { row, column };
                                self.set_focus(Focus::Cell { row, column });
                                if was_focused && column.editable() {
                                    self.start_editor(row, column);
                                    self.pointer_caret(
                                        context,
                                        cell_id(slot, column.index()),
                                        *x,
                                        *y,
                                    );
                                }
                            }
                        }
                    }
                    _ => {
                        self.commit_editor();
                    }
                }
            }
            RawEvent::Release { x, y, .. } => {
                self.pointer = Some((*x, *y));
                let released = self.hovered_control(scroll, *x, *y);
                if let Some(button) = self.pressed.take()
                    && released == Some(Control::Button(button))
                {
                    self.activate_button(context, button);
                }
            }
            RawEvent::PointerLeave {} | RawEvent::PointerCancel {} => {
                self.pointer = None;
                self.hover = None;
                self.pressed = None;
            }
            RawEvent::Wheel { .. } => {
                self.commit_editor();
                self.hover = self
                    .pointer
                    .and_then(|(x, y)| self.hovered_control(scroll, x, y));
            }
            RawEvent::Key { key, modifiers } => self.handle_key(context, key, *modifiers),
            RawEvent::Ime { kind } => {
                let _ = self.handle_editor_event(context, &RawEvent::ime(kind.clone()));
            }
            RawEvent::Paste { text } => {
                let _ = self.handle_editor_event(context, &RawEvent::paste(text.clone()));
            }
            _ => {}
        }
        let _ = self.project(context);
    }

    fn control_point(&self, scroll: i32, control: Option<Control>) -> Option<(i32, i32)> {
        match control? {
            Control::Title => Some((12 + TITLE_WIDTH as i32 / 2, 12 + TOP_HEIGHT as i32 / 2)),
            Control::Note => Some((
                12 + USABLE_WIDTH as i32 / 2,
                NOTE_Y + NOTE_HEIGHT as i32 / 2,
            )),
            Control::Button(button) => {
                let (x, y, w, h) = button_rect(button);
                Some((x + w as i32 / 2, y + h as i32 / 2))
            }
            Control::Header(column) => Some((
                COLUMN_X[column.index()] + COLUMN_WIDTHS[column.index()] as i32 / 2,
                HEADER_Y + HEADER_HEIGHT as i32 / 2,
            )),
            Control::Cell { slot, column } => {
                let top = BODY_Y - scroll.rem_euclid(ROW_HEIGHT as i32);
                Some((
                    COLUMN_X[column.index()] + COLUMN_WIDTHS[column.index()] as i32 / 2,
                    top + slot as i32 * ROW_HEIGHT as i32 + ROW_HEIGHT as i32 / 2,
                ))
            }
            _ => None,
        }
    }

    fn hovered_control(&self, scroll: i32, x: i32, y: i32) -> Option<Control> {
        for button in Button::ALL {
            if !self.button_enabled(button) {
                continue;
            }
            let (bx, by, bw, bh) = button_rect(button);
            if (bx..bx + bw as i32).contains(&x) && (by..by + bh as i32).contains(&y) {
                return Some(Control::Button(button));
            }
        }
        if (12..12 + TITLE_WIDTH as i32).contains(&x) && (12..12 + TOP_HEIGHT as i32).contains(&y) {
            return Some(Control::Title);
        }
        if (12..12 + USABLE_WIDTH as i32).contains(&x)
            && (NOTE_Y..NOTE_Y + NOTE_HEIGHT as i32).contains(&y)
        {
            return Some(Control::Note);
        }
        if (12..12 + USABLE_WIDTH as i32).contains(&x)
            && (HEADER_Y..HEADER_Y + HEADER_HEIGHT as i32).contains(&y)
        {
            return Some(Control::Header(column_at(x)));
        }
        if (12..12 + USABLE_WIDTH as i32).contains(&x)
            && (BODY_Y..BODY_Y + BODY_HEIGHT as i32).contains(&y)
        {
            let top = BODY_Y - scroll.rem_euclid(ROW_HEIGHT as i32);
            let slot = (y - top) / ROW_HEIGHT as i32;
            if (0..SLOTS as i32).contains(&slot) {
                return Some(Control::Cell {
                    slot: slot as usize,
                    column: column_at(x),
                });
            }
        }
        None
    }

    fn pointer_caret(&mut self, context: &CapabilityContext, id: WidgetId, x: i32, y: i32) {
        if self.focus_widget(Self::body_scroll(context)) != Some(id) {
            return;
        }
        let Some(element) = context.element_for(id) else {
            return;
        };
        let Some((local_x, local_y)) = element.local_point(x, y) else {
            return;
        };
        let Some((origin, align)) = self.text_origin() else {
            return;
        };
        let Some(rect) = element.rect() else {
            return;
        };
        let Some(editor) = self.active_editor_mut() else {
            return;
        };
        let Ok(layout) = editor.state.layout(&editor.state.display()) else {
            return;
        };
        let dy = align.offset(rect.height, layout.size.height) as i32;
        editor
            .state
            .set_pointer_caret(local_x - origin.0, local_y - origin.1 - dy);
    }

    fn handle_key(&mut self, context: &CapabilityContext, key: &KeyPress, modifiers: KeyModifiers) {
        if matches!(key.code, KeyCode::Named(NamedKey::Tab)) && !modifiers.control {
            self.move_focus(context, !modifiers.shift);
            return;
        }
        if matches!(key.code, KeyCode::Named(NamedKey::Enter)) && self.active_editor().is_some() {
            let change = self.handle_editor_event(context, &RawEvent::key(key.clone(), modifiers));
            if matches!(change, InputChange::Submit) {
                self.commit_editor();
                self.set_focus(Focus::Note);
            }
            return;
        }
        if self.active_editor().is_some() {
            self.handle_editor_event(context, &RawEvent::key(key.clone(), modifiers));
            return;
        }
        if let Focus::Cell { .. } = self.focus {
            if matches!(
                key.code,
                KeyCode::Named(
                    NamedKey::ArrowLeft
                        | NamedKey::ArrowRight
                        | NamedKey::ArrowUp
                        | NamedKey::ArrowDown
                        | NamedKey::Home
                        | NamedKey::End
                        | NamedKey::PageUp
                        | NamedKey::PageDown
                )
            ) {
                self.move_cell_focus(context, &key.code);
                return;
            }
            if let KeyCode::Character(text) = &key.code
                && !modifiers.control
                && !modifiers.alt
                && !modifiers.meta
            {
                if let Focus::Cell { row, column } = self.focus
                    && self.start_editor(row, column)
                {
                    self.handle_editor_event(context, &RawEvent::key(key.clone(), modifiers));
                }
                let _ = text;
                return;
            }
            return;
        }
        if matches!(
            key.code,
            KeyCode::Named(NamedKey::PageUp | NamedKey::PageDown)
        ) {
            let delta = if key.code == KeyCode::Named(NamedKey::PageUp) {
                -(BODY_HEIGHT as i32)
            } else {
                BODY_HEIGHT as i32
            };
            context.element_for(ID_BODY).expect("body").scroll_by(delta);
        }
    }

    fn handle_editor_event(
        &mut self,
        context: &CapabilityContext,
        event: &RawEvent,
    ) -> InputChange {
        if self.active_editor().is_none() {
            return InputChange::None;
        }
        let raw = RawUiEvent::at(EventTarget::Window, event.clone());
        self.editor_input(context, &raw)
    }

    fn editor_input(&mut self, context: &CapabilityContext, event: &RawUiEvent) -> InputChange {
        let kind = self.active_editor().map(|(_, kind)| kind).expect("editor");
        self.last_editor = kind;
        let Some(editor) = self.active_editor_mut() else {
            return InputChange::None;
        };
        let change = editor.input(context, event);
        match &change {
            InputChange::Copy(Some(text)) => {
                context.set_clipboard(&ClipboardData::from(text.clone()))
            }
            InputChange::Cut(text) => context.set_clipboard(&ClipboardData::from(text.clone())),
            InputChange::Paste => {
                if let Some(clipboard) = context.clipboard()
                    && let ClipboardData::Text(text) = clipboard
                {
                    let paste = RawUiEvent::at(EventTarget::Window, RawEvent::paste(text));
                    self.active_editor_mut()
                        .expect("editor")
                        .input(context, &paste);
                }
            }
            _ => {}
        }
        change
    }

    fn assign_state(&self, context: &CapabilityContext, scroll: i32) -> Result<(), ViewError> {
        let mut component = context.component().borrow_mut();
        component.assign("rows", Value::from(self.model.row_count() as f64))?;
        component.assign("scroll", Value::from(scroll as f64))?;
        component.assign("focus", Value::from(self.focus_name()))?;
        component.assign("sort", Value::from(self.sort_name()))?;
        Ok(())
    }

    fn focus_name(&self) -> &'static str {
        match self.focus {
            Focus::Title => "title",
            Focus::Note => "note",
            Focus::Cell { .. } => "cell",
            Focus::Button(button) => match button {
                Button::Add => "add",
                Button::Delete => "delete",
                Button::Sort => "sort-button",
                Button::Undo => "undo",
                Button::Redo => "redo",
            },
        }
    }

    fn sort_name(&self) -> String {
        match self.model.sort_order() {
            None => "none".to_owned(),
            Some((column, false)) => format!("{}-asc", column.label().to_lowercase()),
            Some((column, true)) => format!("{}-desc", column.label().to_lowercase()),
        }
    }

    pub fn project(&mut self, context: &CapabilityContext) -> Result<(), ViewError> {
        let extent =
            (self.model.row_count() as u64 * ROW_HEIGHT as u64).min(u32::MAX as u64) as u32;
        let body = context.element_for(ID_BODY).expect("body");
        body.set_scroll_extent(Some(extent));
        let scroll = body.scroll_offset();

        let first = Self::first_row(scroll);
        let editing = self.cell_editor.as_ref().and_then(|(row, column, editor)| {
            self.cell_slot(*row, scroll)
                .map(|slot| (slot, *row, *column, InputSnapshot::from_editor(editor)))
        });
        for slot in 0..SLOTS {
            let y = (first + slot) as i32 * ROW_HEIGHT as i32 - scroll;
            if let Some(element) = context.element_for(slot_id(slot)) {
                element.set_offset(0, y);
            }
            let row = self.model.row_at_view(first + slot);
            for column in Column::ALL {
                let active = editing.as_ref().filter(|(edit_slot, edit_row, col, _)| {
                    *edit_slot == slot && Some(*edit_row) == row && *col == column
                });
                let content = match active {
                    Some((_, _, _, snapshot)) => TextContent::Editing(snapshot.clone()),
                    None => {
                        let text = row
                            .and_then(|id| self.model.cell(id, column))
                            .map_or(String::new(), |text| text.to_string());
                        TextContent::Static(text)
                    }
                };
                let decor = matches!(content, TextContent::Editing(_)).then_some(FieldDecor {
                    caret: true,
                    focus_ring: true,
                    ring_inset: CELL_RING_INSET,
                    focused: true,
                });
                let index = slot * Column::ALL.len() + column.index();
                Self::set_painter(
                    context,
                    cell_id(slot, column.index()),
                    &mut self.cell_painters[index],
                    TextPainter::new(
                        content,
                        CELL_TEXT_ORIGIN,
                        VERTICAL_ALIGN,
                        body_text_style(),
                        decor,
                    ),
                );
            }
        }

        for column in Column::ALL {
            let label = match self.model.sort_order() {
                Some((sorted, descending)) if sorted == column => {
                    if descending {
                        format!("{} v", column.label())
                    } else {
                        format!("{} ^", column.label())
                    }
                }
                _ => column.label().to_owned(),
            };
            if let Some(element) = context.element_for(header_id(column.index())) {
                element.set_text(label);
            }
        }

        for button in Button::ALL {
            if let Some(element) = context.element_for(button_id(button.index())) {
                element.set_disabled(!self.button_enabled(button));
                element.set_pressed(self.pressed == Some(button));
                element.set_hovered(self.hover == Some(Control::Button(button)));
            }
        }
        if let Some(element) = context.element_for(ID_TITLE) {
            element.set_hovered(self.hover == Some(Control::Title));
        }
        if let Some(element) = context.element_for(ID_NOTE) {
            element.set_hovered(self.hover == Some(Control::Note));
        }
        for slot in 0..SLOTS {
            for column in Column::ALL {
                if let Some(element) = context.element_for(cell_id(slot, column.index())) {
                    element.set_hovered(self.hover == Some(Control::Cell { slot, column }));
                }
            }
        }
        for column in Column::ALL {
            if let Some(element) = context.element_for(header_id(column.index())) {
                element.set_hovered(self.hover == Some(Control::Header(column)));
            }
        }

        let focused = self.focus_widget(scroll);
        Self::set_painter(
            context,
            ID_TITLE,
            &mut self.title_painter,
            TextPainter::new(
                TextContent::Editing(InputSnapshot::from_editor(&self.title)),
                TITLE_TEXT_ORIGIN,
                CANVAS_TEXT_ALIGN,
                body_text_style(),
                Some(FieldDecor {
                    caret: false,
                    focus_ring: false,
                    ring_inset: (0, 0),
                    focused: focused == Some(ID_TITLE),
                }),
            ),
        );
        Self::set_painter(
            context,
            ID_NOTE,
            &mut self.note_painter,
            TextPainter::new(
                TextContent::Editing(InputSnapshot::from_editor(&self.note)),
                NOTE_TEXT_ORIGIN,
                CANVAS_TEXT_ALIGN,
                body_text_style(),
                Some(FieldDecor {
                    caret: true,
                    focus_ring: true,
                    ring_inset: (0, 0),
                    focused: focused == Some(ID_NOTE),
                }),
            ),
        );

        if let Some(id) = focused {
            context.focus(Some(id));
        }
        self.sync_ime(context);
        self.assign_state(context, scroll)
    }

    fn set_painter(
        context: &CapabilityContext,
        id: WidgetId,
        slot: &mut Option<PainterSlot>,
        painter: TextPainter,
    ) {
        if slot
            .as_ref()
            .is_some_and(|current| current.key == painter.content && current.decor == painter.decor)
        {
            return;
        }
        let Some(element) = context.element_for(id) else {
            return;
        };
        let key = painter.content.clone();
        let decor = painter.decor;
        let guard = element.set_painter(Rc::new(painter));
        *slot = Some(PainterSlot {
            key,
            decor,
            _guard: guard,
        });
    }

    fn sync_ime(&mut self, context: &CapabilityContext) {
        let scroll = Self::body_scroll(context);
        let Some(id) = self.focus_widget(scroll) else {
            return;
        };
        let Some((origin, align)) = self.text_origin() else {
            return;
        };
        let Some(element) = context.element_for(id) else {
            return;
        };
        let Some((ox, oy)) = element.content_origin() else {
            return;
        };
        let Some(rect) = element.rect() else {
            return;
        };
        let Some(editor) = self.active_editor_mut() else {
            return;
        };
        let Ok(layout) = editor.state.layout(&editor.state.display()) else {
            return;
        };
        let area = layout.caret_area(editor.state.display_caret());
        let dy = align.offset(rect.height, layout.size.height) as i32;
        let _ = element.set_ime_caret_area(Some(CaretArea {
            x: ox + origin.0 + area.x,
            y: oy + origin.1 + dy + area.y,
            ..area
        }));
    }
}
