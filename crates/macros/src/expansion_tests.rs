// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

use crate::choices::{self, kebab_case};
use crate::documentation::plain_text;
use crate::options;
use crate::or_compile_error;
use crate::parameter::inner_type;
use crate::task::expand;
use quote::quote;
use syn::Type;

#[test]
fn rejects_unsupported_signatures() {
    for source in [
        "async fn example() {}",
        "unsafe fn example() {}",
        "extern \"C\" fn example() {}",
        "fn example<T>() {}",
        "fn example() where (): Copy {}",
        "fn example(&self) {}",
        "fn example((first, second): (String, String)) {}",
        "fn example(value: &str) {}",
        "fn example(ref value: String) {}",
        "fn example(value @ _: String) {}",
        "fn example(#[bake(default = 1)] value: Option<usize>) {}",
        "fn example(#[bake(default = 1)] value: Vec<usize>) {}",
        "fn example(context: &mut Context, #[bake(context)] other: &mut Context) {}",
        "fn example(#[bake(unknown)] value: String) {}",
        "fn example(#[bake(default = 1, default = 2)] value: usize) {}",
        "fn example(#[bake(default)] value: usize) {}",
        "fn example(#[bake(default = let)] value: usize) {}",
        "fn example(#[bake(help)] value: String) {}",
        "fn example(#[bake(help = 42)] value: String) {}",
        "fn example(#[bake(input)] value: &Value) {}",
        "fn example(#[bake(input)] value: impl Serialize) {}",
        "fn example(#[bake(input)] value: _) {}",
        "fn example(#[bake(input)] first: Value, #[bake(input)] second: Value) {}",
        "fn example(#[bake(input)] first: Stream, #[bake(input)] second: Value) {}",
        "fn example(#[bake(input)] items: &Stream) {}",
        "fn example(#[bake(input, named)] items: Stream<Row>) {}",
        "fn example(#[bake(input, named)] value: Value) {}",
        "fn example(#[bake(positional)] value: String) {}",
        "fn example(#[bake(named, positional)] values: Vec<String>) {}",
        "fn example(#[bake(positional)] values: Vec<String>, name: String) {}",
        "fn example(#[bake(positional)] first: Vec<String>, #[bake(positional)] second: Vec<String>) {}",
        "fn example(#[bake(input, positional)] value: Value) {}",
        "fn example(#[bake(context, positional)] context: &mut Context) {}",
        "fn example(#[bake(flatten, help = \"Shared.\")] target: Target) {}",
        "fn example(#[bake(flatten, default = 1)] target: Target) {}",
        "fn example(#[bake(flatten, named)] target: Target) {}",
        "fn example(#[bake(flatten, positional)] targets: Vec<Target>) {}",
        "fn example(#[bake(flatten)] target: Option<Target>) {}",
        "fn example(#[bake(flatten)] targets: Vec<Target>) {}",
        "fn example(#[bake(flatten)] target: &Target) {}",
        "fn example(#[bake(input, flatten)] value: Value) {}",
        "fn example(#[bake(context, flatten)] context: &mut Context) {}",
        "fn example(#[bake(named)] help: String) {}",
        "fn example(help: Option<String>) {}",
        "fn example(#[bake(default = 1)] help: usize) {}",
        "fn example(#[bake(positional)] values: Vec<String>, #[bake(flatten)] target: Target, name: String) {}",
    ] {
        assert!(
            expand(quote!(), syn::parse_str(source).unwrap()).is_err(),
            "{source}"
        );
    }
}

#[test]
fn renamed_runtime_and_custom_task_name_expand() {
    let output = expand(
        quote!(name = "nested:example", runtime = ::renamed),
        syn::parse_quote! {
            /// Some helpful text.
            pub fn example(#[bake(default = "value")] name: String) -> Result<String> { Ok(name) }
        },
    )
    .unwrap()
    .to_string();
    assert!(output.contains("nested:example"));
    assert!(output.contains("renamed :: Task"));
    assert!(output.contains("Some helpful text."));
    assert!(output.contains("pub fn example_task"));
}

#[test]
fn rejects_unknown_task_options() {
    assert!(
        expand(
            quote!(unknown),
            syn::parse_quote!(
                fn example() {}
            )
        )
        .is_err()
    );
}

#[test]
fn reports_invalid_values_for_task_options() {
    let function: syn::ItemFn = syn::parse_quote!(
        fn example() {}
    );

    assert!(expand(quote!(name), function.clone()).is_err());
    assert!(expand(quote!(name = 42), function.clone()).is_err());
    assert!(expand(quote!(runtime), function.clone()).is_err());
    assert!(expand(quote!(runtime = 42), function).is_err());
}

#[test]
fn compile_error_adapter_preserves_successful_expansions() {
    let output = or_compile_error(expand(
        quote!(),
        syn::parse_quote!(
            fn example() -> Result<()> {
                Ok(())
            }
        ),
    ))
    .to_string();

    assert!(output.contains("example_task"));
    assert!(!output.contains("compile_error"));
}

#[test]
fn converts_expansion_errors_to_compile_errors() {
    let output = or_compile_error(expand(
        quote!(unknown),
        syn::parse_quote!(
            fn example() {}
        ),
    ))
    .to_string();

    assert!(output.contains("compile_error"));
    assert!(output.contains("expected name, runtime, output, text, or builtin"));
}

#[test]
fn parameter_options_preserve_other_attributes() {
    let output = expand(
        quote!(),
        syn::parse_quote! {
            fn example(#[allow(unused_variables)] value: String) {}
        },
    )
    .unwrap()
    .to_string();

    assert!(output.contains("allow (unused_variables)"));
}

#[test]
fn inner_type_rejects_unexpected_path_arguments() {
    let non_path: Type = syn::parse_quote!(&str);
    let empty_path = Type::Path(syn::TypePath {
        qself: None,
        path: syn::Path {
            leading_colon: None,
            segments: syn::punctuated::Punctuated::new(),
        },
    });
    let no_arguments: Type = syn::parse_quote!(Option);
    let multiple_arguments: Type = syn::parse_quote!(std::collections::HashMap<String, usize>);
    let non_type_argument: Type = syn::parse_quote!(Option<'static>);

    assert!(inner_type("Option", &non_path).is_none());
    assert!(inner_type("Option", &empty_path).is_none());
    assert!(inner_type("Option", &no_arguments).is_none());
    assert!(inner_type("HashMap", &multiple_arguments).is_none());
    assert!(inner_type("Option", &non_type_argument).is_none());
}

#[test]
fn output_and_previous_input_options_expand() {
    let output = expand(
        quote!(output),
        syn::parse_quote! {
            fn render(#[bake(input)] input: Value) -> Result<Value> { Ok(input) }
        },
    )
    .unwrap()
    .to_string();
    assert!(output.contains(". output ()"));
    assert!(output.contains("TASK_REGISTRATIONS"));
    assert!(output.contains("Input > :: from_context"));
    // Fallible streams of errors that keep their sources are the most
    // specific result kind.
    assert!(output.contains("SourcedStreamResult"));
    // Four references, one more than the deepest rule, so that it is tried
    // first.
    let compact: String = output.split_whitespace().collect();
    assert!(compact.contains("(&&&&::bake::__private::ResultOf::of(&__bake_output))"));
    // Only a task marked `text` has a text form.
    assert!(!output.contains("text_outcome"));
    let text = expand(
        quote!(text),
        syn::parse_quote! {
            fn report() -> Result<Report> { Ok(Report) }
        },
    )
    .unwrap()
    .to_string();
    assert!(text.contains("text_outcome"));
    let both = expand(
        quote!(output, text),
        syn::parse_quote! {
            fn render() -> Result<Value> { Ok(Value::Null) }
        },
    )
    .unwrap_err()
    .to_string();
    assert!(both.contains("cannot also be marked text"), "{both}");
    let twice = expand(
        quote!(text, text),
        syn::parse_quote! {
            fn render() -> Result<Value> { Ok(Value::Null) }
        },
    )
    .unwrap_err()
    .to_string();
    assert!(twice.contains("duplicate text option"), "{twice}");
    assert!(!output.contains("Parameter :: new"));
    // Whether the task reads a stream is the input type's to say.
    assert!(output.contains("READS_STREAM"));
    let streaming = expand(
        quote!(),
        syn::parse_quote! {
            fn keep(#[bake(input)] items: bake::Stream<Row>) -> Result<Vec<Row>> { items.collect() }
        },
    )
    .unwrap()
    .to_string();
    assert!(streaming.contains("from_context"));
    assert!(streaming.contains("reads_stream"));
    let plain = expand(
        quote!(),
        syn::parse_quote! { fn plain() -> Result<()> { Ok(()) } },
    )
    .unwrap()
    .to_string();
    assert!(!plain.contains("READS_STREAM"));
    assert!(
        expand(
            quote!(output, output),
            syn::parse_quote!(
                fn example() {}
            )
        )
        .is_err()
    );
}

#[test]
fn expands_optional_repeated_context_and_named_parameters() {
    let output = expand(
        quote!(builtin),
        syn::parse_quote! {
            #[cfg(unix)]
            /// Describe the generated task.
            fn example(
                #[bake(help = "An optional value.")] optional: Option<String>,
                #[bake(named, help = "Repeat this value.")] values: Vec<String>,
                #[bake(default = 7, named, help = "A numeric default.")] count: usize,
                #[bake(context)] context: &mut Context,
            ) -> Result<usize> {
                let _ = (optional, values, context);
                Ok(count)
            }
        },
    )
    .unwrap()
    .to_string();

    assert!(output.contains("cfg (unix)"));
    assert!(output.contains("optional ()"));
    assert!(output.contains("repeated ()"));
    assert!(output.contains("default (\"7\")"));
    assert!(output.contains("help (\"A numeric default.\")"));
    // A built-in is marked as one and is not registered for discovery.
    assert!(output.contains("__private :: builtin"));
    assert!(!output.contains("TASK_REGISTRATIONS"));
    assert!(output.contains("Describe the generated task."));
}

#[test]
fn expands_positional_variadic_arguments() {
    let output = expand(
        quote!(),
        syn::parse_quote! {
            fn example(#[bake(positional, help = "Input files.")] paths: Vec<String>) -> Result<Vec<String>> {
                Ok(paths)
            }
        },
    )
    .unwrap()
    .to_string();

    assert!(output.contains("variadic ()"));
    assert!(output.contains("repeated :: < String >"));
    assert!(output.contains("Input files."));
}

#[test]
fn expands_context_parameters_by_convention() {
    let output = expand(
        quote!(),
        syn::parse_quote! {
            fn example(context: &mut Context) -> Result<()> {
                let _ = context;
                Ok(())
            }
        },
    )
    .unwrap()
    .to_string();

    assert!(output.contains("__private :: task"));
    assert!(!output.contains("Parameter :: new"));

    let named_context = expand(
        quote!(),
        syn::parse_quote! {
            fn example(context: String) -> Result<()> {
                let _ = context;
                Ok(())
            }
        },
    )
    .unwrap()
    .to_string();
    assert!(named_context.contains("Parameter :: new :: < String >"));
}

#[test]
fn flattened_option_groups_expand_into_the_task() {
    let output = expand(
        quote!(),
        syn::parse_quote! {
            fn example(name: String, #[bake(flatten)] target: Target, #[bake(default = 6)] samples: usize) {}
        },
    )
    .unwrap()
    .to_string();
    assert!(output.contains("< Target as :: bake :: Options > :: parameters ()"));
    assert!(output.contains("< Target as :: bake :: Options > :: from_arguments"));
    let name = output.find("\"name\"").unwrap();
    let group = output.find(":: parameters ()").unwrap();
    let samples = output.find("\"samples\"").unwrap();
    assert!(name < group && group < samples, "{output}");
}

#[test]
fn rejects_unsupported_option_groups() {
    for source in [
        "struct Group<T> { value: T }",
        "struct Group where (): Copy { value: String }",
        "#[bake(flatten)] struct Group { value: String }",
        "enum Group { Value }",
        "struct Group(String);",
        "struct Group;",
        "struct Group { #[bake(positional)] values: Vec<String> }",
        "struct Group { #[bake(context)] context: Context }",
        "struct Group { #[bake(input)] value: Value }",
        "struct Group { value: &'static str }",
        "struct Group { #[bake(unknown)] value: String }",
        "struct Group { #[bake(default = 1)] values: Vec<usize> }",
        "struct Group { #[bake(flatten, help = \"Nested.\")] nested: Nested }",
        "#[bake(runtime)] struct Group { value: String }",
        "struct Group { help: String }",
        "#[bake(runtime = 42)] struct Group { value: String }",
    ] {
        assert!(
            options::expand(syn::parse_str(source).unwrap()).is_err(),
            "{source}"
        );
    }
}

#[test]
fn option_group_fields_are_named_options() {
    let output = options::expand(syn::parse_quote! {
        struct Group {
            #[bake(help = "Required.")]
            required: String,
            #[bake(default = "app")]
            package: String,
            #[bake(named)]
            explicit: String,
            output: Option<std::path::PathBuf>,
            cases: Vec<String>,
            r#type: String,
            #[bake(flatten)]
            nested: Nested,
        }
    })
    .unwrap()
    .to_string();
    assert!(output.contains("impl :: bake :: Options for Group"));
    assert!(output.contains(
        "Parameter :: new :: < String > (\"required\") . named () . help (\"Required.\")"
    ));
    assert!(output.contains(". default (\"\\\"app\\\"\")"));
    assert!(!output.contains(". default (\"\\\"app\\\"\") . named ()"));
    assert!(output.contains("(\"explicit\") . named ()"));
    assert!(output.contains("(\"type\")"));
    assert!(output.contains("< Nested as :: bake :: Options > :: from_arguments"));
}

#[test]
fn option_groups_must_be_structs_with_named_fields() {
    let failure = options::expand(syn::parse_quote!(
        struct Group(String);
    ))
    .unwrap_err()
    .to_string();
    assert!(failure.contains("option groups must be non-generic structs with named fields"));
}

#[test]
fn option_groups_use_a_renamed_runtime() {
    let output = options::expand(syn::parse_quote! {
        #[bake(runtime = ::renamed)]
        struct Group {
            value: String,
            #[bake(flatten)]
            nested: Nested,
        }
    })
    .unwrap()
    .to_string();
    assert!(output.contains("impl :: renamed :: Options for Group"));
    assert!(output.contains(":: renamed :: Parameter :: new"));
    assert!(output.contains("< Nested as :: renamed :: Options >"));
}

#[test]
fn a_positional_parameter_may_be_called_help() {
    let output = expand(
        quote!(),
        syn::parse_quote!(
            fn example(help: String) {}
        ),
    )
    .unwrap()
    .to_string();
    assert!(output.contains("Parameter :: new :: < String > (\"help\")"));
}

#[test]
fn the_adapter_calls_the_task_through_a_binding_made_before_its_parameters() {
    let output = expand(
        quote!(),
        syn::parse_quote!(
            fn count(count: usize) -> Result<usize> {
                Ok(count)
            }
        ),
    )
    .unwrap()
    .to_string();
    let binding = output.find("let __bake_function = count ;").unwrap();
    let parameter = output.find("let count : usize =").unwrap();
    let call = output.find("__bake_function (count)").unwrap();
    assert!(binding < parameter && parameter < call, "{output}");
}

#[test]
fn option_group_field_documentation_is_help() {
    let output = options::expand(syn::parse_quote! {
        struct Group {
            ///
            /// Package to measure,
            /// by name.
            ///
            /// More detail.
            package: String,
            /// Ignored in favour of `help`.
            #[bake(help = "Explicit.")]
            explicit: String,
            /// Documented nested group.
            #[bake(flatten)]
            nested: Nested,
            ///
            undocumented: String,
        }
    })
    .unwrap()
    .to_string();
    assert!(
        output.contains("(\"package\") . named () . help (\"Package to measure, by name.\")"),
        "{output}"
    );
    assert!(output.contains(". help (\"Explicit.\")"));
    assert!(!output.contains("Ignored"));
    assert!(!output.contains("Documented nested group"));
    assert!(
        output.contains("(\"undocumented\") . named () ,"),
        "{output}"
    );
}

#[test]
fn field_help_is_plain_text() {
    assert_eq!(
        plain_text("Write `--format` to [the file](https://example.com) or `stdout`."),
        "Write --format to the file or stdout."
    );
    assert_eq!(plain_text("An [unclosed link"), "An [unclosed link");
    assert_eq!(plain_text("A [label] alone"), "A [label] alone");
    assert_eq!(plain_text("[a](x) and [b](y"), "a and [b](y");
}

#[test]
fn choices_name_variants_in_kebab_case() {
    assert_eq!(kebab_case("Debug"), "debug");
    assert_eq!(kebab_case("ReleaseWithDebug"), "release-with-debug");
    assert_eq!(kebab_case("HttpServer"), "http-server");
    assert_eq!(kebab_case("HTTPServer"), "http-server");
    assert_eq!(kebab_case("Http2"), "http2");
    assert_eq!(kebab_case("Ipv4Address"), "ipv4-address");

    let output = choices::expand(syn::parse_quote! {
        #[bake(runtime = ::renamed)]
        enum Profile {
            Debug,
            #[bake(name = "rel")]
            Release,
        }
    })
    .unwrap()
    .to_string();
    assert!(
        output.contains("impl :: renamed :: Choices for Profile"),
        "{output}"
    );
    assert!(output.contains("& [\"debug\" , \"rel\"]"), "{output}");
    assert!(output.contains("use debug, or rel"), "{output}");

    let single = choices::expand(syn::parse_quote!(
        enum Only {
            One,
        }
    ))
    .unwrap()
    .to_string();
    assert!(single.contains("use one"), "{single}");
}

#[test]
fn rejects_unsupported_choices() {
    for source in [
        "enum Choice<T> { One(T) }",
        "enum Choice where (): Copy { One }",
        "struct Choice;",
        "enum Choice {}",
        "enum Choice { One(String) }",
        "enum Choice { Named { value: String } }",
        "#[bake(name = \"x\")] enum Choice { One }",
        "enum Choice { #[bake(help = \"x\")] One }",
        "enum Choice { #[bake(name = 1)] One }",
        "enum Choice { #[bake(name)] One }",
        "#[bake(runtime)] enum Choice { One }",
        "#[bake(runtime = 42)] enum Choice { One }",
        "enum Choice { One, #[bake(name = \"one\")] Other }",
    ] {
        assert!(
            choices::expand(syn::parse_str(source).unwrap()).is_err(),
            "{source}"
        );
    }
    assert!(
        choices::expand(syn::parse_quote!(
            struct Choice;
        ))
        .is_err()
    );
}
