// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

use crate::documentation::documentation;
use crate::parameter::{Declaration, options, parameter, parameter_list};
use proc_macro2::{Ident, Span, TokenStream};
use quote::{format_ident, quote, quote_spanned};
use syn::spanned::Spanned;
use syn::{FnArg, ItemFn, LitStr, Pat, Path, Type};

/// The options of `#[bake::task(...)]`.
struct TaskOptions {
    /// The task's name, instead of the function's.
    name: Option<LitStr>,
    /// The core crate's path, if it was renamed from `bake`.
    runtime: Path,
    /// Whether the task is an output task.
    output: bool,
    /// Where `text` marks the result's `Display` output as its text form.
    text: Option<Span>,
    /// Whether the task is one of Bake's own.
    builtin: bool,
}

impl TaskOptions {
    fn parse(attributes: TokenStream) -> syn::Result<Self> {
        use syn::parse::Parser;
        let mut options = Self {
            name: None,
            runtime: syn::parse_quote!(::bake),
            output: false,
            text: None,
            builtin: false,
        };
        let parser = syn::meta::parser(|meta| {
            if meta.path.is_ident("name") {
                options.name = Some(meta.value()?.parse()?);
            } else if meta.path.is_ident("runtime") {
                options.runtime = meta.value()?.parse()?;
            } else if meta.path.is_ident("output") {
                if options.output {
                    return Err(meta.error("duplicate output option"));
                }
                options.output = true;
            } else if meta.path.is_ident("text") {
                if options.text.is_some() {
                    return Err(meta.error("duplicate text option"));
                }
                options.text = Some(meta.path.span());
            } else if meta.path.is_ident("builtin") {
                options.builtin = true;
            } else {
                return Err(meta.error("expected name, runtime, output, text, or builtin"));
            }
            Ok(())
        });
        parser.parse2(attributes)?;
        if let Some(text) = options.text
            && options.output
        {
            return Err(syn::Error::new(
                text,
                "an output task's text form is its input's, so it cannot also be marked text",
            ));
        }
        Ok(options)
    }
}

/// The generated code's local names. They are hygienic, so a parameter may
/// take any name, even the function's, and defaults can refer to earlier
/// parameters by theirs; and they are unlike any name a project would give
/// an item, which a local binding cannot shadow.
struct Locals {
    context: Ident,
    arguments: Ident,
    function: Ident,
    output: Ident,
    rule: Ident,
    error: Ident,
    name: Ident,
    resolved: Ident,
    task: Ident,
}

impl Locals {
    fn new() -> Self {
        let local = |name| Ident::new(name, Span::mixed_site());
        Self {
            context: local("__bake_context"),
            arguments: local("__bake_arguments"),
            function: local("__bake_function"),
            output: local("__bake_output"),
            rule: local("__bake_rule"),
            error: local("__bake_error"),
            name: local("__BAKE_TASK_NAME"),
            resolved: local("__bake_name"),
            task: local("__bake_task"),
        }
    }
}

/// How the generated adapter describes and reads the function's parameters.
#[derive(Default)]
struct Parameters {
    /// Expressions yielding the parameters' descriptors.
    descriptors: Vec<TokenStream>,
    /// Statements reading each parameter's value.
    bindings: Vec<TokenStream>,
    /// The function's arguments.
    call_arguments: Vec<TokenStream>,
    /// The `#[bake(input)]` parameter's type.
    input_type: Option<Type>,
}

/// Generate a task function's descriptor, `function_task()`, and unless it
/// is built in, its registration for discovery.
pub(crate) fn expand(attributes: TokenStream, mut function: ItemFn) -> syn::Result<TokenStream> {
    let options = TaskOptions::parse(attributes)?;
    let signature = &function.sig;
    if signature.asyncness.is_some()
        || signature.unsafety.is_some()
        || signature.abi.is_some()
        || signature.variadic.is_some()
        || !signature.generics.params.is_empty()
        || signature.generics.where_clause.is_some()
    {
        return Err(syn::Error::new_spanned(
            signature,
            "tasks must be safe, synchronous, non-generic Rust functions",
        ));
    }
    let locals = Locals::new();
    let parameters = parameters(&mut function, &options.runtime, &locals)?;
    let task = task(&function, &options, &parameters, &locals);
    let descriptor = descriptor(&function, options, task, &locals);
    Ok(quote! {
        #function

        #descriptor
    })
}

/// Read the function's parameters, removing their `#[bake(...)]` attributes.
fn parameters(function: &mut ItemFn, runtime: &Path, locals: &Locals) -> syn::Result<Parameters> {
    let Locals {
        context, arguments, ..
    } = locals;
    let mut parameters = Parameters::default();
    let mut has_context = false;
    let mut has_positional_variadic = false;
    for input in &mut function.sig.inputs {
        let FnArg::Typed(argument) = input else {
            return Err(syn::Error::new_spanned(
                input,
                "task methods with self are not supported",
            ));
        };
        let Pat::Ident(pattern) = argument.pat.as_ref() else {
            return Err(syn::Error::new_spanned(
                &argument.pat,
                "task parameters must have simple names",
            ));
        };
        if pattern.by_ref.is_some() || pattern.subpat.is_some() {
            return Err(syn::Error::new_spanned(
                pattern,
                "task parameters must have simple names",
            ));
        }
        let identifier = &pattern.ident;
        let parameter_name = identifier.to_string().trim_start_matches("r#").to_owned();
        let settings = options(&mut argument.attrs)?;
        let parameter_type = argument.ty.as_ref();
        if settings.input {
            if matches!(
                parameter_type,
                Type::Reference(_) | Type::ImplTrait(_) | Type::Infer(_)
            ) || parameters.input_type.is_some()
                || settings.count() > 1
            {
                return Err(syn::Error::new_spanned(
                    argument,
                    "use one owned #[bake(input)] parameter, such as bake::Value, a deserializable type, or bake::Stream<T>, without other options",
                ));
            }
            parameters.input_type = Some(parameter_type.clone());
            parameters.bindings.push(quote!(
                let #identifier: #parameter_type =
                    <#parameter_type as #runtime::__private::Input>::from_context(#context)?;
            ));
            parameters.call_arguments.push(quote!(#identifier));
            continue;
        }
        let is_context = settings.context
            || (parameter_name == "context" && matches!(parameter_type, Type::Reference(_)));
        if is_context {
            if has_context || settings.count() > usize::from(settings.context) {
                return Err(syn::Error::new_spanned(
                    argument,
                    "use one context parameter without argument options",
                ));
            }
            has_context = true;
            parameters.call_arguments.push(quote!(#context));
            continue;
        }
        let parsed = parameter(
            &parameter_name,
            parameter_type,
            settings,
            runtime,
            arguments,
            Declaration::Task,
            &*argument,
        )?;
        if has_positional_variadic && parsed.positional {
            return Err(syn::Error::new_spanned(
                argument,
                "a positional variadic parameter must be the last positional argument",
            ));
        }
        if parsed.variadic {
            has_positional_variadic = true;
        }
        parameters.descriptors.push(parsed.descriptors);
        let value = parsed.value;
        parameters
            .bindings
            .push(quote!(let #identifier: #parameter_type = #value;));
        parameters.call_arguments.push(quote!(#identifier));
    }
    Ok(parameters)
}

/// An expression for the task: its description, and the adapter that reads
/// its arguments and input, calls the function, and hands on its result.
fn task(
    function: &ItemFn,
    options: &TaskOptions,
    parameters: &Parameters,
    locals: &Locals,
) -> TokenStream {
    let runtime = &options.runtime;
    let Locals {
        context,
        arguments,
        function: task_function,
        output,
        rule,
        error,
        name,
        task: generated_task,
        ..
    } = locals;
    let function_name = &function.sig.ident;
    let documentation = documentation(&function.attrs).join("\n");
    let parameter_list = parameter_list(runtime, &parameters.descriptors);
    let Parameters {
        bindings,
        call_arguments,
        ..
    } = parameters;
    // An error about the result, or the task's error, is reported at the
    // return type, and one about a text form at `text`: the generated code
    // that needs it is located there, keeping its locals' hygiene.
    let at = |local: &Ident, span: Span| {
        let mut local = local.clone();
        local.set_span(local.span().located_at(span));
        local
    };
    let return_type = match &function.sig.output {
        syn::ReturnType::Type(_, result) => result.span(),
        syn::ReturnType::Default => function.sig.span(),
    };
    let (error_rule, task_error) = (at(rule, return_type), at(error, return_type));
    let convert = quote_spanned!(error_rule.span()=> #error_rule.convert(#task_error));
    let (result, rule) = match options.text {
        Some(text) => (at(output, text), at(rule, text)),
        None => (at(output, return_type), at(rule, return_type)),
    };
    // A task marked `text` gives its value's `Display` output as its text
    // form.
    let call = match options.text {
        Some(_) => quote_spanned!(rule.span()=> #runtime::__private::text_outcome(#rule, #result)),
        None => quote_spanned!(rule.span()=> #rule.outcome(#result)),
    };
    let mut task = quote! {
            #runtime::__private::task(#name, #documentation, #parameter_list, |#context, #arguments| {
                let #task_function = #function_name;
                #(#bindings)*
                let #output = #task_function(#(#call_arguments),*).map_err(|#error| {
                    #[allow(unused_imports)]
                    use #runtime::__private::{MessageKind as _, SourcedKind as _};
                    let #error_rule = (&&#runtime::__private::Kind::of(&#error)).bake_error_kind();
                    #convert
                })?;
                #[allow(unused_imports)]
                use #runtime::__private::{
                    MessageStreamResult as _, OutcomeResult as _, SourcedStreamResult as _,
                    StreamResult as _, ValueResult as _,
                };
                let #rule = (&&&&#runtime::__private::ResultOf::of(&#output)).bake_result_kind();
                #call
            })
    };
    if options.output {
        task = quote!(#task.output());
    }
    // The input type says whether the task reads a stream unread.
    if let Some(input_type) = &parameters.input_type {
        task = quote!({
            let #generated_task = #task;
            if <#input_type as #runtime::__private::Input>::READS_STREAM {
                #runtime::__private::reads_stream(#generated_task)
            } else {
                #generated_task
            }
        });
    }
    task
}

/// The descriptor function, which names the task, and unless it is built in,
/// its registration for discovery.
fn descriptor(
    function: &ItemFn,
    options: TaskOptions,
    task: TokenStream,
    locals: &Locals,
) -> TokenStream {
    let runtime = &options.runtime;
    let Locals { name, resolved, .. } = locals;
    let function_name = &function.sig.ident;
    let bare_name = function_name
        .to_string()
        .trim_start_matches("r#")
        .to_owned();
    let descriptor_name = format_ident!("{}_task", function_name);
    let visibility = &function.vis;
    let conditional_attributes: Vec<_> = function
        .attrs
        .iter()
        .filter(|attribute| {
            attribute.path().is_ident("cfg") || attribute.path().is_ident("cfg_attr")
        })
        .collect();
    let infer_crate_namespace = options.name.is_none();
    let command_name = options
        .name
        .unwrap_or_else(|| LitStr::new(&bare_name, function_name.span()));
    // A built-in task has its plain name and is not discovered: the registry
    // starts with it.
    if options.builtin {
        return quote! {
            #(#conditional_attributes)*
            #[doc = "Generated Bake task descriptor."]
            #visibility fn #descriptor_name() -> #runtime::Task {
                const #name: &str = #command_name;
                #runtime::__private::builtin(#task)
            }
        };
    }
    let registration_name = format_ident!("__BAKE_REGISTER_{}", bare_name.to_uppercase());
    quote! {
        #(#conditional_attributes)*
        #[doc = "Generated Bake task descriptor."]
        #visibility fn #descriptor_name() -> #runtime::Task {
            const #name: &str = {
                const STORAGE: #runtime::__private::TaskName<{ module_path!().len() + #command_name.len() + 1 }> =
                    #runtime::__private::TaskName::new(
                        #command_name,
                        module_path!(),
                        #infer_crate_namespace && option_env!("CARGO_BIN_NAME").is_none(),
                    );
                match ::core::str::from_utf8(STORAGE.as_bytes()) {
                    Ok(#resolved) => #resolved,
                    Err(_) => panic!("task name must remain valid UTF-8"),
                }
            };
            #task
        }

        #(#conditional_attributes)*
        #[doc(hidden)]
        #[#runtime::__private::linkme::distributed_slice(#runtime::__private::TASK_REGISTRATIONS)]
        #[linkme(crate = #runtime::__private::linkme)]
        static #registration_name: #runtime::__private::TaskRegistration =
            #runtime::__private::TaskRegistration {
                factory: #descriptor_name,
            };
    }
}
