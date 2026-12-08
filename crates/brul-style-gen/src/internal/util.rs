use brul_style_schema::{FieldType, PatchBinding, StyleOwner, fields as schema_fields, patches};
use proc_macro2::TokenStream;
use quote::{format_ident, quote};

use crate::tokens::{apply_line, merge_line};

pub(crate) fn apply_lines(owner: StyleOwner) -> Vec<TokenStream> {
    let mut lines = Vec::new();
    for field in schema_fields(owner) {
        let bindings: Vec<_> = field
            .patches
            .iter()
            .map(|patch| PatchBinding { field, patch })
            .collect();
        let sides: Vec<_> = bindings.iter().copied().filter(|b| b.is_side()).collect();
        if sides.is_empty() {
            lines.extend(bindings.into_iter().map(apply_line));
            continue;
        }
        let name = ident(field.name);
        let arms: Vec<_> = sides
            .iter()
            .filter_map(|binding| {
                binding.side().map(|side| {
                    let side = side_variant(side);
                    let patch = ident(binding.patch.name);
                    quote!(Side::#side => patch.#patch,)
                })
            })
            .collect();
        lines.push(quote! {
            for side in Side::ALL {
                let value = match side {
                    #(#arms)*
                };
                if let Some(value) = value {
                    self.#name[side] = value;
                }
            }
        });
    }
    lines
}

pub(crate) fn merge_lines(owner: StyleOwner) -> Vec<TokenStream> {
    let bindings: Vec<_> = patches(owner).collect();
    let mut lines: Vec<_> = bindings
        .iter()
        .copied()
        .filter(|binding| binding.side().is_none())
        .map(merge_line)
        .collect();
    let sides: Vec<_> = bindings
        .iter()
        .copied()
        .filter_map(|binding| binding.side().map(|side| (binding, side)))
        .collect();
    if !sides.is_empty() {
        let arms: Vec<_> = sides
            .iter()
            .map(|(binding, side)| {
                let side = side_variant(*side);
                let name = ident(binding.patch.name);
                quote!(Side::#side => (other.#name, &mut self.#name),)
            })
            .collect();
        lines.push(quote! {
            for side in Side::ALL {
                let (value, target) = match side {
                    #(#arms)*
                };
                if value.is_some() {
                    *target = value;
                }
            }
        });
    }
    lines
}

pub(crate) fn ident(name: &str) -> proc_macro2::Ident {
    format_ident!("{name}")
}

pub(crate) fn side_ident(side: brul_style_schema::Side) -> proc_macro2::Ident {
    format_ident!("{}", format!("{side:?}").to_lowercase())
}

pub(crate) fn side_variant(side: brul_style_schema::Side) -> proc_macro2::Ident {
    format_ident!("{side:?}")
}

pub(crate) fn is_copy(ty: FieldType) -> bool {
    !matches!(
        ty,
        FieldType::TrackList | FieldType::AreaTemplate | FieldType::String
    )
}
