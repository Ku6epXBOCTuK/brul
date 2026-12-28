use super::*;

pub(super) const NAME: &str = "name";

pub(super) fn name(component: &mut Component) -> Result<String, CoreError> {
    Ok(component.slot::<String>(NAME, String::new())?.get())
}

pub(super) fn seed_name(component: &mut Component) -> Result<(), CoreError> {
    component.slot::<String>(NAME, String::new())?;
    Ok(())
}

pub(super) fn generated_view(
    _theme: ThemeIndex,
    _build: &mut Build,
    component: &ComponentHandle,
) -> Result<Built, ViewError> {
    let widget = Widget::text("");
    let id = widget.id();
    Ok(Built {
        widget,
        bindings: vec![Binding::new(
            component,
            id,
            BindingTarget::Text(Rc::new(name)),
        )],
        handlers: Vec::new(),
        props: Vec::new(),
    })
}

pub(super) fn defs() -> Vec<WindowDef> {
    ["First", "Second"]
        .into_iter()
        .map(|name| WindowDef {
            name,
            config: WindowConfig::default(),
            content: WindowContent::tree(generated_view, |_| {}),
        })
        .collect()
}

pub(super) fn runtime(theme: ThemeIndex) -> Runtime {
    runtime_with_theme(defs(), theme)
}

pub(super) fn runtime_with<A: Default + 'static>(defs: Vec<WindowDef<A>>) -> Runtime<A> {
    runtime_with_theme(defs, ThemeIndex::new(0))
}

pub(super) fn runtime_with_theme<A: Default + 'static>(
    defs: Vec<WindowDef<A>>,
    theme: ThemeIndex,
) -> Runtime<A> {
    Runtime::from_defs(
        defs,
        seed_name,
        ThemeChannel::new(theme),
        Arc::new(NoopPlatformBackendFactory),
        None,
    )
    .expect("runtime")
}

pub(super) fn assembled(
    theme: ThemeIndex,
    seeds: impl Fn(&mut Component) -> Result<(), CoreError>,
    graph: brul::ReactiveHandle,
) -> (WidgetId, Ui) {
    let (component, built, structures, queue) =
        generated_built(generated_view, theme, seeds, graph).expect("launch succeeds");
    let id = built.widget.id();
    (id, Ui::assemble(component, built, theme, structures, queue))
}
