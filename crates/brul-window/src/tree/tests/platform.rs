use super::*;

struct RecordingPlatform {
    calls: Rc<RefCell<Vec<String>>>,
}

impl RecordingPlatform {
    fn push(&self, call: String) {
        self.calls.borrow_mut().push(call);
    }
}

impl PlatformViewBackend for RecordingPlatform {
    fn apply(
        &mut self,
        targets: &[crate::platform::PlatformViewTarget<'_>],
        scale: f64,
    ) -> PlatformResult {
        for target in targets {
            self.push(format!(
                "view {} {} {},{},{}x{} visible={} @{}",
                target.id.state_id().path(),
                target.source,
                target.bounds.x,
                target.bounds.y,
                target.bounds.width,
                target.bounds.height,
                target.visible,
                scale as u32
            ));
        }
        if targets.is_empty() {
            self.push(format!("apply empty @{}", scale as u32));
        }
        Ok(())
    }

    fn set_focus(&mut self, id: Option<PlatformViewId>) -> PlatformResult {
        match id {
            Some(id) => self.push(format!("focus {}", id.state_id().path())),
            None => self.push("blur".to_owned()),
        }
        Ok(())
    }
}

struct FailingPlatform;

impl FailingPlatform {
    fn error() -> PlatformError {
        PlatformError::op("test", std::io::Error::other("boom"))
    }
}

impl PlatformViewBackend for FailingPlatform {
    fn apply(&mut self, _: &[crate::platform::PlatformViewTarget<'_>], _: f64) -> PlatformResult {
        Err(Self::error())
    }

    fn set_focus(&mut self, _: Option<PlatformViewId>) -> PlatformResult {
        Err(Self::error())
    }
}

struct FailingBlur;

impl PlatformViewBackend for FailingBlur {
    fn apply(&mut self, _: &[crate::platform::PlatformViewTarget<'_>], _: f64) -> PlatformResult {
        Ok(())
    }

    fn set_focus(&mut self, id: Option<PlatformViewId>) -> PlatformResult {
        match id {
            Some(_) => Ok(()),
            None => Err(FailingPlatform::error()),
        }
    }
}

fn platform_app() -> (TreeApp, FakeSurface, Rc<RefCell<Vec<String>>>) {
    let (mut app, surface, _) = renderable_app();
    let calls = Rc::new(RefCell::new(Vec::new()));
    app.set_platform_backend(Box::new(RecordingPlatform {
        calls: Rc::clone(&calls),
    }));
    let mut engine = TextEngine::new();
    let tree = Rc::new(RefCell::new(WidgetTree::new(
        Widget::column(vec![
            Widget::platform_view(
                PlatformViewId::new(StateId::source("test", "view")),
                "about:blank",
            )
            .focusable(true)
            .with_layout(LayoutStyle {
                width: Dimension::Px(4),
                height: Dimension::Px(2),
                ..LayoutStyle::default()
            }),
            Widget::text("").focusable(true),
        ])
        .with_layout(LayoutStyle {
            width: Dimension::Px(8),
            height: Dimension::Px(6),
            ..LayoutStyle::default()
        }),
    )));
    tree.borrow_mut()
        .layout(
            &mut engine,
            Size {
                width: 8,
                height: 6,
            },
            2.0,
        )
        .expect("layout");
    app.tree = tree;
    app.engine = Some(engine);
    (app, surface, calls)
}

#[test]
fn platform_views_follow_the_snapshot_geometry() {
    let (mut app, surface, calls) = platform_app();

    app.render_frame(&surface).expect("render");

    assert!(
        calls
            .borrow()
            .contains(&"view view about:blank 0,0,4x2 visible=true @1".to_owned()),
        "{calls:?}"
    );
}

#[test]
fn a_focus_event_focuses_and_blurs_a_platform_view() {
    let (mut app, surface, calls) = platform_app();
    let view = app
        .tree
        .borrow()
        .focusables()
        .into_iter()
        .find(|id| app.tree.borrow().platform_view(*id).is_some())
        .expect("platform view");
    assert!(app.tree.borrow_mut().set_focused(Some(view)));
    app.dispatch_events(
        &surface,
        vec![DispatchEvent::semantic(view, Event::focus())],
    );
    assert!(calls.borrow().contains(&"focus view".to_owned()));

    assert!(app.tree.borrow_mut().set_focused(None));
    app.dispatch_events(&surface, vec![DispatchEvent::semantic(view, Event::blur())]);
    assert!(calls.borrow().contains(&"blur".to_owned()));
}

#[test]
fn a_focused_platform_view_swallows_keyboard_input() {
    let (mut app, surface, calls) = platform_app();
    let view = app
        .tree
        .borrow()
        .focusables()
        .into_iter()
        .find(|id| app.tree.borrow().platform_view(*id).is_some())
        .expect("platform view");
    assert!(app.tree.borrow_mut().set_focused(Some(view)));
    app.dispatch_events(
        &surface,
        vec![DispatchEvent::semantic(view, Event::focus())],
    );

    let seen = Rc::new(RefCell::new(Vec::new()));
    let record = Rc::clone(&seen);
    app.handler = Box::new(move |events| {
        record
            .borrow_mut()
            .extend(events.iter().map(|event| format!("{event:?}")));
        Ok(Vec::new())
    });
    seen.borrow_mut().clear();

    app.handle(
        &surface,
        Input::Key(KeyPress {
            code: KeyCode::Character("A".to_owned()),
            physical: None,
        }),
    );
    assert!(seen.borrow().is_empty());
    assert!(!calls.borrow().contains(&"blur".to_owned()));
}

#[test]
fn a_failed_apply_reaches_the_app() {
    let (mut app, surface, _) = platform_app();
    app.set_platform_backend(Box::new(FailingPlatform));

    assert_eq!(app.render(&surface), Step::Exit);
    assert!(app.error.take().is_some());
}

#[test]
fn a_failed_focus_reaches_the_app() {
    let (mut app, surface, _) = platform_app();
    let view = app
        .tree
        .borrow()
        .focusables()
        .into_iter()
        .find(|id| app.tree.borrow().platform_view(*id).is_some())
        .expect("platform view");
    assert!(app.tree.borrow_mut().set_focused(Some(view)));
    app.set_platform_backend(Box::new(FailingPlatform));

    let step = app.dispatch_events(
        &surface,
        vec![DispatchEvent::semantic(view, Event::focus())],
    );
    assert_eq!(step, Step::Exit);
    assert!(app.error.take().is_some());
}

#[test]
fn a_failed_blur_reaches_the_app() {
    let (mut app, surface, _) = platform_app();
    let view = app
        .tree
        .borrow()
        .focusables()
        .into_iter()
        .find(|id| app.tree.borrow().platform_view(*id).is_some())
        .expect("platform view");
    assert!(app.tree.borrow_mut().set_focused(Some(view)));
    app.set_platform_backend(Box::new(FailingBlur));
    app.dispatch_events(
        &surface,
        vec![DispatchEvent::semantic(view, Event::focus())],
    );
    assert!(app.tree.borrow_mut().set_focused(None));

    let step = app.dispatch_events(&surface, vec![DispatchEvent::semantic(view, Event::blur())]);
    assert_eq!(step, Step::Exit);
    assert!(app.error.take().is_some());
}
