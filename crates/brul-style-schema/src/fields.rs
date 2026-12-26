use crate::{
    FieldDefault, FieldSpec, FieldType, PatchBinding, PatchField, PatchTarget, ShadowPart, Side,
    Side::*, StyleOwner, TweenKind,
};

pub const fn patch(name: &'static str, order: u16) -> PatchField {
    PatchField {
        name,
        order,
        target: PatchTarget::This,
    }
}

pub const fn side_patch(name: &'static str, order: u16, side: Side) -> PatchField {
    PatchField {
        name,
        order,
        target: PatchTarget::Side(side),
    }
}

pub const fn sub_patch(name: &'static str, order: u16, part: ShadowPart) -> PatchField {
    PatchField {
        name,
        order,
        target: PatchTarget::Shadow(part),
    }
}

pub const fn scaled_patch(name: &'static str, order: u16, factor: f32) -> PatchField {
    PatchField {
        name,
        order,
        target: PatchTarget::Scaled(factor),
    }
}

pub const fn field(
    owner: StyleOwner,
    name: &'static str,
    ty: FieldType,
    default: FieldDefault,
    tween: Option<TweenKind>,
    patches: &'static [PatchField],
) -> FieldSpec {
    FieldSpec {
        owner,
        name,
        ty,
        default,
        tween,
        patches,
    }
}

macro_rules! fields {
    ($($name:ident: $spec:expr,)*) => {
        $(
            pub static $name: FieldSpec = $spec;
        )*
        pub static FIELDS: &[&FieldSpec] = &[$(&$name,)*];
    };
}

fields! {
    LAYOUT_WIDTH: field(
        StyleOwner::Layout,
        "width",
        FieldType::Dimension,
        FieldDefault::Default,
        None,
        &[patch("width", 0)],
    ),
    LAYOUT_HEIGHT: field(
        StyleOwner::Layout,
        "height",
        FieldType::Dimension,
        FieldDefault::Default,
        None,
        &[patch("height", 1)],
    ),
    LAYOUT_PADDING: field(
        StyleOwner::Layout,
        "padding",
        FieldType::SidesU32,
        FieldDefault::Default,
        None,
        &[patch("padding", 2)],
    ),
    LAYOUT_BORDER_WIDTH: field(
        StyleOwner::Layout,
        "border_width",
        FieldType::SidesU32,
        FieldDefault::Default,
        None,
        &[patch(
            "border_width",
            3,
        )],
    ),
    LAYOUT_GAP: field(
        StyleOwner::Layout,
        "gap",
        FieldType::U32,
        FieldDefault::Zero,
        None,
        &[patch("gap", 4)],
    ),
    LAYOUT_ROW_GAP: field(
        StyleOwner::Layout,
        "row_gap",
        FieldType::U32,
        FieldDefault::InheritGap,
        None,
        &[patch("row_gap", 5)],
    ),
    LAYOUT_COLUMN_GAP: field(
        StyleOwner::Layout,
        "column_gap",
        FieldType::U32,
        FieldDefault::InheritGap,
        None,
        &[patch("column_gap", 6)],
    ),
    LAYOUT_FLEX_GROW: field(
        StyleOwner::Layout,
        "flex_grow",
        FieldType::F32,
        FieldDefault::Zero,
        None,
        &[patch("flex_grow", 7)],
    ),
    LAYOUT_FLEX_SHRINK: field(
        StyleOwner::Layout,
        "flex_shrink",
        FieldType::F32,
        FieldDefault::Zero,
        None,
        &[patch("flex_shrink", 8)],
    ),
    LAYOUT_FLEX_BASIS: field(
        StyleOwner::Layout,
        "flex_basis",
        FieldType::Dimension,
        FieldDefault::Default,
        None,
        &[patch("flex_basis", 9)],
    ),
    LAYOUT_DISPLAY: field(
        StyleOwner::Layout,
        "display",
        FieldType::Display,
        FieldDefault::Default,
        None,
        &[patch("display", 10)],
    ),
    LAYOUT_FLEX_DIRECTION: field(
        StyleOwner::Layout,
        "flex_direction",
        FieldType::Direction,
        FieldDefault::Default,
        None,
        &[patch("flex_direction", 11)],
    ),
    LAYOUT_JUSTIFY: field(
        StyleOwner::Layout,
        "justify",
        FieldType::Justify,
        FieldDefault::Default,
        None,
        &[patch("justify", 12)],
    ),
    LAYOUT_ALIGN: field(
        StyleOwner::Layout,
        "align",
        FieldType::Align,
        FieldDefault::Default,
        None,
        &[patch("align", 13)],
    ),
    LAYOUT_GRID_TEMPLATE_COLUMNS: field(
        StyleOwner::Layout,
        "grid_template_columns",
        FieldType::TrackList,
        FieldDefault::Default,
        None,
        &[patch("grid_template_columns", 14)],
    ),
    LAYOUT_GRID_TEMPLATE_ROWS: field(
        StyleOwner::Layout,
        "grid_template_rows",
        FieldType::TrackList,
        FieldDefault::Default,
        None,
        &[patch("grid_template_rows", 15)],
    ),
    LAYOUT_GRID_COLUMN: field(
        StyleOwner::Layout,
        "grid_column",
        FieldType::GridLine,
        FieldDefault::Default,
        None,
        &[patch("grid_column", 16)],
    ),
    LAYOUT_GRID_ROW: field(
        StyleOwner::Layout,
        "grid_row",
        FieldType::GridLine,
        FieldDefault::Default,
        None,
        &[patch("grid_row", 17)],
    ),
    LAYOUT_GRID_AUTO_FLOW: field(
        StyleOwner::Layout,
        "grid_auto_flow",
        FieldType::GridAutoFlow,
        FieldDefault::Default,
        None,
        &[patch("grid_auto_flow", 18)],
    ),
    LAYOUT_GRID_TEMPLATE_AREAS: field(
        StyleOwner::Layout,
        "grid_template_areas",
        FieldType::AreaTemplate,
        FieldDefault::Default,
        None,
        &[patch("grid_template_areas", 19)],
    ),
    LAYOUT_GRID_AREA: field(
        StyleOwner::Layout,
        "grid_area",
        FieldType::String,
        FieldDefault::Default,
        None,
        &[patch("grid_area", 20)],
    ),
    LAYOUT_ANCHOR_SIDE: field(
        StyleOwner::Layout,
        "anchor_side",
        FieldType::AnchorSide,
        FieldDefault::Default,
        None,
        &[patch("anchor_side", 21)],
    ),
    LAYOUT_ANCHOR_GAP: field(
        StyleOwner::Layout,
        "anchor_gap",
        FieldType::I32,
        FieldDefault::Zero,
        None,
        &[patch("anchor_gap", 22)],
    ),
    LAYOUT_ANCHOR_ALIGN: field(
        StyleOwner::Layout,
        "anchor_align",
        FieldType::AnchorAlign,
        FieldDefault::Default,
        None,
        &[patch("anchor_align", 23)],
    ),
    LAYOUT_ANCHOR_FLIP: field(
        StyleOwner::Layout,
        "anchor_flip",
        FieldType::Bool,
        FieldDefault::True,
        None,
        &[patch("anchor_flip", 24)],
    ),
    LAYOUT_GRID_LINE_WIDTH: field(
        StyleOwner::Layout,
        "grid_line_width",
        FieldType::U32,
        FieldDefault::Zero,
        None,
        &[patch("grid_line_width", 25)],
    ),
    WIDGET_BACKGROUND: field(
        StyleOwner::Widget,
        "background",
        FieldType::Paint,
        FieldDefault::Default,
        Some(TweenKind::Paint),
        &[patch("background", 0)],
    ),
    WIDGET_BORDER: field(
        StyleOwner::Widget,
        "border",
        FieldType::SidesColor,
        FieldDefault::TransparentSides,
        Some(TweenKind::Color),
        &[
            side_patch("border_left", 1, Left),
            side_patch("border_top", 2, Top),
            side_patch("border_right", 3, Right),
            side_patch("border_bottom", 4, Bottom),
        ],
    ),
    WIDGET_TEXT: field(
        StyleOwner::Widget,
        "text",
        FieldType::Color,
        FieldDefault::ThemeText,
        Some(TweenKind::Color),
        &[patch("text", 5)],
    ),
    WIDGET_TINT: field(
        StyleOwner::Widget,
        "tint",
        FieldType::OptionColor,
        FieldDefault::None,
        Some(TweenKind::OptionColor),
        &[patch("tint", 6)],
    ),
    WIDGET_OPACITY: field(
        StyleOwner::Widget,
        "opacity",
        FieldType::F32,
        FieldDefault::One,
        Some(TweenKind::Float),
        &[patch("opacity", 7)],
    ),
    WIDGET_VERTICAL_ALIGN: field(
        StyleOwner::Widget,
        "vertical_align",
        FieldType::VerticalAlign,
        FieldDefault::Default,
        None,
        &[patch("vertical_align", 8)],
    ),
    WIDGET_CLIP: field(
        StyleOwner::Widget,
        "clip",
        FieldType::Bool,
        FieldDefault::Default,
        None,
        &[patch("clip", 9)],
    ),
    WIDGET_SHADOW: field(
        StyleOwner::Widget,
        "shadow",
        FieldType::Shadow,
        FieldDefault::Default,
        Some(TweenKind::Color),
        &[
            sub_patch("shadow", 10, ShadowPart::Color),
            sub_patch("shadow_x", 13, ShadowPart::X),
            sub_patch("shadow_y", 14, ShadowPart::Y),
            sub_patch("shadow_blur", 15, ShadowPart::Blur),
        ],
    ),
    WIDGET_BORDER_RADIUS: field(
        StyleOwner::Widget,
        "border_radius",
        FieldType::U32,
        FieldDefault::Zero,
        None,
        &[patch("border_radius", 11)],
    ),
    WIDGET_SCROLL: field(
        StyleOwner::Widget,
        "scroll",
        FieldType::Bool,
        FieldDefault::Default,
        None,
        &[patch("scroll", 12)],
    ),
    WIDGET_CURSOR: field(
        StyleOwner::Widget,
        "cursor",
        FieldType::Cursor,
        FieldDefault::Default,
        None,
        &[patch("cursor", 16)],
    ),
    WIDGET_GRID_LINE_COLOR: field(
        StyleOwner::Widget,
        "grid_line_color",
        FieldType::Color,
        FieldDefault::Default,
        Some(TweenKind::Color),
        &[patch("grid_line_color", 17)],
    ),
    TEXT_FAMILY: field(
        StyleOwner::Text,
        "family",
        FieldType::OptionString,
        FieldDefault::WindowFont,
        None,
        &[patch("family", 3)],
    ),
    TEXT_FONT_SIZE: field(
        StyleOwner::Text,
        "font_size",
        FieldType::F32,
        FieldDefault::FontSize,
        None,
        &[patch("size", 2)],
    ),
    TEXT_LINE_HEIGHT: field(
        StyleOwner::Text,
        "line_height",
        FieldType::F32,
        FieldDefault::LineHeight,
        None,
        &[scaled_patch("size", 2, 1.2)],
    ),
    TEXT_WEIGHT: field(
        StyleOwner::Text,
        "weight",
        FieldType::U16,
        FieldDefault::Weight,
        None,
        &[patch("weight", 0)],
    ),
    TEXT_ALIGN: field(
        StyleOwner::Text,
        "align",
        FieldType::TextAlign,
        FieldDefault::Default,
        None,
        &[patch("align", 1)],
    ),
    TRANSITION_BACKGROUND: field(
        StyleOwner::Transition,
        "background",
        FieldType::Duration,
        FieldDefault::None,
        None,
        &[patch("background", 0)],
    ),
    TRANSITION_BORDER_LEFT: field(
        StyleOwner::Transition,
        "border_left",
        FieldType::Duration,
        FieldDefault::None,
        None,
        &[patch("border_left", 1)],
    ),
    TRANSITION_BORDER_TOP: field(
        StyleOwner::Transition,
        "border_top",
        FieldType::Duration,
        FieldDefault::None,
        None,
        &[patch("border_top", 2)],
    ),
    TRANSITION_BORDER_RIGHT: field(
        StyleOwner::Transition,
        "border_right",
        FieldType::Duration,
        FieldDefault::None,
        None,
        &[patch("border_right", 3)],
    ),
    TRANSITION_BORDER_BOTTOM: field(
        StyleOwner::Transition,
        "border_bottom",
        FieldType::Duration,
        FieldDefault::None,
        None,
        &[patch("border_bottom", 4)],
    ),
    TRANSITION_TEXT: field(
        StyleOwner::Transition,
        "text",
        FieldType::Duration,
        FieldDefault::None,
        None,
        &[patch("text", 5)],
    ),
    TRANSITION_TINT: field(
        StyleOwner::Transition,
        "tint",
        FieldType::Duration,
        FieldDefault::None,
        None,
        &[patch("tint", 6)],
    ),
    TRANSITION_OPACITY: field(
        StyleOwner::Transition,
        "opacity",
        FieldType::Duration,
        FieldDefault::None,
        None,
        &[patch("opacity", 7)],
    ),
    TRANSITION_SHADOW: field(
        StyleOwner::Transition,
        "shadow",
        FieldType::Duration,
        FieldDefault::None,
        None,
        &[patch("shadow", 8)],
    ),
    TRANSITION_GRID_LINE_COLOR: field(
        StyleOwner::Transition,
        "grid_line_color",
        FieldType::Duration,
        FieldDefault::None,
        None,
        &[patch("grid_line_color", 9)],
    ),
}

pub fn fields(owner: StyleOwner) -> impl Iterator<Item = &'static FieldSpec> {
    FIELDS
        .iter()
        .copied()
        .filter(move |spec| spec.owner == owner)
}

pub fn patches(owner: StyleOwner) -> impl Iterator<Item = PatchBinding> {
    let mut bindings: Vec<_> = fields(owner)
        .flat_map(|field| {
            field
                .patches
                .iter()
                .filter(|patch| !matches!(patch.target, PatchTarget::Scaled(_)))
                .map(move |patch| PatchBinding { field, patch })
        })
        .collect();
    bindings.sort_by_key(|binding| binding.patch.order);
    bindings.into_iter()
}

pub fn tweenable_patches(owner: StyleOwner) -> impl Iterator<Item = PatchBinding> {
    patches(owner).filter(|binding| binding.tween().is_some())
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use crate::{FIELDS, PROPERTIES, StyleOwner};

    use super::patches;

    #[test]
    fn fields_are_unique_within_an_owner() {
        for (index, field) in FIELDS.iter().enumerate() {
            for other in FIELDS.iter().skip(index + 1) {
                assert!(
                    field.owner != other.owner || field.name != other.name,
                    "duplicate field {} for {:?}",
                    field.name,
                    field.owner
                );
            }
        }
    }

    #[test]
    fn grid_line_width_is_geometry_and_grid_line_color_is_visual() {
        use crate::{LayoutField, StatePolicy, StyleField, Target, Type};

        let width = PROPERTIES
            .iter()
            .find(|spec| spec.name == "grid-line-width")
            .expect("grid-line-width");
        let color = PROPERTIES
            .iter()
            .find(|spec| spec.name == "grid-line-color")
            .expect("grid-line-color");
        assert_eq!(width.ty, Type::Px);
        assert_eq!(width.in_state, StatePolicy::Forbidden);
        assert_eq!(width.target, Target::Layout(LayoutField::GridLineWidth));
        assert_eq!(color.ty, Type::Color);
        assert_eq!(color.in_state, StatePolicy::Visual);
        assert_eq!(color.target, Target::Style(StyleField::GridLineColor));
        assert!(color.animatable);
    }

    #[test]
    fn every_property_points_into_fields() {
        for property in PROPERTIES {
            assert!(
                FIELDS
                    .iter()
                    .any(|field| std::ptr::eq(*field, property.field)),
                "{} points to a field outside FIELDS",
                property.name
            );
        }
    }

    #[test]
    fn patch_names_are_unique_within_an_owner() {
        let owners = [
            StyleOwner::Layout,
            StyleOwner::Widget,
            StyleOwner::Text,
            StyleOwner::Transition,
        ];
        for owner in owners {
            let mut names = HashSet::new();
            for binding in patches(owner) {
                assert!(
                    names.insert(binding.patch.name),
                    "duplicate patch {} for {:?}",
                    binding.patch.name,
                    owner
                );
            }
        }
    }
}
