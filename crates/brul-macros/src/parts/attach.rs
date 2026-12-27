use super::*;
pub(super) fn expand_attach(
    arguments: brul_capability::AttachAttr,
    function: ItemFn,
) -> Result<TokenStream2> {
    let mut function = function;
    let Some(FnArg::Typed(first)) = function.sig.inputs.first_mut() else {
        return Err(syn::Error::new_spanned(
            &function.sig,
            "an attachment takes a context first",
        ));
    };
    *first.ty = syn::parse_quote!(&::brul::CapabilityContext<A>);
    if function.sig.generics.params.is_empty() {
        function.sig.generics.params.push(syn::parse_quote!(A));
    }
    let mut inputs = function.sig.inputs.iter();
    let _ = inputs.next();
    let mut names = Vec::new();
    let mut keys = Vec::new();
    let mut types = Vec::new();
    for input in inputs {
        let FnArg::Typed(argument) = input else {
            return Err(syn::Error::new_spanned(
                &function.sig,
                "an attachment has no receiver",
            ));
        };
        if !matches!(
            brul_command::kind(&argument.ty),
            Kind::String | Kind::Number | Kind::Bool
        ) {
            return Err(syn::Error::new_spanned(
                &argument.ty,
                "an attachment param must be Number, String or Bool",
            ));
        }
        let Pat::Ident(pattern) = &*argument.pat else {
            return Err(syn::Error::new_spanned(
                &argument.pat,
                "an attachment param needs a name",
            ));
        };
        names.push(pattern.ident.clone());
        keys.push(LitStr::new(
            &pattern.ident.to_string(),
            pattern.ident.span(),
        ));
        types.push((*argument.ty).clone());
    }
    let state_ty = attachment_state_type(&function.sig.output)?;
    let name = &function.sig.ident;
    let shims = brul_capability::attach_shims(name);
    let apply = shims.apply;
    let event = shims.event;
    let raw_event = shims.raw_event;
    let cleanup = shims.cleanup;
    let spec = brul_capability::attach_spec_ident(name);
    let spec_fn = syn::Ident::new(&spec.to_string().to_ascii_lowercase(), spec.span());
    let semantic = arguments
        .events
        .semantic
        .iter()
        .map(|kind| {
            let field = syn::Ident::new(kind.field(), proc_macro2::Span::call_site());
            quote! { ::brul::EventKind::#field }
        })
        .collect::<Vec<_>>();
    let raw = arguments
        .events
        .raw
        .iter()
        .map(|kind| {
            let field = syn::Ident::new(kind.field(), proc_macro2::Span::call_site());
            quote! { ::brul::RawKind::#field }
        })
        .collect::<Vec<_>>();
    let indices = 0..names.len();
    let reads = indices
        .clone()
        .zip(keys.iter().zip(types.iter()))
        .map(|(index, (key, ty))| {
            let value = format_ident!("param_{index}");
            quote! {
                let #value: #ty = ctx
                    .component()
                    .borrow_mut()
                    .slot::<#ty>(#key, ::std::default::Default::default())?
                    .get();
            }
        })
        .collect::<Vec<_>>();
    let values = (0..names.len())
        .map(|index| format_ident!("param_{index}"))
        .collect::<Vec<_>>();
    let update = match &arguments.update {
        Some(hook) => {
            quote! { #hook(&mut *state, ctx, #(Clone::clone(&#values)),*)?; let _ = &*state; }
        }
        None => quote! { let _ = (&mut *state, &*ctx, #(#values),*); },
    };
    let event_call = match &arguments.event {
        Some(hook) => quote! {
            #hook(&mut *state, ctx, event)
        },
        None => quote! {
            let _ = (&mut *state, &*ctx, event);
            Ok(::brul::Dispatch::CONTINUE)
        },
    };
    let raw_event_call = match &arguments.raw_event {
        Some(hook) => quote! {
            #hook(&mut *state, ctx, event)
        },
        None => quote! {
            let _ = (&mut *state, &*ctx, event);
            Ok(::brul::Dispatch::CONTINUE)
        },
    };
    let cleanup_call = match &arguments.cleanup {
        Some(hook) => quote! { #hook(&mut *state, ctx); },
        None => quote! { let _ = (&mut *state, &*ctx); },
    };
    let bound = quote! { A: ::brul::AttachState<#state_ty> };
    Ok(quote! {
        #function

        pub fn #apply<A>(ctx: &::brul::CapabilityContext<A>) -> Result<(), ::brul::ViewError>
        where
            #bound,
        {
            #(#reads)*
            let cell = ::brul::CapabilityContext::attach_cell::<#state_ty>(ctx);
            let missing = cell.borrow().is_none();
            if missing {
                let state = #name(ctx, #(Clone::clone(&#values)),*)?;
                *cell.borrow_mut() = Some(state);
            }
            let mut slot = cell.borrow_mut();
            let mut state = slot.as_mut().expect("attachment state was just created");
            #update
            Ok(())
        }

        pub fn #event<A>(
            ctx: &::brul::CapabilityContext<A>,
            event: &::brul::UiEvent,
        ) -> ::brul::HookResult
        where
            #bound,
        {
            let cell = ::brul::CapabilityContext::attach_cell::<#state_ty>(ctx);
            let mut slot = cell.borrow_mut();
            let Some(state) = slot.as_mut() else {
                return Ok(::brul::Dispatch::CONTINUE);
            };
            #event_call
        }

        pub fn #raw_event<A>(
            ctx: &::brul::CapabilityContext<A>,
            event: &::brul::RawUiEvent,
        ) -> ::brul::HookResult
        where
            #bound,
        {
            let cell = ::brul::CapabilityContext::attach_cell::<#state_ty>(ctx);
            let mut slot = cell.borrow_mut();
            let Some(state) = slot.as_mut() else {
                return Ok(::brul::Dispatch::CONTINUE);
            };
            #raw_event_call
        }

        pub fn #cleanup<A>(ctx: &::brul::CapabilityContext<A>)
        where
            #bound,
        {
            let cell = ::brul::CapabilityContext::attach_cell::<#state_ty>(ctx);
            let mut slot = cell.borrow_mut();
            if let Some(state) = slot.as_mut() {
                #cleanup_call
            }
            *slot = None;
        }

        pub const #spec: ::brul::AttachmentSets = ::brul::AttachmentSets {
            events: ::brul::EventSet::from_kinds(&[#(#semantic),*]),
            raw_events: ::brul::RawEventSet::from_kinds(&[#(#raw),*]),
        };

        pub fn #spec_fn<A>() -> ::brul::Attachment<A>
        where
            #bound,
        {
            ::brul::Attachment {
                events: #spec.events,
                raw_events: #spec.raw_events,
                apply: #apply,
                event: #event,
                raw_event: #raw_event,
                cleanup: #cleanup,
            }
        }
    })
}

pub(super) fn attachment_state_type(output: &ReturnType) -> Result<Type> {
    let ReturnType::Type(_, ty) = output else {
        return Err(syn::Error::new_spanned(
            output,
            "an attachment returns a state",
        ));
    };
    let Type::Path(path) = &**ty else {
        return Err(syn::Error::new_spanned(ty, "an attachment returns a state"));
    };
    let segment = path.path.segments.last().expect("result type");
    if segment.ident != "Result" {
        return Ok((**ty).clone());
    }
    let syn::PathArguments::AngleBracketed(arguments) = &segment.arguments else {
        return Err(syn::Error::new_spanned(
            ty,
            "an attachment returns Result<State, Error>",
        ));
    };
    let Some(syn::GenericArgument::Type(state)) = arguments.args.first() else {
        return Err(syn::Error::new_spanned(
            ty,
            "an attachment returns Result<State, Error>",
        ));
    };
    Ok(state.clone())
}
