use brul_style_schema::{
    FieldSpec, PatchBinding, StyleOwner, TweenKind, fields, patches, tweenable_patches,
};
use proc_macro2::TokenStream;
use quote::quote;

use crate::tokens::{default_expr, field_type, patch_target, tween_expr};
use crate::util::{apply_lines, ident, merge_lines, side_variant};

fn style(specs: &[&'static FieldSpec]) -> TokenStream {
    let style_fields = specs.iter().map(|spec| {
        let name = ident(spec.name);
        let ty = field_type(spec.ty);
        quote!(pub #name: #ty,)
    });
    let defaults = specs.iter().map(|spec| {
        let name = ident(spec.name);
        let default = default_expr(spec);
        quote!(#name: #default,)
    });
    quote! {
        #[derive(Clone, Copy, Debug, PartialEq)]
        pub struct WidgetStyle {
            #(#style_fields)*
        }

        impl Default for WidgetStyle {
            fn default() -> Self {
                Self {
                    #(#defaults)*
                }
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
        #[derive(Clone, Copy, Debug, Default, PartialEq)]
        pub struct WidgetStylePatch {
            #(#patch_fields)*
        }

        impl WidgetStylePatch {
            pub const DEFAULT: Self = Self {
                #(#defaults)*
            };

            pub(crate) fn merge(&mut self, other: &Self) {
                #(#merge)*
            }
        }
    }
}

fn apply() -> TokenStream {
    let lines = apply_lines(StyleOwner::Widget);
    quote! {
        impl WidgetStyle {
            fn apply(&mut self, patch: &WidgetStylePatch) {
                #(#lines)*
            }
        }
    }
}

fn transitions(specs: &[&'static FieldSpec], merge: &[TokenStream]) -> TokenStream {
    let transition_fields = specs.iter().map(|spec| {
        let name = ident(spec.name);
        quote!(pub #name: Option<Duration>,)
    });
    let defaults = specs.iter().map(|spec| {
        let name = ident(spec.name);
        quote!(#name: None,)
    });
    quote! {
        #[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
        pub struct Transitions {
            #(#transition_fields)*
        }

        impl Transitions {
            pub const DEFAULT: Self = Self {
                #(#defaults)*
            };

            pub fn is_empty(&self) -> bool {
                *self == Self::DEFAULT
            }

            pub(crate) fn merge(&mut self, other: &Self) {
                #(#merge)*
            }
        }
    }
}

fn transition(tracks: &[PatchBinding]) -> TokenStream {
    let track_fields = tracks.iter().map(|binding| {
        let name = ident(binding.patch.name);
        quote!(#name: Option<Track>,)
    });
    let track_new = tracks.iter().map(|binding| {
        let name = ident(binding.patch.name);
        quote!(#name: durations.#name.map(Track::new),)
    });
    let mut track_style: Vec<_> = tracks
        .iter()
        .filter(|binding| !binding.is_side())
        .filter_map(|binding| {
            let tween = binding.tween()?;
            let name = ident(binding.patch.name);
            let target = patch_target(*binding);
            let value = tween_expr(tween, &target);
            Some(quote! {
                if let Some(track) = self.#name {
                    style.#target = #value;
                }
            })
        })
        .collect();
    let sides: Vec<_> = tracks.iter().filter(|binding| binding.is_side()).collect();
    if !sides.is_empty() {
        let arms = sides.iter().filter_map(|binding| {
            binding.side().map(|side| {
                let side = side_variant(side);
                let name = ident(binding.patch.name);
                quote!(Side::#side => self.#name,)
            })
        });
        let target = quote!(border[side]);
        let value = tween_expr(TweenKind::Color, &target);
        track_style.push(quote! {
            for side in Side::ALL {
                let Some(track) = (match side {
                    #(#arms)*
                }) else {
                    continue
                };
                style.#target = #value;
            }
        });
    }
    let track_advance = tracks.iter().map(|binding| {
        let name = ident(binding.patch.name);
        quote!(&mut self.#name,)
    });
    quote! {
        pub(super) struct Transition {
            from: WidgetStyle,
            pub(super) to: WidgetStyle,
            #(#track_fields)*
        }

        impl Transition {
            pub(super) fn new(from: WidgetStyle, to: WidgetStyle, durations: Transitions) -> Self {
                Self {
                    from,
                    to,
                    #(#track_new)*
                }
            }

            pub(super) fn style(&self) -> WidgetStyle {
                let mut style = self.to;
                #(#track_style)*
                style
            }

            pub(super) fn advance(&mut self, delta: Duration) -> bool {
                let tracks = [#(#track_advance)*];
                let mut running = false;
                for track in tracks.into_iter().flatten() {
                    running |= track.advance(delta);
                }
                running
            }
        }
    }
}

pub(crate) fn widget() -> TokenStream {
    let widgets: Vec<_> = fields(StyleOwner::Widget).collect();
    let widget_patches: Vec<_> = patches(StyleOwner::Widget).collect();
    let transition_specs: Vec<_> = fields(StyleOwner::Transition).collect();
    let tracks: Vec<_> = tweenable_patches(StyleOwner::Widget).collect();

    let style = style(&widgets);
    let patch = patch(&widget_patches, &merge_lines(StyleOwner::Widget));
    let apply = apply();
    let transitions = transitions(&transition_specs, &merge_lines(StyleOwner::Transition));
    let transition = transition(&tracks);

    quote! {
        #style
        #patch
        #apply
        #transitions
        #transition
    }
}
