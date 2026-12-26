use brul_lang_schema::{ArgSpec, BUILTINS, EmitSpec, HostSpecial};
use proc_macro2::{Span, TokenStream};
use quote::quote;

fn type_ident(name: &str) -> syn::Ident {
    syn::Ident::new(name, Span::call_site())
}

pub fn builtins() -> TokenStream {
    let entries = BUILTINS.iter().map(|spec| {
        let name = spec.name;
        let arguments = spec.arguments.iter().map(|argument| match argument {
            ArgSpec::Any => quote!(Argument::Any),
            ArgSpec::Function => quote!(Argument::Function),
            ArgSpec::Value(type_name) => {
                let ty = type_ident(type_name);
                quote!(Argument::Value(Type::#ty))
            }
        });
        let result = type_ident(spec.result);
        let emit = match spec.emit {
            EmitSpec::Function(path) => quote!(BuiltinEmit::Function { path: #path }),
            EmitSpec::Host(host) => {
                let marker = host.marker;
                quote!(BuiltinEmit::Host { marker: #marker })
            }
            EmitSpec::Method(name) => quote!(BuiltinEmit::Method { name: #name }),
        };
        quote! {
            Builtin {
                name: #name,
                arguments: &[#(#arguments),*],
                result: Type::#result,
                emit: #emit,
            },
        }
    });

    quote! {
        pub const BUILTINS: &[Builtin] = &[
            #(#entries)*
        ];
    }
}

pub fn script_call() -> TokenStream {
    let entries = BUILTINS.iter().filter_map(|spec| {
        let EmitSpec::Function(path) = spec.emit else {
            return None;
        };
        let name = spec.name;
        let function = path.rsplit("::").next().expect("a function path");
        let function = type_ident(&format!("{function}_value"));
        Some(quote! {
            (#name, crate::builtins::#function),
        })
    });

    quote! {
        type ScriptCall = (
            &'static str,
            fn(Vec<crate::Value>) -> Result<crate::Value, crate::Error>,
        );

        const SCRIPT_CALL: &[ScriptCall] = &[
            #(#entries)*
        ];
    }
}

pub fn dispatch() -> TokenStream {
    let arms = BUILTINS.iter().map(|spec| {
        let name = spec.name;
        let result = type_ident(spec.result);
        let call = match spec.emit {
            EmitSpec::Function(path) => quote! {
                call_value_function(#path, Type::#result, arguments, context)
            },
            EmitSpec::Host(_) => quote! {
                call_host(builtin, arguments, position, context)
            },
            EmitSpec::Method(method) => {
                let index = spec
                    .arguments
                    .iter()
                    .position(|argument| matches!(argument, ArgSpec::Function));
                let index = match index {
                    Some(index) => quote!(Some(#index)),
                    None => quote!(None),
                };
                quote! {
                    call_method(
                        #method,
                        #index,
                        Type::#result,
                        builtin,
                        arguments,
                        context,
                    )
                }
            }
        };
        quote!(#name => #call,)
    });

    quote! {
        pub(super) fn emit_builtin(
            builtin: &Builtin,
            arguments: &[Expr],
            position: Position,
            context: &ExprContext<'_>,
        ) -> Result<Option<(String, Type)>, Error> {
            match builtin.name {
                #(#arms)*
                _ => Ok(None),
            }
        }
    }
}

fn host_argument_type(name: &str) -> TokenStream {
    match name {
        "String" => quote!(String),
        "Bool" => quote!(bool),
        other => panic!("unsupported host argument type: {other}"),
    }
}

pub fn markers() -> TokenStream {
    let entries = BUILTINS.iter().filter_map(|spec| {
        let EmitSpec::Host(host) = spec.emit else {
            return None;
        };
        let marker = type_ident(host.marker);
        let name = spec.name;
        let arguments = match host.argument {
            None => quote!(()),
            Some(argument) => {
                let ty = host_argument_type(argument);
                quote!((#ty,))
            }
        };
        Some(quote! {
            pub struct #marker;

            impl crate::HostCommand for #marker {
                type Arguments = #arguments;
                const NAME: &'static str = #name;
            }
        })
    });

    let markers = BUILTINS.iter().filter_map(|spec| {
        let EmitSpec::Host(host) = spec.emit else {
            return None;
        };
        let marker = type_ident(host.marker);
        let name = spec.name;
        let marker_name = host.marker;
        Some(quote! {
            (#name, #marker_name, || <#marker as crate::HostCommand>::NAME)
        })
    });
    quote! {
        #(#entries)*

        #[cfg(test)]
        type MarkerEntry = (&'static str, &'static str, fn() -> &'static str);

        #[cfg(test)]
        pub(crate) const HOST_MARKERS: &[MarkerEntry] = &[
            #(#markers),*
        ];
    }
}

pub fn host_dispatch() -> TokenStream {
    let arms = BUILTINS.iter().filter_map(|spec| {
        let EmitSpec::Host(host) = spec.emit else {
            return None;
        };
        let body = match host.special {
            Some(HostSpecial::OpenWindow) => quote! {
                let Some(key) = self.windows.get(window.as_str()) else {
                    return Err(crate::CoreError::UnknownWindow(window));
                };
                self.commands.borrow_mut().push(WindowCommand::Open(*key));
            },
            None => {
                let command = type_ident(host.command.expect("a host command"));
                match host.argument {
                    None => quote! {
                        self.commands.borrow_mut().push(WindowCommand::#command);
                    },
                    Some(_) => quote! {
                        self.commands.borrow_mut().push(WindowCommand::#command(value));
                    },
                }
            }
        };
        let variant = framework_variant(&host);
        let binding = match host.special {
            Some(HostSpecial::OpenWindow) => quote!(FrameworkCommand::#variant(window)),
            None => match host.argument {
                None => quote!(FrameworkCommand::#variant),
                Some(_) => quote!(FrameworkCommand::#variant(value)),
            },
        };
        Some(quote! {
            #binding => { #body Ok(()) }
        })
    });

    quote! {
        impl CommandHost {
            pub(crate) fn framework_call(&mut self, command: FrameworkCommand) -> Result<(), crate::CoreError> {
                match command {
                    #(#arms)*
                    FrameworkCommand::App(name) => self.app_command(name),
                }
            }
        }
    }
}

fn framework_variant(host: &brul_lang_schema::HostEmit) -> syn::Ident {
    let name = match host.marker {
        "SetAlwaysOnTop" => "SetAlwaysOnTop",
        "OpenWindow" => "OpenWindow",
        "Exit" => "Exit",
        "CloseWindow" => "CloseWindow",
        "DragWindow" => "DragWindow",
        "ShowWindow" => "ShowWindow",
        "HideWindow" => "HideWindow",
        "FocusWindow" => "FocusWindow",
        other => panic!("unsupported host marker: {other}"),
    };
    syn::Ident::new(name, Span::call_site())
}
