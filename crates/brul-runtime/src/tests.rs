use bindings::{six_widgets, text_binding_targets};
#[path = "tests/macros.rs"]
#[macro_use]
mod macros;
#[path = "tests/bindings.rs"]
mod bindings;
#[path = "tests/events.rs"]
mod events;
#[path = "tests/primitives.rs"]
mod primitives;
use super::binding::offset_value;
use super::*;
use brul_gui::{
    Dimension, KeyModifiers, KeyPress, LayoutStyle, Size, TextEngine, Widget, WidgetTree,
};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

#[test]
fn text_binding_follows_the_component() {
    let reactive = brul_reactive::Reactive::new();
    let graph = reactive.handle();
    let mut component = Component::new(graph.clone());
    component.slot("name", "hello".to_owned()).unwrap();
    let widget = Widget::text("");
    let id = widget.id();
    let tree = Rc::new(RefCell::new(WidgetTree::new(widget)));
    let component = Rc::new(RefCell::new(component));
    let bindings = [Binding {
        widget: id,
        target: BindingTarget::Text(text!("name")),
        scope: Scope::default(),
        component: Rc::clone(&component),
    }];

    let binding_graph = component.borrow().handle();

    let _bindings = Bindings::new(binding_graph, &bindings, &tree);
    assert!(!tree.borrow_mut().set_text(id, "hello".to_owned()));

    component
        .borrow_mut()
        .slot::<String>("name", String::new())
        .unwrap()
        .set("bye".to_owned());
    reactive.flush();
    assert!(!tree.borrow_mut().set_text(id, "bye".to_owned()));
}

#[test]
fn a_binding_expression_reaches_the_tree_while_it_runs() {
    let reactive = brul_reactive::Reactive::new();
    let graph = reactive.handle();
    let widget = Widget::text("");
    let id = widget.id();
    let tree = Rc::new(RefCell::new(WidgetTree::new(widget)));
    let free = Rc::new(Cell::new(false));
    let probe_tree = Rc::clone(&tree);
    let probe_free = Rc::clone(&free);
    let handle = Rc::new(RefCell::new(Component::new(graph)));
    handle.borrow_mut().set_command_sink(Rc::new(move |_| {
        probe_free.set(probe_tree.try_borrow_mut().is_ok());
        Ok(())
    }));
    let bindings = [Binding {
        widget: id,
        target: BindingTarget::Visible(Rc::new(|component: &mut Component| {
            component.call(FrameworkCommand::CloseWindow)?;
            Ok(true)
        })),
        scope: Scope::default(),
        component: Rc::clone(&handle),
    }];

    let binding_graph = handle.borrow().handle();

    let _bindings = Bindings::new(binding_graph, &bindings, &tree);
    assert!(free.get());
    assert!(!tree.borrow_mut().set_visible(id, true));
}

#[test]
fn an_offset_binding_rounds_and_ignores_what_it_has_no_number_for() {
    let reactive = brul_reactive::Reactive::new();
    let graph = reactive.handle();
    let none = RefCell::new(Component::new(graph.clone()));
    assert_eq!(offset_value(&none, None), Some(0));

    let fractional = RefCell::new(Component::new(graph.clone()));
    fractional.borrow_mut().slot("x", 1.5_f64).unwrap();
    assert_eq!(
        offset_value(&fractional, Some(number!("x").as_ref())),
        Some(2)
    );

    let whole = RefCell::new(Component::new(graph.clone()));
    whole.borrow_mut().slot("x", 4.0_f64).unwrap();
    assert_eq!(offset_value(&whole, Some(number!("x").as_ref())), Some(4));
}

#[test]
fn event_names_round_trip_and_stay_distinct() {
    let events = EventKind::ALL;
    for event in events {
        let name: &'static str = (*event).into();
        assert_eq!(name.parse::<EventKind>().unwrap(), *event);
    }
    let mut names: Vec<_> = events
        .iter()
        .map(|event| Into::<&'static str>::into(*event))
        .collect();
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), events.len());
    assert!("hover".parse::<EventKind>().is_err());
}

#[test]
fn every_binding_target_writes_its_own_state() {
    let reactive = brul_reactive::Reactive::new();
    let component = Rc::new(RefCell::new(Component::new(reactive.handle())));
    {
        let mut state = component.borrow_mut();
        state.slot("title", "hi".to_owned()).unwrap();
        state.slot("on", true).unwrap();
        state.slot("off", false).unwrap();
        state.slot("x", 4.0_f64).unwrap();
        state.slot("y", 6.0_f64).unwrap();
    }
    let (ids, tree) = six_widgets();
    let bindings: Vec<Binding> = text_binding_targets()
        .into_iter()
        .enumerate()
        .map(|(index, target)| Binding {
            widget: ids[index],
            target,
            scope: Scope::default(),
            component: Rc::clone(&component),
        })
        .collect();

    let graph = component.borrow().handle();
    let _bindings = Bindings::new(graph, &bindings, &tree);
    assert!(!tree.borrow_mut().set_text(ids[0], "hi".to_owned()));
    assert!(tree.borrow().state(ids[1]).expect("state").checked);
    assert!(tree.borrow().state(ids[2]).expect("state").selected);
    assert!(tree.borrow().state(ids[3]).expect("state").disabled);
    assert!(!tree.borrow().state(ids[4]).expect("state").visible);
    let mut engine = TextEngine::new();
    tree.borrow_mut()
        .layout(
            &mut engine,
            Size {
                width: 200,
                height: 200,
            },
            1.0,
        )
        .expect("layout");
    let mut tree = tree.borrow_mut();
    let node = tree
        .snapshot()
        .expect("snapshot")
        .item(ids[5])
        .cloned()
        .expect("node");
    assert_eq!((node.x, node.y), (4, 6));
}

#[test]
fn a_binding_and_a_handler_keep_context_captured_in_one_loop() {
    let reactive = brul_reactive::Reactive::new();
    let graph = reactive.handle();
    let views = ["now", "calendar", "map", "charts", "settings"];
    let component = Rc::new(RefCell::new(Component::new(graph.clone())));
    component
        .borrow_mut()
        .slot::<String>("view", String::new())
        .unwrap()
        .set("calendar".to_owned());
    component
        .borrow_mut()
        .slot::<String>("picked", String::new())
        .unwrap();
    let (ids, tree) = six_widgets();

    let mut handlers = Vec::new();
    let bindings: Vec<Binding> = views
        .iter()
        .enumerate()
        .map(|(index, view)| {
            let name = *view;
            let target = BindingTarget::Visible(Rc::new(move |component: &mut Component| {
                Ok(component.slot::<String>("view", String::new())?.get() == name)
            }));
            handlers.push(Handler::new(
                &component,
                Some(ids[index]),
                EventKind::Click,
                move |component: &mut Component| {
                    component
                        .slot::<String>("picked", String::new())?
                        .set(views[index].to_owned());
                    Ok(())
                },
            ));
            Binding {
                widget: ids[index],
                target,
                scope: Scope::default(),
                component: Rc::clone(&component),
            }
        })
        .collect();

    let graph = component.borrow().handle();
    let _bindings = Bindings::new(graph, &bindings, &tree);
    for (index, _) in views.iter().enumerate() {
        let visible = tree.borrow().state(ids[index]).expect("state").visible;
        assert_eq!(
            visible,
            index == 1,
            "widget {index} shows only its own view"
        );
    }
    for (index, handler) in handlers.iter().enumerate() {
        handler
            .call
            .call(&mut component.borrow_mut())
            .expect("handler");
        assert_eq!(
            component
                .borrow_mut()
                .slot::<String>("picked", String::new())
                .unwrap()
                .get(),
            views[index]
        );
    }
}

#[test]
fn a_class_binding_applies_the_named_class() {
    let reactive = brul_reactive::Reactive::new();
    let component = Rc::new(RefCell::new(Component::new(reactive.handle())));
    component
        .borrow_mut()
        .slot("title", "wide".to_owned())
        .unwrap();
    let (ids, tree) = six_widgets();
    let binding = Binding {
        widget: ids[0],
        target: BindingTarget::Class {
            resolver: events::class_resolver,
            expression: text!("title"),
        },
        scope: Scope::default(),
        component,
    };

    let graph = binding.component.borrow().handle();
    let _bindings = Bindings::new(graph, std::slice::from_ref(&binding), &tree);
    let mut engine = TextEngine::new();
    tree.borrow_mut()
        .layout(
            &mut engine,
            Size {
                width: 200,
                height: 200,
            },
            1.0,
        )
        .expect("layout");
    let mut tree = tree.borrow_mut();
    let node = tree.snapshot().expect("snapshot").item(ids[0]).cloned();
    assert_eq!(node.expect("node").width, 40);
}

#[test]
fn a_class_binding_ignores_an_unknown_name() {
    let reactive = brul_reactive::Reactive::new();
    let component = Rc::new(RefCell::new(Component::new(reactive.handle())));
    component
        .borrow_mut()
        .slot("title", "missing".to_owned())
        .unwrap();
    let (ids, _tree) = six_widgets();
    let binding = Binding {
        widget: ids[0],
        target: BindingTarget::Class {
            resolver: events::class_resolver,
            expression: text!("title"),
        },
        scope: Scope::default(),
        component,
    };

    assert!(matches!(
        evaluate(&binding),
        Write::Class { name: Some(name), .. } if name == "missing"
    ));
}
