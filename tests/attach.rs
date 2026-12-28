use std::cell::RefCell;
use std::rc::Rc;

use brul::{
    AttachState, CapabilityContext, Component, ComponentHandle, Dispatch, Event, EventQueue,
    HookResult, RawUiEvent, Services, StateId, UiEvent, ViewError,
};

thread_local! {
    static LOG: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

#[derive(Debug, PartialEq)]
struct CounterState {
    amount: f64,
    flag: bool,
    label: String,
}

#[derive(Default)]
struct TestApp {
    counter: RefCell<Option<CounterState>>,
    failing: RefCell<Option<FailingState>>,
}

impl AttachState<CounterState> for TestApp {
    fn attach_cell(&self) -> &RefCell<Option<CounterState>> {
        &self.counter
    }
}

impl AttachState<FailingState> for TestApp {
    fn attach_cell(&self) -> &RefCell<Option<FailingState>> {
        &self.failing
    }
}

#[brul::attach(
    events(Key),
    update = counter_update,
    event = counter_event,
    raw_event = counter_raw_event,
    cleanup = counter_cleanup
)]
fn counter<A>(
    _ctx: &CapabilityContext<A>,
    amount: f64,
    flag: bool,
    label: String,
) -> Result<CounterState, ViewError> {
    LOG.with(|log| log.borrow_mut().push("create".into()));
    Ok(CounterState {
        amount,
        flag,
        label,
    })
}

fn counter_update<A>(
    state: &mut CounterState,
    _ctx: &CapabilityContext<A>,
    amount: f64,
    flag: bool,
    label: String,
) -> Result<(), ViewError> {
    LOG.with(|log| log.borrow_mut().push(format!("{amount}|{flag}|{label}")));
    state.amount = amount;
    state.flag = flag;
    state.label = label;
    Ok(())
}

fn counter_event<A>(
    _state: &mut CounterState,
    _ctx: &CapabilityContext<A>,
    event: &UiEvent,
) -> HookResult {
    Ok(if matches!(event.event, Event::Key { .. }) {
        Dispatch::stop()
    } else {
        Dispatch::CONTINUE
    })
}

fn counter_raw_event<A>(
    _state: &mut CounterState,
    _ctx: &CapabilityContext<A>,
    event: &RawUiEvent,
) -> HookResult {
    Ok(if matches!(event.event, brul::gui::RawEvent::Key { .. }) {
        Dispatch::stop()
    } else {
        Dispatch::CONTINUE
    })
}

fn counter_cleanup<A>(state: &mut CounterState, _ctx: &CapabilityContext<A>) {
    LOG.with(|log| log.borrow_mut().push(format!("cleanup:{}", state.amount)));
}

#[test]
fn attach_shims_create_update_event_and_cleanup_state() {
    let reactive = brul::Reactive::new();
    let graph = reactive.handle();
    LOG.with(|log| log.borrow_mut().clear());

    let component: ComponentHandle = Rc::new(RefCell::new(Component::new(graph)));
    let tree = Rc::new(RefCell::new(brul::gui::WidgetTree::new(
        brul::gui::Widget::text("root"),
    )));
    let state_id = StateId::source("test", "forty_two");
    let ctx = CapabilityContext::new(
        Services {
            app: Rc::new(TestApp::default()),
            event_sink: None,
            clipboard: None,
            gpu: None,
        },
        tree,
        brul::EventTarget::Widget(brul::gui::WidgetId::new(1)),
        state_id,
        Rc::clone(&component),
        None,
        EventQueue::default(),
    );

    params(&ctx, 1.0, false, "first");
    __brul_attach_counter_apply(&ctx).expect("first apply");
    params(&ctx, 2.5, true, "second");
    __brul_attach_counter_apply(&ctx).expect("second apply");

    {
        let cell = ctx.app().counter.borrow();
        let cell = cell.as_ref().expect("state created");
        assert_eq!(
            *cell,
            CounterState {
                amount: 2.5,
                flag: true,
                label: "second".to_owned(),
            }
        );
    }

    let log = LOG.with(|log| log.borrow().clone());
    assert_eq!(
        log.iter()
            .filter(|entry| entry.as_str() == "create")
            .count(),
        1
    );
    assert_eq!(log[1], "1|false|first");
    assert_eq!(log[2], "2.5|true|second");

    let key = brul::gui::KeyPress::from("Enter");
    let modifiers = brul::gui::KeyModifiers::default();
    let key_event = UiEvent::widget(brul::gui::WidgetId::new(1), Event::key(key, modifiers));
    assert_eq!(
        __brul_attach_counter_event(&ctx, &key_event).expect("event"),
        Dispatch::stop()
    );
    assert_eq!(
        __brul_attach_counter_event(&ctx, &UiEvent::window(Event::submit())).expect("event"),
        Dispatch::CONTINUE
    );

    let raw_key = RawUiEvent::widget(
        brul::gui::WidgetId::new(1),
        brul::gui::RawEvent::key(
            brul::gui::KeyPress::from("Enter"),
            brul::gui::KeyModifiers::default(),
        ),
    );
    assert_eq!(
        __brul_attach_counter_raw_event(&ctx, &raw_key).expect("event"),
        Dispatch::stop()
    );

    __brul_attach_counter_cleanup(&ctx);
    assert!(ctx.app().counter.borrow().is_none());

    let log = LOG.with(|log| log.borrow().clone());
    assert_eq!(log.last().map(String::as_str), Some("cleanup:2.5"));
}

fn counter_context() -> CapabilityContext<TestApp> {
    let reactive = brul::Reactive::new();
    let graph = reactive.handle();
    let component: ComponentHandle = Rc::new(RefCell::new(Component::new(graph)));
    let tree = Rc::new(RefCell::new(brul::gui::WidgetTree::new(
        brul::gui::Widget::text("root"),
    )));
    CapabilityContext::new(
        Services {
            app: Rc::new(TestApp::default()),
            event_sink: None,
            clipboard: None,
            gpu: None,
        },
        tree,
        brul::EventTarget::Widget(brul::gui::WidgetId::new(1)),
        StateId::source("test", "reentrant"),
        component,
        None,
        EventQueue::default(),
    )
}

fn params<A>(ctx: &CapabilityContext<A>, amount: f64, flag: bool, label: &str) {
    let mut component = ctx.component().borrow_mut();
    component
        .slot::<f64>("amount", amount)
        .expect("amount slot")
        .set(amount);
    component
        .slot::<bool>("flag", flag)
        .expect("flag slot")
        .set(flag);
    component
        .slot::<String>("label", label.to_owned())
        .expect("label slot")
        .set(label.to_owned());
}

fn seed_counter(ctx: &CapabilityContext<TestApp>) {
    params(ctx, 1.0, false, "first");
    __brul_attach_counter_apply(ctx).expect("apply");
}

#[test]
fn apply_panics_when_state_is_already_borrowed() {
    let ctx = counter_context();
    seed_counter(&ctx);
    let guard = ctx.app().counter.borrow_mut();

    params(&ctx, 2.0, true, "second");
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        __brul_attach_counter_apply(&ctx)
    }));
    drop(guard);

    assert!(result.is_err());
    assert_eq!(
        ctx.app().counter.borrow().as_ref().expect("state").amount,
        1.0
    );
}

#[test]
#[should_panic(expected = "already borrowed")]
fn event_panics_when_state_is_already_borrowed() {
    let ctx = counter_context();
    seed_counter(&ctx);
    let _guard = ctx.app().counter.borrow_mut();
    let key = UiEvent::widget(
        brul::gui::WidgetId::new(1),
        Event::key(
            brul::gui::KeyPress::from("Enter"),
            brul::gui::KeyModifiers::default(),
        ),
    );

    let _ = __brul_attach_counter_event(&ctx, &key);
}

#[test]
#[should_panic(expected = "already borrowed")]
fn raw_event_panics_when_state_is_already_borrowed() {
    let ctx = counter_context();
    seed_counter(&ctx);
    let _guard = ctx.app().counter.borrow_mut();
    let raw = RawUiEvent::widget(
        brul::gui::WidgetId::new(1),
        brul::gui::RawEvent::key(
            brul::gui::KeyPress::from("Enter"),
            brul::gui::KeyModifiers::default(),
        ),
    );

    let _ = __brul_attach_counter_raw_event(&ctx, &raw);
}

#[test]
fn cleanup_panics_and_keeps_state_when_state_is_already_borrowed() {
    let ctx = counter_context();
    seed_counter(&ctx);
    let guard = ctx.app().counter.borrow_mut();

    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        __brul_attach_counter_cleanup(&ctx);
    }));
    drop(guard);

    assert!(result.is_err());
    assert_eq!(
        ctx.app().counter.borrow().as_ref().expect("state").amount,
        1.0
    );
}

struct FailingState;

#[brul::attach(raw_events(Key), raw_event = failing_raw)]
fn failing<A>(_ctx: &CapabilityContext<A>) -> Result<FailingState, ViewError> {
    Ok(FailingState)
}

fn failing_raw<A>(
    _state: &mut FailingState,
    _ctx: &CapabilityContext<A>,
    _event: &RawUiEvent,
) -> HookResult {
    Err(ViewError::UnknownValue {
        target: "capability",
        value: "boom".to_owned(),
    })
}

#[test]
fn a_failing_hook_reaches_the_generated_shim() {
    let ctx = counter_context();
    __brul_attach_failing_apply(&ctx).expect("apply");
    let raw = RawUiEvent::widget(
        brul::gui::WidgetId::new(1),
        brul::gui::RawEvent::key(
            brul::gui::KeyPress::from("Enter"),
            brul::gui::KeyModifiers::default(),
        ),
    );

    let error = __brul_attach_failing_raw_event(&ctx, &raw).expect_err("hook failure");
    assert!(matches!(error, ViewError::UnknownValue { .. }));
}
