use super::*;
use brul_gui::WidgetId;

pub(super) fn text_binding_targets() -> Vec<BindingTarget> {
    vec![
        BindingTarget::Text(text!("title")),
        BindingTarget::Checked(flag!("on")),
        BindingTarget::Selected(flag!("on")),
        BindingTarget::Disabled(flag!("on")),
        BindingTarget::Visible(flag!("off")),
        BindingTarget::Offset {
            x: Some(number!("x")),
            y: Some(number!("y")),
        },
    ]
}

pub(super) fn six_widgets() -> (Vec<WidgetId>, Rc<RefCell<WidgetTree>>) {
    let widgets: Vec<Widget> = (0..6)
        .map(|index| Widget::text(index.to_string()))
        .collect();
    let ids: Vec<WidgetId> = widgets.iter().map(Widget::id).collect();
    let tree = Rc::new(RefCell::new(WidgetTree::new(Widget::view(
        brul_gui::Direction::Column,
        widgets,
    ))));
    (ids, tree)
}
