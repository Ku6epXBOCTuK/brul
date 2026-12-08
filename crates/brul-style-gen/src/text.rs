use brul_style_schema::{FieldSpec, PatchBinding, StyleOwner, fields, patches};
use proc_macro2::TokenStream;
use quote::quote;

use crate::tokens::{default_expr, field_type};
use crate::util::{apply_lines, ident, merge_lines};

fn style(specs: &[&'static FieldSpec]) -> TokenStream {
    let style_fields = specs.iter().map(|spec| {
        let name = ident(spec.name);
        let ty = field_type(spec.ty);
        quote!(pub #name: #ty,)
    });
    let new_fields = specs.iter().map(|spec| match spec.name {
        "font_size" => quote!(font_size,),
        "line_height" => quote!(line_height: font_size * 1.2,),
        _ => {
            let name = ident(spec.name);
            let default = default_expr(spec);
            quote!(#name: #default,)
        }
    });
    let apply = apply_lines(StyleOwner::Text);
    quote! {
        #[derive(Clone, Debug, PartialEq)]
        pub struct TextStyle {
            #(#style_fields)*
        }

        impl TextStyle {
            pub fn new(font_size: f32) -> Self {
                Self {
                    #(#new_fields)*
                }
            }

            pub(crate) fn apply(&mut self, patch: &TextStylePatch) {
                #(#apply)*
            }
        }

        impl Default for TextStyle {
            fn default() -> Self {
                Self::new(14.0)
            }
        }
    }
}

fn patch(bindings: &[PatchBinding], merge: &[TokenStream]) -> TokenStream {
    let patch_fields = bindings.iter().map(|binding| {
        let name = ident(binding.patch.name);
        let ty = field_type(binding.value_type());
        quote!(pub #name: Option<#ty>,)
    });
    let defaults = bindings.iter().map(|binding| {
        let name = ident(binding.patch.name);
        quote!(#name: None,)
    });
    quote! {
        #[derive(Clone, Debug, Default, PartialEq)]
        pub struct TextStylePatch {
            #(#patch_fields)*
        }

        impl TextStylePatch {
            pub const DEFAULT: Self = Self {
                #(#defaults)*
            };

            pub(crate) fn merge(&mut self, other: &Self) {
                #(#merge)*
            }
        }
    }
}

pub(crate) fn text() -> TokenStream {
    let specs: Vec<_> = fields(StyleOwner::Text).collect();
    let patch_bindings: Vec<_> = patches(StyleOwner::Text).collect();

    let style = style(&specs);
    let patch = patch(&patch_bindings, &merge_lines(StyleOwner::Text));
    quote! {
        #style
        #patch
    }
}
