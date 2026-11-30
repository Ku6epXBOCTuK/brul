use crate::{
    Converter, FieldDefault, FieldSpec, FieldType, PatchField, PatchTarget, ShadowPart, Side,
    Side::*, SidesType, StyleOwner, TweenKind,
};

pub const fn patch(name: &'static str, order: u16, converter: Converter) -> PatchField {
    PatchField {
        name,
        order,
        target: PatchTarget::This,
        converter,
    }
}

pub const fn side_patch(
    name: &'static str,
    order: u16,
    side: Side,
    converter: Converter,
) -> PatchField {
    PatchField {
        name,
        order,
        target: PatchTarget::Side(side),
        converter,
    }
}

pub const fn sub_patch(
    name: &'static str,
    order: u16,
    part: ShadowPart,
    converter: Converter,
) -> PatchField {
    PatchField {
        name,
        order,
        target: PatchTarget::Shadow(part),
        converter,
    }
}

pub const fn scaled_patch(name: &'static str, order: u16, factor: f32) -> PatchField {
    PatchField {
        name,
        order,
        target: PatchTarget::Scaled(factor),
        converter: Converter::Float,
    }
}

pub const fn field(
    owner: StyleOwner,
    name: &'static str,
    ty: FieldType,
    default: FieldDefault,
    tween: TweenKind,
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
        TweenKind::None,
        &[patch("width", 0, Converter::Dimension)],
    ),
    LAYOUT_HEIGHT: field(
        StyleOwner::Layout,
        "height",
        FieldType::Dimension,
        FieldDefault::Default,
        TweenKind::None,
        &[patch("height", 1, Converter::Dimension)],
    ),
    LAYOUT_PADDING: field(
        StyleOwner::Layout,
        "padding",
        FieldType::SidesU32,
        FieldDefault::Default,
        TweenKind::None,
        &[patch("padding", 2, Converter::Sides(SidesType::Padding))],
    ),
    LAYOUT_BORDER_WIDTH: field(
        StyleOwner::Layout,
        "border_width",
        FieldType::SidesU32,
        FieldDefault::Default,
        TweenKind::None,
        &[patch(
            "border_width",
            3,
            Converter::Sides(SidesType::BorderWidths),
        )],
    ),
    LAYOUT_GAP: field(
        StyleOwner::Layout,
        "gap",
        FieldType::U32,
        FieldDefault::Zero,
        TweenKind::None,
        &[patch("gap", 4, Converter::Raw)],
    ),
    LAYOUT_ROW_GAP: field(
        StyleOwner::Layout,
        "row_gap",
        FieldType::U32,
        FieldDefault::InheritGap,
        TweenKind::None,
        &[patch("row_gap", 5, Converter::Raw)],
    ),
    LAYOUT_COLUMN_GAP: field(
        StyleOwner::Layout,
        "column_gap",
        FieldType::U32,
        FieldDefault::InheritGap,
        TweenKind::None,
        &[patch("column_gap", 6, Converter::Raw)],
    ),
    LAYOUT_FLEX_GROW: field(
        StyleOwner::Layout,
        "flex_grow",
        FieldType::F32,
        FieldDefault::Zero,
        TweenKind::None,
        &[patch("flex_grow", 7, Converter::Float)],
    ),
    LAYOUT_FLEX_SHRINK: field(
        StyleOwner::Layout,
        "flex_shrink",
        FieldType::F32,
        FieldDefault::Zero,
        TweenKind::None,
        &[patch("flex_shrink", 8, Converter::Float)],
    ),
    LAYOUT_FLEX_BASIS: field(
        StyleOwner::Layout,
        "flex_basis",
        FieldType::Dimension,
        FieldDefault::Default,
        TweenKind::None,
        &[patch("flex_basis", 9, Converter::Dimension)],
    ),
    LAYOUT_DISPLAY: field(
        StyleOwner::Layout,
        "display",
        FieldType::Display,
        FieldDefault::Default,
        TweenKind::None,
        &[patch("display", 10, Converter::Display)],
    ),
    LAYOUT_FLEX_DIRECTION: field(
        StyleOwner::Layout,
        "flex_direction",
        FieldType::Direction,
        FieldDefault::Default,
        TweenKind::None,
        &[patch("flex_direction", 11, Converter::Direction)],
    ),
    LAYOUT_JUSTIFY: field(
        StyleOwner::Layout,
        "justify",
        FieldType::Justify,
        FieldDefault::Default,
        TweenKind::None,
        &[patch("justify", 12, Converter::Justify)],
    ),
    LAYOUT_ALIGN: field(
        StyleOwner::Layout,
        "align",
        FieldType::Align,
        FieldDefault::Default,
        TweenKind::None,
        &[patch("align", 13, Converter::Align)],
    ),
    LAYOUT_GRID_TEMPLATE_COLUMNS: field(
        StyleOwner::Layout,
        "grid_template_columns",
        FieldType::TrackList,
        FieldDefault::Default,
        TweenKind::None,
        &[patch("grid_template_columns", 14, Converter::Tracks)],
    ),
    LAYOUT_GRID_TEMPLATE_ROWS: field(
        StyleOwner::Layout,
        "grid_template_rows",
        FieldType::TrackList,
        FieldDefault::Default,
        TweenKind::None,
        &[patch("grid_template_rows", 15, Converter::Tracks)],
    ),
    LAYOUT_GRID_COLUMN: field(
        StyleOwner::Layout,
        "grid_column",
        FieldType::GridLine,
        FieldDefault::Default,
        TweenKind::None,
        &[patch("grid_column", 16, Converter::GridLine)],
    ),
    LAYOUT_GRID_ROW: field(
        StyleOwner::Layout,
        "grid_row",
        FieldType::GridLine,
        FieldDefault::Default,
        TweenKind::None,
        &[patch("grid_row", 17, Converter::GridLine)],
    ),
    LAYOUT_GRID_AUTO_FLOW: field(
        StyleOwner::Layout,
        "grid_auto_flow",
        FieldType::GridAutoFlow,
        FieldDefault::Default,
        TweenKind::None,
        &[patch("grid_auto_flow", 18, Converter::AutoFlow)],
    ),
    LAYOUT_GRID_TEMPLATE_AREAS: field(
        StyleOwner::Layout,
        "grid_template_areas",
        FieldType::AreaTemplate,
        FieldDefault::Default,
        TweenKind::None,
        &[patch("grid_template_areas", 19, Converter::AreaTemplate)],
    ),
    LAYOUT_GRID_AREA: field(
        StyleOwner::Layout,
        "grid_area",
        FieldType::String,
        FieldDefault::Default,
        TweenKind::None,
        &[patch("grid_area", 20, Converter::String)],
    ),
    LAYOUT_ANCHOR_SIDE: field(
        StyleOwner::Layout,
        "anchor_side",
        FieldType::AnchorSide,
        FieldDefault::Default,
        TweenKind::None,
        &[patch("anchor_side", 21, Converter::AnchorSide)],
    ),
    LAYOUT_ANCHOR_GAP: field(
        StyleOwner::Layout,
        "anchor_gap",
        FieldType::I32,
        FieldDefault::Zero,
        TweenKind::None,
        &[patch("anchor_gap", 22, Converter::Raw)],
    ),
    LAYOUT_ANCHOR_ALIGN: field(
        StyleOwner::Layout,
        "anchor_align",
        FieldType::AnchorAlign,
        FieldDefault::Default,
        TweenKind::None,
        &[patch("anchor_align", 23, Converter::AnchorAlign)],
    ),
    LAYOUT_ANCHOR_FLIP: field(
        StyleOwner::Layout,
        "anchor_flip",
        FieldType::Bool,
        FieldDefault::True,
        TweenKind::None,
        &[patch("anchor_flip", 24, Converter::Raw)],
    ),
    WIDGET_BACKGROUND: field(
        StyleOwner::Widget,
        "background",
        FieldType::Paint,
        FieldDefault::Default,
        TweenKind::Paint,
        &[patch("background", 0, Converter::Paint)],
    ),
    WIDGET_BORDER: field(
        StyleOwner::Widget,
        "border",
        FieldType::SidesColor,
        FieldDefault::TransparentSides,
        TweenKind::Color,
        &[
            side_patch("border_left", 1, Left, Converter::Color),
            side_patch("border_top", 2, Top, Converter::Color),
            side_patch("border_right", 3, Right, Converter::Color),
            side_patch("border_bottom", 4, Bottom, Converter::Color),
        ],
    ),
    WIDGET_TEXT: field(
        StyleOwner::Widget,
        "text",
        FieldType::Color,
        FieldDefault::ThemeText,
        TweenKind::Color,
        &[patch("text", 5, Converter::Color)],
    ),
    WIDGET_TINT: field(
        StyleOwner::Widget,
        "tint",
        FieldType::OptionColor,
        FieldDefault::None,
        TweenKind::OptionColor,
        &[patch("tint", 6, Converter::Color)],
    ),
    WIDGET_OPACITY: field(
        StyleOwner::Widget,
        "opacity",
        FieldType::F32,
        FieldDefault::One,
        TweenKind::Float,
        &[patch("opacity", 7, Converter::Float)],
    ),
    WIDGET_VERTICAL_ALIGN: field(
        StyleOwner::Widget,
        "vertical_align",
        FieldType::VerticalAlign,
        FieldDefault::Default,
        TweenKind::None,
        &[patch("vertical_align", 8, Converter::VerticalAlign)],
    ),
    WIDGET_CLIP: field(
        StyleOwner::Widget,
        "clip",
        FieldType::Bool,
        FieldDefault::Default,
        TweenKind::None,
        &[patch("clip", 9, Converter::Raw)],
    ),
    WIDGET_SHADOW: field(
        StyleOwner::Widget,
        "shadow",
        FieldType::Shadow,
        FieldDefault::Default,
        TweenKind::Color,
        &[
            sub_patch("shadow", 10, ShadowPart::Color, Converter::Color),
            sub_patch("shadow_x", 13, ShadowPart::X, Converter::Raw),
            sub_patch("shadow_y", 14, ShadowPart::Y, Converter::Raw),
            sub_patch("shadow_blur", 15, ShadowPart::Blur, Converter::Raw),
        ],
    ),
    WIDGET_BORDER_RADIUS: field(
        StyleOwner::Widget,
        "border_radius",
        FieldType::U32,
        FieldDefault::Zero,
        TweenKind::None,
        &[patch("border_radius", 11, Converter::Raw)],
    ),
    WIDGET_SCROLL: field(
        StyleOwner::Widget,
        "scroll",
        FieldType::Bool,
        FieldDefault::Default,
        TweenKind::None,
        &[patch("scroll", 12, Converter::Raw)],
    ),
    WIDGET_CURSOR: field(
        StyleOwner::Widget,
        "cursor",
        FieldType::Cursor,
        FieldDefault::Default,
        TweenKind::None,
        &[patch("cursor", 16, Converter::Cursor)],
    ),
    TEXT_FAMILY: field(
        StyleOwner::Text,
        "family",
        FieldType::OptionString,
        FieldDefault::WindowFont,
        TweenKind::None,
        &[patch("family", 3, Converter::String)],
    ),
    TEXT_FONT_SIZE: field(
        StyleOwner::Text,
        "font_size",
        FieldType::F32,
        FieldDefault::FontSize,
        TweenKind::None,
        &[patch("size", 2, Converter::Float)],
    ),
    TEXT_LINE_HEIGHT: field(
        StyleOwner::Text,
        "line_height",
        FieldType::F32,
        FieldDefault::LineHeight,
        TweenKind::None,
        &[scaled_patch("size", 2, 1.2)],
    ),
    TEXT_WEIGHT: field(
        StyleOwner::Text,
        "weight",
        FieldType::U16,
        FieldDefault::Weight,
        TweenKind::None,
        &[patch("weight", 0, Converter::Raw)],
    ),
    TEXT_ALIGN: field(
        StyleOwner::Text,
        "align",
        FieldType::TextAlign,
        FieldDefault::Default,
        TweenKind::None,
        &[patch("align", 1, Converter::TextAlign)],
    ),
    TRANSITION_BACKGROUND: field(
        StyleOwner::Transition,
        "background",
        FieldType::Duration,
        FieldDefault::None,
        TweenKind::None,
        &[patch("background", 0, Converter::Duration)],
    ),
    TRANSITION_BORDER_LEFT: field(
        StyleOwner::Transition,
        "border_left",
        FieldType::Duration,
        FieldDefault::None,
        TweenKind::None,
        &[patch("border_left", 1, Converter::Duration)],
    ),
    TRANSITION_BORDER_TOP: field(
        StyleOwner::Transition,
        "border_top",
        FieldType::Duration,
        FieldDefault::None,
        TweenKind::None,
        &[patch("border_top", 2, Converter::Duration)],
    ),
    TRANSITION_BORDER_RIGHT: field(
        StyleOwner::Transition,
        "border_right",
        FieldType::Duration,
        FieldDefault::None,
        TweenKind::None,
        &[patch("border_right", 3, Converter::Duration)],
    ),
    TRANSITION_BORDER_BOTTOM: field(
        StyleOwner::Transition,
        "border_bottom",
        FieldType::Duration,
        FieldDefault::None,
        TweenKind::None,
        &[patch("border_bottom", 4, Converter::Duration)],
    ),
    TRANSITION_TEXT: field(
        StyleOwner::Transition,
        "text",
        FieldType::Duration,
        FieldDefault::None,
        TweenKind::None,
        &[patch("text", 5, Converter::Duration)],
    ),
    TRANSITION_TINT: field(
        StyleOwner::Transition,
        "tint",
        FieldType::Duration,
        FieldDefault::None,
        TweenKind::None,
        &[patch("tint", 6, Converter::Duration)],
    ),
    TRANSITION_OPACITY: field(
        StyleOwner::Transition,
        "opacity",
        FieldType::Duration,
        FieldDefault::None,
        TweenKind::None,
        &[patch("opacity", 7, Converter::Duration)],
    ),
    TRANSITION_SHADOW: field(
        StyleOwner::Transition,
        "shadow",
        FieldType::Duration,
        FieldDefault::None,
        TweenKind::None,
        &[patch("shadow", 8, Converter::Duration)],
    ),
}

#[cfg(test)]
mod tests {
    use crate::{FIELDS, PROPERTIES};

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
}
