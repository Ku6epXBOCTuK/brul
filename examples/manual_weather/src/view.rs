use brul::gui::{
    Align, Color, Dimension, Direction, DragRegion, Gradient, Image, Justify, LayoutStyle, Paint,
    Shadow, Sides, StyleSet, StyleState, TextStyle, Widget, WidgetStyle, WidgetStylePatch,
};
use brul::{
    Binding, BindingTarget, Build, Built, Component, ComponentHandle, Dyn, Error, EventCall,
    EventKind, FlagExpression, Handler, NumberExpression, RowInfo, TextExpression, Value,
    ViewError, register_structure,
};

use crate::data::{Forecast, condition, icon_code};
use crate::{BRUL_EFFECT_SKY, WeatherTheme};

const NAMES: &[&str] = &[
    "view",
    "show_now",
    "show_calendar",
    "show_map",
    "show_charts",
    "show_settings",
    "temp",
    "condition",
    "place",
    "sky_warmth",
    "sky_glow",
    "sky_rain",
];

const VIEW_FLAGS: [&str; 5] = [
    "show_now",
    "show_calendar",
    "show_map",
    "show_charts",
    "show_settings",
];

const INK: Color = Color::rgb(238, 244, 255);
const MUTED: Color = Color::rgb(158, 178, 208);
const ACCENT: Color = Color::rgb(126, 196, 255);
const WARM: Color = Color::rgb(255, 198, 126);
const PANEL_TOP: Color = Color::rgba(38, 54, 84, 226);
const PANEL_BOTTOM: Color = Color::rgba(16, 26, 46, 232);
const RAIL_TOP: Color = Color::rgba(13, 20, 36, 242);
const RAIL_BOTTOM: Color = Color::rgba(9, 14, 26, 248);
const EDGE: Color = Color::rgba(255, 255, 255, 28);

const ICON_SUN: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><circle cx="12" cy="12" r="4.5" fill="currentColor"/><path d="M12 2v3M12 19v3M2 12h3M19 12h3M4.9 4.9l2.1 2.1M17 17l2.1 2.1M19.1 4.9 17 7M7 17l-2.1 2.1" stroke="currentColor" stroke-width="1.6" stroke-linecap="round"/></svg>"#;
const ICON_PARTLY: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><circle cx="9" cy="8" r="4" fill="currentColor"/><path d="M6 20h11a4 4 0 0 0 .3-8A5.5 5.5 0 0 0 6.5 12 4 4 0 0 0 6 20Z" fill="currentColor"/></svg>"#;
const ICON_CLOUD: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path d="M6 19h12a4 4 0 0 0 .3-8A6 6 0 0 0 6.5 11 4 4 0 0 0 6 19Z" fill="currentColor"/></svg>"#;
const ICON_RAIN: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path d="M6 16h12a4 4 0 0 0 .3-8A6 6 0 0 0 6.5 8 4 4 0 0 0 6 16Z" fill="currentColor"/><path d="M8 18l-1 3M13 18l-1 3M18 18l-1 3" stroke="currentColor" stroke-width="1.8" stroke-linecap="round"/></svg>"#;
const ICON_SNOW: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path d="M6 15h12a4 4 0 0 0 .3-8A6 6 0 0 0 6.5 7 4 4 0 0 0 6 15Z" fill="currentColor"/><circle cx="9" cy="19" r="1.3" fill="currentColor"/><circle cx="14" cy="19" r="1.3" fill="currentColor"/><circle cx="19" cy="19" r="1.3" fill="currentColor"/></svg>"#;
const ICON_STORM: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path d="M6 15h12a4 4 0 0 0 .3-8A6 6 0 0 0 6.5 7 4 4 0 0 0 6 15Z" fill="currentColor"/><path d="M13 15l-3 5h3l-1 4 5-6h-3l1-3Z" fill="currentColor"/></svg>"#;
const ICON_CALENDAR: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><rect x="4" y="5" width="16" height="15" rx="2" fill="none" stroke="currentColor" stroke-width="1.8"/><path d="M4 10h16M8 3v4M16 3v4M8 14h3M8 17h3M14 14h3" stroke="currentColor" stroke-width="1.6" stroke-linecap="round"/></svg>"#;
const ICON_MAP: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path d="M12 22s7-6.4 7-12a7 7 0 1 0-14 0c0 5.6 7 12 7 12Z" fill="none" stroke="currentColor" stroke-width="1.8"/><circle cx="12" cy="10" r="2.5" fill="currentColor"/></svg>"#;
const ICON_CHART: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path d="M4 20V11M9 20V5M14 20v-7M19 20V8" stroke="currentColor" stroke-width="2.4" stroke-linecap="round"/></svg>"#;
const ICON_SETTINGS: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path d="M4 7h16M4 17h16" stroke="currentColor" stroke-width="1.8" stroke-linecap="round"/><circle cx="9" cy="7" r="2.4" fill="currentColor"/><circle cx="16" cy="17" r="2.4" fill="currentColor"/></svg>"#;
const ICON_SEARCH: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><circle cx="10.5" cy="10.5" r="6" fill="none" stroke="currentColor" stroke-width="1.8"/><path d="M15 15l5 5" stroke="currentColor" stroke-width="1.8" stroke-linecap="round"/></svg>"#;

pub fn names() -> &'static [&'static str] {
    NAMES
}

pub fn seeds() -> Vec<(&'static str, Value)> {
    vec![
        ("view", Value::from("now")),
        ("show_now", Value::Bool(true)),
        ("show_calendar", Value::Bool(false)),
        ("show_map", Value::Bool(false)),
        ("show_charts", Value::Bool(false)),
        ("show_settings", Value::Bool(false)),
        ("temp", Value::Number(11.0)),
        ("condition", Value::from("Partly cloudy")),
        ("place", Value::from("Amsterdam")),
        ("sky_warmth", Value::Number(0.35)),
        ("sky_glow", Value::Number(0.9)),
        ("sky_rain", Value::Number(0.2)),
    ]
}

fn text_of(component: &mut Component, name: &str) -> Result<String, Error> {
    String::try_from(&component.read(name)?)
}

fn number_of(component: &mut Component, name: &str) -> Result<f64, Error> {
    f64::try_from(&component.read(name)?)
}

fn flag_of(component: &mut Component, name: &str) -> Result<bool, Error> {
    bool::try_from(&component.read(name)?)
}

fn temp_text(component: &mut Component) -> Result<String, Error> {
    Ok(format!("{}", number_of(component, "temp")? as i32))
}

fn condition_text(component: &mut Component) -> Result<String, Error> {
    text_of(component, "condition")
}

fn place_text(component: &mut Component) -> Result<String, Error> {
    text_of(component, "place")
}

fn view_name(component: &mut Component) -> Result<Value, Error> {
    component.read("view")
}

fn show_now(component: &mut Component) -> Result<bool, Error> {
    flag_of(component, "show_now")
}

fn show_calendar(component: &mut Component) -> Result<bool, Error> {
    flag_of(component, "show_calendar")
}

fn show_map(component: &mut Component) -> Result<bool, Error> {
    flag_of(component, "show_map")
}

fn show_charts(component: &mut Component) -> Result<bool, Error> {
    flag_of(component, "show_charts")
}

fn show_settings(component: &mut Component) -> Result<bool, Error> {
    flag_of(component, "show_settings")
}

fn warmth(component: &mut Component) -> Result<f64, Error> {
    number_of(component, "sky_warmth")
}

fn glow(component: &mut Component) -> Result<f64, Error> {
    number_of(component, "sky_glow")
}

fn rain(component: &mut Component) -> Result<f64, Error> {
    number_of(component, "sky_rain")
}

fn select(component: &mut Component, view: &'static str) -> Result<Dyn, Error> {
    for name in VIEW_FLAGS {
        component.assign(name, Value::Bool(false))?;
    }
    let flag = match view {
        "now" => "show_now",
        "calendar" => "show_calendar",
        "map" => "show_map",
        "charts" => "show_charts",
        _ => "show_settings",
    };
    component.assign(flag, Value::Bool(true))?;
    component.assign("view", Value::from(view))?;
    Ok(Dyn::from(()))
}

fn now_click(component: &mut Component, _: &[Dyn]) -> Result<Dyn, Error> {
    select(component, "now")
}

fn calendar_click(component: &mut Component, _: &[Dyn]) -> Result<Dyn, Error> {
    select(component, "calendar")
}

fn map_click(component: &mut Component, _: &[Dyn]) -> Result<Dyn, Error> {
    select(component, "map")
}

fn charts_click(component: &mut Component, _: &[Dyn]) -> Result<Dyn, Error> {
    select(component, "charts")
}

fn settings_click(component: &mut Component, _: &[Dyn]) -> Result<Dyn, Error> {
    select(component, "settings")
}

fn label(content: impl Into<String>, size: u16, weight: u16, color: Color) -> Widget {
    Widget::styled_text(
        content,
        TextStyle {
            font_size: size as f32,
            weight,
            ..TextStyle::default()
        },
    )
    .with_styles(StyleSet::new(WidgetStyle {
        text: color,
        ..WidgetStyle::default()
    }))
}

fn icon(name: &str, size: u32, color: Color) -> Widget {
    let source = match name {
        "sun" => ICON_SUN,
        "partly" => ICON_PARTLY,
        "rain" => ICON_RAIN,
        "snow" => ICON_SNOW,
        "storm" => ICON_STORM,
        "calendar" => ICON_CALENDAR,
        "map" => ICON_MAP,
        "chart" => ICON_CHART,
        "settings" => ICON_SETTINGS,
        "search" => ICON_SEARCH,
        _ => ICON_CLOUD,
    };
    Widget::image(Image::from_bytes(source.as_bytes()).expect("icon"))
        .with_layout(LayoutStyle {
            width: Dimension::Px(size),
            height: Dimension::Px(size),
            ..LayoutStyle::default()
        })
        .with_styles(StyleSet::new(WidgetStyle {
            tint: Some(color),
            ..WidgetStyle::default()
        }))
}

fn card(children: Vec<Widget>, layout: LayoutStyle) -> Widget {
    Widget::column(children).with_layout(layout).with_styles(
        StyleSet::new(WidgetStyle {
            background: Paint::Gradient(Gradient::Linear {
                angle: 120.0,
                from: PANEL_TOP,
                to: PANEL_BOTTOM,
            }),
            border: Sides::all(EDGE),
            border_radius: 20,
            shadow: Shadow {
                x: 0,
                y: 12,
                blur: 30,
                color: Color::rgba(0, 0, 0, 110),
            },
            ..WidgetStyle::default()
        })
        .with(
            StyleState::Hovered,
            WidgetStylePatch {
                background: Some(Paint::Color(Color::rgba(48, 66, 100, 230))),
                ..WidgetStylePatch::default()
            },
        ),
    )
}

fn bound_text(
    component: &ComponentHandle,
    bindings: &mut Vec<Binding>,
    initial: &str,
    size: u16,
    weight: u16,
    color: Color,
    expression: TextExpression,
) -> Widget {
    let widget = label(initial, size, weight, color);
    bindings.push(Binding::new(
        component,
        widget.id(),
        BindingTarget::Text(expression),
    ));
    widget
}

fn bound_visible(
    component: &ComponentHandle,
    bindings: &mut Vec<Binding>,
    mut widget: Widget,
    initial: bool,
    expression: FlagExpression,
) -> Widget {
    widget = widget.visible(initial);
    bindings.push(Binding::new(
        component,
        widget.id(),
        BindingTarget::Visible(expression),
    ));
    widget
}

fn rail(
    component: &ComponentHandle,
    bindings: &mut Vec<Binding>,
    handlers: &mut Vec<Handler>,
) -> Widget {
    let entries: [(&str, &str, EventCall, FlagExpression); 5] = [
        ("Now", "partly", now_click, show_now),
        ("10d", "calendar", calendar_click, show_calendar),
        ("Map", "map", map_click, show_map),
        ("Chart", "chart", charts_click, show_charts),
        ("Set", "settings", settings_click, show_settings),
    ];
    let mut buttons = Vec::new();
    for (title, glyph, call, selected) in entries {
        let marker = bound_visible(
            component,
            bindings,
            Widget::column(Vec::new()),
            false,
            selected,
        )
        .with_layout(LayoutStyle {
            width: Dimension::Px(3),
            height: Dimension::Px(26),
            ..LayoutStyle::default()
        })
        .with_styles(StyleSet::new(WidgetStyle {
            background: Paint::Color(ACCENT),
            border_radius: 2,
            ..WidgetStyle::default()
        }));
        let button = Widget::column(vec![icon(glyph, 24, INK), label(title, 11, 500, MUTED)])
            .with_layout(LayoutStyle {
                width: Dimension::Px(68),
                height: Dimension::Px(60),
                gap: 4,
                justify: Justify::Center,
                align: Align::Center,
                ..LayoutStyle::default()
            })
            .with_styles(
                StyleSet::new(WidgetStyle {
                    background: Paint::Color(PANEL_TOP),
                    border_radius: 14,
                    ..WidgetStyle::default()
                })
                .with(
                    StyleState::Hovered,
                    WidgetStylePatch {
                        background: Some(Paint::Color(Color::rgba(56, 76, 112, 235))),
                        ..WidgetStylePatch::default()
                    },
                ),
            );
        handlers.push(Handler::new(
            component,
            Some(button.id()),
            EventKind::Click,
            call,
        ));
        buttons.push(Widget::row(vec![marker, button]).with_layout(LayoutStyle {
            width: Dimension::Px(76),
            height: Dimension::Px(60),
            gap: 2,
            align: Align::Center,
            ..LayoutStyle::default()
        }));
    }
    Widget::column(buttons)
        .with_layout(LayoutStyle {
            width: Dimension::Px(92),
            height: Dimension::Percent(100.0),
            padding: Sides::new(8, 16, 8, 8),
            gap: 10,
            ..LayoutStyle::default()
        })
        .with_styles(StyleSet::new(WidgetStyle {
            background: Paint::Gradient(Gradient::Linear {
                angle: 90.0,
                from: RAIL_TOP,
                to: RAIL_BOTTOM,
            }),
            border: Sides::new(EDGE, EDGE, Color::TRANSPARENT, EDGE),
            border_radius: 18,
            ..WidgetStyle::default()
        }))
}

fn hourly_strip(forecast: &Forecast) -> Widget {
    let cells = forecast
        .hours
        .iter()
        .map(|hour| {
            card(
                vec![
                    label(hour.label.clone(), 12, 500, MUTED),
                    icon(icon_code(hour.code), 22, WARM),
                    label(format!("{}", hour.temp as i32), 17, 600, INK),
                    label(format!("{}%", hour.chance), 10, 400, ACCENT),
                ],
                LayoutStyle {
                    width: Dimension::Px(72),
                    height: Dimension::Px(126),
                    padding: Sides::all(10),
                    gap: 6,
                    align: Align::Center,
                    ..LayoutStyle::default()
                },
            )
        })
        .collect();
    Widget::row(cells)
        .with_layout(LayoutStyle {
            width: Dimension::Percent(100.0),
            height: Dimension::Px(140),
            gap: 8,
            ..LayoutStyle::default()
        })
        .with_styles(StyleSet::new(WidgetStyle {
            scroll: true,
            ..WidgetStyle::default()
        }))
}

fn detail(label_text: &str, value: &str) -> Widget {
    card(
        vec![
            label(label_text, 11, 500, MUTED),
            label(value, 16, 600, INK),
        ],
        LayoutStyle {
            width: Dimension::Px(120),
            height: Dimension::Px(64),
            padding: Sides::all(12),
            gap: 4,
            ..LayoutStyle::default()
        },
    )
}

fn mini_rain(forecast: &Forecast) -> Widget {
    let bars = forecast
        .nowcast
        .iter()
        .map(|value| {
            let height = 8.0 + value * 50.0;
            Widget::column(Vec::new())
                .with_layout(LayoutStyle {
                    width: Dimension::Px(38),
                    height: Dimension::Px(height as u32),
                    align: Align::End,
                    ..LayoutStyle::default()
                })
                .with_styles(StyleSet::new(WidgetStyle {
                    background: Paint::Color(ACCENT),
                    border_radius: 6,
                    ..WidgetStyle::default()
                }))
        })
        .collect();
    card(
        vec![
            label("Precipitation - next 8 h", 13, 600, ACCENT),
            Widget::row(bars).with_layout(LayoutStyle {
                gap: 10,
                align: Align::End,
                ..LayoutStyle::default()
            }),
        ],
        LayoutStyle {
            height: Dimension::Px(150),
            padding: Sides::all(18),
            gap: 12,
            flex_grow: 1.0,
            ..LayoutStyle::default()
        },
    )
}

fn sun_card() -> Widget {
    card(
        vec![
            Widget::row(vec![icon("sun", 30, WARM), label("Sun", 15, 600, INK)]).with_layout(
                LayoutStyle {
                    gap: 10,
                    align: Align::Center,
                    ..LayoutStyle::default()
                },
            ),
            label("Sunrise 06:12", 13, 400, MUTED),
            label("Sunset 21:34", 13, 400, MUTED),
        ],
        LayoutStyle {
            width: Dimension::Px(240),
            height: Dimension::Px(150),
            padding: Sides::all(18),
            gap: 10,
            ..LayoutStyle::default()
        },
    )
}

fn now_view(
    forecast: &Forecast,
    component: &ComponentHandle,
    bindings: &mut Vec<Binding>,
) -> Widget {
    let temp = bound_text(component, bindings, "11", 56, 500, INK, temp_text);
    let condition_widget = bound_text(
        component,
        bindings,
        "Partly cloudy",
        17,
        500,
        INK,
        condition_text,
    );
    let place = bound_text(component, bindings, "Amsterdam", 14, 400, MUTED, place_text);
    let hero = card(
        vec![
            place,
            Widget::row(vec![
                icon(icon_code(forecast.now.code), 72, WARM),
                Widget::column(vec![
                    Widget::row(vec![temp, label("C", 20, 400, MUTED)]).with_layout(LayoutStyle {
                        gap: 6,
                        align: Align::Center,
                        ..LayoutStyle::default()
                    }),
                    condition_widget,
                ])
                .with_layout(LayoutStyle {
                    gap: 2,
                    ..LayoutStyle::default()
                }),
            ])
            .with_layout(LayoutStyle {
                gap: 18,
                align: Align::Center,
                ..LayoutStyle::default()
            }),
        ],
        LayoutStyle {
            width: Dimension::Px(360),
            height: Dimension::Px(170),
            padding: Sides::all(22),
            gap: 8,
            ..LayoutStyle::default()
        },
    );
    let details = card(
        vec![
            label("Details", 14, 600, ACCENT),
            Widget::row(vec![
                detail("Now", &format!("{} C", forecast.now.temp as i32)),
                detail("Feels", &format!("{} C", forecast.now.feels as i32)),
                detail("Humidity", &format!("{}%", forecast.now.humidity)),
                detail("Wind", &format!("{} km/h", forecast.now.wind)),
                detail("UV", &format!("{}", forecast.now.uv)),
            ])
            .with_layout(LayoutStyle {
                gap: 8,
                ..LayoutStyle::default()
            }),
        ],
        LayoutStyle {
            padding: Sides::all(18),
            gap: 12,
            flex_grow: 1.0,
            ..LayoutStyle::default()
        },
    );
    let days = forecast.days.iter().take(5).map(day_row).collect();
    let week = card(
        vec![label("Next 5 days", 14, 600, ACCENT), Widget::column(days)],
        LayoutStyle {
            padding: Sides::all(18),
            gap: 8,
            ..LayoutStyle::default()
        },
    );
    Widget::column(vec![
        Widget::row(vec![hero, details]).with_layout(LayoutStyle {
            gap: 16,
            ..LayoutStyle::default()
        }),
        hourly_strip(forecast),
        week,
        Widget::row(vec![mini_rain(forecast), sun_card()]).with_layout(LayoutStyle {
            gap: 16,
            height: Dimension::Px(150),
            ..LayoutStyle::default()
        }),
    ])
    .with_layout(LayoutStyle {
        padding: Sides::all(24),
        gap: 18,
        ..LayoutStyle::default()
    })
}

fn day_row(day: &crate::data::Day) -> Widget {
    Widget::row(vec![
        label(day.label, 13, 600, INK).with_layout(LayoutStyle {
            width: Dimension::Px(56),
            ..LayoutStyle::default()
        }),
        icon(icon_code(day.code), 22, WARM),
        label(condition(day.code), 13, 400, MUTED).with_layout(LayoutStyle {
            width: Dimension::Px(150),
            ..LayoutStyle::default()
        }),
        label(format!("{}%", day.chance), 12, 400, ACCENT).with_layout(LayoutStyle {
            width: Dimension::Px(48),
            ..LayoutStyle::default()
        }),
        label(format!("{}", day.low as i32), 13, 400, MUTED),
        label(format!("{}", day.high as i32), 13, 600, INK),
    ])
    .with_layout(LayoutStyle {
        padding: Sides::new(10, 6, 10, 6),
        gap: 10,
        ..LayoutStyle::default()
    })
}

fn calendar_view(forecast: &Forecast) -> Widget {
    let rows = forecast.days.iter().map(day_row).collect();
    card(
        vec![label("10-day forecast", 18, 600, INK), Widget::column(rows)],
        LayoutStyle {
            padding: Sides::all(24),
            gap: 12,
            flex_grow: 1.0,
            ..LayoutStyle::default()
        },
    )
    .with_layout(LayoutStyle {
        padding: Sides::all(24),
        ..LayoutStyle::default()
    })
}

fn map_view(forecast: &Forecast) -> Widget {
    let mut rows = Vec::new();
    for y in 0..8 {
        let mut cells = Vec::new();
        for x in 0..12 {
            let index = (x + y) % forecast.nowcast.len();
            let intensity = forecast.nowcast[index];
            let shade = (120.0 - intensity * 70.0) as u8;
            cells.push(
                Widget::column(Vec::new())
                    .with_layout(LayoutStyle {
                        width: Dimension::Px(48),
                        height: Dimension::Px(32),
                        ..LayoutStyle::default()
                    })
                    .with_styles(StyleSet::new(WidgetStyle {
                        background: Paint::Color(Color::rgb(shade, shade, 96)),
                        border: Sides::all(Color::rgba(255, 255, 255, 14)),
                        ..WidgetStyle::default()
                    })),
            );
        }
        rows.push(Widget::row(cells));
    }
    card(
        vec![
            Widget::row(vec![
                label("Rain radar - offline", 18, 600, INK),
                icon("map", 22, ACCENT),
            ])
            .with_layout(LayoutStyle {
                gap: 10,
                ..LayoutStyle::default()
            }),
            Widget::column(rows),
        ],
        LayoutStyle {
            padding: Sides::all(24),
            gap: 14,
            flex_grow: 1.0,
            ..LayoutStyle::default()
        },
    )
    .with_layout(LayoutStyle {
        padding: Sides::all(24),
        ..LayoutStyle::default()
    })
}

fn charts_view(forecast: &Forecast) -> Widget {
    let bars = forecast
        .hours
        .iter()
        .take(12)
        .map(|hour| {
            let height = 24.0 + (hour.temp - 8.0).max(0.0) * 12.0;
            Widget::column(vec![label(hour.label.clone(), 10, 400, MUTED)])
                .with_layout(LayoutStyle {
                    width: Dimension::Px(54),
                    height: Dimension::Px(height as u32),
                    ..LayoutStyle::default()
                })
                .with_styles(StyleSet::new(WidgetStyle {
                    background: Paint::Gradient(Gradient::Linear {
                        angle: 90.0,
                        from: ACCENT,
                        to: PANEL_TOP,
                    }),
                    border_radius: 8,
                    ..WidgetStyle::default()
                }))
        })
        .collect();
    card(
        vec![
            label("Temperature", 18, 600, INK),
            Widget::row(bars).with_layout(LayoutStyle {
                gap: 8,
                align: Align::End,
                ..LayoutStyle::default()
            }),
        ],
        LayoutStyle {
            padding: Sides::all(24),
            gap: 16,
            flex_grow: 1.0,
            ..LayoutStyle::default()
        },
    )
    .with_layout(LayoutStyle {
        padding: Sides::all(24),
        ..LayoutStyle::default()
    })
}

fn settings_view() -> Widget {
    card(
        vec![
            label("Units", 18, 600, INK),
            Widget::row(vec![
                card(
                    vec![label("Celsius", 14, 600, INK)],
                    LayoutStyle {
                        width: Dimension::Px(110),
                        height: Dimension::Px(44),
                        padding: Sides::all(12),
                        ..LayoutStyle::default()
                    },
                ),
                card(
                    vec![label("km/h", 14, 500, MUTED)],
                    LayoutStyle {
                        width: Dimension::Px(110),
                        height: Dimension::Px(44),
                        padding: Sides::all(12),
                        ..LayoutStyle::default()
                    },
                ),
                card(
                    vec![label("24 h", 14, 500, MUTED)],
                    LayoutStyle {
                        width: Dimension::Px(110),
                        height: Dimension::Px(44),
                        padding: Sides::all(12),
                        ..LayoutStyle::default()
                    },
                ),
            ])
            .with_layout(LayoutStyle {
                gap: 12,
                ..LayoutStyle::default()
            }),
            label("Refresh forecast every 15 minutes", 13, 400, MUTED),
            label("Rain radar every 10 minutes", 13, 400, MUTED),
        ],
        LayoutStyle {
            padding: Sides::all(24),
            gap: 14,
            flex_grow: 1.0,
            ..LayoutStyle::default()
        },
    )
    .with_layout(LayoutStyle {
        padding: Sides::all(24),
        ..LayoutStyle::default()
    })
}

fn topbar(forecast: &Forecast, component: &ComponentHandle, bindings: &mut Vec<Binding>) -> Widget {
    let place = bound_text(
        component,
        bindings,
        forecast.place.name,
        20,
        600,
        INK,
        place_text,
    );
    let search = Widget::row(vec![
        icon("search", 18, MUTED),
        label("Search place", 13, 400, MUTED),
    ])
    .with_layout(LayoutStyle {
        width: Dimension::Px(220),
        height: Dimension::Px(40),
        padding: Sides::new(14, 8, 14, 8),
        gap: 10,
        align: Align::Center,
        ..LayoutStyle::default()
    })
    .with_styles(StyleSet::new(WidgetStyle {
        background: Paint::Color(Color::rgba(255, 255, 255, 18)),
        border: Sides::all(EDGE),
        border_radius: 20,
        ..WidgetStyle::default()
    }))
    .drag_region(DragRegion::NoDrag);
    Widget::row(vec![
        place,
        search,
        label(
            format!("Weather - {}", forecast.place.country),
            12,
            400,
            MUTED,
        ),
    ])
    .with_layout(LayoutStyle {
        width: Dimension::Percent(100.0),
        height: Dimension::Px(72),
        padding: Sides::new(28, 12, 28, 12),
        gap: 18,
        justify: Justify::SpaceBetween,
        align: Align::Center,
        ..LayoutStyle::default()
    })
    .drag_region(DragRegion::Drag)
}

fn rebuild_page(
    _theme: Option<&str>,
    _build: &mut Build,
    component: &ComponentHandle,
    _rows: &[RowInfo],
) -> Result<(Built, Vec<RowInfo>), ViewError> {
    let forecast = crate::data::sample();
    let view = component.borrow().read("view")?;
    let view = view.as_text().unwrap_or("now");
    let mut bindings = Vec::new();
    let handlers = Vec::new();
    let widget = match view {
        "calendar" => calendar_view(&forecast),
        "map" => map_view(&forecast),
        "charts" => charts_view(&forecast),
        "settings" => settings_view(),
        _ => now_view(&forecast, component, &mut bindings),
    };
    Ok((
        Built {
            widget,
            bindings,
            handlers,
            props: Vec::new(),
        },
        Vec::new(),
    ))
}

fn attach_effect(component: &ComponentHandle, bindings: &mut Vec<Binding>, root: &Widget) {
    let effect_args: Vec<NumberExpression> = vec![warmth, glow, rain];
    bindings.push(Binding::new(
        component,
        root.id(),
        BindingTarget::Effect {
            def: BRUL_EFFECT_SKY,
            args: effect_args,
        },
    ));
}

fn compose(
    component: &ComponentHandle,
    bindings: &mut Vec<Binding>,
    handlers: &mut Vec<Handler>,
    holder: Widget,
) -> Widget {
    let forecast = crate::data::sample();
    let content = Widget::column(vec![topbar(&forecast, component, bindings), holder]).with_layout(
        LayoutStyle {
            height: Dimension::Percent(100.0),
            flex_grow: 1.0,
            align: Align::Stretch,
            ..LayoutStyle::default()
        },
    );
    let main =
        Widget::row(vec![rail(component, bindings, handlers), content]).with_layout(LayoutStyle {
            width: Dimension::Percent(100.0),
            height: Dimension::Percent(100.0),
            align: Align::Stretch,
            ..LayoutStyle::default()
        });
    Widget::view(Direction::Column, vec![main])
        .with_layout(LayoutStyle {
            width: Dimension::Percent(100.0),
            height: Dimension::Percent(100.0),
            align: Align::Stretch,
            ..LayoutStyle::default()
        })
        .with_styles(StyleSet::new(WidgetStyle {
            background: Paint::Gradient(Gradient::Linear {
                angle: 90.0,
                from: Color::rgb(24, 46, 76),
                to: Color::rgb(9, 16, 30),
            }),
            ..WidgetStyle::default()
        }))
}

pub fn view(
    _theme: Option<WeatherTheme>,
    build: &mut Build,
    component: &ComponentHandle,
) -> Result<Built, brul::ViewError> {
    let mut bindings = Vec::new();
    let mut handlers = Vec::new();
    let (page, _) = rebuild_page(None, build, component, &[])?;
    bindings.extend(page.bindings);
    handlers.extend(page.handlers);
    let holder = Widget::view(Direction::Column, vec![page.widget]).with_layout(LayoutStyle {
        flex_grow: 1.0,
        align: Align::Stretch,
        ..LayoutStyle::default()
    });
    register_structure(
        build,
        component,
        holder.id(),
        false,
        view_name,
        rebuild_page,
    );
    let root = compose(component, &mut bindings, &mut handlers, holder);
    attach_effect(component, &mut bindings, &root);
    Ok(Built {
        widget: root,
        bindings,
        handlers,
        props: Vec::new(),
    })
}

#[cfg(test)]
pub fn headless_root(component: &ComponentHandle) -> Widget {
    let mut bindings = Vec::new();
    let mut handlers = Vec::new();
    let (page, _) = rebuild_page(
        None,
        &mut Build::new(brul::Services::default()),
        component,
        &[],
    )
    .expect("active page");
    bindings.extend(page.bindings);
    handlers.extend(page.handlers);
    let mut holder = Widget::view(Direction::Column, Vec::new()).with_layout(LayoutStyle {
        flex_grow: 1.0,
        align: Align::Stretch,
        ..LayoutStyle::default()
    });
    holder.set_children(vec![page.widget]);
    let root = compose(component, &mut bindings, &mut handlers, holder);
    attach_effect(component, &mut bindings, &root);
    root
}
