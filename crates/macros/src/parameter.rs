// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

use quote::{ToTokens, quote};
use syn::{Attribute, Expr, LitStr, Path, Type};

/// The `#[bake(...)]` options of a task parameter or option group field.
#[derive(Default)]
pub(crate) struct ParameterOptions {
    pub(crate) default: Option<Expr>,
    pub(crate) named: bool,
    pub(crate) positional: bool,
    pub(crate) context: bool,
    pub(crate) input: bool,
    pub(crate) flatten: bool,
    pub(crate) help: Option<LitStr>,
}

impl ParameterOptions {
    /// How many options are set: `context`, `input`, and `flatten` each take
    /// no others.
    pub(crate) fn count(&self) -> usize {
        [
            self.default.is_some(),
            self.named,
            self.positional,
            self.context,
            self.input,
            self.flatten,
            self.help.is_some(),
        ]
        .into_iter()
        .filter(|&set| set)
        .count()
    }
}

/// Take a parameter's `#[bake(...)]` attributes, leaving its others.
pub(crate) fn options(attributes: &mut Vec<Attribute>) -> syn::Result<ParameterOptions> {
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

/// The type argument of `kind<T>`, such as `T` in `Option<T>`.
pub(crate) fn inner_type<'a>(kind: &str, value: &'a Type) -> Option<&'a Type> {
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

/// Where a parameter is declared. Option group fields are always named options.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Declaration {
    Task,
    Group,
}

/// A task parameter or option group field, as the generated code describes and reads it.
pub(crate) struct ParsedParameter {
    /// An expression yielding the parameter's descriptors: one, or a flattened group's.
    pub(crate) descriptors: proc_macro2::TokenStream,
    /// An expression reading the parameter's value from the invocation's arguments.
    pub(crate) value: proc_macro2::TokenStream,
    /// Whether the parameter takes bare positional tokens.
    pub(crate) positional: bool,
    /// Whether the parameter is a positional variadic `Vec`.
    pub(crate) variadic: bool,
}

/// Describe one parameter, so that a task parameter and an option group field with the same type and options behave the same.
pub(crate) fn parameter(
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
        if settings.count() > 1 {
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
pub(crate) fn parameter_list(
    runtime: &Path,
    descriptors: &[proc_macro2::TokenStream],
) -> proc_macro2::TokenStream {
    quote!(::core::iter::empty::<#runtime::Parameter>()#(.chain(#descriptors))*.collect::<::std::vec::Vec<#runtime::Parameter>>())
}
