use super::*;
use crate::{Scope, Signal, TestTheme};

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use brul_gui::{Direction, Size, TextEngine, Texture, Widget};
use brul_syntax::markup::PropType;
use brul_syntax::script::{BUILTINS, BuiltinEmit};
use brul_window::{TimerCommand, WindowCommand, WindowKey};

use crate::run::generated_built;
use crate::{
    Binding, BindingTarget, Component, Dyn, Error, EventSet, Expression, RawEventSet, RowInfo,
    RowKey, Script, ViewError,
};

const NAMES: &[&str] = &[
    "shown", "label", "colour", "title", "on", "off", "x", "y", "ran", "seen", "code", "accent",
    "missing", "icon", "value", "script", "cleaned", "attach", "window", "first", "second",
    "handled", "count",
];

fn unknown_theme() -> ViewError {
    ViewError::from(crate::gui::style::StyleError::from(
        crate::style::SnapshotError::UnknownTheme("sepia".to_owned()),
    ))
}

macro_rules! typed_read {
    ($macro:ident, $name:literal, $ty:ty) => {{
        fn read(component: &mut Component) -> Result<$ty, Error> {
            (&component.read($name)?).try_into()
        }
        Rc::new(read) as Rc<dyn Expression<$ty>>
    }};
}

macro_rules! text {
    ($name:literal) => {
        typed_read!(text, $name, String)
    };
}

macro_rules! flag {
    ($name:literal) => {
        typed_read!(flag, $name, bool)
    };
}

macro_rules! number {
    ($name:literal) => {
        typed_read!(number, $name, f64)
    };
}

fn shown(component: &mut Component) -> Result<Value, Error> {
    let flag = component.read("shown")?.as_flag();
    Ok(Value::Bool(flag.unwrap_or(false)))
}

fn rebuild_shown(
    theme: ThemeIndex,
    _build: &mut Build,
    component: &ComponentHandle,
    _old_rows: &[RowInfo],
) -> Result<(Built, Vec<RowInfo>), ViewError> {
    if theme == ThemeIndex::new(1) {
        return Err(unknown_theme());
    }
    let mut widget = Widget::view(Direction::Column, Vec::new());
    let flag = shown(&mut component.borrow_mut())
        .ok()
        .and_then(|value| value.as_flag());
    if flag.unwrap_or(false) {
        widget.set_children(vec![Widget::text("shown")]);
    }
    Ok((
        Built {
            widget,
            bindings: Vec::new(),
            handlers: Vec::new(),
            props: Vec::new(),
        },
        Vec::new(),
    ))
}

fn rebuild_timer_structure(
    _theme: ThemeIndex,
    build: &mut Build,
    component: &ComponentHandle,
    _old_rows: &[RowInfo],
) -> Result<(Built, Vec<RowInfo>), ViewError> {
    let mut widget = Widget::view(Direction::Column, Vec::new());
    let flag = shown(&mut component.borrow_mut())
        .ok()
        .and_then(|value| value.as_flag())
        .unwrap_or(false);
    if flag {
        let child = runtime::instance(
            build,
            component,
            runtime::Instance {
                theme: ThemeIndex::new(0),
                view: child_timer_view,
                script: Some(script_with(schedule_child_tick)),
                name: "TimerChild",
                names: NAMES,
                props: &[],
                defaults: &[],
                events: &[],
                slots: &[],
            },
        )?;
        widget.set_children(vec![child.widget]);
    }
    Ok((
        Built {
            widget,
            bindings: Vec::new(),
            handlers: Vec::new(),
            props: Vec::new(),
        },
        Vec::new(),
    ))
}

fn timer_structure_view(
    theme: ThemeIndex,
    _build: &mut Build,
    component: &ComponentHandle,
) -> Result<Built, ViewError> {
    if theme == ThemeIndex::new(1) {
        return Err(unknown_theme());
    }
    let holder = Widget::view(Direction::Column, Vec::new());
    runtime::register_structure(
        _build,
        component,
        holder.id(),
        false,
        shown,
        rebuild_timer_structure,
    );
    Ok(Built {
        widget: holder,
        bindings: Vec::new(),
        handlers: Vec::new(),
        props: Vec::new(),
    })
}

fn list(component: &mut Component) -> Result<Value, Error> {
    component.read("label")
}

fn list_script(component: &mut Component) -> Result<(), Error> {
    component.declare("label", Value::Array(Vec::new().into()), false)
}

fn rebuild_timer_rows(
    _theme: ThemeIndex,
    build: &mut Build,
    component: &ComponentHandle,
    old_rows: &[RowInfo],
) -> Result<(Built, Vec<RowInfo>), ViewError> {
    let Value::Array(items) = component.borrow().read("label").map_err(ViewError::from)? else {
        return Ok((
            Built {
                widget: Widget::view(Direction::Column, Vec::new()),
                bindings: Vec::new(),
                handlers: Vec::new(),
                props: Vec::new(),
            },
            Vec::new(),
        ));
    };
    let mut matcher = crate::each::RowMatcher::new(old_rows);
    let mut children = Vec::new();
    let mut handlers = Vec::new();
    let mut rows = Vec::new();
    for (position, item) in items.iter().cloned().enumerate() {
        let key = RowKey::Explicit(item.clone());
        if let Some(other) = matcher.take(&key, position) {
            let old = &old_rows[other];
            old.component
                .borrow_mut()
                .set_scope(Scope::each((item.clone(), position as f64)));
            old.component.borrow().touch();
            rows.push(RowInfo {
                key,
                item,
                widget: old.widget,
                component: Rc::clone(&old.component),
                fresh: None,
            });
            continue;
        }
        let child = runtime::instance(
            build,
            component,
            runtime::Instance {
                theme: ThemeIndex::new(0),
                view: child_timer_view,
                script: Some(script_with(schedule_child_tick)),
                name: "TimerChild",
                names: NAMES,
                props: &[],
                defaults: &[],
                events: &[],
                slots: &[],
            },
        )?;
        let row_component = Rc::clone(build.last_component().expect("row component"));
        row_component
            .borrow_mut()
            .set_scope(Scope::each((item.clone(), position as f64)));
        let widget = child.widget.id();
        children.push(child.widget);
        handlers.extend(child.handlers);
        rows.push(RowInfo {
            key,
            item,
            widget,
            component: row_component,
            fresh: Some(children.len() - 1),
        });
    }
    Ok((
        Built {
            widget: Widget::view(Direction::Column, children),
            bindings: Vec::new(),
            handlers,
            props: Vec::new(),
        },
        rows,
    ))
}

fn timer_rows_view(
    theme: ThemeIndex,
    _build: &mut Build,
    component: &ComponentHandle,
) -> Result<Built, ViewError> {
    if theme == ThemeIndex::new(1) {
        return Err(unknown_theme());
    }
    let holder = Widget::view(Direction::Column, Vec::new());
    runtime::register_structure(
        _build,
        component,
        holder.id(),
        true,
        list,
        rebuild_timer_rows,
    );
    Ok(Built {
        widget: holder,
        bindings: Vec::new(),
        handlers: Vec::new(),
        props: Vec::new(),
    })
}

fn structured_view(
    theme: ThemeIndex,
    build: &mut Build,
    component: &ComponentHandle,
) -> Result<Built, ViewError> {
    if theme == ThemeIndex::new(1) {
        return Err(unknown_theme());
    }
    let widget = Widget::view(Direction::Column, Vec::new());
    runtime::register_structure(build, component, widget.id(), false, shown, rebuild_shown);
    Ok(Built {
        widget,
        bindings: Vec::new(),
        handlers: Vec::new(),
        props: Vec::new(),
    })
}

fn child_count(ui: &Ui, _parent: brul_gui::WidgetId) -> usize {
    let mut tree = ui.tree.borrow_mut();
    let mut engine = TextEngine::new();
    tree.layout(
        &mut engine,
        Size {
            width: 100,
            height: 100,
        },
        1.0,
    )
    .expect("layout");
    tree.snapshot()
        .expect("snapshot")
        .items
        .len()
        .saturating_sub(1)
}

#[test]
fn structure_rebuilds_when_its_value_changes() {
    let reactive = brul::Reactive::new();
    let graph = reactive.handle();
    let (component, built, structures, queue) = generated_built(
        structured_view,
        NAMES,
        ThemeIndex::new(0),
        &[],
        Some(script_with(shown_false)),
        graph,
    )
    .expect("launch succeeds");
    let parent = built.widget.id();
    let mut ui: Ui = Ui::assemble(
        component,
        built,
        ThemeIndex::new(0),
        structures,
        None,
        queue,
    );
    reactive.flush();
    assert_eq!(child_count(&ui, parent), 0);

    ui.component
        .borrow_mut()
        .assign("shown", Value::Bool(true))
        .unwrap();
    reactive.flush();
    ui.settle().expect("settle");
    assert_eq!(child_count(&ui, parent), 1);
}

fn slot_child_view(
    _theme: ThemeIndex,
    build: &mut Build,
    component: &ComponentHandle,
) -> Result<Built, ViewError> {
    let holder = Widget::view(Direction::Column, Vec::new());
    runtime::register_structure(build, component, holder.id(), false, shown, rebuild_slot);
    Ok(Built {
        widget: holder,
        bindings: Vec::new(),
        handlers: Vec::new(),
        props: Vec::new(),
    })
}

fn rebuild_slot(
    _theme: ThemeIndex,
    build: &mut Build,
    _component: &ComponentHandle,
    _old_rows: &[RowInfo],
) -> Result<(Built, Vec<RowInfo>), ViewError> {
    let built = runtime::slot(ThemeIndex::new(0), build, runtime::DEFAULT_SLOT)?;
    Ok((
        Built {
            widget: Widget::view(Direction::Column, built.widget.into_children()),
            bindings: built.bindings,
            handlers: built.handlers,
            props: built.props,
        },
        Vec::new(),
    ))
}

fn slot_fill(
    _theme: ThemeIndex,
    _build: &mut Build,
    _component: &ComponentHandle,
) -> Result<Built, ViewError> {
    Ok(Built {
        widget: Widget::view(Direction::Column, vec![Widget::text("filled")]),
        bindings: Vec::new(),
        handlers: Vec::new(),
        props: Vec::new(),
    })
}

fn slot_view(
    theme: ThemeIndex,
    build: &mut Build,
    component: &ComponentHandle,
) -> Result<Built, ViewError> {
    let slots = [runtime::SlotArgument {
        name: runtime::DEFAULT_SLOT,
        view: slot_fill,
    }];
    runtime::instance(
        build,
        component,
        runtime::Instance {
            theme,
            view: slot_child_view,
            script: None,
            name: "Slot",
            names: NAMES,
            props: &[],
            defaults: &[],
            events: &[],
            slots: &slots,
        },
    )
}

#[test]
fn a_slot_survives_a_structure_rebuild() {
    let reactive = brul::Reactive::new();
    let graph = reactive.handle();
    let (_component, _built, structures, _queue) =
        generated_built(slot_view, NAMES, ThemeIndex::new(0), &[], None, graph).expect("launch");
    assert_eq!(structures.len(), 1);
    let mut build = Build::with_slots(structures[0].slots.clone(), Services::default());
    let rebuilt = (structures[0].rebuild)(
        ThemeIndex::new(0),
        &mut build,
        &structures[0].component,
        &[],
    )
    .expect("rebuild");
    assert_eq!(rebuilt.0.widget.into_children().len(), 1);
}

fn bound_view(
    theme: ThemeIndex,
    build: &mut Build,
    component: &ComponentHandle,
) -> Result<Built, ViewError> {
    if theme == ThemeIndex::new(1) {
        return Err(unknown_theme());
    }
    let holder = Widget::view(Direction::Column, Vec::new());
    runtime::register_structure(build, component, holder.id(), false, shown, rebuild_bound);
    Ok(Built {
        widget: holder,
        bindings: Vec::new(),
        handlers: Vec::new(),
        props: Vec::new(),
    })
}

fn rebuild_bound(
    theme: ThemeIndex,
    _build: &mut Build,
    component: &ComponentHandle,
    _old_rows: &[RowInfo],
) -> Result<(Built, Vec<RowInfo>), ViewError> {
    if theme == ThemeIndex::new(1) {
        return Err(unknown_theme());
    }
    let mut children = Vec::new();
    let mut bindings = Vec::new();
    let visible = shown(&mut component.borrow_mut())
        .ok()
        .and_then(|value| value.as_flag())
        .unwrap_or(false);
    if visible {
        let text = Widget::text("bound");
        bindings.push(Binding::new(
            component,
            text.id(),
            BindingTarget::Text(text!("label")),
        ));
        children.push(text);
    }
    Ok((
        Built {
            widget: Widget::view(Direction::Column, children),
            bindings,
            handlers: Vec::new(),
            props: Vec::new(),
        },
        Vec::new(),
    ))
}

#[path = "tests/bindings.rs"]
mod bindings;
#[path = "tests/commands.rs"]
mod commands;
#[path = "tests/dispatch.rs"]
mod dispatch;
#[path = "tests/event_policy.rs"]
mod event_policy;
#[path = "tests/handler_events.rs"]
mod handler_events;
#[path = "tests/queue.rs"]
mod queue;
#[path = "tests/timers.rs"]
mod timers;

use bindings::*;
use commands::*;
use dispatch::*;
use event_policy::*;
use handler_events::*;
use timers::*;
