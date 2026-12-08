use brul_lang_schema::{TYPES, TypeSpec};
use proc_macro2::{Span, TokenStream};
use quote::quote;
use syn::parse_str;

use crate::keywords;

fn ident(name: &str) -> syn::Ident {
    syn::Ident::new(name, Span::call_site())
}

fn pattern(spec: &TypeSpec) -> TokenStream {
    let variant = ident(spec.variant);
    if spec.payload.is_some() {
        quote!(Self::#variant(_))
    } else {
        quote!(Self::#variant)
    }
}

fn variant(spec: &TypeSpec) -> syn::Ident {
    ident(spec.variant)
}

fn lit(value: &'static str) -> TokenStream {
    quote!(#value)
}

fn flag(value: bool) -> TokenStream {
    quote!(#value)
}

fn opt(value: Option<&'static str>) -> TokenStream {
    match value {
        Some(value) => quote!(Some(#value)),
        None => quote!(None),
    }
}

fn names(values: &'static [&'static str]) -> TokenStream {
    quote!([#(#values),*].contains(&name))
}

fn arms<'a>(
    specs: impl IntoIterator<Item = &'a TypeSpec>,
    value: impl Fn(&TypeSpec) -> TokenStream,
) -> Vec<TokenStream> {
    specs
        .into_iter()
        .map(|spec| {
            let pattern = pattern(spec);
            let value = value(spec);
            quote! { #pattern => #value, }
        })
        .collect()
}

fn self_arms(value: impl Fn(&TypeSpec) -> TokenStream) -> Vec<TokenStream> {
    arms(TYPES, value)
}

fn variant_arm(spec: &TypeSpec) -> TokenStream {
    let variant = variant(spec);
    match spec.payload {
        Some(payload) => {
            let payload: syn::Type = parse_str(payload).expect("type payload parses");
            quote! { #variant(#payload), }
        }
        None => quote! { #variant, },
    }
}

fn state_read_arm(spec: &TypeSpec) -> TokenStream {
    let pattern = pattern(spec);
    if spec.state {
        let value = spec.state_read;
        quote! { #pattern => Some(#value.replace("{state}", state)), }
    } else {
        quote! { #pattern => None, }
    }
}

fn state_write_arm(spec: &TypeSpec) -> TokenStream {
    let pattern = pattern(spec);
    if spec.state {
        let value = spec.state_write;
        quote! {
            #pattern => Some(#value.replace("{state}", state).replace("{value}", value)),
        }
    } else {
        quote! { #pattern => None, }
    }
}

fn core_methods() -> TokenStream {
    let from_arms = TYPES
        .iter()
        .filter(|spec| spec.payload.is_none())
        .map(|spec| {
            let name = spec.name;
            let variant = variant(spec);
            quote! { #name => Self::#variant, }
        });
    let path_arms = arms(TYPES.iter().filter(|spec| spec.payload.is_none()), |spec| {
        let path = format!("PropType::{}", spec.variant);
        quote! { #path.to_owned() }
    });
    let path_array = quote! {
        Self::Array(item) => format!("PropType::Array(Box::new({}))", item.rust_path()),
    };
    quote! {
        pub fn from_name(name: &str) -> Option<Self> {
            Some(match name {
                #(#from_arms)*
                _ => return None,
            })
        }

        pub fn rust_path(&self) -> String {
            match self {
                #path_array
                #(#path_arms)*
            }
        }
    }
}

fn conversion_methods() -> TokenStream {
    let rust_arms = self_arms(|spec| lit(spec.rust));
    let local_arms = self_arms(|spec| lit(spec.local));
    let wrap_arms = self_arms(|spec| lit(spec.dyn_wrap));
    let wrap_local_arms = self_arms(|spec| lit(spec.dyn_local));
    let convert_arms = self_arms(|spec| lit(spec.convert));
    let from_dyn_arms = self_arms(|spec| opt(spec.from_dyn));
    quote! {
        pub fn rust_type(&self) -> &'static str {
            match self {
                #(#rust_arms)*
            }
        }

        pub fn local_type(&self) -> &'static str {
            match self {
                #(#local_arms)*
            }
        }

        pub fn dyn_wrap(&self, code: &str) -> String {
            match self {
                #(#wrap_arms)*
            }
            .replace("{code}", code)
        }

        pub fn dyn_wrap_local(&self, code: &str) -> String {
            match self {
                #(#wrap_local_arms)*
            }
            .replace("{code}", code)
        }

        pub fn convert(&self, code: &str) -> String {
            match self {
                #(#convert_arms)*
            }
            .replace("{code}", code)
        }

        pub fn from_dyn(&self) -> Option<&'static str> {
            match self {
                #(#from_dyn_arms)*
            }
        }
    }
}

fn value_methods() -> TokenStream {
    let clone_arms = self_arms(|spec| flag(spec.clone_on_read));
    let is_value_arms = self_arms(|spec| flag(spec.is_value));
    let void_arms = self_arms(|spec| flag(spec.variant == "Void"));
    let scalar_arms = self_arms(|spec| flag(spec.scalar));
    let accept_arms = self_arms(|spec| names(spec.value_names));
    let default_arms = self_arms(|spec| lit(spec.default));
    let expression_arms = self_arms(|spec| lit(spec.prop_expression));
    let state_arms = self_arms(|spec| flag(spec.state));
    quote! {
        pub fn clone_on_read(&self) -> bool {
            match self {
                #(#clone_arms)*
            }
        }

        pub fn is_value(&self) -> bool {
            match self {
                #(#is_value_arms)*
            }
        }

        pub fn is_void(&self) -> bool {
            match self {
                #(#void_arms)*
            }
        }

        pub fn is_scalar(&self) -> bool {
            match self {
                #(#scalar_arms)*
            }
        }

        pub fn accepts_value(&self, name: &str) -> bool {
            match self {
                #(#accept_arms)*
            }
        }

        pub fn scope_default(&self) -> &'static str {
            match self {
                #(#default_arms)*
            }
        }

        pub fn prop_expression(&self) -> &'static str {
            match self {
                #(#expression_arms)*
            }
        }

        pub fn supports_state(&self) -> bool {
            match self {
                #(#state_arms)*
            }
        }
    }
}

fn state_methods() -> TokenStream {
    let read_arms: Vec<_> = TYPES.iter().map(state_read_arm).collect();
    let write_arms: Vec<_> = TYPES.iter().map(state_write_arm).collect();
    quote! {
        pub fn state_read(&self, state: &str) -> Option<String> {
            match self {
                #(#read_arms)*
            }
        }

        pub fn state_write(&self, state: &str, value: &str) -> Option<String> {
            match self {
                #(#write_arms)*
            }
        }
    }
}

pub fn types() -> TokenStream {
    let variants = TYPES.iter().map(variant_arm);
    let keyword_items = keywords::items();
    let core = core_methods();
    let conversion = conversion_methods();
    let value = value_methods();
    let state = state_methods();
    quote! {
        #[derive(Debug, Clone, PartialEq, Eq, strum::IntoStaticStr)]
        pub enum Type {
            #(#variants)*
        }

        #keyword_items

        impl Type {
            #core
            #conversion
            #value
            #state
        }

        impl TypeName for Type {
            fn type_name(&self) -> &'static str {
                self.into()
            }
        }
    }
}
