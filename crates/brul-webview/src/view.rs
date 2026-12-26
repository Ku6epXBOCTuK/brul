use brul_gui::{PlatformViewId, Widget};
use brul_runtime::{Build, Built, ComponentHandle, ViewError};

pub fn view(
    _theme: Option<&str>,
    build: &mut Build,
    component: &ComponentHandle,
) -> Result<Built, ViewError> {
    let source = component
        .borrow_mut()
        .slot::<String>("source", String::new())?
        .get();
    let visible = component.borrow_mut().slot::<bool>("visible", false)?.get();
    Ok(Built {
        widget: Widget::platform_view(PlatformViewId::new(build.state_id()), source)
            .visible(visible),
        bindings: Vec::new(),
        handlers: Vec::new(),
        props: Vec::new(),
    })
}
