use brul_style_schema::{
    FieldDefault, FieldSpec, FieldType, LayoutField, PatchBinding, PatchTarget, PropertyKey,
    PropertySpec, ShorthandParser, StatePolicy, StyleField, Target, TweenKind, Type,
};
use proc_macro2::TokenStream;
use quote::{format_ident, quote};

use crate::util::{ident, is_copy, side_ident, side_variant};

pub(crate) fn field_type(ty: FieldType) -> TokenStream {
    match ty {
        FieldType::Dimension => quote!(Dimension),
        FieldType::U32 => quote!(u32),
        FieldType::I32 => quote!(i32),
        FieldType::F32 => quote!(f32),
        FieldType::Bool => quote!(bool),
        FieldType::SidesU32 => quote!(Sides<u32>),
        FieldType::Display => quote!(Display),
        FieldType::Direction => quote!(Direction),
        FieldType::Justify => quote!(Justify),
        FieldType::Align => quote!(Align),
        FieldType::AnchorSide => quote!(AnchorSide),
        FieldType::AnchorAlign => quote!(AnchorAlign),
        FieldType::TrackList => quote!(Vec<TrackSize>),
        FieldType::GridLine => quote!(GridLine),
        FieldType::GridAutoFlow => quote!(GridAutoFlow),
        FieldType::AreaTemplate => quote!(AreaTemplate),
        FieldType::String => quote!(String),
        FieldType::Paint => quote!(Paint),
        FieldType::Color => quote!(Color),
        FieldType::SidesColor => quote!(BorderColors),
        FieldType::Shadow => quote!(Shadow),
        FieldType::VerticalAlign => quote!(VerticalAlign),
        FieldType::OptionColor => quote!(Option<Color>),
        FieldType::OptionString => quote!(Option<String>),
        FieldType::TextAlign => quote!(TextAlign),
        FieldType::U16 => quote!(u16),
        FieldType::Duration => quote!(Duration),
        FieldType::Cursor => quote!(Cursor),
    }
}

pub(crate) fn default_repr(
    field: &FieldSpec,
    target: Option<Target>,
) -> (TokenStream, &'static str) {
    use FieldDefault::*;
    use FieldType::*;
    match (field.default, field.ty, target) {
        (
            Default,
            Shadow,
            Some(Target::Style(StyleField::ShadowX | StyleField::ShadowY | StyleField::ShadowBlur)),
        ) => (quote!(Default::default()), "0"),
        (Default, Shadow, Some(Target::Style(StyleField::ShadowColor))) => {
            (quote!(Default::default()), "transparent")
        }
        (Default, Dimension, _) => (quote!(Default::default()), "auto"),
        (Default, SidesU32, _) => (quote!(Default::default()), "0"),
        (Default, Display, _) => (quote!(Default::default()), "flex"),
        (Default, Direction, _) => (quote!(Default::default()), "row"),
        (Default, Justify | Align, _) => (quote!(Default::default()), "start"),
        (Default, TrackList | AreaTemplate, _) => (quote!(Default::default()), "none"),
        (Default, GridLine, _) => (quote!(Default::default()), "auto"),
        (Default, GridAutoFlow, _) => (quote!(Default::default()), "row"),
        (Default, String, _) => (quote!(Default::default()), "auto"),
        (Default, AnchorSide, _) => (quote!(Default::default()), "bottom"),
        (Default, AnchorAlign, _) => (quote!(Default::default()), "center"),
        (Default, Paint, _) => (quote!(Default::default()), "transparent"),
        (Default, Bool, _) => (quote!(Default::default()), "false"),
        (Default, VerticalAlign, _) => (quote!(Default::default()), "top"),
        (Default, Cursor, _) => (quote!(Default::default()), "default"),
        (Default, TextAlign, _) => (quote!(Default::default()), "left"),
        (Default, Shadow, _) => (quote!(Default::default()), "none"),
        (Default, _, _) => (quote!(Default::default()), "none"),
        (Zero, F32, _) => (quote!(0.0), "0"),
        (Zero, _, _) => (quote!(0), "0"),
        (One, _, _) => (quote!(1.0), "1.0"),
        (True, _, _) => (quote!(true), "true"),
        (None, _, _) => (quote!(None), "none"),
        (InheritGap, _, _) => (quote!(0), "gap"),
        (ThemeText, _, _) => (quote!(Color::rgb(15, 23, 42)), "theme"),
        (WindowFont, _, _) => (quote!(None), "window"),
        (FontSize, _, _) => (quote!(14.0), "14"),
        (LineHeight, _, _) => (quote!(14.0 * 1.2), "14 * 1.2"),
        (Weight, _, _) => (quote!(400), "400"),
        (TransparentSides, _, _) => (quote!(BorderColors::all(Color::TRANSPARENT)), "transparent"),
    }
}

pub(crate) fn default_expr(field: &FieldSpec) -> TokenStream {
    default_repr(field, None).0
}

pub(crate) fn default_label(field: &FieldSpec, target: Target) -> &'static str {
    default_repr(field, Some(target)).1
}

pub(crate) fn patch_target(binding: PatchBinding) -> TokenStream {
    let field = ident(binding.field.name);
    match binding.patch.target {
        PatchTarget::This => quote!(#field),
        PatchTarget::Side(side) => {
            let side = side_ident(side);
            quote!(#field.#side)
        }
        PatchTarget::Shadow(part) => {
            let name = ident(part.name());
            quote!(#field.#name)
        }
        PatchTarget::Scaled(_) => quote!(#field),
    }
}

pub(crate) fn tween_expr(tween: TweenKind, target: &TokenStream) -> TokenStream {
    match tween {
        TweenKind::Paint => quote!(tween_paint(self.from.#target, self.to.#target, track.value())),
        TweenKind::OptionColor => {
            quote!(tween_tint(self.from.#target, self.to.#target, track.value()))
        }
        TweenKind::Color | TweenKind::Float => {
            quote!(self.from.#target.tween(self.to.#target, track.value()))
        }
    }
}

pub(crate) fn apply_line(binding: PatchBinding) -> TokenStream {
    let name = ident(binding.patch.name);
    let target = patch_target(binding);
    match binding.patch.target {
        PatchTarget::Scaled(factor) => {
            quote!(patch.#name.inspect(|&value| self.#target = value * #factor);)
        }
        PatchTarget::This if binding.field.ty == FieldType::OptionString => {
            quote!(patch.#name.as_ref().inspect(|value| self.#target = Some((*value).clone()));)
        }
        PatchTarget::This if binding.field.ty == FieldType::OptionColor => {
            quote!(patch.#name.inspect(|&value| self.#target = Some(value));)
        }
        _ if is_copy(binding.value_type()) => {
            quote!(patch.#name.inspect(|&value| self.#target = value);)
        }
        _ => quote!(patch.#name.as_ref().inspect(|value| self.#target = (*value).clone());),
    }
}

pub(crate) fn merge_line(binding: PatchBinding) -> TokenStream {
    let name = ident(binding.patch.name);
    match binding.field.ty {
        ty if ty == FieldType::OptionString || !is_copy(ty) => {
            quote!(other.#name.as_ref().inspect(|value| self.#name = Some((*value).clone()));)
        }
        _ => quote!(other.#name.inspect(|&value| self.#name = Some(value));),
    }
}

pub(crate) fn spec(spec: &PropertySpec) -> TokenStream {
    let kind = kind(spec.key);
    let name = spec.name;
    let ty = ty(&spec.ty);
    let state = state(spec.in_state);
    let target = target(spec.target);
    let animatable = spec.animatable;
    quote! {
        Spec {
            kind: #kind,
            name: #name,
            ty: #ty,
            in_state: #state,
            target: #target,
            animatable: #animatable,
        }
    }
}

pub(crate) fn variant(key: PropertyKey) -> (proc_macro2::Ident, bool) {
    match key {
        PropertyKey::PaddingSide(_) => (format_ident!("PaddingSide"), true),
        PropertyKey::BorderWidthSide(_) => (format_ident!("BorderWidthSide"), true),
        PropertyKey::BorderColorSide(_) => (format_ident!("BorderColorSide"), true),
        key => (format_ident!("{key:?}"), false),
    }
}

pub(crate) fn kind(key: PropertyKey) -> TokenStream {
    let (name, sided) = variant(key);
    if sided {
        let side = side_variant(match key {
            PropertyKey::PaddingSide(side)
            | PropertyKey::BorderWidthSide(side)
            | PropertyKey::BorderColorSide(side) => side,
            _ => unreachable!("only three property keys are sided"),
        });
        quote!(Kind::#name(Side::#side))
    } else {
        quote!(Kind::#name)
    }
}

pub(crate) fn ty(ty: &Type) -> TokenStream {
    match ty {
        Type::Keywords(names) => quote!(Type::Keywords(&[#(#names),*])),
        Type::NumberRange(from, to) => quote!(Type::NumberRange(#from, #to)),
        Type::NumberIn(numbers) => quote!(Type::NumberIn(&[#(#numbers),*])),
        ty => {
            let name = format_ident!("{ty:?}");
            quote!(Type::#name)
        }
    }
}

pub(crate) fn state(policy: StatePolicy) -> TokenStream {
    let name = format_ident!("{policy:?}");
    quote!(StatePolicy::#name)
}

pub(crate) fn target(target: Target) -> TokenStream {
    match target {
        Target::Layout(field) => {
            let field = layout_field(field);
            quote!(Target::Layout(#field))
        }
        Target::Style(field) => {
            let field = style_field(field);
            quote!(Target::Style(#field))
        }
        Target::Text(field) => {
            let name = format_ident!("{field:?}");
            quote!(Target::Text(TextField::#name))
        }
    }
}

pub(crate) fn layout_field(field: LayoutField) -> TokenStream {
    match field {
        LayoutField::Padding(side) => {
            let side = side_variant(side);
            quote!(LayoutField::Padding(Side::#side))
        }
        LayoutField::BorderWidthSide(side) => {
            let side = side_variant(side);
            quote!(LayoutField::BorderWidthSide(Side::#side))
        }
        field => {
            let name = format_ident!("{field:?}");
            quote!(LayoutField::#name)
        }
    }
}

pub(crate) fn style_field(field: StyleField) -> TokenStream {
    match field {
        StyleField::BorderSide(side) => {
            let side = side_variant(side);
            quote!(StyleField::BorderSide(Side::#side))
        }
        field => {
            let name = format_ident!("{field:?}");
            quote!(StyleField::#name)
        }
    }
}

pub(crate) fn parser(parser: ShorthandParser) -> proc_macro2::Ident {
    match parser {
        ShorthandParser::Box => format_ident!("box_values"),
        ShorthandParser::Border => format_ident!("border_values"),
        ShorthandParser::BorderColor => format_ident!("color_values"),
        ShorthandParser::Shadow => format_ident!("shadow_values"),
    }
}

#[cfg(test)]
mod tests {
    use brul_style_schema::PROPERTIES;

    use super::default_label;

    #[test]
    fn documented_effective_defaults_match_runtime_behavior() {
        let label = |name| {
            let property = PROPERTIES
                .iter()
                .find(|property| property.name == name)
                .unwrap();
            default_label(property.field, property.target)
        };
        assert_eq!(label("row-gap"), "gap");
        assert_eq!(label("column-gap"), "gap");
        assert_eq!(label("color"), "theme");
        assert_eq!(label("font-family"), "window");
        assert_eq!(label("box-shadow-offset-x"), "0");
        assert_eq!(label("box-shadow-color"), "transparent");
    }
}
