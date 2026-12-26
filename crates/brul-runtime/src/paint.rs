use brul_gui::{EffectSpec, Image, WidgetId, WidgetTree};

pub fn set_texture(tree: &mut WidgetTree, widget: WidgetId, value: Option<Image>) {
    if let Some(value) = value {
        tree.set_image(widget, value);
    }
}

pub fn set_text(tree: &mut WidgetTree, widget: WidgetId, value: Option<String>) {
    if let Some(value) = value {
        tree.set_text(widget, value);
    }
}

pub fn set_flag(
    tree: &mut WidgetTree,
    widget: WidgetId,
    value: Option<bool>,
    set: fn(&mut WidgetTree, WidgetId, bool) -> bool,
) {
    if let Some(value) = value {
        set(tree, widget, value);
    }
}

pub fn set_offset(tree: &mut WidgetTree, widget: WidgetId, x: Option<i32>, y: Option<i32>) {
    if let (Some(x), Some(y)) = (x, y) {
        tree.set_offset(widget, x, y);
    }
}

pub fn set_effect(tree: &mut WidgetTree, widget: WidgetId, value: Option<EffectSpec>) {
    if let Some(value) = value {
        tree.set_effect(widget, value);
    }
}
