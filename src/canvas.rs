//! Builtin `Canvas` view for the `.brul` markup.

use crate::gui::{CanvasSpec, ThemeIndex, Widget};
use crate::{Build, Built, ComponentHandle, ViewError};

pub fn view(
    _theme: ThemeIndex,
    _build: &mut Build,
    component: &ComponentHandle,
) -> Result<Built, ViewError> {
    let animated = component
        .borrow_mut()
        .slot::<bool>("animated", false)?
        .get();
    let focusable = component
        .borrow_mut()
        .slot::<bool>("focusable", false)?
        .get();
    Ok(Built {
        widget: Widget::canvas(CanvasSpec::new().animated(animated)).focusable(focusable),
        bindings: Vec::new(),
        handlers: Vec::new(),
        props: Vec::new(),
    })
}
