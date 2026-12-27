use std::rc::Rc;

use brul::gui::{
    Align, Anchor, AnchorAlign, AnchorSide, Color, Dimension, EventKind, EventTarget, Image,
    Justify, LayoutStyle, Paint, Sides, StyleSet, StyleState, TextAlign, TextStyle, UiEvent,
    VerticalAlign, Widget, WidgetStyle, WidgetStylePatch,
};
use brul::policy::{
    __BRUL_ATTACH_KEYBOARD, __BRUL_ATTACH_POINTER, __BRUL_ATTACH_SCROLL,
    __brul_attach_keyboard_apply, __brul_attach_keyboard_cleanup, __brul_attach_keyboard_raw_event,
    __brul_attach_pointer_apply, __brul_attach_pointer_cleanup, __brul_attach_pointer_raw_event,
    __brul_attach_scroll_apply, __brul_attach_scroll_cleanup, __brul_attach_scroll_raw_event,
};
use brul::{
    AttachmentSets, Backend, Background, Binding, BindingTarget, Build, Built, Capability,
    Component, ComponentHandle, CoreError, Dispatch, FrameworkCommand, Handler, HookResult, Hooks,
    StateId, WindowConfig, WindowContent, WindowDef, WindowSettings,
};

use crate::state::{Control, State};

pub const WIDTH: u32 = 640;
pub const HEIGHT: u32 = 480;
pub const HEADER_HEIGHT: u32 = 44;

pub const INCREMENT_CENTER: (i32, i32) = (170, 228);
pub const OPEN_RESULT_CENTER: (i32, i32) = (470, 228);
pub const BACK_CENTER: (i32, i32) = (170, 228);
pub const RESET_CENTER: (i32, i32) = (470, 228);

pub const COLOR_BACK: Color = Color {
    r: 17,
    g: 19,
    b: 24,
    a: 255,
};
const COLOR_CARD: Color = Color {
    r: 33,
    g: 38,
    b: 47,
    a: 255,
};
const COLOR_BORDER: Color = Color {
    r: 66,
    g: 76,
    b: 92,
    a: 255,
};
const COLOR_TEXT: Color = Color {
    r: 228,
    g: 234,
    b: 242,
    a: 255,
};
const COLOR_MUTED: Color = Color {
    r: 140,
    g: 152,
    b: 170,
    a: 255,
};
const COLOR_ACCENT: Color = Color {
    r: 242,
    g: 179,
    b: 61,
    a: 255,
};
const COLOR_CLOSE_HOVER: Color = Color {
    r: 217,
    g: 84,
    b: 79,
    a: 255,
};

pub fn window() -> WindowDef<brul::policy::PolicyStates> {
    WindowDef {
        name: "minimal",
        config: WindowConfig::from(WindowSettings {
            title: "Minimal probe".to_owned(),
            width: WIDTH,
            height: HEIGHT,
            header_height: HEADER_HEIGHT,
            frameless: true,
            background: Background::solid(COLOR_BACK.into()),
            visible: true,
            centered: false,
            position: None,
            scroll: false,
            icon: None,
            backend: Backend::Gpu,
        }),
        content: WindowContent::tree(view, |_| {}),
    }
}

fn text_style(size: f32, align: TextAlign, line_height: f32) -> TextStyle {
    let mut style = TextStyle::new(size);
    style.family = Some("Cascadia Mono".to_owned());
    style.weight = 400;
    style.line_height = line_height;
    style.align = align;
    style
}

fn icon(path: &str, color: Color, alpha: f32) -> Widget {
    let svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 24 24\" width=\"24\" height=\"24\" \
         fill=\"none\" stroke=\"rgba({},{},{},{})\" stroke-width=\"1.6\" \
         stroke-linecap=\"round\" stroke-linejoin=\"round\"><path d=\"{}\"/></svg>",
        color.r, color.g, color.b, alpha, path
    );
    Widget::image(Image::from_bytes(svg.as_bytes()).expect("icon svg")).with_layout(LayoutStyle {
        width: Dimension::Px(16),
        height: Dimension::Px(16),
        ..LayoutStyle::default()
    })
}

fn header_button(icon_widget: Widget, hover: Color) -> Widget {
    Widget::row(vec![icon_widget])
        .with_layout(LayoutStyle {
            width: Dimension::Px(46),
            height: Dimension::Px(HEADER_HEIGHT),
            justify: Justify::Center,
            align: Align::Center,
            ..LayoutStyle::default()
        })
        .with_styles(StyleSet::new(WidgetStyle::default()).with(
            StyleState::Hovered,
            WidgetStylePatch {
                background: Some(Paint::Color(hover)),
                ..WidgetStylePatch::default()
            },
        ))
}

fn label(content: &str, size: f32, height: u32, color: Color, line_height: f32) -> Widget {
    Widget::styled_text(content, text_style(size, TextAlign::Left, line_height))
        .with_layout(LayoutStyle {
            width: Dimension::Px(560),
            height: Dimension::Px(height),
            ..LayoutStyle::default()
        })
        .with_styles(StyleSet::new(WidgetStyle {
            text: color,
            vertical_align: VerticalAlign::Center,
            ..WidgetStyle::default()
        }))
}

fn button(
    component: &ComponentHandle,
    handlers: &mut Vec<Handler>,
    title: &str,
    control: Control,
) -> Widget {
    let widget = Widget::styled_text(title, text_style(16.0, TextAlign::Center, 16.0 * 1.2))
        .focusable(true)
        .with_layout(LayoutStyle {
            width: Dimension::Px(260),
            height: Dimension::Px(56),
            border_width: Sides::all(1),
            ..LayoutStyle::default()
        })
        .with_styles(
            StyleSet::new(WidgetStyle {
                background: Paint::Color(COLOR_CARD),
                text: COLOR_TEXT,
                border: Sides::all(COLOR_BORDER),
                border_radius: 8,
                vertical_align: VerticalAlign::Center,
                ..WidgetStyle::default()
            })
            .with(
                StyleState::Hovered,
                WidgetStylePatch {
                    background: Some(Paint::Color(COLOR_ACCENT)),
                    text: Some(COLOR_BACK),
                    ..WidgetStylePatch::default()
                },
            ),
        );
    handlers.push(Handler::new(
        component,
        Some(widget.id()),
        EventKind::Click,
        move |component: &mut Component| {
            let mut state = State::from_component(component)?;
            state.activate(control);
            state.store(component)?;
            Ok(())
        },
    ));
    widget
}

fn header(component: &ComponentHandle, handlers: &mut Vec<Handler>) -> Widget {
    const HOVER: Color = Color {
        r: 255,
        g: 255,
        b: 255,
        a: 20,
    };
    let minimize = header_button(icon("M6 12h12", COLOR_MUTED, 1.0), HOVER);
    let maximize = header_button(icon("M6 6h12v12H6z", COLOR_MUTED, 0.35), HOVER);
    let close = header_button(
        icon("M6.5 6.5l11 11 M17.5 6.5l-11 11", COLOR_MUTED, 1.0),
        COLOR_CLOSE_HOVER,
    );
    handlers.push(Handler::new(
        component,
        Some(close.id()),
        EventKind::Click,
        |component: &mut Component| {
            component.call(FrameworkCommand::CloseWindow)?;
            Ok(())
        },
    ));
    Widget::row(vec![minimize, maximize, close]).with_layout(LayoutStyle {
        width: Dimension::Px(WIDTH),
        height: Dimension::Px(HEADER_HEIGHT),
        justify: Justify::End,
        align: Align::Center,
        ..LayoutStyle::default()
    })
}

fn ignore_event<A>(_: &brul::CapabilityContext<A>, _: &UiEvent) -> HookResult {
    Ok(Dispatch::CONTINUE)
}

fn policy(
    component: &ComponentHandle,
    name: &'static str,
    spec: AttachmentSets,
    apply: brul::Apply<brul::policy::PolicyStates>,
    raw_event: brul::RawEventHook<brul::policy::PolicyStates>,
    cleanup: brul::CleanupHook<brul::policy::PolicyStates>,
) -> Capability<'static, brul::policy::PolicyStates> {
    Capability::hooks(Hooks {
        target: EventTarget::Window,
        state: StateId::source("minimal", name),
        component: Rc::clone(component),
        params: Vec::new(),
        apply,
        event: ignore_event,
        raw_event,
        cleanup,
        events: spec.events,
        raw_events: spec.raw_events,
    })
}

pub fn view(
    _theme: brul::ThemeIndex,
    build: &mut Build<brul::policy::PolicyStates>,
    component: &ComponentHandle,
) -> Result<Built, brul::ViewError> {
    build.capability(policy(
        component,
        "keyboard",
        __BRUL_ATTACH_KEYBOARD,
        __brul_attach_keyboard_apply,
        __brul_attach_keyboard_raw_event,
        __brul_attach_keyboard_cleanup,
    ))?;
    build.capability(policy(
        component,
        "pointer",
        __BRUL_ATTACH_POINTER,
        __brul_attach_pointer_apply,
        __brul_attach_pointer_raw_event,
        __brul_attach_pointer_cleanup,
    ))?;
    build.capability(policy(
        component,
        "scroll",
        __BRUL_ATTACH_SCROLL,
        __brul_attach_scroll_apply,
        __brul_attach_scroll_raw_event,
        __brul_attach_scroll_cleanup,
    ))?;
    let mut bindings = Vec::new();
    let mut handlers = Vec::new();
    let title = label("", 24.0, 40, COLOR_TEXT, 24.0 * 1.2).with_layout(LayoutStyle {
        width: Dimension::Px(560),
        height: Dimension::Px(40),
        padding: Sides {
            top: 2,
            ..Sides::default()
        },
        ..LayoutStyle::default()
    });
    bindings.push(Binding::new(
        component,
        title.id(),
        BindingTarget::Text(Rc::new(|component: &mut Component| {
            Ok(State::from_component(component)?.title().to_owned())
        })),
    ));
    let count = label("", 18.0, 32, COLOR_MUTED, 18.0 * 1.2);
    bindings.push(Binding::new(
        component,
        count.id(),
        BindingTarget::Text(Rc::new(|component: &mut Component| {
            Ok(format!(
                "COUNT: {}",
                State::from_component(component)?.counter()
            ))
        })),
    ));
    let spacer = |height| {
        Widget::column(Vec::new()).with_layout(LayoutStyle {
            height: Dimension::Px(height),
            ..LayoutStyle::default()
        })
    };

    let buttons_slot = spacer(0);
    let anchor = Anchor::new(buttons_slot.id());
    let anchor_layout = |layout: &mut LayoutStyle| {
        layout.anchor_side = AnchorSide::Bottom;
        layout.anchor_align = AnchorAlign::Center;
    };

    let home = Widget::row(vec![
        button(component, &mut handlers, "INCREMENT", Control::Increment),
        button(component, &mut handlers, "OPEN RESULT", Control::OpenResult),
    ])
    .visible(true)
    .anchored(anchor)
    .with_layout({
        let mut layout = LayoutStyle {
            width: Dimension::Px(560),
            height: Dimension::Px(56),
            gap: 40,
            ..LayoutStyle::default()
        };
        anchor_layout(&mut layout);
        layout
    });
    bindings.push(Binding::new(
        component,
        home.id(),
        BindingTarget::Visible(Rc::new(|component: &mut Component| {
            Ok(matches!(
                State::from_component(component)?,
                State::Home { .. }
            ))
        })),
    ));

    let result = Widget::row(vec![
        button(component, &mut handlers, "BACK", Control::Back),
        button(component, &mut handlers, "RESET", Control::Reset),
    ])
    .visible(false)
    .anchored(anchor)
    .with_layout({
        let mut layout = LayoutStyle {
            width: Dimension::Px(560),
            height: Dimension::Px(56),
            gap: 40,
            ..LayoutStyle::default()
        };
        anchor_layout(&mut layout);
        layout
    });
    bindings.push(Binding::new(
        component,
        result.id(),
        BindingTarget::Visible(Rc::new(|component: &mut Component| {
            Ok(matches!(
                State::from_component(component)?,
                State::Result { .. }
            ))
        })),
    ));

    let body = Widget::column(vec![
        title,
        spacer(24),
        count,
        spacer(56),
        buttons_slot,
        home,
        result,
    ])
    .with_layout(LayoutStyle {
        width: Dimension::Px(WIDTH),
        padding: Sides {
            left: 40,
            top: 4,
            right: 40,
            bottom: 0,
        },
        align: Align::Stretch,
        ..LayoutStyle::default()
    });

    let root =
        Widget::column(vec![header(component, &mut handlers), body]).with_layout(LayoutStyle {
            width: Dimension::Px(WIDTH),
            height: Dimension::Px(HEIGHT),
            align: Align::Stretch,
            ..LayoutStyle::default()
        });
    Ok(Built {
        widget: root.with_styles(StyleSet::new(WidgetStyle {
            background: Paint::Color(COLOR_BACK),
            ..WidgetStyle::default()
        })),
        bindings,
        handlers,
        props: Vec::new(),
    })
}

pub fn seeds(component: &mut Component) -> Result<(), CoreError> {
    component.slot::<String>("screen", "home".to_owned())?;
    component.slot::<u32>("count", 0)?;
    Ok(())
}
