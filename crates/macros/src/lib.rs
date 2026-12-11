// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

//! Compile ordinary Rust functions into explicit Bake task descriptors.
use proc_macro::TokenStream;
use quote::{ToTokens, format_ident, quote};
use syn::{
    Attribute, Data, DeriveInput, Expr, Fields, FnArg, ItemFn, LitStr, Pat, Path, Type,
    parse_macro_input,
};

/// Preserve a synchronous function and generate `function_task()` beside it.
/// Task functions return a Result whose successful value implements Serialize.
#[proc_macro_attribute]
pub fn task(attributes: TokenStream, input: TokenStream) -> TokenStream {
    let function = parse_macro_input!(input as ItemFn);
    expand_or_compile_error(attributes.into(), function).into()
}

fn expand_or_compile_error(
    attributes: proc_macro2::TokenStream,
    function: ItemFn,
) -> proc_macro2::TokenStream {
    match expand(attributes, function) {
        Ok(output) => output,
        Err(error) => error.into_compile_error(),
    }
}

#[derive(Default)]
struct ParameterOptions {
    default: Option<Expr>,
    named: bool,
    positional: bool,
    context: bool,
    input: bool,
    flatten: bool,
    help: Option<LitStr>,
}

/// The lines of an item's documentation comments, trimmed.
fn documentation(attributes: &[Attribute]) -> Vec<String> {
    let mut lines = Vec::new();
    for attribute in attributes {
        if attribute.path().is_ident("doc")
            && let syn::Meta::NameValue(value) = &attribute.meta
            && let Expr::Lit(value) = &value.value
            && let syn::Lit::Str(value) = &value.lit
        {
            lines.push(value.value().trim().to_owned());
        }
    }
    lines
}

/// The first paragraph of an item's documentation, on one line, as help.
fn documentation_help(attributes: &[Attribute]) -> Option<String> {
    let help = documentation(attributes)
        .into_iter()
        .skip_while(String::is_empty)
        .take_while(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    let help = plain_text(&help);
    (!help.is_empty()).then_some(help)
}

/// Documentation as plain text for help: `` `code` `` as `code`, and a link
/// `[text](url)` as its text.
fn plain_text(markdown: &str) -> String {
    let mut text = String::new();
    let mut rest = markdown;
    while let Some(start) = rest.find('[') {
        let link = rest[start..]
            .find("](")
            .map(|middle| start + middle)
            .and_then(|middle| rest[middle..].find(')').map(|end| (middle, middle + end)));
        let Some((middle, end)) = link else {
            break;
        };
        text.push_str(&rest[..start]);
        text.push_str(&rest[start + 1..middle]);
        rest = &rest[end + 1..];
    }
    text.push_str(rest);
    text.replace('`', "")
}

fn options(attributes: &mut Vec<Attribute>) -> syn::Result<ParameterOptions> {
    let mut options = ParameterOptions::default();
    let mut retained = Vec::new();
    for attribute in attributes.drain(..) {
        if !attribute.path().is_ident("bake") {
            retained.push(attribute);
            continue;
        }
        attribute.parse_nested_meta(|meta| {
            if meta.path.is_ident("default") {
                if options.default.is_some() {
                    return Err(meta.error("duplicate default"));
                }
                options.default = Some(meta.value()?.parse()?);
            } else if meta.path.is_ident("named") {
                options.named = true;
            } else if meta.path.is_ident("positional") {
                options.positional = true;
            } else if meta.path.is_ident("context") {
                options.context = true;
            } else if meta.path.is_ident("input") {
                options.input = true;
            } else if meta.path.is_ident("flatten") {
                options.flatten = true;
            } else if meta.path.is_ident("help") {
                options.help = Some(meta.value()?.parse()?);
            } else {
                return Err(meta.error(
                    "expected default, named, positional, context, input, flatten, or help",
                ));
            }
            Ok(())
        })?;
    }
    *attributes = retained;
    Ok(options)
}

fn inner_type<'a>(kind: &str, value: &'a Type) -> Option<&'a Type> {
    let Type::Path(path) = value else { return None };
    let segment = path.path.segments.last()?;
    if segment.ident != kind {
        return None;
    }
    let syn::PathArguments::AngleBracketed(arguments) = &segment.arguments else {
        return None;
    };
    if arguments.args.len() != 1 {
        return None;
    }
    let Some(argument) = arguments.args.first() else {
        unreachable!("the single generic argument was checked above")
    };
    match argument {
        syn::GenericArgument::Type(value) => Some(value),
        _ => None,
    }
}

fn expand(
    attributes: proc_macro2::TokenStream,
    mut function: ItemFn,
) -> syn::Result<proc_macro2::TokenStream> {
    use syn::parse::Parser;
    let mut name = None::<LitStr>;
    let mut handles_output = false;
    let mut output_option_seen = false;
    let mut builtin = false;
    let mut runtime: Path = syn::parse_quote!(::bake);
    let parser = syn::meta::parser(|meta| {
        if meta.path.is_ident("name") {
            name = Some(meta.value()?.parse()?);
        } else if meta.path.is_ident("runtime") {
            runtime = meta.value()?.parse()?;
        } else if meta.path.is_ident("output") {
            if output_option_seen {
                return Err(meta.error("duplicate output option"));
            }
            output_option_seen = true;
            handles_output = true;
        } else if meta.path.is_ident("builtin") {
            builtin = true;
        } else {
            return Err(meta.error("expected name, runtime, output, or builtin"));
        }
        Ok(())
    });
    parser.parse2(attributes)?;
    if function.sig.asyncness.is_some()
        || function.sig.unsafety.is_some()
        || function.sig.abi.is_some()
        || function.sig.variadic.is_some()
        || !function.sig.generics.params.is_empty()
        || function.sig.generics.where_clause.is_some()
    {
        return Err(syn::Error::new_spanned(
            &function.sig,
            "tasks must be safe, synchronous, non-generic Rust functions",
        ));
    }
    let function_name = &function.sig.ident;
    let descriptor_name = format_ident!("{}_task", function_name);
    let registration_name = format_ident!(
        "__BAKE_REGISTER_{}",
        function_name
            .to_string()
            .trim_start_matches("r#")
            .to_uppercase()
    );
    let infer_crate_namespace = name.is_none();
    let command_name = name.unwrap_or_else(|| {
        LitStr::new(
            function_name.to_string().trim_start_matches("r#"),
            function_name.span(),
        )
    });
    let visibility = &function.vis;
    let documentation = documentation(&function.attrs).join("\n");
    let conditional_attributes: Vec<_> = function
        .attrs
        .iter()
        .filter(|attribute| {
            attribute.path().is_ident("cfg") || attribute.path().is_ident("cfg_attr")
        })
        .cloned()
        .collect();
    let mut descriptors = Vec::new();
    let mut bindings = Vec::new();
    let mut call_arguments = Vec::new();
    let invocation_context =
        format_ident!("__bake_context", span = proc_macro2::Span::mixed_site());
    let invocation_arguments =
        format_ident!("__bake_arguments", span = proc_macro2::Span::mixed_site());
    let resolved_name = format_ident!("__BAKE_TASK_NAME", span = proc_macro2::Span::mixed_site());
    // Parameter locals take the parameters' own names, so that defaults can
    // refer to earlier parameters; one may also share the function's name.
    let task_function = format_ident!("__bake_function", span = proc_macro2::Span::mixed_site());
    let mut has_context = false;
    let mut has_input = false;
    let mut input_type: Option<Type> = None;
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
            ) || has_input
                || settings.default.is_some()
                || settings.named
                || settings.positional
                || settings.context
                || settings.flatten
                || settings.help.is_some()
            {
                return Err(syn::Error::new_spanned(
                    argument,
                    "use one owned #[bake(input)] parameter, such as bake::Value, a deserializable type, or bake::Stream<T>, without other options",
                ));
            }
            has_input = true;
            input_type = Some(parameter_type.clone());
            bindings.push(quote!(
                let #identifier: #parameter_type =
                    <#parameter_type as #runtime::__private::Input>::from_context(#invocation_context)?;
            ));
            call_arguments.push(quote!(#identifier));
            continue;
        }
        let is_context = settings.context
            || (parameter_name == "context" && matches!(parameter_type, Type::Reference(_)));
        if is_context {
            if has_context
                || settings.default.is_some()
                || settings.named
                || settings.positional
                || settings.help.is_some()
                || settings.input
                || settings.flatten
            {
                return Err(syn::Error::new_spanned(
                    argument,
                    "use one context parameter without argument options",
                ));
            }
            has_context = true;
            call_arguments.push(quote!(#invocation_context));
            continue;
        }
        let parsed = parameter(
            &parameter_name,
            parameter_type,
            settings,
            &runtime,
            &invocation_arguments,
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
        descriptors.push(parsed.descriptors);
        let value = parsed.value;
        bindings.push(quote!(let #identifier: #parameter_type = #value;));
        call_arguments.push(quote!(#identifier));
    }
    let parameters = parameter_list(&runtime, &descriptors);
    let task = quote! {
            #runtime::Task::new(#resolved_name, #documentation, #parameters, |#invocation_context, #invocation_arguments| {
                let #task_function = #function_name;
                #(#bindings)*
                let output = #task_function(#(#call_arguments),*).map_err(|error| {
                    #[allow(unused_imports)]
                    use #runtime::__private::{BakeKind as _, MessageKind as _, StdKind as _};
                    (&&&#runtime::__private::Kind::of(&error)).bake_error_kind().convert(error)
                })?;
                let text = {
                    #[allow(unused_imports)]
                    use #runtime::__private::{DataText as _, DisplayText as _, ValueText as _};
                    (&&&#runtime::__private::TextForm::of(&output)).bake_text_kind().text(&output)
                };
                #runtime::__private::set_text(#invocation_context, text);
                #[allow(unused_imports)]
                use #runtime::__private::{
                    ErrorStreamResult as _, MessageStreamResult as _, StreamResult as _, ValueResult as _,
                };
                (&&&&#runtime::__private::ResultOf::of(&output))
                    .bake_result_kind()
                    .finish(#invocation_context, output)
            })
    };
    let task = if handles_output {
        quote!(#task.handles_output())
    } else {
        task
    };
    // The input type says whether the task reads a stream unread.
    let generated_task = format_ident!("__bake_task", span = proc_macro2::Span::mixed_site());
    let task = match &input_type {
        Some(input_type) => quote!({
            let #generated_task = #task;
            if <#input_type as #runtime::__private::Input>::READS_STREAM {
                #runtime::__private::reads_stream(#generated_task)
            } else {
                #generated_task
            }
        }),
        None => task,
    };
    // A built-in task has its plain name and is not discovered: the registry
    // starts with it.
    if builtin {
        return Ok(quote! {
            #function

            #(#conditional_attributes)*
            #[doc = "Generated Bake task descriptor."]
            #visibility fn #descriptor_name() -> #runtime::Task {
                const #resolved_name: &str = #command_name;
                #runtime::__private::builtin(#task)
            }
        });
    }
    Ok(quote! {
        #function

        #(#conditional_attributes)*
        #[doc = "Generated Bake task descriptor."]
        #visibility fn #descriptor_name() -> #runtime::Task {
            const #resolved_name: &str = {
                const STORAGE: #runtime::__private::TaskName<{ module_path!().len() + #command_name.len() + 1 }> =
                    #runtime::__private::TaskName::new(
                        #command_name,
                        module_path!(),
                        #infer_crate_namespace && option_env!("CARGO_BIN_NAME").is_none(),
                    );
                match ::core::str::from_utf8(STORAGE.as_bytes()) {
                    Ok(name) => name,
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
    })
}

/// Where a parameter is declared. Option group fields are always named options.
#[derive(Clone, Copy, PartialEq)]
enum Declaration {
    Task,
    Group,
}

/// A task parameter or option group field, as the generated code describes and reads it.
struct ParsedParameter {
    /// An expression yielding the parameter's descriptors: one, or a flattened group's.
    descriptors: proc_macro2::TokenStream,
    /// An expression reading the parameter's value from the invocation's arguments.
    value: proc_macro2::TokenStream,
    /// Whether the parameter takes bare positional tokens.
    positional: bool,
    /// Whether the parameter is a positional variadic `Vec`.
    variadic: bool,
}

/// Describe one parameter, so that a task parameter and an option group field with the same type and options behave the same.
fn parameter(
    name: &str,
    parameter_type: &Type,
    settings: ParameterOptions,
    runtime: &Path,
    arguments: &proc_macro2::Ident,
    declaration: Declaration,
    declared: &dyn ToTokens,
) -> syn::Result<ParsedParameter> {
    if matches!(parameter_type, Type::Reference(_)) {
        return Err(syn::Error::new_spanned(
            parameter_type,
            "use owned task arguments such as String or PathBuf",
        ));
    }
    let optional_type = inner_type("Option", parameter_type);
    let repeated_type = inner_type("Vec", parameter_type);
    if settings.flatten {
        if settings.default.is_some()
            || settings.named
            || settings.positional
            || settings.help.is_some()
            || settings.context
            || settings.input
        {
            return Err(syn::Error::new_spanned(
                declared,
                "#[bake(flatten)] takes no other options",
            ));
        }
        if optional_type.is_some() || repeated_type.is_some() {
            return Err(syn::Error::new_spanned(
                parameter_type,
                "#[bake(flatten)] takes the option group type itself, not an Option or Vec of it",
            ));
        }
        return Ok(ParsedParameter {
            descriptors: quote!(<#parameter_type as #runtime::Options>::parameters()),
            value: quote!(<#parameter_type as #runtime::Options>::from_arguments(#arguments)?),
            positional: false,
            variadic: false,
        });
    }
    if declaration == Declaration::Group
        && (settings.positional || settings.context || settings.input)
    {
        return Err(syn::Error::new_spanned(
            declared,
            "option group fields cannot be positional, context, or input",
        ));
    }
    if settings.positional && repeated_type.is_none() {
        return Err(syn::Error::new_spanned(
            parameter_type,
            "#[bake(positional)] requires a Vec<T> parameter",
        ));
    }
    if settings.positional && settings.named {
        return Err(syn::Error::new_spanned(
            declared,
            "a positional variadic parameter cannot also be named",
        ));
    }
    if settings.default.is_some() && (optional_type.is_some() || repeated_type.is_some()) {
        return Err(syn::Error::new_spanned(
            parameter_type,
            "Option and Vec already default to None and empty; use a scalar for an explicit default",
        ));
    }
    let required_scalar =
        settings.default.is_none() && optional_type.is_none() && repeated_type.is_none();
    let named = settings.named || (declaration == Declaration::Group && required_scalar);
    let parsed_type = optional_type.or(repeated_type).unwrap_or(parameter_type);
    let mut descriptor = quote!(#runtime::Parameter::new::<#parsed_type>(#name));
    let value = if optional_type.is_some() {
        descriptor = quote!(#descriptor.named().optional());
        quote!(#arguments.optional::<#parsed_type>(#name)?)
    } else if repeated_type.is_some() {
        descriptor = if settings.positional {
            quote!(#descriptor.variadic())
        } else {
            quote!(#descriptor.repeated())
        };
        quote!(#arguments.repeated::<#parsed_type>(#name)?)
    } else if let Some(default) = &settings.default {
        // Token streams print paths spaced, as `Mode :: Fast`.
        let description = quote!(#default).to_string().replace(" :: ", "::");
        descriptor = quote!(#descriptor.default(#description));
        // String literals conveniently initialize String/PathBuf/custom types.
        // Other expressions retain the parameter's type inference (e.g. 1
        // for a usize) and must produce that parameter's type.
        let default = if matches!(default, Expr::Lit(value) if matches!(value.lit, syn::Lit::Str(_)))
        {
            quote!((#default).into())
        } else {
            quote!(#default)
        };
        quote!(#arguments.optional::<#parsed_type>(#name)?.unwrap_or_else(|| #default))
    } else {
        quote!(#arguments.required::<#parsed_type>(#name)?)
    };
    if named {
        descriptor = quote!(#descriptor.named());
    }
    if let Some(help) = settings.help {
        descriptor = quote!(#descriptor.help(#help));
    }
    let positional = settings.positional || (!named && required_scalar);
    if !positional && name == "help" {
        return Err(syn::Error::new_spanned(
            declared,
            "--help shows a task's help, so a named option cannot be called help",
        ));
    }
    // Record the values a type with a fixed set of names can take.
    let descriptor = quote!(#runtime::__private::with_choices(#descriptor, {
        #[allow(unused_imports)]
        use #runtime::__private::{HasChoices as _, NoChoices as _};
        (&&#runtime::__private::ChoicesOf::<#parsed_type>::new()).bake_choices()
    }));
    Ok(ParsedParameter {
        descriptors: quote!([#descriptor]),
        value,
        positional,
        variadic: settings.positional,
    })
}

/// Collect the parameters' descriptors in declaration order.
fn parameter_list(
    runtime: &Path,
    descriptors: &[proc_macro2::TokenStream],
) -> proc_macro2::TokenStream {
    quote!(::core::iter::empty::<#runtime::Parameter>()#(.chain(#descriptors))*.collect::<::std::vec::Vec<#runtime::Parameter>>())
}

/// Implement `bake::Options` for a struct whose named fields become named options of every task that flattens it with `#[bake(flatten)]`.
///
/// Fields take the same options as task parameters, except `positional`, `context`, and `input`: a scalar field without a default is a required named option. Use `#[bake(runtime = ::alias)]` on the struct if the core dependency was renamed from bake.
#[proc_macro_derive(Options, attributes(bake))]
pub fn options_group(input: TokenStream) -> TokenStream {
    let item = parse_macro_input!(input as DeriveInput);
    expand_options_or_compile_error(item).into()
}

fn expand_options_or_compile_error(item: DeriveInput) -> proc_macro2::TokenStream {
    match expand_options(item) {
        Ok(output) => output,
        Err(error) => error.into_compile_error(),
    }
}

fn expand_options(item: DeriveInput) -> syn::Result<proc_macro2::TokenStream> {
    const SHAPE: &str = "option groups must be non-generic structs with named fields";
    if !item.generics.params.is_empty() || item.generics.where_clause.is_some() {
        return Err(syn::Error::new_spanned(&item.generics, SHAPE));
    }
    let mut runtime: Path = syn::parse_quote!(::bake);
    for attribute in item
        .attrs
        .iter()
        .filter(|attribute| attribute.path().is_ident("bake"))
    {
        attribute.parse_nested_meta(|meta| {
            if meta.path.is_ident("runtime") {
                runtime = meta.value()?.parse()?;
                Ok(())
            } else {
                Err(meta.error("expected runtime; other options belong on fields"))
            }
        })?;
    }
    let Data::Struct(data) = &item.data else {
        return Err(syn::Error::new_spanned(&item.ident, SHAPE));
    };
    let Fields::Named(fields) = &data.fields else {
        return Err(syn::Error::new_spanned(&item.ident, SHAPE));
    };
    let arguments = format_ident!("__bake_arguments", span = proc_macro2::Span::mixed_site());
    let mut descriptors = Vec::new();
    let mut values = Vec::new();
    for field in &fields.named {
        let Some(identifier) = &field.ident else {
            unreachable!("fields of a struct with named fields have names")
        };
        let name = identifier.to_string().trim_start_matches("r#").to_owned();
        let mut settings = options(&mut field.attrs.clone())?;
        // A field's documentation is its help, unless `help` gives other text.
        if settings.help.is_none() && !settings.flatten {
            settings.help = documentation_help(&field.attrs)
                .map(|help| LitStr::new(&help, proc_macro2::Span::call_site()));
        }
        let parsed = parameter(
            &name,
            &field.ty,
            settings,
            &runtime,
            &arguments,
            Declaration::Group,
            field,
        )?;
        descriptors.push(parsed.descriptors);
        let value = parsed.value;
        values.push(quote!(#identifier: #value));
    }
    let group = &item.ident;
    let parameters = parameter_list(&runtime, &descriptors);
    Ok(quote! {
        impl #runtime::Options for #group {
            fn parameters() -> ::std::vec::Vec<#runtime::Parameter> {
                #parameters
            }

            fn from_arguments(#arguments: &#runtime::Arguments) -> #runtime::Result<Self> {
                ::core::result::Result::Ok(Self { #(#values),* })
            }
        }
    })
}

/// Implement `bake::Choices`, `FromStr`, and `Display` for an enum whose
/// variants have no fields, naming each value after its variant in kebab case,
/// so the enum can be a task parameter whose help lists its values.
///
/// `#[bake(name = "...")]` on a variant gives it another name, and
/// `#[bake(runtime = ::alias)]` on the enum names a renamed core dependency.
#[proc_macro_derive(Choices, attributes(bake))]
pub fn choices(input: TokenStream) -> TokenStream {
    let item = parse_macro_input!(input as DeriveInput);
    expand_choices_or_compile_error(item).into()
}

fn expand_choices_or_compile_error(item: DeriveInput) -> proc_macro2::TokenStream {
    match expand_choices(item) {
        Ok(output) => output,
        Err(error) => error.into_compile_error(),
    }
}

fn expand_choices(item: DeriveInput) -> syn::Result<proc_macro2::TokenStream> {
    const SHAPE: &str = "choices must be a non-generic enum whose variants have no fields";
    if !item.generics.params.is_empty() || item.generics.where_clause.is_some() {
        return Err(syn::Error::new_spanned(&item.generics, SHAPE));
    }
    let mut runtime: Path = syn::parse_quote!(::bake);
    for attribute in item
        .attrs
        .iter()
        .filter(|attribute| attribute.path().is_ident("bake"))
    {
        attribute.parse_nested_meta(|meta| {
            if meta.path.is_ident("runtime") {
                runtime = meta.value()?.parse()?;
                Ok(())
            } else {
                Err(meta.error("expected runtime; names belong on variants"))
            }
        })?;
    }
    let Data::Enum(data) = &item.data else {
        return Err(syn::Error::new_spanned(&item.ident, SHAPE));
    };
    if data.variants.is_empty() {
        return Err(syn::Error::new_spanned(
            &item.ident,
            "choices need at least one variant",
        ));
    }
    let mut variants = Vec::new();
    let mut names = Vec::new();
    for variant in &data.variants {
        if !matches!(variant.fields, Fields::Unit) {
            return Err(syn::Error::new_spanned(variant, SHAPE));
        }
        let mut name = None;
        for attribute in variant
            .attrs
            .iter()
            .filter(|attribute| attribute.path().is_ident("bake"))
        {
            attribute.parse_nested_meta(|meta| {
                if meta.path.is_ident("name") {
                    let value: LitStr = meta.value()?.parse()?;
                    name = Some(value.value());
                    Ok(())
                } else {
                    Err(meta.error("expected name"))
                }
            })?;
        }
        let name = name.unwrap_or_else(|| kebab_case(&variant.ident.to_string()));
        if names.contains(&name) {
            return Err(syn::Error::new_spanned(
                variant,
                format!("duplicate choice {name:?}"),
            ));
        }
        variants.push(&variant.ident);
        names.push(name);
    }
    let expected = match names.as_slice() {
        [only] => only.clone(),
        [rest @ .., last] => format!("{}, or {last}", rest.join(", ")),
        [] => unreachable!("checked above"),
    };
    let message = format!("use {expected}");
    let enumeration = &item.ident;
    Ok(quote! {
        impl #runtime::Choices for #enumeration {
            fn choices() -> &'static [&'static str] {
                &[#(#names),*]
            }
        }

        impl ::core::str::FromStr for #enumeration {
            type Err = #runtime::Error;

            fn from_str(value: &str) -> #runtime::Result<Self> {
                match value {
                    #(#names => ::core::result::Result::Ok(Self::#variants),)*
                    _ => ::core::result::Result::Err(#runtime::Error::new(::std::format!(
                        "unknown value {value:?}; {}",
                        #message
                    ))),
                }
            }
        }

        impl ::core::fmt::Display for #enumeration {
            fn fmt(&self, formatter: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
                formatter.write_str(match self {
                    #(Self::#variants => #names,)*
                })
            }
        }
    })
}

/// A variant name in kebab case: `ReleaseWithDebug` is `release-with-debug`,
/// and `HttpServer` or `HTTPServer` is `http-server`.
fn kebab_case(name: &str) -> String {
    let characters: Vec<char> = name.chars().collect();
    let mut kebab = String::new();
    for (index, character) in characters.iter().enumerate() {
        if character.is_uppercase() && index > 0 {
            let previous = characters[index - 1];
            let next_lowercase = characters
                .get(index + 1)
                .is_some_and(|next| next.is_lowercase());
            if previous.is_lowercase()
                || previous.is_ascii_digit()
                || (previous.is_uppercase() && next_lowercase)
            {
                kebab.push('-');
            }
        }
        kebab.extend(character.to_lowercase());
    }
    kebab
}

#[cfg(test)]
mod expansion_tests;
