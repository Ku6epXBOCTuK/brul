use brul_reactive::{EffectScope, Reactive, ReactiveHandle};

fn add_effect(scope: &EffectScope, graph: &ReactiveHandle) {
    scope.run(|| {
        graph.effect(|| {});
    });
}

#[test]
fn window_removal_releases_nested_component_effects() {
    let reactive = Reactive::new();
    let graph = reactive.handle();

    let baseline = reactive.live_nodes();
    let window = graph.scope();
    let component = window.child();
    add_effect(&component, &graph);
    assert_eq!(reactive.live_nodes(), baseline + 1);

    window.dispose();
    assert_eq!(reactive.live_nodes(), baseline);
}

#[test]
fn if_branch_removal_releases_its_effects() {
    let reactive = Reactive::new();
    let graph = reactive.handle();

    let baseline = reactive.live_nodes();
    let component = graph.scope();
    add_effect(&component, &graph);
    let branch = component.child();
    add_effect(&branch, &graph);
    assert_eq!(reactive.live_nodes(), baseline + 2);

    branch.dispose();
    assert_eq!(reactive.live_nodes(), baseline + 1);
}

#[test]
fn each_row_removal_releases_its_effect() {
    let reactive = Reactive::new();
    let graph = reactive.handle();

    let baseline = reactive.live_nodes();
    let component = graph.scope();
    add_effect(&component, &graph);
    let row = component.child();
    add_effect(&row, &graph);
    assert_eq!(reactive.live_nodes(), baseline + 2);

    drop(row);
    assert_eq!(reactive.live_nodes(), baseline + 1);
}

#[test]
fn component_removal_releases_own_and_descendant_effects() {
    let reactive = Reactive::new();
    let graph = reactive.handle();

    let baseline = reactive.live_nodes();
    let window = graph.scope();
    add_effect(&window, &graph);
    let component = window.child();
    add_effect(&component, &graph);
    let branch = component.child();
    add_effect(&branch, &graph);
    let row = component.child();
    add_effect(&row, &graph);
    assert_eq!(reactive.live_nodes(), baseline + 4);

    component.dispose();
    assert_eq!(reactive.live_nodes(), baseline + 1);
    window.dispose();
    assert_eq!(reactive.live_nodes(), baseline);
}
