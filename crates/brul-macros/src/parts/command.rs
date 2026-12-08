use super::*;
use quote::ToTokens;

pub(super) fn expand(function: ItemFn) -> Result<TokenStream2> {
    let command = Command::try_from(&function)?;
    let entry = Entry(&command);
    let core = Core(&command);
    let marker = Marker(&command);
    Ok(quote!(#entry #core #marker))
}

pub(super) struct Command<'a> {
    function: &'a ItemFn,
    name: &'a Ident,
    command: String,
    entry: Ident,
    marker: Ident,
    host: &'a Pat,
    host_type: &'a Type,
    host_owned: &'a Type,
    generics: &'a Generics,
    output: brul_command::Output<'a>,
    params: Vec<Param<'a>>,
}

struct Param<'a> {
    name: &'a Ident,
    ty: &'a Type,
    value: Ident,
    argument: Ident,
}

impl<'a> TryFrom<&'a ItemFn> for Command<'a> {
    type Error = syn::Error;

    fn try_from(function: &'a ItemFn) -> Result<Self> {
        let signature = brul_command::parse(function)?;
        let name = signature.name;
        let params = signature
            .params
            .iter()
            .enumerate()
            .map(|(index, &(name, ty))| Param {
                name,
                ty,
                value: format_ident!("__value{index}"),
                argument: format_ident!("__argument{index}"),
            })
            .collect();
        Ok(Self {
            function,
            name,
            command: camel(&name.to_string()),
            entry: format_ident!("{}", brul_command::dispatch_name(name)),
            marker: format_ident!("{}", brul_command::marker_name(name)),
            host: signature.host,
            host_type: signature.host_type,
            host_owned: owned_type(signature.host_type),
            generics: &function.sig.generics,
            output: brul_command::Output::from(signature.output),
            params,
        })
    }
}

impl Command<'_> {
    fn declare(&self) -> TokenStream2 {
        let generics = self.generics;
        let where_clause = &generics.where_clause;
        quote!(#generics #where_clause)
    }

    fn names(&self) -> Vec<&Ident> {
        self.params.iter().map(|param| param.name).collect()
    }

    fn values(&self) -> Vec<&Ident> {
        self.params.iter().map(|param| &param.value).collect()
    }

    fn arguments(&self) -> Vec<&Ident> {
        self.params.iter().map(|param| &param.argument).collect()
    }

    fn marker_types(&self) -> Vec<TokenStream2> {
        self.params
            .iter()
            .map(|param| marker_type(param.ty))
            .collect()
    }

    fn entry_bindings(&self) -> Vec<TokenStream2> {
        let command = &self.command;
        self.params
            .iter()
            .map(|param| {
                let name = param.name;
                let ty = param.ty;
                let value = &param.value;
                quote!(let #name: #ty = ::brul::command_argument(#value, #command)?;)
            })
            .collect()
    }

    fn invoke_bindings(&self) -> Vec<TokenStream2> {
        let command = &self.command;
        self.params
            .iter()
            .map(|param| {
                let name = param.name;
                let ty = param.ty;
                let argument = &param.argument;
                let conversion = argument_value(argument, ty, command);
                quote!(let #name: #ty = #conversion;)
            })
            .collect()
    }

    fn marker_output(&self) -> TokenStream2 {
        self.output
            .ty
            .map(marker_type)
            .unwrap_or_else(|| quote!(()))
    }

    fn entry_output(&self) -> TokenStream2 {
        quote!(::std::result::Result<::brul::Value, ::brul::Error>)
    }

    fn entry_value(&self) -> TokenStream2 {
        match self.output.ty {
            None => quote!(::brul::Value::Null),
            Some(ty) => match brul_command::kind(ty) {
                Kind::Value => quote!(value),
                Kind::Number => quote!(::brul::Value::from(value as f64)),
                Kind::Null => quote!(::brul::Value::Null),
                _ => quote!(::brul::Value::from(value)),
            },
        }
    }

    fn output_value(&self) -> TokenStream2 {
        match self.output.ty {
            Some(ty)
                if brul_command::kind(ty) == Kind::String && matches!(ty, Type::Reference(_)) =>
            {
                quote!(::std::result::Result::Ok(value.to_owned()))
            }
            _ => quote!(::std::result::Result::Ok(value)),
        }
    }

    fn question(&self) -> TokenStream2 {
        if self.output.is_result {
            quote!(?)
        } else {
            quote!()
        }
    }
}

pub(super) struct Entry<'a>(pub(super) &'a Command<'a>);

impl ToTokens for Entry<'_> {
    fn to_tokens(&self, tokens: &mut TokenStream2) {
        let command = self.0;
        let name = command.name;
        let entry = &command.entry;
        let command_name = &command.command;
        let attrs = &command.function.attrs;
        let vis = &command.function.vis;
        let host = command.host;
        let host_type = command.host_type;
        let declare = command.declare();
        let output = command.entry_output();
        let values = command.values();
        let names = command.names();
        let bindings = command.entry_bindings();
        let length = command.params.len();
        let question = command.question();
        let result = command.entry_value();
        tokens.extend(quote! {
            #(#attrs)*
            #vis fn #entry #declare (#host: #host_type, __arguments: &[::brul::Value]) -> #output {
                let [#(#values),*] = __arguments else {
                    return ::std::result::Result::Err(
                        ::brul::Error::arity(#command_name, #length),
                    );
                };
                #(#bindings)*
                let value = #name(#host #(, #names)*) #question;
                ::std::result::Result::Ok(#result)
            }
        });
    }
}

pub(super) struct Core<'a>(pub(super) &'a Command<'a>);

impl ToTokens for Core<'_> {
    fn to_tokens(&self, tokens: &mut TokenStream2) {
        self.0.function.to_tokens(tokens);
    }
}

pub(super) struct Marker<'a>(pub(super) &'a Command<'a>);

impl ToTokens for Marker<'_> {
    fn to_tokens(&self, tokens: &mut TokenStream2) {
        let command = self.0;
        let marker = &command.marker;
        let name = command.name;
        let command_name = &command.command;
        let marker_types = command.marker_types();
        let output = command.marker_output();
        let host_owned = command.host_owned;
        let arguments = command.arguments();
        let bindings = command.invoke_bindings();
        let names = command.names();
        let question = command.question();
        let result = command.output_value();
        tokens.extend(quote! {
            #[doc(hidden)]
            pub struct #marker;

            impl ::brul::HostCommand for #marker {
                type Arguments = (#(#marker_types,)*);
                type Output = #output;

                const NAME: &'static str = #command_name;

                fn invoke(
                    component: &mut ::brul::Component,
                    arguments: Self::Arguments,
                ) -> ::std::result::Result<Self::Output, ::brul::Error> {
                    let host = component
                        .host_mut::<#host_owned>()
                        .ok_or_else(|| ::brul::Error::UnknownFunction(#command_name.to_owned()))?;
                    let (#(#arguments,)*) = arguments;
                    #(#bindings)*
                    let value = #name(host #(, #names)*) #question;
                    #result
                }
            }
        });
    }
}

pub(super) struct Commands {
    host: Ident,
    generics: Generics,
    commands: Punctuated<Ident, Token![,]>,
}

impl Parse for Commands {
    fn parse(input: ParseStream) -> Result<Self> {
        let host = input.parse()?;
        let generics = input.parse()?;
        input.parse::<Token![:]>()?;
        let commands = Punctuated::parse_terminated(input)?;
        Ok(Commands {
            host,
            generics,
            commands,
        })
    }
}

impl Commands {
    pub(super) fn expand(&self) -> TokenStream2 {
        let host = &self.host;
        let (impl_generics, ty_generics, where_clause) = self.generics.split_for_impl();
        let names: Vec<String> = self
            .commands
            .iter()
            .map(|command| camel(&command.to_string()))
            .collect();
        let calls: Vec<Ident> = self
            .commands
            .iter()
            .map(|command| format_ident!("{}", brul_command::dispatch_name(command)))
            .collect();
        quote! {
            impl #impl_generics ::brul::Host for #host #ty_generics #where_clause {
                fn call(
                    &mut self,
                    name: &str,
                    arguments: &[::brul::Value],
                ) -> ::std::result::Result<::brul::Value, ::brul::Error> {
                    match name {
                        #(#names => #calls(self, arguments),)*
                        _ => ::std::result::Result::Err(
                            ::brul::Error::UnknownFunction(name.to_owned()),
                        ),
                    }
                }

                fn commands(&self) -> ::std::vec::Vec<&'static str> {
                    ::std::vec![#(#names),*]
                }
            }
        }
    }
}

pub(super) fn marker_type(ty: &Type) -> TokenStream2 {
    match brul_command::kind(ty) {
        Kind::String => quote!(::std::string::String),
        Kind::Number => quote!(f64),
        Kind::Bool => quote!(bool),
        Kind::Null => quote!(()),
        Kind::Value | Kind::Other => quote!(::brul::Value),
    }
}

pub(super) fn argument_value(argument: &Ident, ty: &Type, command: &str) -> TokenStream2 {
    match brul_command::kind(ty) {
        Kind::String if matches!(ty, Type::Reference(_)) => quote!(#argument.as_str()),
        Kind::String | Kind::Bool | Kind::Null | Kind::Value => quote!(#argument),
        Kind::Number | Kind::Other => quote! {
            ::brul::command_argument(&::brul::Value::from(#argument), #command)?
        },
    }
}

fn owned_type(ty: &Type) -> &Type {
    match ty {
        Type::Reference(reference) => &reference.elem,
        _ => ty,
    }
}
