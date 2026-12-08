use brul_lang_schema::TYPES;
use proc_macro2::{Span, TokenStream};
use quote::quote;
use syn::parse_str;

struct KeywordArm {
    token: &'static str,
    expr: syn::Expr,
    pattern: syn::Pat,
    code: &'static str,
    variant: &'static str,
}

fn arms() -> Vec<KeywordArm> {
    TYPES
        .iter()
        .flat_map(|spec| {
            spec.keywords.iter().map(|keyword| KeywordArm {
                token: keyword.token,
                expr: parse_str(keyword.expr).expect("keyword expr parses"),
                pattern: syn::parse::Parser::parse_str(syn::Pat::parse_single, keyword.expr)
                    .expect("keyword pattern parses"),
                code: keyword.code,
                variant: spec.variant,
            })
        })
        .collect()
}

pub fn items() -> TokenStream {
    let arms = arms();
    let tokens = arms.iter().map(|arm| arm.token);
    let name_arms = arms.iter().map(|arm| {
        let token = arm.token;
        let expr = &arm.expr;
        quote! { #token => Some(#expr), }
    });
    let type_arms = arms.iter().map(|arm| {
        let pattern = &arm.pattern;
        let variant = syn::Ident::new(arm.variant, Span::call_site());
        quote! { #pattern => Some(Type::#variant), }
    });
    let code_arms = arms.iter().map(|arm| {
        let pattern = &arm.pattern;
        let code = arm.code;
        quote! { #pattern => Some(#code), }
    });

    quote! {
        pub const KEYWORDS: &[&str] = &[#(#tokens),*];

        pub fn keyword(name: &str) -> Option<crate::ast::ExprKind> {
            match name {
                #(#name_arms)*
                _ => None,
            }
        }

        pub fn keyword_type(kind: &crate::ast::ExprKind) -> Option<Type> {
            match kind {
                #(#type_arms)*
                _ => None,
            }
        }

        pub fn keyword_code(kind: &crate::ast::ExprKind) -> Option<&'static str> {
            match kind {
                #(#code_arms)*
                _ => None,
            }
        }
    }
}
