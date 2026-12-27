use crate::{
    CapabilityContext, Dispatch, Event, HookResult, RawEvent, RawUiEvent, UiEvent, ViewError,
    gui::WidgetId,
};

pub struct PointerPolicy {
    pressed: Option<WidgetId>,
    hovered: Vec<WidgetId>,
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
pub fn pointer<A>(_build: &CapabilityContext<A>) -> Result<PointerPolicy, ViewError> {
    Ok(PointerPolicy {
        pressed: None,
        hovered: Vec::new(),
    })
}

fn pointer_raw<A>(
    state: &mut PointerPolicy,
    build: &CapabilityContext<A>,
    event: &RawUiEvent,
) -> HookResult {
    if build.handled() {
        return Ok(Dispatch::CONTINUE);
    }
    match &event.event {
        RawEvent::Press { x, y, .. } => Ok(press(state, build, event.target.widget(), *x, *y)),
        RawEvent::Release { x, y, .. } => Ok(release(state, build, *x, *y)),
        RawEvent::PointerMove { x, y, .. } => Ok(move_pointer(state, build, *x, *y)),
        RawEvent::PointerEnter {} => Ok(hover(build, event.target.widget(), true)),
        RawEvent::PointerLeave {} => Ok(leave(state, build, event.target.widget())),
        RawEvent::PointerCancel {} => Ok(cancel(state, build, event.target.widget())),
        RawEvent::Drag { .. } => Ok(Dispatch::CONTINUE),
        _ => Ok(Dispatch::CONTINUE),
    }
}

fn press<A>(
    state: &mut PointerPolicy,
    build: &CapabilityContext<A>,
    target: Option<WidgetId>,
    x: i32,
    y: i32,
) -> Dispatch {
    let Some(primary) = build.hit(x, y).or(target) else {
        return Dispatch::CONTINUE;
    };
    let path = build.path_to(primary);
    state.pressed = Some(primary);
    focus(build, primary);
    let changed = path.iter().copied().any(|id| {
        build
            .element_for(id)
            .is_some_and(|element| element.set_pressed(true))
    });
    changed_dispatch(changed)
}

fn release<A>(state: &mut PointerPolicy, build: &CapabilityContext<A>, x: i32, y: i32) -> Dispatch {
    let Some(anchor) = state.pressed.take() else {
        return Dispatch::CONTINUE;
    };
    let path = build.path_to(anchor);
    let clicks = build.hit(x, y) == Some(anchor);
    let mut changed = path.iter().copied().any(|id| {
        build
            .element_for(id)
            .is_some_and(|element| element.set_pressed(false))
    });
    if clicks {
        for id in path.iter().rev() {
            build.emit_event(UiEvent::widget(*id, Event::click()));
        }
        changed = true;
    }
    changed_dispatch(changed)
}

fn move_pointer<A>(
    state: &mut PointerPolicy,
    build: &CapabilityContext<A>,
    x: i32,
    y: i32,
) -> Dispatch {
    let next = build.hit(x, y).map_or(Vec::new(), |id| build.path_to(id));
    let mut changed = false;
    let common = state
        .hovered
        .iter()
        .zip(&next)
        .take_while(|(left, right)| left == right)
        .count();
    for &id in state.hovered[common..].iter().rev() {
        changed |= build
            .element_for(id)
            .is_some_and(|element| element.set_hovered(false));
    }
    for &id in &next[common..] {
        changed |= build
            .element_for(id)
            .is_some_and(|element| element.set_hovered(true));
    }
    state.hovered = next;
    changed_dispatch(changed)
}

fn hover<A>(build: &CapabilityContext<A>, target: Option<WidgetId>, value: bool) -> Dispatch {
    let Some(id) = target else {
        return Dispatch::CONTINUE;
    };
    changed_dispatch(
        build
            .element_for(id)
            .is_some_and(|element| element.set_hovered(value)),
    )
}

fn leave<A>(
    state: &mut PointerPolicy,
    build: &CapabilityContext<A>,
    target: Option<WidgetId>,
) -> Dispatch {
    let mut changed = false;
    if target.is_none() {
        for &id in state.hovered.iter().rev() {
            changed |= build
                .element_for(id)
                .is_some_and(|element| element.set_hovered(false));
        }
        state.hovered.clear();
        let anchor = state.pressed.take();
        if let Some(anchor) = anchor {
            for id in build.path_to(anchor) {
                changed |= build
                    .element_for(id)
                    .is_some_and(|element| element.set_pressed(false));
            }
        }
        return changed_dispatch(changed);
    }
    hover(build, target, false) | cancel(state, build, target)
}

fn cancel<A>(
    state: &mut PointerPolicy,
    build: &CapabilityContext<A>,
    target: Option<WidgetId>,
) -> Dispatch {
    let Some(id) = target else {
        return Dispatch::CONTINUE;
    };
    state.pressed = None;
    changed_dispatch(
        build
            .element_for(id)
            .is_some_and(|element| element.set_pressed(false)),
    )
}

fn focus<A>(build: &CapabilityContext<A>, id: WidgetId) {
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

fn changed_dispatch(changed: bool) -> Dispatch {
    if changed {
        Dispatch::handled()
    } else {
        Dispatch::CONTINUE
    }
}
