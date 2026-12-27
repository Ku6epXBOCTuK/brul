use crate::{CapabilityContext, Dispatch, HookResult, RawEvent, RawUiEvent, ViewError};

pub struct ScrollPolicy;

#[brul::attach(
    raw_events(Wheel),
    raw_event = scroll_raw
)]
pub fn scroll<A>(_build: &CapabilityContext<A>) -> Result<ScrollPolicy, ViewError> {
    Ok(ScrollPolicy)
}

fn scroll_raw<A>(
    _state: &mut ScrollPolicy,
    build: &CapabilityContext<A>,
    event: &RawUiEvent,
) -> HookResult {
    if build.handled() {
        return Ok(Dispatch::CONTINUE);
    }
    let RawEvent::Wheel { delta, .. } = event.event else {
        return Ok(Dispatch::CONTINUE);
    };
    if delta == 0 {
        return Ok(Dispatch::CONTINUE);
    }
    let Some(id) = event.target.widget() else {
        return Ok(Dispatch::CONTINUE);
    };
    let Some(target) = build.nearest_scrollable(id) else {
        return Ok(Dispatch::CONTINUE);
    };
    if build
        .element_for(target)
        .is_some_and(|element| element.scroll_by(delta))
    {
        Ok(Dispatch::handled())
    } else {
        Ok(Dispatch::CONTINUE)
    }
}
