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
    fn create(
        &mut self,
        id: PlatformViewId,
        source: &str,
        bounds: PlatformViewBounds,
        scale: f64,
    ) -> PlatformResult {
        self.push(format!(
            "create {} {} {},{},{}x{} @{}",
            id.state_id().path(),
            source,
            bounds.x,
            bounds.y,
            bounds.width,
            bounds.height,
            scale as u32
        ));
        Ok(())
    }
    fn set_bounds(
        &mut self,
        id: PlatformViewId,
        bounds: PlatformViewBounds,
        scale: f64,
    ) -> PlatformResult {
        self.push(format!(
            "bounds {} {},{},{}x{} @{}",
            id.state_id().path(),
            bounds.x,
            bounds.y,
            bounds.width,
            bounds.height,
            scale as u32
        ));
        Ok(())
    }
    fn set_source(&mut self, id: PlatformViewId, source: &str) -> PlatformResult {
        self.push(format!("source {} {}", id.state_id().path(), source));
        Ok(())
    }
    fn set_visible(&mut self, id: PlatformViewId, visible: bool) -> PlatformResult {
        self.push(format!("visible {} {visible}", id.state_id().path()));
        Ok(())
    }
    fn focus(&mut self, id: PlatformViewId) -> PlatformResult {
        self.push(format!("focus {}", id.state_id().path()));
        Ok(())
    }
    fn blur(&mut self) -> PlatformResult {
        self.push("blur".to_owned());
        Ok(())
    }
    fn remove(&mut self, id: PlatformViewId) -> PlatformResult {
        self.push(format!("remove {}", id.state_id().path()));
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
    fn create(
        &mut self,
        _: PlatformViewId,
        _: &str,
        _: PlatformViewBounds,
        _: f64,
    ) -> PlatformResult {
        Err(Self::error())
    }
    fn set_bounds(&mut self, _: PlatformViewId, _: PlatformViewBounds, _: f64) -> PlatformResult {
        Err(Self::error())
    }
    fn set_source(&mut self, _: PlatformViewId, _: &str) -> PlatformResult {
        Err(Self::error())
    }
    fn set_visible(&mut self, _: PlatformViewId, _: bool) -> PlatformResult {
        Err(Self::error())
    }
    fn focus(&mut self, _: PlatformViewId) -> PlatformResult {
        Err(Self::error())
    }
    fn blur(&mut self) -> PlatformResult {
        Err(Self::error())
    }
    fn remove(&mut self, _: PlatformViewId) -> PlatformResult {
        Err(Self::error())
    }
}

struct FailingBlur;

impl PlatformViewBackend for FailingBlur {
    fn create(
        &mut self,
        _: PlatformViewId,
        _: &str,
        _: PlatformViewBounds,
        _: f64,
    ) -> PlatformResult {
        Ok(())
    }
    fn set_bounds(&mut self, _: PlatformViewId, _: PlatformViewBounds, _: f64) -> PlatformResult {
        Ok(())
    }
    fn set_source(&mut self, _: PlatformViewId, _: &str) -> PlatformResult {
        Ok(())
    }
    fn set_visible(&mut self, _: PlatformViewId, _: bool) -> PlatformResult {
        Ok(())
    }
    fn focus(&mut self, _: PlatformViewId) -> PlatformResult {
        Ok(())
    }
    fn blur(&mut self) -> PlatformResult {
        Err(FailingPlatform::error())
    }
    fn remove(&mut self, _: PlatformViewId) -> PlatformResult {
        Ok(())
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
            Widget::input(""),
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
            .contains(&"create view about:blank 0,0,4x2 @1".to_owned()),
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
fn a_failed_create_reaches_the_app() {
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
