#[path = "support/codegen_stubs.rs"]
mod codegen_stubs;
pub use codegen_stubs::*;

#[path = "support/fixture.rs"]
mod fixture_support;

use std::cell::RefCell;
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use brul::gui::{Size, TextEngine, WidgetKind, WidgetTree};
use brul::{Build, Component, ComponentHandle, Script, Services, Value};

const SIZE: Size = Size {
    width: 420,
    height: 240,
};

trait Case {
    fn view() -> brul::View;
    fn config() -> Option<brul::WindowConfig>;
    fn names() -> &'static [&'static str];
    fn script() -> Option<Script>;
}

struct ConfigExpectation {
    title: &'static str,
    width: u32,
    height: u32,
    frameless: bool,
    transparent: bool,
}

struct Expectation {
    size: Size,
    min_nodes: usize,
    kinds: &'static [WidgetKind],
    allow_overflow: bool,
    config: Option<ConfigExpectation>,
    seed: Option<fn(&ComponentHandle)>,
    script: Option<fn(&ComponentHandle)>,
    view_error: Option<&'static str>,
}

impl Default for Expectation {
    fn default() -> Self {
        Self {
            size: SIZE,
            min_nodes: 0,
            kinds: &[],
            allow_overflow: false,
            config: None,
            seed: None,
            script: None,
            view_error: None,
        }
    }
}

fn expectation(name: &str) -> Expectation {
    match name {
        "emits_static_tree" => Expectation {
            min_nodes: 3,
            kinds: &[WidgetKind::View],
            ..Expectation::default()
        },
        "emits_a_registered_widget" => Expectation {
            kinds: &[WidgetKind::Text],
            ..Expectation::default()
        },
        "emits_window_config" => Expectation {
            config: Some(ConfigExpectation {
                title: "demo",
                width: 488,
                height: 800,
                frameless: true,
                transparent: true,
            }),
            ..Expectation::default()
        },
        "emits_script_program" => Expectation {
            script: Some(check_script_state),
            ..Expectation::default()
        },
        "accepts_host_calls_with_declared_variables_at_build" => Expectation {
            seed: Some(seed_label),
            ..Expectation::default()
        },
        "emits_if_structure" => Expectation {
            seed: Some(seed_shown),
            ..Expectation::default()
        },
        "emits_an_if_chain_as_one_structure" => Expectation {
            seed: Some(seed_pending),
            ..Expectation::default()
        },
        "emits_a_video_widget" => Expectation {
            view_error: Some("DecodeIo"),
            ..Expectation::default()
        },
        "emits_the_kit_components" => Expectation {
            allow_overflow: true,
            ..Expectation::default()
        },
        _ => Expectation::default(),
    }
}

fn seed_label(component: &ComponentHandle) {
    component
        .borrow_mut()
        .declare("label", Value::String("seed".into()), false)
        .expect("label seed");
}

fn seed_shown(component: &ComponentHandle) {
    component
        .borrow_mut()
        .declare("shown", Value::Bool(true), false)
        .expect("shown seed");
}

fn seed_pending(component: &ComponentHandle) {
    component
        .borrow_mut()
        .declare("shown", Value::Bool(false), false)
        .expect("shown seed");
    component
        .borrow_mut()
        .declare("pending", Value::Bool(true), false)
        .expect("pending seed");
}

fn check_script_state(component: &ComponentHandle) {
    let count = component.borrow().read("count").expect("count");
    assert_eq!(count, Value::Number(0.0), "script starts from zero");
}

fn component(
    names: &'static [&'static str],
    script: Option<Script>,
    seed: Option<fn(&ComponentHandle)>,
) -> ComponentHandle {
    let reactive = brul::Reactive::new();
    let graph = reactive.handle();
    let component: ComponentHandle = Rc::new(RefCell::new(Component::new(graph)));
    component.borrow_mut().set_names(names);
    if let Some(seed) = seed {
        seed(&component);
    }
    match script {
        Some(Script::Generated { init, dispatch }) => {
            component.borrow_mut().set_dispatch(dispatch);
            init(&mut component.borrow_mut()).expect("script init");
        }
        Some(Script::Typed {
            init,
            call,
            dispatch,
        }) => {
            component.borrow_mut().set_dispatch(dispatch);
            component.borrow_mut().set_typed_call(call);
            init(&mut component.borrow_mut()).expect("script init");
        }
        None => {}
    }
    component
}

fn run_case<C: Case>(name: &str) {
    let expected = expectation(name);
    if let Some(wanted) = &expected.config {
        let config = C::config().expect("window config");
        assert_eq!(config.settings.title, wanted.title, "{name}: title");
        assert_eq!(config.settings.width, wanted.width, "{name}: width");
        assert_eq!(config.settings.height, wanted.height, "{name}: height");
        assert_eq!(
            config.settings.frameless, wanted.frameless,
            "{name}: frameless"
        );
        assert_eq!(
            config.settings.background.is_transparent(),
            wanted.transparent,
            "{name}: transparent"
        );
    }

    let component = component(C::names(), C::script(), expected.seed);
    let mut build = Build::new(Services::default());
    let built = match C::view()(None, &mut build, &component) {
        Ok(built) => built,
        Err(error) => {
            let message = format!("{error:?}");
            assert!(
                expected
                    .view_error
                    .is_some_and(|expected| message.contains(expected)),
                "{name}: unexpected view failure: {message}"
            );
            return;
        }
    };
    assert!(
        expected.view_error.is_none(),
        "{name}: view succeeded but an error was expected"
    );
    let mut tree = WidgetTree::new(built.widget);
    let mut engine = TextEngine::new();
    tree.layout(&mut engine, expected.size, 1.0)
        .unwrap_or_else(|error| panic!("{name}: layout failed: {error:?}"));
    let snapshot = tree
        .snapshot()
        .unwrap_or_else(|error| panic!("{name}: snapshot failed: {error:?}"));

    assert!(
        snapshot.size.width <= expected.size.width && snapshot.size.height <= expected.size.height,
        "{name}: snapshot {:?} exceeds the window",
        snapshot.size
    );
    assert!(
        snapshot.nodes.len() >= expected.min_nodes,
        "{name}: {} nodes, expected at least {}",
        snapshot.nodes.len(),
        expected.min_nodes
    );
    for node in snapshot.nodes.iter().filter(|_| !expected.allow_overflow) {
        assert!(
            i64::from(node.x) + i64::from(node.width) <= i64::from(expected.size.width),
            "{name}: node extends beyond the window width"
        );
        assert!(
            i64::from(node.y) + i64::from(node.height) <= i64::from(expected.size.height),
            "{name}: node {:?} at y={} height={} exceeds window {}",
            node.content.kind(),
            node.y,
            node.height,
            expected.size.height
        );
    }
    for kind in expected.kinds {
        assert!(
            snapshot
                .nodes
                .iter()
                .any(|node| node.content.kind() == *kind),
            "{name}: missing {kind:?} node"
        );
    }
    if let Some(check) = expected.script {
        check(&component);
    }
}

fn apply_hook(services: &Services, tree: &Rc<RefCell<WidgetTree>>, hooks: &brul::Hooks) {
    let context = brul::CapabilityContext::new(
        services.clone(),
        Rc::clone(tree),
        hooks.target,
        hooks.state,
        Rc::clone(&hooks.component),
        None,
        brul::EventQueue::default(),
    );
    brul::apply_capability(&context, &hooks.params, hooks.apply).expect("apply attach");
}

fn attach_value(services: &Services, id: brul::StateId) -> Option<i32> {
    services
        .states
        .borrow()
        .get_cloned::<RefCell<i32>>(id)
        .map(|value| *value.borrow())
}

// NOTE: generated fixtures are compiled as-is; their lint debt belongs to codegen.
macro_rules! codegen_case {
    ($name:ident, window) => {
        #[allow(clippy::all, unused)]
        mod $name {
            include!(concat!(
                env!("OUT_DIR"),
                "/codegen_",
                stringify!($name),
                ".rs"
            ));

            pub struct Case;
        }

        impl Case for $name::Case {
            fn view() -> brul::View {
                |theme, build, component| {
                    let window = $name::windows().into_iter().next().expect("window");
                    (window.view)(
                        theme.and_then(<$name::ThemeId as brul::Theme>::parse),
                        build,
                        component,
                    )
                }
            }

            fn config() -> Option<brul::WindowConfig> {
                Some($name::windows().into_iter().next().expect("window").config)
            }

            fn names() -> &'static [&'static str] {
                $name::names()
            }

            fn script() -> Option<Script> {
                $name::script()
            }
        }

        #[test]
        fn $name() {
            run_case::<$name::Case>(stringify!($name));
        }
    };
    ($name:ident, component) => {
        #[allow(clippy::all, unused)]
        mod $name {
            include!(concat!(
                env!("OUT_DIR"),
                "/codegen_",
                stringify!($name),
                ".rs"
            ));

            pub struct Case;
        }

        impl Case for $name::Case {
            fn view() -> brul::View {
                $name::badge_view
            }

            fn config() -> Option<brul::WindowConfig> {
                None
            }

            fn names() -> &'static [&'static str] {
                $name::names()
            }

            fn script() -> Option<Script> {
                $name::script()
            }
        }

        #[test]
        fn $name() {
            run_case::<$name::Case>(stringify!($name));
        }
    };
}

macro_rules! syntax_case {
    ($name:ident) => {
        #[test]
        fn $name() {
            let module = include_str!(concat!(
                env!("OUT_DIR"),
                "/codegen_",
                stringify!($name),
                ".rs"
            ));
            syn::parse_file(module)
                .unwrap_or_else(|error| panic!("{}: {error}", stringify!($name)));
        }
    };
}

include!(concat!(env!("OUT_DIR"), "/codegen_cases.rs"));

#[test]
fn two_canvases_keep_separate_attach_state() {
    type Apply = fn(&brul::CapabilityContext, &[brul::Dyn]) -> Result<(), brul::ViewError>;
    type C = emits_two_canvas_widgets_with_separate_attach_state::Case;
    let component = component(C::names(), C::script(), None);
    let services = Services::default();
    let mut build = Build::new(services.clone());
    let built = C::view()(None, &mut build, &component).expect("two canvases view");
    let tree = Rc::new(RefCell::new(WidgetTree::new(built.widget)));
    let capabilities = build.finish().capabilities;
    let probes: Vec<_> = capabilities
        .iter()
        .filter(|hooks| std::ptr::fn_addr_eq(hooks.apply, state_probe_apply as Apply))
        .collect();
    assert_eq!(probes.len(), 2, "one attach per canvas");
    assert_ne!(probes[0].state, probes[1].state);

    apply_hook(&services, &tree, probes[0]);
    assert_eq!(attach_value(&services, probes[0].state), Some(1));
    assert_eq!(attach_value(&services, probes[1].state), None);

    apply_hook(&services, &tree, probes[1]);
    assert_eq!(attach_value(&services, probes[0].state), Some(1));
    assert_eq!(attach_value(&services, probes[1].state), Some(2));
}

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("crates/brul-codegen/tests/fixtures/codegen")
}

fn generate(name: &str) -> String {
    fixture_support::module(&fixtures(), name)
        .expect("generated module")
        .flat()
        .to_owned()
}

#[test]
fn keeps_exactly_one_syntax_golden() {
    let expected: Vec<_> = fs::read_dir(fixtures())
        .expect("codegen fixtures")
        .map(|entry| entry.expect("fixture entry").path())
        .filter(|path| path.is_dir() && path.join("expected.rs").is_file())
        .collect();
    assert_eq!(expected.len(), 1, "stale goldens: {expected:?}");
}

#[test]
fn syntax_golden() {
    let module = generate("emits_static_tree");
    syn::parse_file(&module).expect("generated Rust must parse");
    let signature = module
        .lines()
        .find(|line| line.starts_with("pub fn demo_view("))
        .expect("view signature");
    assert_eq!(
        format!("{signature}\n"),
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/crates/brul-codegen/tests/fixtures/codegen/emits_static_tree/expected.rs"
        ))
    );
}
