use crate::{
    CapabilityContext, Dispatch, Event, HookResult, RawEvent, RawUiEvent, UiEvent, ViewError,
    gui::WidgetId,
};

pub struct PointerPolicy {
    pressed: Option<WidgetId>,
}

#[brul::attach(
    raw_events(
        Press,
        Release,
        PointerMove,
        PointerEnter,
        PointerLeave,
        PointerCancel,
        Drag
    ),
    raw_event = pointer_raw
)]
pub fn pointer(_build: &CapabilityContext) -> Result<PointerPolicy, ViewError> {
    Ok(PointerPolicy { pressed: None })
}

fn pointer_raw(
    state: &mut PointerPolicy,
    build: &CapabilityContext,
    event: &RawUiEvent,
) -> HookResult {
    if build.handled() {
        return Ok(Dispatch::CONTINUE);
    }
    match &event.event {
        RawEvent::Press { x, y, .. } => Ok(press(state, build, event.target.widget(), *x, *y)),
        RawEvent::Release { x, y, .. } => Ok(release(state, build, event.target.widget(), *x, *y)),
        RawEvent::PointerMove { .. } => Ok(move_pointer(state, event.target.widget())),
        RawEvent::PointerEnter {} => Ok(hover(build, event.target.widget(), true)),
        RawEvent::PointerLeave {} => Ok(hover(build, event.target.widget(), false)),
        RawEvent::PointerCancel {} => Ok(cancel(state, build, event.target.widget())),
        RawEvent::Drag { .. } => Ok(Dispatch::CONTINUE),
        _ => Ok(Dispatch::CONTINUE),
    }
}

fn press(
    state: &mut PointerPolicy,
    build: &CapabilityContext,
    target: Option<WidgetId>,
    x: i32,
    y: i32,
) -> Dispatch {
    let Some(id) = target else {
        return Dispatch::CONTINUE;
    };
    let primary = build.hit(x, y) == Some(id);
    if primary {
        state.pressed = Some(id);
        focus(build, id);
    }
    changed(
        build
            .element_for(id)
            .is_some_and(|element| element.set_pressed(true)),
    )
}

fn release(
    state: &mut PointerPolicy,
    build: &CapabilityContext,
    target: Option<WidgetId>,
    x: i32,
    y: i32,
) -> Dispatch {
    let Some(id) = target else {
        return Dispatch::CONTINUE;
    };
    let Some(anchor) = state.pressed else {
        return changed(
            build
                .element_for(id)
                .is_some_and(|element| element.set_pressed(false)),
        );
    };
    let last = build.path_to(anchor).first() == Some(&id);
    let clicks = last && build.hit(x, y) == Some(anchor);
    if last {
        state.pressed = None;
    }
    let was_changed = build
        .element_for(id)
        .is_some_and(|element| element.set_pressed(false));
    if clicks {
        for path_id in build.path_to(anchor).into_iter().rev() {
            build.emit_event(UiEvent::widget(path_id, Event::click()));
        }
    }
    changed(was_changed || clicks)
}

fn move_pointer(_state: &mut PointerPolicy, _target: Option<WidgetId>) -> Dispatch {
    Dispatch::CONTINUE
}

fn hover(build: &CapabilityContext, target: Option<WidgetId>, value: bool) -> Dispatch {
    let Some(id) = target else {
        return Dispatch::CONTINUE;
    };
    changed(
        build
            .element_for(id)
            .is_some_and(|element| element.set_hovered(value)),
    )
}

fn cancel(
    state: &mut PointerPolicy,
    build: &CapabilityContext,
    target: Option<WidgetId>,
) -> Dispatch {
    let Some(id) = target else {
        return Dispatch::CONTINUE;
    };
    state.pressed = None;
    changed(
        build
            .element_for(id)
            .is_some_and(|element| element.set_pressed(false)),
    )
}

fn focus(build: &CapabilityContext, id: WidgetId) {
    build.enter_modal_scope();
    let focusables = build.focusables();
    let target = build
        .path_to(id)
        .into_iter()
        .rev()
        .find(|candidate| focusables.contains(candidate));
    if target == build.focused() {
        return;
    }
    if let Some(current) = build.focused() {
        build.emit_event(UiEvent::widget(current, Event::blur()));
    }
    if let Some(next) = target {
        build.emit_event(UiEvent::widget(next, Event::focus()));
    }
    build.focus(target);
}

fn changed(changed: bool) -> Dispatch {
    if changed {
        Dispatch::handled()
    } else {
        Dispatch::CONTINUE
    }
}
