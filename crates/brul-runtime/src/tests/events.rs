pub(super) fn class_resolver(_theme: brul_gui::ThemeIndex, name: &str) -> Option<brul_gui::Class> {
    (name == "wide").then(|| brul_gui::Class {
        layout: brul_gui::LayoutPatch {
            width: Some(brul_gui::Dimension::Px(40)),
            ..brul_gui::LayoutPatch::default()
        },
        ..brul_gui::Class::default()
    })
}
