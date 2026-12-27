use std::cell::RefCell;
use std::rc::Rc;

use brul::gui::{
    CaretArea, ClipboardData, EventTarget, KeyCode, KeyModifiers, KeyPress, NamedKey, RawEvent,
    RawUiEvent, VerticalAlign, WidgetId,
};
use brul::kit::InputChange;
use brul::{CapabilityContext, Dispatch, HookResult, PainterGuard, ViewError};

use crate::editor::{Editor, InputSnapshot, TextContent, TextPainter, text_vertical_offset};
use crate::layout::*;
use crate::model::{Column, RowId, TableModel};
use crate::view::{DEFAULT_NOTE, DEFAULT_TITLE, body_text_style};

type ActiveEditor<'a> = Option<(&'a Editor, TextKind)>;

struct PainterSlot {
    key: TextContent,
    caret: bool,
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

#[derive(Copy, Clone, PartialEq, Eq)]
struct CellsKey {
    first: usize,
    version: u64,
    editing: Option<(RowId, Column)>,
}

pub struct TableApp {
    model: TableModel,
    title: Editor,
    note: Editor,
    cell_editor: Option<(RowId, Column, Editor)>,
    focus: Focus,
    last_editor: TextKind,
    pressed: Option<Button>,
    title_painter: Option<PainterSlot>,
    note_painter: Option<PainterSlot>,
    editor_painter: Option<PainterSlot>,
    bound_cells: Option<CellsKey>,
}

#[derive(Default)]
pub struct TableAppState {
    policy: brul::policy::PolicyStates,
    table: RefCell<Option<TableApp>>,
}

brul::impl_policy_attach_state!(TableAppState, policy);

impl brul::AttachState<TableApp> for TableAppState {
    fn attach_cell(&self) -> &RefCell<Option<TableApp>> {
        &self.table
    }
}

pub fn attach<A>(context: &CapabilityContext<A>) -> Result<(), ViewError>
where
    A: brul::AttachState<TableApp>,
{
    let rows = context
        .component()
        .borrow_mut()
        .slot::<usize>("rows", 100_000)?
        .get();
    let cell = context.attach_cell::<TableApp>();
    if cell.borrow().is_none() {
        let app = TableApp::new(rows, context.scale());
        *cell.borrow_mut() = Some(app);
    }
    let mut slot = cell.borrow_mut();
    slot.as_mut().expect("table app state").project(context)
}

pub fn raw_event<A>(context: &CapabilityContext<A>, event: &RawUiEvent) -> HookResult
where
    A: brul::AttachState<TableApp>,
{
    let forward = matches!(
        event.event,
        RawEvent::PointerEnter {}
            | RawEvent::PointerLeave {}
            | RawEvent::PointerMove { .. }
            | RawEvent::Wheel { .. }
    );
    let cell = context.attach_cell::<TableApp>();
    if let Some(state) = cell.borrow_mut().as_mut() {
        state.handle(context, event);
    }
    Ok(if forward {
        Dispatch::CONTINUE
    } else {
        Dispatch::stop()
    })
}

pub fn cleanup<A>(context: &CapabilityContext<A>)
where
    A: brul::AttachState<TableApp>,
{
    *context.attach_cell::<TableApp>().borrow_mut() = None;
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
            pressed: None,
            title_painter: None,
            note_painter: None,
            editor_painter: None,
            bound_cells: None,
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

    fn body_scroll<A>(context: &CapabilityContext<A>) -> i32 {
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

    fn move_focus<A>(&mut self, context: &CapabilityContext<A>, forward: bool) {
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

    fn move_cell_focus<A>(&mut self, context: &CapabilityContext<A>, key: &KeyCode) -> bool {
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

    fn scroll_row_into_view<A>(&self, context: &CapabilityContext<A>, row: RowId) {
        let Some(view) = self.model.view_index(row) else {
            return;
        };
        let top = view as i32 * ROW_HEIGHT as i32;
        let bottom = top + ROW_HEIGHT as i32;
        let body = context.element_for(ID_BODY).expect("body");
        let current = body.scroll_offset();
        let viewport = (BODY_HEIGHT - GRID_VERTICAL_BORDER) as i32;
        let delta = if top < current {
            top - current
        } else if bottom > current + viewport {
            bottom - viewport - current
        } else {
            return;
        };
        body.scroll_by(delta);
    }

    fn activate_button<A>(&mut self, context: &CapabilityContext<A>, button: Button) {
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

    fn handle<A>(&mut self, context: &CapabilityContext<A>, event: &RawUiEvent) {
        let scroll = Self::body_scroll(context);
        match &event.event {
            RawEvent::Press { x, y, .. } => {
                let control = self.control_at(context, scroll, *x, *y);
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
                        self.pointer_caret(context, *x, *y);
                    }
                    Some(Control::Header(column)) => {
                        self.commit_editor();
                        self.model.sort_by(column);
                    }
                    Some(Control::Cell { row, column }) => {
                        let editing = self
                            .cell_editor
                            .as_ref()
                            .is_some_and(|(current, col, _)| *current == row && *col == column);
                        if editing {
                            if column.editable() {
                                self.last_editor = TextKind::Cell(row, column);
                                self.pointer_caret(context, *x, *y);
                            }
                        } else {
                            self.commit_editor();
                            let was_focused = self.focus == Focus::Cell { row, column };
                            self.set_focus(Focus::Cell { row, column });
                            if was_focused && column.editable() {
                                self.start_editor(row, column);
                                self.pointer_caret(context, *x, *y);
                            }
                        }
                    }
                    _ => {
                        self.commit_editor();
                    }
                }
            }
            RawEvent::Release { x, y, .. } => {
                let released = self.control_at(context, scroll, *x, *y);
                if let Some(button) = self.pressed.take()
                    && released == Some(Control::Button(button))
                {
                    self.activate_button(context, button);
                }
            }
            RawEvent::PointerLeave {} | RawEvent::PointerCancel {} => {
                self.pressed = None;
            }
            RawEvent::Wheel { .. } => {
                self.commit_editor();
            }
            RawEvent::Key { key, modifiers } => self.handle_key(context, key, *modifiers),
            RawEvent::Ime { kind } => {
                let _ = self.handle_editor_event(context, &RawEvent::ime(kind.clone()));
            }
            RawEvent::Paste { text } => {
                let _ = self.handle_editor_event(context, &RawEvent::paste(text.clone()));
            }
            _ => return,
        }
        let _ = self.project(context);
    }

    fn control_at<A>(
        &self,
        context: &CapabilityContext<A>,
        scroll: i32,
        x: i32,
        y: i32,
    ) -> Option<Control> {
        let id = context.hit(x, y)?;
        if id == ID_EDITOR {
            let (row, column, _) = self.cell_editor.as_ref()?;
            return Some(Control::Cell {
                row: *row,
                column: *column,
            });
        }
        Some(control_for(id, Self::first_row(scroll), &self.model))
    }

    fn pointer_caret<A>(&mut self, context: &CapabilityContext<A>, x: i32, y: i32) {
        let Some((origin, align)) = self.text_origin() else {
            return;
        };
        let editing = self.cell_editor.is_some() && matches!(self.focus, Focus::Cell { .. });
        let id = if editing {
            ID_EDITOR
        } else {
            let Some(id) = self.focus_widget(Self::body_scroll(context)) else {
                return;
            };
            id
        };
        let Some(element) = context.element_for(id) else {
            return;
        };
        let Some((local_x, local_y)) = element.local_point(x, y) else {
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
        let dy = text_vertical_offset(origin.1, align, rect, layout.size.height);
        editor
            .state
            .set_pointer_caret(local_x - origin.0, local_y - origin.1 - dy);
    }

    fn handle_key<A>(
        &mut self,
        context: &CapabilityContext<A>,
        key: &KeyPress,
        modifiers: KeyModifiers,
    ) {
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

    fn handle_editor_event<A>(
        &mut self,
        context: &CapabilityContext<A>,
        event: &RawEvent,
    ) -> InputChange {
        if self.active_editor().is_none() {
            return InputChange::None;
        }
        let raw = RawUiEvent::at(EventTarget::Window, event.clone());
        self.editor_input(context, &raw)
    }

    fn editor_input<A>(
        &mut self,
        context: &CapabilityContext<A>,
        event: &RawUiEvent,
    ) -> InputChange {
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

    fn assign_state<A>(
        &self,
        context: &CapabilityContext<A>,
        scroll: i32,
    ) -> Result<(), ViewError> {
        let mut component = context.component().borrow_mut();
        component
            .slot::<usize>("rows", 100_000)?
            .set(self.model.row_count());
        component.slot::<i32>("scroll", 0)?.set(scroll);
        component
            .slot::<String>("focus", "note".to_owned())?
            .set(self.focus_name().to_owned());
        component
            .slot::<String>("sort", "none".to_owned())?
            .set(self.sort_name());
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

    pub fn project<A>(&mut self, context: &CapabilityContext<A>) -> Result<(), ViewError> {
        let extent = (self.model.row_count() as u64 * ROW_HEIGHT as u64
            + GRID_VERTICAL_BORDER as u64)
            .min(u32::MAX as u64) as u32;
        let body = context.element_for(ID_BODY).expect("body");
        body.set_scroll_extent(Some(extent));
        let scroll = body.scroll_offset();

        let first = Self::first_row(scroll);
        let grid = context.element_for(ID_GRID).expect("grid");
        let (dx, dy) = (GRID_BORDER as i32, GRID_TOP_BORDER as i32);
        grid.set_offset(0, first as i32 * ROW_HEIGHT as i32);

        let editing = self.cell_editor.as_ref().and_then(|(row, column, editor)| {
            self.cell_slot(*row, scroll)
                .map(|slot| (slot, *row, *column, InputSnapshot::from_editor(editor)))
        });
        let editing_target = editing.as_ref().map(|(_, row, column, _)| (*row, *column));
        let cells_key = CellsKey {
            first,
            version: self.model.version(),
            editing: editing_target,
        };
        if self.bound_cells != Some(cells_key) {
            for slot in 0..SLOTS {
                let row = self.model.row_at_view(first + slot);
                for column in Column::ALL {
                    let active = editing
                        .as_ref()
                        .is_some_and(|(edit_slot, edit_row, col, _)| {
                            *edit_slot == slot && Some(*edit_row) == row && *col == column
                        });
                    let text = if active {
                        String::new()
                    } else {
                        row.and_then(|id| self.model.cell(id, column))
                            .map_or(String::new(), |text| text.to_string())
                    };
                    if let Some(element) = context.element_for(cell_id(slot, column.index())) {
                        element.set_text(text);
                    }
                }
            }
            self.bound_cells = Some(cells_key);
        }

        let editor = context.element_for(ID_EDITOR).expect("editor");
        let (content, editor_x, editor_y) = match &editing {
            Some((slot, _, column, snapshot)) => (
                TextContent::Editing(snapshot.clone()),
                dx + column_x(*column),
                dy + first as i32 * ROW_HEIGHT as i32 + *slot as i32 * ROW_HEIGHT as i32,
            ),
            None => (TextContent::Empty, dx, BODY_HEIGHT as i32),
        };
        editor.set_offset(editor_x, editor_y);
        Self::set_painter(
            context,
            ID_EDITOR,
            &mut self.editor_painter,
            TextPainter::new(
                content,
                CELL_TEXT_ORIGIN,
                VERTICAL_ALIGN,
                body_text_style(),
                editing.is_some(),
            ),
        );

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
                false,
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
                focused == Some(ID_NOTE),
            ),
        );

        context.focus(focused);
        self.sync_ime(context);
        self.assign_state(context, scroll)
    }

    fn set_painter<A>(
        context: &CapabilityContext<A>,
        id: WidgetId,
        slot: &mut Option<PainterSlot>,
        painter: TextPainter,
    ) {
        if slot
            .as_ref()
            .is_some_and(|current| current.key == painter.content && current.caret == painter.caret)
        {
            return;
        }
        let Some(element) = context.element_for(id) else {
            return;
        };
        let key = painter.content.clone();
        let caret = painter.caret;
        let guard = element.set_painter(Rc::new(painter));
        *slot = Some(PainterSlot {
            key,
            caret,
            _guard: guard,
        });
    }

    fn sync_ime<A>(&mut self, context: &CapabilityContext<A>) {
        let scroll = Self::body_scroll(context);
        let Some(id) = self.focus_widget(scroll) else {
            return;
        };
        let Some((origin, align)) = self.text_origin() else {
            return;
        };
        let editing = self.cell_editor.is_some() && matches!(self.focus, Focus::Cell { .. });
        let area_widget = if editing { ID_EDITOR } else { id };
        let Some(element) = context.element_for(area_widget) else {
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
        let dy = text_vertical_offset(origin.1, align, rect, layout.size.height);
        let Some(target) = context.element_for(id) else {
            return;
        };
        let _ = target.set_ime_caret_area(Some(CaretArea {
            x: ox + origin.0 + area.x,
            y: oy + origin.1 + dy + area.y,
            ..area
        }));
    }
}
