// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

use bake::{Context, Error, Parameter, Registry, Result, Task, Value};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

#[bake::task]
fn greet(
    name: String,
    #[bake(default = false)] excited: bool,
    #[bake(default = 1)] repeat: usize,
) -> Result<String> {
    Ok(format!("{name}{}", if excited { "!" } else { "." }).repeat(repeat))
}

#[bake::task]
fn options(
    output: Option<PathBuf>,
    labels: Vec<String>,
    #[bake(default = "releases.md")] release_path: PathBuf,
) -> Result<Value> {
    bake::value((output, labels, release_path))
}

#[bake::task]
fn collect_files(
    #[bake(positional, help = "Files to collect.")] files: Vec<String>,
    #[bake(default = false)] recursive: bool,
) -> Result<Value> {
    bake::value((files, recursive))
}

#[bake::task]
fn add(left: i64, right: i64) -> Result<i64> {
    Ok(left + right)
}

#[bake::task]
fn previous(context: &mut Context) -> Result<Value> {
    // A task that does not read a stream receives the previous result whole.
    Ok(context.previous().unwrap().clone())
}

#[bake::task]
fn remember(context: &mut Context, value: usize) -> Result<()> {
    context.insert(value);
    Ok(())
}

#[bake::task]
fn increment(#[bake(context)] execution: &mut Context) -> Result<usize> {
    let value = execution
        .get_mut::<usize>()
        .ok_or_else(|| Error::new("no remembered value"))?;
    *value += 1;
    Ok(*value)
}

#[bake::task]
fn nested(context: &mut Context) -> Result<Value> {
    context.call("add", &["10", "20"])?;
    context.call("previous", &[])
}

#[bake::task]
fn recurse(context: &mut Context) -> Result<Value> {
    context.call("recurse", &[])
}

#[bake::task]
fn required(#[bake(named, help = "A required named argument.")] message: String) -> Result<String> {
    Ok(message)
}

#[bake::task]
fn fail() -> Result<()> {
    Err(Error::new("intentional failure"))
}

#[bake::task(name = "optional:hook")]
fn optional_hook(value: String) -> Result<String> {
    Ok(format!("hook:{value}"))
}

#[bake::task(name = "optional:failure")]
fn failing_optional_hook() -> Result<()> {
    Err(Error::new("hook failure"))
}

#[derive(Debug)]
struct MissingTool {
    build: std::io::Error,
}

impl std::fmt::Display for MissingTool {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("valgrind not found")
    }
}

impl std::error::Error for MissingTool {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.build)
    }
}

#[bake::task]
fn typed_failure() -> std::result::Result<(), MissingTool> {
    Err(MissingTool {
        build: std::io::Error::other("tec build failed"),
    })
}

#[bake::task]
fn message_failure() -> std::result::Result<(), String> {
    Err("plain message".to_owned())
}

/// Not `Send`, so it is reported by its message.
#[derive(Debug)]
struct LocalFailure(std::rc::Rc<str>);

impl std::fmt::Display for LocalFailure {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl std::error::Error for LocalFailure {}

#[bake::task]
fn local_failure() -> std::result::Result<(), LocalFailure> {
    Err(LocalFailure("local message".into()))
}

static CALLS: AtomicUsize = AtomicUsize::new(0);
#[bake::task]
fn effect() -> Result<()> {
    CALLS.fetch_add(1, Ordering::SeqCst);
    Ok(())
}

#[bake::task]
fn r#type(__bake_arguments: String, __bake_context: String) -> Result<String> {
    Ok(format!("{__bake_arguments}:{__bake_context}"))
}

#[bake::task]
fn values() -> Result<Vec<usize>> {
    Ok(vec![3, 5, 8])
}

/// Options shared by the measurement tasks.
#[derive(bake::Options)]
struct Target {
    #[bake(default = "app", help = "Package to measure.")]
    package: String,
    #[bake(help = "Cases to measure; repeat for more than one.")]
    cases: Vec<String>,
    /// Where to write the measurement.
    ///
    /// Further detail stays in the Rust documentation.
    output: Option<PathBuf>,
    #[bake(default = false)]
    verbose: bool,
    #[bake(flatten)]
    environment: Environment,
}

/// A nested group whose scalar field is a required named option.
#[derive(bake::Options)]
struct Environment {
    #[bake(help = "Build profile to measure.")]
    profile: String,
}

/// Measure a target.
#[bake::task]
fn measure(
    name: String,
    #[bake(flatten)] target: Target,
    #[bake(default = 6)] samples: usize,
) -> Result<Value> {
    bake::value((
        name,
        target.package,
        target.cases,
        target.output,
        target.verbose,
        target.environment.profile,
        samples,
    ))
}

/// A group whose `profile` option clashes with the one `Target` flattens.
#[derive(bake::Options)]
struct Profile {
    #[bake(default = "release")]
    profile: String,
}

#[bake::task]
fn clashing_groups(
    #[bake(flatten)] target: Target,
    #[bake(flatten)] profile: Profile,
) -> Result<String> {
    Ok(format!(
        "{} {}",
        target.environment.profile, profile.profile
    ))
}

/// Collect files for a target, then let a following task run.
#[bake::task]
fn collect_target(
    kind: String,
    #[bake(flatten)] target: Target,
    #[bake(positional)] files: Vec<String>,
) -> Result<Value> {
    bake::value((kind, target.package, target.environment.profile, files))
}

#[bake::task]
fn clashing(#[bake(flatten)] target: Target, package: String) -> Result<String> {
    Ok(format!("{} {package}", target.package))
}

/// A parameter may share its task function's name.
#[bake::task]
fn count(count: usize, #[bake(default = count + 1)] next: usize) -> Result<Vec<usize>> {
    Ok(vec![count, next])
}

/// An option group whose natural name is the task's.
#[derive(bake::Options)]
struct Full {
    #[bake(default = 2)]
    depth: usize,
}

#[bake::task]
fn full(#[bake(flatten)] full: Full) -> Result<usize> {
    Ok(full.depth)
}

/// A build profile: one of a fixed set of names.
#[derive(bake::Choices, Debug)]
enum BuildProfile {
    Debug,
    ReleaseWithDebug,
}

#[bake::task]
fn build(
    profile: BuildProfile,
    #[bake(default = BuildProfile::Debug)] fallback: BuildProfile,
) -> Result<String> {
    Ok(format!("{profile} {fallback:?}"))
}

static ROWS_READ: AtomicUsize = AtomicUsize::new(0);

#[derive(serde::Serialize)]
struct Row {
    index: usize,
    name: String,
}

#[derive(serde::Deserialize, serde::Serialize)]
struct Event {
    level: String,
    message: String,
}

/// Keep a stream's error events, reading it item by item and passing on its
/// errors.
#[bake::task]
fn errors(
    #[bake(input)] events: bake::Stream<Event>,
) -> Result<impl Iterator<Item = Result<Event>>> {
    Ok(events.filter(|event| event.as_ref().map_or(true, |event| event.level == "error")))
}

/// The first `count` items of a stream, without reading the rest.
#[bake::task]
fn first(#[bake(input)] items: bake::Stream, count: usize) -> Result<Vec<Value>> {
    items.take(count).collect()
}

/// Tasks in a module with items named like the generated code's locals,
/// which its own local bindings must neither resolve to nor shadow.
#[allow(dead_code, non_upper_case_globals)]
mod hygiene {
    static task: u8 = 0;
    static output: u8 = 0;
    static error: u8 = 0;
    static name: u8 = 0;

    /// A project's own output task that passes the result on through
    /// another task called from Rust.
    #[bake::task(output)]
    pub fn relay(context: &mut bake::Context) -> bake::Result<bake::Value> {
        context.call("pass", &[])
    }

    /// A project's own output task, counting the items of the result.
    #[bake::task(output)]
    pub fn tally(#[bake(input)] numbers: Vec<u64>) -> bake::Result<usize> {
        Ok(numbers.len())
    }
}

#[derive(serde::Deserialize)]
struct Plan {
    tag: String,
    packages: Vec<String>,
}

/// Describe a plan given as the previous result.
#[bake::task]
fn describe(#[bake(input)] plan: Plan) -> Result<String> {
    Ok(format!("{} ({})", plan.tag, plan.packages.join(", ")))
}

/// Double a number given as the previous result, if there is one.
#[bake::task]
fn double(#[bake(input)] number: Option<u64>) -> Result<Option<u64>> {
    Ok(number.map(|number| number * 2))
}

/// Strings, read item by item through an alias of `bake::Stream`.
type Words = bake::Stream<String>;

/// Join a stream of strings with spaces.
#[bake::task]
fn join(#[bake(input)] words: Words) -> Result<String> {
    words
        .collect::<Result<Vec<_>>>()
        .map(|words| words.join(" "))
}

/// Describe what a task reading a stream sees of the previous result, and
/// what a task it calls that takes its input whole receives.
#[bake::task]
fn peek(context: &mut Context, #[bake(input)] _items: bake::Stream) -> Result<Value> {
    let nested = |context: &mut Context, task: &str, arguments: &[&str]| {
        context
            .call(task, arguments)
            .map_err(|error| error.to_string())
            .err()
    };
    Ok(serde_json::json!({
        "previous": context.previous(),
        "whole": nested(context, "double", &[]),
        "stream": nested(context, "first", &["1"]),
        "output": nested(context, "output:json", &[]),
        "null": nested(context, "null", &[]),
    }))
}

/// Stream `count` numbers, failing at `failing` with a message.
#[bake::task]
fn messages(
    count: u64,
    failing: u64,
) -> Result<impl Iterator<Item = std::result::Result<u64, String>>> {
    Ok((0..count).map(move |number| {
        if number == failing {
            Err(format!("number {number} is unwelcome"))
        } else {
            Ok(number)
        }
    }))
}

/// Stream `count` numbers, failing at `failing` with a message that cannot be
/// sent between threads.
#[bake::task]
fn unsendable(
    count: u64,
    failing: u64,
) -> Result<impl Iterator<Item = std::result::Result<u64, std::rc::Rc<str>>>> {
    Ok((0..count).map(move |number| {
        if number == failing {
            Err(std::rc::Rc::from(format!("number {number} stays here")))
        } else {
            Ok(number)
        }
    }))
}

/// Stream `count` numbers, failing at `failing` with an I/O error.
#[bake::task]
fn reads(count: u64, failing: u64) -> Result<impl Iterator<Item = std::io::Result<u64>>> {
    Ok((0..count).map(move |number| {
        if number == failing {
            Err(std::io::Error::other(Error::with_source(
                format!("read {number} failed"),
                std::io::Error::other("disk gone"),
            )))
        } else {
            Ok(number)
        }
    }))
}

/// Stream `count` numbers, failing at `failing` with a boxed error.
#[bake::task]
fn boxed(
    count: u64,
    failing: u64,
) -> Result<impl Iterator<Item = std::result::Result<u64, Box<dyn std::error::Error + Send + Sync>>>>
{
    Ok((0..count).map(move |number| {
        if number == failing {
            Err(Box::new(std::io::Error::other(Error::with_source(
                "boxed",
                std::io::Error::other("cause"),
            ))) as Box<dyn std::error::Error + Send + Sync>)
        } else {
            Ok(number)
        }
    }))
}

/// Pass a stream on unchanged, item by item.
#[bake::task]
fn pass(#[bake(input)] items: bake::Stream) -> Result<bake::Stream> {
    Ok(items)
}

/// Count without end: a stream that can only be read lazily.
#[bake::task]
fn naturals() -> Result<impl Iterator<Item = u64>> {
    Ok(0..)
}

/// Stream `count` numbers, failing at `failing`.
#[bake::task]
fn fallible(count: u64, failing: u64) -> Result<impl Iterator<Item = Result<u64>>> {
    Ok((0..count).map(move |number| {
        if number == failing {
            Err(Error::new(format!("number {number} failed")))
        } else {
            Ok(number)
        }
    }))
}

/// Stream rows, counting how many were read.
#[bake::task]
fn rows(count: usize) -> Result<impl Iterator<Item = Row>> {
    Ok((0..count).map(|index| {
        ROWS_READ.fetch_add(1, Ordering::SeqCst);
        Row {
            index,
            name: format!("row {index}"),
        }
    }))
}

/// Stream numbers and words.
#[bake::task]
fn mixed() -> Result<std::vec::IntoIter<Value>> {
    Ok(vec![Value::from(1), Value::from("two")].into_iter())
}

/// A summary whose text form differs from its data.
#[derive(serde::Serialize)]
struct Summary {
    packages: usize,
}

impl std::fmt::Display for Summary {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{} packages", self.packages)
    }
}

#[bake::task(text)]
fn summary(#[bake(default = 3)] packages: usize) -> Result<Summary> {
    Ok(Summary { packages })
}

/// Return two numbers, as a stream or as a value with a text form, as asked.
#[bake::task]
fn chosen(#[bake(default = false)] stream: bool) -> Result<bake::Outcome> {
    let numbers = [1, 2].map(Value::from);
    Ok(if stream {
        bake::Outcome::stream(numbers.into_iter().map(Ok))
    } else {
        bake::Outcome::with_text(Value::from(numbers.to_vec()), "two numbers")
    })
}

/// Return a summary, as data only.
#[bake::task]
fn summary_only_data() -> Result<Summary> {
    Ok(Summary { packages: 3 })
}

/// Return the data of a summary computed by a nested call.
#[bake::task]
fn summary_data(context: &mut Context) -> Result<Value> {
    context.call("summary", &[])
}

#[bake::task(name = "output", output)]
fn custom_output(context: &mut Context, #[bake(input)] input: Value) -> Result<Value> {
    context.write_output(&format!("handled: {input}\n"));
    Ok(input)
}

fn registry() -> Registry {
    let mut registry = Registry::new();
    for task in [
        greet_task(),
        options_task(),
        collect_files_task(),
        add_task(),
        previous_task(),
        remember_task(),
        increment_task(),
        nested_task(),
        recurse_task(),
        required_task(),
        fail_task(),
        typed_failure_task(),
        message_failure_task(),
        local_failure_task(),
        effect_task(),
        type_task(),
        values_task(),
        measure_task(),
        summary_task(),
        summary_only_data_task(),
        chosen_task(),
        build_task(),
        rows_task(),
        mixed_task(),
        summary_data_task(),
        count_task(),
        full_task(),
        collect_target_task(),
        errors_task(),
        first_task(),
        naturals_task(),
        fallible_task(),
        pass_task(),
        peek_task(),
        messages_task(),
        reads_task(),
        boxed_task(),
        unsendable_task(),
        describe_task(),
        hygiene::tally_task(),
        hygiene::relay_task(),
        double_task(),
        join_task(),
    ] {
        registry.register(task).unwrap();
    }
    registry
}

/// The final result of `arguments` as data, by ending the chain with
/// `:: output:json`.
fn data(arguments: &[&str]) -> Value {
    let mut arguments = arguments.to_vec();
    arguments.extend(["::", "output:json"]);
    serde_json::from_str(&run(&arguments).unwrap()).unwrap()
}

fn run(arguments: &[&str]) -> Result<String> {
    registry().run_arguments(
        ".",
        &arguments
            .iter()
            .map(|argument| (*argument).to_owned())
            .collect::<Vec<_>>(),
    )
}

#[test]
fn positional_arguments_and_typed_defaults() {
    assert_eq!(run(&["greet", "Samuel"]).unwrap(), "Samuel.\n");
    assert_eq!(
        run(&["greet", "Samuel", "--repeat", "2", "--excited", "true"]).unwrap(),
        "Samuel!Samuel!\n"
    );
    assert_eq!(greet("Sam".into(), false, 1).unwrap(), "Sam.");
}

#[test]
fn named_arguments_use_two_tokens_and_boolean_flags_may_omit_the_value() {
    for arguments in [
        vec!["greet", "Sam", "--excited", "true"],
        vec!["greet", "--excited", "true", "Sam"],
        vec!["greet", "--name", "Sam", "--excited", "true"],
        vec!["greet", "Sam", "--excited"],
        vec!["greet", "--excited", "Sam"],
        vec!["greet", "--excited", "--name", "Sam"],
    ] {
        assert_eq!(run(&arguments).unwrap(), "Sam!\n", "{arguments:?}");
    }
    assert_eq!(
        run(&["greet", "Sam", "--excited", "false"]).unwrap(),
        "Sam.\n"
    );
    assert_eq!(
        run(&["greet", "Sam", "--excited", "::", "previous"]).unwrap(),
        "Sam!\n"
    );
    assert_eq!(
        data(&["collect_files", "--recursive", "a"]),
        serde_json::json!([["a"], true])
    );
    assert!(run(&["greet", "Sam", "--excited", "yes"]).is_err());
    assert!(run(&["greet", "Sam", "excited=true"]).is_err());
    assert!(run(&["greet", "Sam", "--excited=true"]).is_err());
}

#[test]
fn optional_and_repeated_values_and_hyphenated_names() {
    assert_eq!(
        data(&["options"]),
        serde_json::json!([null, [], "releases.md"])
    );
    let output = data(&[
        "options",
        "--output",
        "some file",
        "--labels",
        "one",
        "--labels",
        "two",
        "--release-path",
        "changes.md",
    ]);
    assert_eq!(
        output,
        serde_json::json!(["some file", ["one", "two"], "changes.md"])
    );
}

#[test]
fn positional_variadic_arguments_consume_values_until_the_chain_separator() {
    assert_eq!(data(&["collect_files"]), serde_json::json!([[], false]));

    assert_eq!(
        data(&["collect_files", "one.md", "two.md"]),
        serde_json::json!([["one.md", "two.md"], false])
    );

    assert_eq!(
        data(&["collect_files", "one.md", "two.md", "::", "previous"]),
        serde_json::json!([["one.md", "two.md"], false])
    );

    assert_eq!(
        data(&["collect_files", "one.md", "previous"]),
        serde_json::json!([["one.md", "previous"], false])
    );

    assert_eq!(
        data(&["collect_files", "one.md", "two.md", "--recursive", "true"]),
        serde_json::json!([["one.md", "two.md"], true])
    );

    assert_eq!(
        data(&["collect_files", "--", "--input.md"]),
        serde_json::json!([["--input.md"], false])
    );

    let help = run(&["help", "collect_files"]).unwrap();
    assert!(
        help.contains("<files: String>...  Files to collect."),
        "{help}"
    );
    assert!(help.contains("Usage: collect_files [OPTIONS] [<files>...]"));
}

#[test]
fn negative_numbers_and_literal_positional_arguments() {
    assert_eq!(run(&["add", "-2", "5"]).unwrap(), "3\n");
    assert_eq!(
        run(&["greet", "--", "--name=value"]).unwrap(),
        "--name=value.\n"
    );
    assert_eq!(
        run(&["greet", "--", "name=value"]).unwrap(),
        "name=value.\n"
    );
}

#[test]
fn argument_errors_are_actionable() {
    for (arguments, message) in [
        (vec!["greet"], "missing argument"),
        (vec!["greet", "Sam", "--repeat", "many"], "invalid usize"),
        (
            vec!["greet", "Sam", "--repeat=many"],
            "separate `--name value` tokens",
        ),
        (
            vec!["greet", "Sam", "--unknown-flag"],
            "greet: unknown argument --unknown-flag; use `greet --help` to see its arguments",
        ),
        (
            vec!["greet", "Sam", "--repat", "2"],
            "greet: unknown argument --repat; did you mean --repeat?",
        ),
        (
            vec!["gret", "Sam"],
            "unknown task \"gret\"; did you mean \"greet\"?",
        ),
        (vec!["greet", "Sam", "--name", "Again"], "more than once"),
        (
            vec!["greet", "Sam", "--repeat"],
            "argument --repeat requires a value",
        ),
        (
            vec!["greet", "Sam", "--repeat", "::", "previous"],
            "requires a value",
        ),
        (vec!["required"], "missing argument"),
        (
            vec!["missing"],
            "unknown task \"missing\"; use --list to see available tasks",
        ),
        (vec!["::"], "expected a task name"),
        (vec!["previous", "::"], "expected a task after"),
    ] {
        assert!(
            run(&arguments).unwrap_err().to_string().contains(message),
            "{arguments:?}"
        );
    }
}

#[test]
fn task_errors_keep_their_sources() {
    let error = run(&["typed_failure"]).unwrap_err();
    assert_eq!(
        error.to_string(),
        "typed_failure: valgrind not found: tec build failed"
    );
    let source = std::error::Error::source(&error).unwrap();
    assert!(source.downcast_ref::<MissingTool>().is_some());
    assert_eq!(source.source().unwrap().to_string(), "tec build failed");

    let error = run(&["fail"]).unwrap_err();
    assert_eq!(error.to_string(), "fail: intentional failure");
    assert!(
        std::error::Error::source(&error)
            .unwrap()
            .downcast_ref::<Error>()
            .is_some()
    );

    assert_eq!(
        run(&["message_failure"]).unwrap_err().to_string(),
        "message_failure: plain message"
    );
    assert_eq!(
        run(&["local_failure"]).unwrap_err().to_string(),
        "local_failure: local message"
    );
}

#[test]
fn required_named_arguments() {
    assert_eq!(run(&["required", "--message", "Hello"]).unwrap(), "Hello\n");
}

#[test]
fn chain_validation_precedes_all_effects() {
    CALLS.store(0, Ordering::SeqCst);
    assert!(run(&["effect", "::", "greet", "Sam", "--repeat", "invalid"]).is_err());
    assert!(run(&["effect", "::", "missing"]).is_err());
    assert_eq!(CALLS.load(Ordering::SeqCst), 0);
}

#[test]
fn implicit_and_explicit_chains_pass_previous_results() {
    assert_eq!(run(&["add", "2", "3", "previous"]).unwrap(), "5\n");
    assert_eq!(run(&["add", "2", "3", "::", "previous"]).unwrap(), "5\n");
    assert_eq!(
        run(&["greet", "Sam", "--excited", "true", "previous"]).unwrap(),
        "Sam!\n"
    );
}

#[test]
fn task_state_is_shared_within_a_context() {
    assert_eq!(
        run(&["remember", "40", "::", "increment", "::", "increment"]).unwrap(),
        "42\n"
    );
    assert!(run(&["increment"]).is_err());
}

#[test]
fn nested_tasks_and_recursion_limit() {
    assert_eq!(run(&["nested"]).unwrap(), "30\n");
    assert!(
        run(&["recurse"])
            .unwrap_err()
            .to_string()
            .contains("depth exceeded")
    );
    let mut context = registry().context(".");
    assert!(context.call("previous", &["previous"]).is_err());
    assert!(context.call("fail", &[]).is_err());
    assert_eq!(context.call("add", &["2", "3"]).unwrap(), 5);
}

#[test]
fn optional_task_calls_skip_missing_tasks_and_propagate_registered_errors() {
    let mut context = Registry::new().context(".");
    assert_eq!(
        context.call_if_registered("optional:missing", &[]).unwrap(),
        None
    );

    let mut registry = Registry::new();
    registry.register(optional_hook_task()).unwrap();
    registry.register(failing_optional_hook_task()).unwrap();
    let mut context = registry.context(".");

    assert_eq!(
        context
            .call_if_registered("optional:hook", &["1.2.3"])
            .unwrap(),
        Some(Value::String("hook:1.2.3".into()))
    );
    assert!(
        context
            .call_if_registered("optional:failure", &[])
            .unwrap_err()
            .to_string()
            .contains("hook failure")
    );
}

#[test]
fn failure_stops_a_chain() {
    let mut context = registry().context(".");
    context.call("remember", &["5"]).unwrap();
    assert!(
        context
            .call("fail", &[])
            .unwrap_err()
            .to_string()
            .starts_with("fail:")
    );
    assert_eq!(*context.get::<usize>().unwrap(), 5);
    assert!(run(&["fail", "::", "previous"]).is_err());
}

#[test]
fn json_and_silent_unit_output() {
    assert_eq!(
        run(&["greet", "Sam", "::", "output:json"]).unwrap(),
        "\"Sam.\"\n"
    );
    assert_eq!(run(&["remember", "1"]).unwrap(), "");
    assert_eq!(
        run(&["remember", "1", "::", "output:json"]).unwrap(),
        "null\n"
    );
}

#[test]
fn default_output_task_formats_text_json_and_ndjson() {
    assert_eq!(run(&["greet", "Sam"]).unwrap(), "Sam.\n");
    assert_eq!(
        run(&["greet", "Sam", "::", "output:json"]).unwrap(),
        "\"Sam.\"\n"
    );
    assert_eq!(
        run(&["values", "output", "--format", "json"]).unwrap(),
        "[\n  3,\n  5,\n  8\n]\n"
    );
    assert_eq!(
        run(&["values", "output", "--format", "ndjson"]).unwrap(),
        "3\n5\n8\n"
    );
    assert!(run(&["greet", "Sam", "output", "--format", "raw"]).is_err());
    assert!(run(&["greet", "Sam", "output", "--format", "unknown"]).is_err());
    assert!(run(&["greet", "Sam", "output", "--format", "ndjson"]).is_err());
}

#[test]
fn explicit_output_consumes_previous_value_and_returns_it() {
    let mut context = registry().context(".");
    assert_eq!(context.call("greet", &["Sam"]).unwrap(), "Sam.");
    assert_eq!(
        context.call("output", &["--format", "json"]).unwrap(),
        "Sam."
    );
    assert_eq!(context.previous(), Some(&Value::from("Sam.")));
    assert_eq!(context.call("null", &[]).unwrap(), "Sam.");
}

#[test]
fn output_task_writes_files_with_inferred_or_explicit_formats() {
    let directory = tempfile::tempdir().unwrap();
    let mut context = registry().context(directory.path());
    context.call("values", &[]).unwrap();
    context.call("output", &["--file", "values.json"]).unwrap();
    assert_eq!(
        std::fs::read_to_string(directory.path().join("values.json")).unwrap(),
        "[\n  3,\n  5,\n  8\n]\n"
    );
    context
        .call("output", &["--file", "values.txt", "--format", "ndjson"])
        .unwrap();
    assert_eq!(
        std::fs::read_to_string(directory.path().join("values.txt")).unwrap(),
        "3\n5\n8\n"
    );
    assert!(
        context
            .call("output", &["--file", "missing/values.txt"])
            .unwrap_err()
            .to_string()
            .contains("missing/values.txt")
    );
}

#[test]
fn input_tasks_read_files_in_the_format_they_name_or_infer() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let write = |name: &str, contents: &[u8]| std::fs::write(root.join(name), contents).unwrap();
    write(
        "plan.json",
        b"{\"packages\": [\"bake\"], \"tag\": \"v1.0.0\"}\n",
    );
    write("rows.ndjson", b"{\"index\": 0}\n\n  \n{\"index\": 1}\n");
    write("notes.txt", b"First line.\nSecond line.\n");
    write("plan.data", b"[1, 2]");
    write("plan", b"[1, 2]");
    let run = |arguments: &[&str]| -> Result<String> {
        let arguments: Vec<_> = arguments
            .iter()
            .map(|argument| (*argument).to_owned())
            .collect();
        registry().run_arguments(root, &arguments)
    };
    let mut context = registry().context(root);

    // The extension selects the format, and other files are text.
    assert_eq!(
        context.call("input", &["--file", "plan.json"]).unwrap(),
        serde_json::json!({"packages": ["bake"], "tag": "v1.0.0"})
    );
    assert_eq!(
        context.call("input", &["--file", "notes.txt"]).unwrap(),
        "First line.\nSecond line.\n"
    );
    assert_eq!(
        context.call("input", &["--file", "plan.data"]).unwrap(),
        "[1, 2]"
    );
    assert_eq!(
        context.call("input", &["--file", "plan"]).unwrap(),
        "[1, 2]"
    );
    assert_eq!(
        context
            .call("input", &["--file", "plan.data", "--format", "json"])
            .unwrap(),
        serde_json::json!([1, 2])
    );
    // Every input format can be chosen, including lines.
    assert_eq!(
        context
            .call("input", &["--file", "notes.txt", "--format", "lines"])
            .unwrap(),
        serde_json::json!(["First line.", "Second line."])
    );
    // An explicit format wins over the extension.
    assert_eq!(
        context
            .call("input", &["--file", "rows.ndjson", "--format", "lines"])
            .unwrap(),
        serde_json::json!(["{\"index\": 0}", "", "  ", "{\"index\": 1}"])
    );
    assert!(
        run(&["input", "--help"])
            .unwrap()
            .contains("--format <text|lines|json|ndjson>")
    );
    // `raw` is a former name of an output format, not an input format.
    assert!(
        context
            .call("input", &["--format", "raw"])
            .unwrap_err()
            .to_string()
            .contains("unknown value \"raw\"; use text, lines, json, or ndjson")
    );
    // NDJSON is a stream, skipping blank lines, read whole when called from Rust.
    assert_eq!(
        context.call("input", &["--file", "rows.ndjson"]).unwrap(),
        serde_json::json!([{"index": 0}, {"index": 1}])
    );
    assert_eq!(
        context
            .call("input:json", &["--file", "plan.json"])
            .unwrap()["tag"],
        "v1.0.0"
    );
    assert_eq!(
        context
            .call("input:text", &["--file", "plan.json"])
            .unwrap(),
        "{\"packages\": [\"bake\"], \"tag\": \"v1.0.0\"}\n"
    );

    // The value feeds the following tasks, and a stream reaches an output task
    // item by item.
    assert_eq!(
        run(&["input", "--file", "plan.json"]).unwrap(),
        "packages:\n  - bake\ntag: v1.0.0\n"
    );
    assert_eq!(
        run(&[
            "input:ndjson",
            "--file",
            "rows.ndjson",
            "::",
            "output:ndjson"
        ])
        .unwrap(),
        "{\"index\":0}\n{\"index\":1}\n"
    );
    assert_eq!(
        run(&["input:ndjson", "--file", "rows.ndjson", "::", "previous"]).unwrap(),
        "- index: 0\n- index: 1\n"
    );
    assert_eq!(
        run(&["input:text", "--file", "notes.txt"]).unwrap(),
        "First line.\nSecond line.\n"
    );
}

#[test]
fn input_tasks_report_the_source_and_line_that_failed() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let write = |name: &str, contents: &[u8]| std::fs::write(root.join(name), contents).unwrap();
    write("broken.json", b"{\"tag\": ");
    write(
        "broken.ndjson",
        b"{\"index\": 0}\nnot json\n{\"index\": 2}\n",
    );
    write("binary.ndjson", b"{\"index\": 0}\n\xff\n");
    write("binary.txt", b"\xff");
    let mut context = registry().context(root);
    let error = |context: &mut Context, task: &str, file: &str| {
        context
            .call(task, &["--file", file])
            .unwrap_err()
            .to_string()
    };

    let missing = error(&mut context, "input", "missing.json");
    assert!(missing.contains("missing.json"), "{missing}");
    let json = error(&mut context, "input:json", "broken.json");
    assert!(json.contains("broken.json: EOF while parsing"), "{json}");
    let ndjson = error(&mut context, "input:ndjson", "broken.ndjson");
    assert!(ndjson.contains("broken.ndjson:2: expected"), "{ndjson}");
    let unreadable = error(&mut context, "input:ndjson", "binary.ndjson");
    assert!(unreadable.contains("binary.ndjson:2: "), "{unreadable}");
    let text = error(&mut context, "input:text", "binary.txt");
    assert!(text.contains("binary.txt: "), "{text}");

    // Items before the invalid line are written before the command fails.
    let arguments: Vec<_> = [
        "input:ndjson",
        "--file",
        "broken.ndjson",
        "::",
        "output:ndjson",
    ]
    .iter()
    .map(|argument| (*argument).to_owned())
    .collect();
    let failure = registry().run_arguments(root, &arguments).unwrap_err();
    assert!(failure.to_string().contains("broken.ndjson:2"), "{failure}");
}

#[test]
fn tasks_read_streams_item_by_item() {
    // Only the items read are produced, so an endless stream works, also
    // through tasks that pass it on.
    assert_eq!(
        data(&["naturals", "::", "first", "3"]),
        serde_json::json!([0, 1, 2])
    );
    assert_eq!(
        data(&["naturals", "::", "pass", "::", "pass", "::", "first", "3"]),
        serde_json::json!([0, 1, 2])
    );
    // An array is read as its elements, and null, as at the start of a
    // chain, as none.
    assert_eq!(
        data(&["values", "::", "first", "2"]),
        serde_json::json!([3, 5])
    );
    assert_eq!(data(&["first", "2"]), serde_json::json!([]));
    let single = run(&["greet", "Sam", "::", "first", "1"]).unwrap_err();
    assert!(
        single
            .to_string()
            .contains("first: expected a stream or an array as input, not a single value"),
        "{single}"
    );
    // A task called from Rust reads the previous result the same way.
    let mut context = registry().context(".");
    context.call("values", &[]).unwrap();
    assert_eq!(
        context.call("first", &["1"]).unwrap(),
        serde_json::json!([3])
    );
}

#[test]
fn a_stream_being_read_is_not_also_a_value() {
    // While a task reads a stream, the previous result is no value, and a
    // task it calls that takes its input whole is told so, not given null.
    assert_eq!(
        data(&["rows", "2", "::", "peek"]),
        serde_json::json!({
            "previous": null,
            "whole": "double: the previous result was a stream that has already been read",
            "stream": "first: the previous result was a stream that has already been read",
            "output": "output:json: the previous result was a stream that has already been read",
            "null": "null: the previous result was a stream that has already been read",
        })
    );
    // Like any failed call, a called task whose stream fails while it is read
    // whole leaves the previous result as it was.
    let mut context = registry().context(".");
    context.call("add", &["20", "1"]).unwrap();
    assert!(context.call("fallible", &["3", "1"]).is_err());
    assert_eq!(context.previous(), Some(&serde_json::json!(21)));
    assert_eq!(context.call("double", &[]).unwrap(), serde_json::json!(42));
    // `null` discards a stream unread, and passes a value on.
    assert_eq!(
        data(&["rows", "2", "::", "null", "::", "double"]),
        Value::Null
    );
    assert_eq!(
        data(&["add", "1", "2", "::", "null", "::", "double"]),
        serde_json::json!(6)
    );
    // An array is read item by item too, but stays the previous value.
    let mut context = registry().context(".");
    context.call("values", &[]).unwrap();
    assert_eq!(
        context.call("peek", &[]).unwrap()["previous"],
        serde_json::json!([3, 5, 8])
    );
}

#[test]
fn typed_streams_filter_items_and_pass_on_errors() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let write = |name: &str, contents: &str| std::fs::write(root.join(name), contents).unwrap();
    write(
        "events.ndjson",
        "{\"level\": \"info\", \"message\": \"started\"}\n\
         {\"level\": \"error\", \"message\": \"disk full\"}\n\
         {\"level\": \"error\", \"message\": \"timed out\"}\n",
    );
    write(
        "partial.ndjson",
        "{\"level\": \"error\", \"message\": \"disk full\"}\n{\"level\": \"error\"}\n",
    );
    write(
        "broken.ndjson",
        "{\"level\": \"error\", \"message\": \"disk full\"}\nnot json\n",
    );
    let run = |file: &str| -> Result<String> {
        let arguments: Vec<_> = [
            "input:ndjson",
            "--file",
            file,
            "::",
            "errors",
            "::",
            "output:ndjson",
        ]
        .iter()
        .map(|argument| (*argument).to_owned())
        .collect();
        registry().run_arguments(root, &arguments)
    };

    assert_eq!(
        run("events.ndjson").unwrap(),
        "{\"level\":\"error\",\"message\":\"disk full\"}\n\
         {\"level\":\"error\",\"message\":\"timed out\"}\n"
    );
    // An item that does not fit the type names the task and the item.
    let mismatch = run("partial.ndjson").unwrap_err().to_string();
    assert!(
        mismatch.contains("errors: item 2: missing field `message`"),
        "{mismatch}"
    );
    // An error from reading the file passes through the filter, still the
    // input task's.
    let unreadable = run("broken.ndjson").unwrap_err();
    let unreadable = unreadable.to_string();
    assert!(
        unreadable.starts_with("input:ndjson: ") && unreadable.contains("broken.ndjson:2: "),
        "{unreadable}"
    );
}

#[test]
fn streams_of_any_error_type_fail_at_their_first_error() {
    // A `String` error fails with its message, rather than streaming
    // `{"Err": ...}` as data, and so does any other error that only implements
    // `Display`.
    assert_eq!(data(&["messages", "3", "9"]), serde_json::json!([0, 1, 2]));
    assert_eq!(
        run(&["messages", "3", "1", "::", "output:ndjson"])
            .unwrap_err()
            .to_string(),
        "messages: number 1 is unwelcome"
    );
    assert_eq!(
        run(&["unsendable", "3", "1"]).unwrap_err().to_string(),
        "unsendable: number 1 stays here"
    );
    // A standard error, or a boxed one, keeps its sources, read through a
    // filter too.
    let sources = |error: &Error| {
        let mut count = 0;
        let mut source = std::error::Error::source(error);
        while let Some(error) = source {
            count += 1;
            source = error.source();
        }
        count
    };
    let read = run(&["reads", "3", "2", "::", "pass", "::", "output:ndjson"]).unwrap_err();
    assert_eq!(read.to_string(), "reads: read 2 failed: disk gone");
    // The task, then the standard error and its cause: a message alone would
    // have one source.
    assert_eq!(sources(&read), 2, "{read:?}");
    let boxed = run(&["boxed", "3", "0"]).unwrap_err();
    // The task's name starts its error's message, so it is shown once.
    assert_eq!(boxed.to_string(), "boxed: cause");
    assert_eq!(sources(&boxed), 2, "{boxed:?}");
}

#[test]
fn fallible_streams_fail_at_their_first_error() {
    assert_eq!(data(&["fallible", "3", "9"]), serde_json::json!([0, 1, 2]));
    for arguments in [
        &["fallible", "3", "1"][..],
        &["fallible", "3", "1", "::", "output:ndjson"],
        &["fallible", "3", "1", "::", "first", "3"],
        // Passed on by a filter, a `bake::Error` keeps the task it belongs to.
        &["fallible", "3", "1", "::", "pass", "::", "output:ndjson"],
    ] {
        // Wherever it is read, the error is the producing task's.
        let error = run(arguments).unwrap_err();
        assert_eq!(
            error.to_string(),
            "fallible: number 1 failed",
            "{arguments:?}"
        );
    }
    // A project's output task receives the result read whole, so an item's
    // error stays the producer's even when the task calls another.
    assert_eq!(
        run(&["fallible", "3", "1", "::", "hygiene:relay"])
            .unwrap_err()
            .to_string(),
        "fallible: number 1 failed"
    );
    let mut context = registry().context(".");
    assert_eq!(
        context
            .call("fallible", &["3", "1"])
            .unwrap_err()
            .to_string(),
        "fallible: number 1 failed"
    );
}

#[test]
fn input_lines_reads_one_string_item_per_line() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    std::fs::write(root.join("notes.txt"), "one\r\ntwo\n\nfour").unwrap();
    std::fs::write(root.join("binary.txt"), b"one\n\xff\n").unwrap();
    let mut context = registry().context(root);
    assert_eq!(
        context
            .call("input:lines", &["--file", "notes.txt"])
            .unwrap(),
        serde_json::json!(["one", "two", "", "four"])
    );
    let arguments: Vec<_> = ["input:lines", "--file", "notes.txt", "::", "first", "2"]
        .iter()
        .map(|argument| (*argument).to_owned())
        .collect();
    assert_eq!(
        registry().run_arguments(root, &arguments).unwrap(),
        "- one\n- two\n"
    );
    let error = context
        .call("input:lines", &["--file", "binary.txt"])
        .unwrap_err()
        .to_string();
    assert!(error.contains("binary.txt:2: "), "{error}");
    let missing = context
        .call("input:lines", &["--file", "missing.txt"])
        .unwrap_err()
        .to_string();
    assert!(missing.contains("missing.txt"), "{missing}");
}

#[test]
fn input_parameters_take_the_previous_result_as_their_type() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    std::fs::write(
        root.join("plan.json"),
        "{\"tag\": \"v1.0.0\", \"packages\": [\"bake\", \"bake-macros\"]}",
    )
    .unwrap();
    let run_in = |arguments: &[&str]| -> Result<String> {
        let arguments: Vec<_> = arguments
            .iter()
            .map(|argument| (*argument).to_owned())
            .collect();
        registry().run_arguments(root, &arguments)
    };

    // A type of the task's own receives the whole result, deserialized.
    assert_eq!(
        run_in(&["input", "--file", "plan.json", "::", "describe"]).unwrap(),
        "v1.0.0 (bake, bake-macros)\n"
    );
    // A result that does not fit fails the task before it runs.
    let mismatch = run_in(&["greet", "Sam", "::", "describe"]).unwrap_err();
    assert!(
        mismatch
            .to_string()
            .starts_with("describe: input: invalid type: string"),
        "{mismatch}"
    );
    // A project's own output task receives a streamed result read whole.
    assert_eq!(
        data(&["fallible", "3", "9", "::", "hygiene:tally"]),
        serde_json::json!(3)
    );
    // An optional input is absent at the start of a chain.
    assert_eq!(data(&["double"]), Value::Null);
    assert_eq!(
        data(&["add", "20", "1", "::", "double"]),
        serde_json::json!(42)
    );
    // An alias of `bake::Stream` reads a stream item by item, and an item
    // that does not fit names the item.
    assert_eq!(
        run(&["collect_files", "x", "::", "join"]).map_err(|error| error.to_string()),
        Err("join: item 1: invalid type: sequence, expected a string".to_owned())
    );
    assert_eq!(
        run_in(&["input:lines", "--file", "plan.json", "::", "join"]).unwrap(),
        "{\"tag\": \"v1.0.0\", \"packages\": [\"bake\", \"bake-macros\"]}\n"
    );
}

#[test]
fn null_task_suppresses_default_output() {
    assert_eq!(run(&["greet", "Sam", "::", "null"]).unwrap(), "");
    assert_eq!(run(&["values", "::", "null"]).unwrap(), "");
    assert!(run(&["--list"]).unwrap().contains("output"));
    assert!(run(&["output", "--help"]).unwrap().contains("format"));
}

#[test]
fn projects_can_replace_default_output_explicitly() {
    let mut registry = registry();
    assert!(registry.register(custom_output_task()).is_err());
    registry.replace("output", custom_output_task()).unwrap();
    assert_eq!(
        run_with_registry(registry, &["greet", "Sam"]),
        "handled: \"Sam.\"\n"
    );
}

fn run_with_registry(registry: Registry, arguments: &[&str]) -> String {
    registry
        .run_arguments(
            ".",
            &arguments
                .iter()
                .map(|argument| (*argument).to_owned())
                .collect::<Vec<_>>(),
        )
        .unwrap()
}

#[test]
fn help_contains_parameters_and_is_sorted() {
    assert_eq!(
        run(&["greet", "--help"]).unwrap(),
        "Usage: greet [OPTIONS] <name>

Arguments:
  <name: String>

Options:
  --excited [<bool>]  [default: false]
  --repeat <usize>    [default: 1]
"
    );
    assert!(
        run(&["required", "--help"])
            .unwrap()
            .contains("A required named argument.")
    );
    let listing = run(&["--list"]).unwrap();
    assert!(listing.find("add").unwrap() < listing.find("greet").unwrap());
    assert_eq!(run(&[]).unwrap(), listing);
}

#[test]
fn namespaces_and_collisions_are_explicit() {
    let mut registry = registry();
    assert!(registry.register(greet_task()).is_err());
    let mut library = Registry::new();
    library.register(greet_task()).unwrap();
    registry.include("examples", library).unwrap();
    let mut collision = Registry::new();
    collision
        .register(add_task())
        .unwrap()
        .register(greet_task())
        .unwrap();
    assert!(registry.include("examples", collision).is_err());
    assert!(!registry.tasks().any(|task| task.name() == "examples:add"));
    assert!(
        !registry
            .tasks()
            .any(|task| task.name() == "examples:output")
    );
    let mut context = registry.context(".");
    assert_eq!(context.call("examples:greet", &["Sam"]).unwrap(), "Sam.");
}

#[test]
fn descriptor_validation() {
    let handler = |_: &mut Context, _: &bake::Arguments| Ok(Value::Null.into());
    for name in ["", ":bad", "bad::name", "bad name", "--json"] {
        // Reserved launcher-style names must not be registerable as tasks.
        assert!(
            Registry::new()
                .register(Task::new(name, "", vec![], handler))
                .is_err(),
            "{name}"
        );
    }
    assert!(
        Registry::new()
            .register(Task::new(
                "valid",
                "",
                vec![
                    Parameter::new::<String>("same"),
                    Parameter::new::<String>("same")
                ],
                handler
            ))
            .is_err()
    );

    assert!(
        Registry::new()
            .register(Task::new(
                "invalid_positional_variadic",
                "",
                vec![
                    Parameter::new::<String>("paths").variadic(),
                    Parameter::new::<String>("path"),
                ],
                handler,
            ))
            .is_err()
    );
}

#[test]
fn context_processes_have_a_local_working_directory() {
    let context = registry().context("project directory");
    assert_eq!(
        context.command("cargo").get_current_dir(),
        Some(std::path::Path::new("project directory"))
    );
}

#[test]
fn macro_identifiers_do_not_shadow_user_arguments() {
    assert_eq!(run(&["type", "one", "two"]).unwrap(), "one:two\n");
}

#[test]
fn option_groups_add_named_options_to_tasks() {
    let parse = |arguments: &[&str]| -> Value { data(arguments) };
    assert_eq!(
        parse(&["measure", "probe", "--profile", "release"]),
        serde_json::json!(["probe", "app", [], null, false, "release", 6])
    );
    assert_eq!(
        parse(&[
            "measure",
            "--package",
            "library",
            "--cases",
            "first",
            "--cases",
            "second",
            "--output",
            "out.txt",
            "--verbose",
            "--profile",
            "debug",
            "--samples",
            "2",
            "probe",
        ]),
        serde_json::json!([
            "probe",
            "library",
            ["first", "second"],
            "out.txt",
            true,
            "debug",
            2
        ])
    );
    assert!(
        run(&["measure", "probe"])
            .unwrap_err()
            .to_string()
            .contains("missing argument \"profile\"")
    );
    assert!(run(&["measure", "probe", "--profile", "release", "--package"]).is_err());
}

#[test]
fn option_group_options_are_listed_in_task_help() {
    let help = run(&["measure", "--help"]).unwrap();
    for expected in [
        "Measure a target.",
        "Usage: measure --profile <String> [OPTIONS] <name>",
        "--package <String>",
        "Package to measure. [default: \"app\"]",
        "--cases <String>...",
        "Cases to measure; repeat for more than one.",
        "--output <PathBuf>",
        "--verbose [<bool>]",
        "--profile <String>",
        "Build profile to measure. [required]",
        "--output <PathBuf>   Where to write the measurement.",
        "--samples <usize>",
    ] {
        assert!(
            help.contains(expected),
            "{expected:?} missing from:\n{help}"
        );
    }
}

#[test]
fn option_group_names_must_not_clash_with_task_parameters() {
    let error = Registry::new().register(clashing_task()).err().unwrap();
    assert!(
        error
            .to_string()
            .contains("task \"clashing\": duplicate parameter \"package\"")
    );
    assert_eq!(
        clashing(
            Target {
                package: "group".into(),
                cases: Vec::new(),
                output: None,
                verbose: false,
                environment: Environment {
                    profile: "release".into()
                },
            },
            "task".into(),
        )
        .unwrap(),
        "group task"
    );
}

#[test]
fn option_groups_clash_with_each_other_and_combine_with_positional_arguments() {
    let error = Registry::new()
        .register(clashing_groups_task())
        .err()
        .unwrap();
    assert!(
        error
            .to_string()
            .contains("task \"clashing_groups\": duplicate parameter \"profile\"")
    );
    let target = |profile: &str| Target {
        package: "app".into(),
        cases: Vec::new(),
        output: None,
        verbose: false,
        environment: Environment {
            profile: profile.into(),
        },
    };
    assert_eq!(
        clashing_groups(
            target("debug"),
            Profile {
                profile: "release".into()
            }
        )
        .unwrap(),
        "debug release"
    );

    let parsed: Value = data(&[
        "collect_target",
        "audio",
        "--profile",
        "debug",
        "first.wav",
        "--package",
        "player",
        "second.wav",
        "::",
        "previous",
    ]);
    assert_eq!(
        parsed,
        serde_json::json!(["audio", "player", "debug", ["first.wav", "second.wav"]])
    );
}

#[test]
fn help_is_available_anywhere_in_a_tasks_arguments() {
    let greet = run(&["greet", "--help"]).unwrap();
    for arguments in [
        vec!["greet", "-h"],
        vec!["greet", "Sam", "--help"],
        vec!["greet", "--excited", "--help"],
        vec!["greet", "Sam", "--repeat", "many", "--help"],
        vec!["greet", "--help", "::", "previous"],
        vec!["help", "greet"],
    ] {
        assert_eq!(run(&arguments).unwrap(), greet, "{arguments:?}");
    }

    let add = run(&["add", "--help"]).unwrap();
    assert!(add.contains("Usage: add <left> <right>"), "{add}");
    assert_eq!(run(&["greet", "Sam", "::", "add", "--help"]).unwrap(), add);
    assert_eq!(run(&["greet", "Sam", "add", "-h"]).unwrap(), add);

    assert_eq!(run(&["greet", "--", "-h"]).unwrap(), "-h.\n");
    assert!(
        run(&["greet", "Sam", "--repeat", "many", "::", "add", "--help"])
            .unwrap_err()
            .to_string()
            .contains("invalid usize")
    );
    assert_eq!(run(&["-h"]).unwrap(), run(&["--list"]).unwrap());
    // A help token that is an option's value does not hide another error.
    assert!(
        run(&["greet", "--repeat", "--help"])
            .unwrap_err()
            .to_string()
            .contains("invalid usize value \"--help\"")
    );
    assert!(
        run(&["options", "--labels", "--help", "--bogus"])
            .unwrap_err()
            .to_string()
            .contains("unknown argument --bogus")
    );
    assert!(
        run(&["collect_files", "--recursive", "--help", "--bogus"])
            .unwrap()
            .starts_with("Usage: collect_files")
    );
    assert!(
        run(&["help", "gret"])
            .unwrap_err()
            .to_string()
            .contains("did you mean \"greet\"?")
    );

    let mut context = registry().context(".");
    assert_eq!(
        context.call("add", &["--help"]).unwrap_err().to_string(),
        "add: help is only available from the command line"
    );
}

#[test]
fn parameters_may_share_their_task_functions_name() {
    assert_eq!(
        run(&["count", "3", "::", "output:json"]).unwrap(),
        "[\n  3,\n  4\n]\n"
    );
    assert_eq!(run(&["full", "--depth", "5"]).unwrap(), "5\n");
    assert_eq!(count(1, 9).unwrap(), vec![1, 9]);
    assert_eq!(full(Full { depth: 2 }).unwrap(), 2);
}

#[test]
fn tasks_declared_in_a_function_body_may_share_a_parameters_name() {
    // `self::inner` cannot name a function declared in a block, so the
    // adapter must call the function it was generated next to.
    #[bake::task]
    fn inner(inner: usize, #[bake(default = 1)] output: usize) -> Result<usize> {
        Ok(inner + output)
    }

    let mut registry = Registry::new();
    registry.register(inner_task()).unwrap();
    assert_eq!(
        registry
            .run_arguments(
                ".",
                &["inner".into(), "2".into(), "--output".into(), "3".into()]
            )
            .unwrap(),
        "5\n"
    );
}

#[test]
fn output_shorthands_select_their_format() {
    assert_eq!(run(&["greet", "Sam", "output:json"]).unwrap(), "\"Sam.\"\n");
    assert_eq!(run(&["values", "output:ndjson"]).unwrap(), "3\n5\n8\n");
    assert_eq!(run(&["values", "output:text"]).unwrap(), "- 3\n- 5\n- 8\n");
    assert_eq!(
        run(&["greet", "Sam", "output:text", "output:json"]).unwrap(),
        "Sam.\n\"Sam.\"\n"
    );
    assert!(run(&["greet", "Sam", "output:ndjson"]).is_err());

    let directory = tempfile::tempdir().unwrap();
    let mut context = registry().context(directory.path());
    context.call("values", &[]).unwrap();
    assert_eq!(
        context
            .call("output:ndjson", &["--file", "values.json"])
            .unwrap(),
        serde_json::json!([3, 5, 8])
    );
    assert_eq!(
        std::fs::read_to_string(directory.path().join("values.json")).unwrap(),
        "3\n5\n8\n"
    );
    let listing = run(&["--list"]).unwrap();
    for name in ["output:text", "output:json", "output:ndjson"] {
        assert!(listing.contains(name), "{name} missing from:\n{listing}");
    }
}

#[test]
fn tasks_returning_an_outcome_choose_a_value_or_a_stream_as_they_run() {
    assert_eq!(run(&["chosen"]).unwrap(), "two numbers\n");
    assert_eq!(data(&["chosen"]), serde_json::json!([1, 2]));
    assert_eq!(run(&["chosen", "--stream"]).unwrap(), "1\n2\n");
    assert_eq!(data(&["chosen", "--stream"]), serde_json::json!([1, 2]));
}

#[test]
fn text_tasks_give_their_results_a_text_form() {
    assert_eq!(run(&["summary"]).unwrap(), "3 packages\n");
    // Only a task marked `text` does, whatever its result's type implements.
    assert_eq!(run(&["summary_only_data"]).unwrap(), "packages: 3\n");
    assert_eq!(run(&["summary", "output:text"]).unwrap(), "3 packages\n");
    assert_eq!(
        run(&["summary", "::", "output:json"]).unwrap(),
        "{\n  \"packages\": 3\n}\n"
    );
    assert_eq!(
        run(&["summary", "output:json"]).unwrap(),
        "{\n  \"packages\": 3\n}\n"
    );
    // Output tasks pass the text form on with their input.
    assert_eq!(
        run(&["summary", "--packages", "2", "output:json", "output:text"]).unwrap(),
        "{\n  \"packages\": 2\n}\n2 packages\n"
    );
    // A task's own result decides, not one from a task it called.
    assert_eq!(run(&["summary_data"]).unwrap(), "packages: 3\n");
    // A following task's result replaces the text form.
    assert_eq!(run(&["summary", "values"]).unwrap(), "- 3\n- 5\n- 8\n");

    let mut context = registry().context(".");
    context.call("summary", &[]).unwrap();
    assert_eq!(context.previous_text(), Some("3 packages"));
    context.call("values", &[]).unwrap();
    assert_eq!(context.previous_text(), None);
}

#[test]
fn list_and_help_are_tasks_whose_data_describes_each_task() {
    assert_eq!(run(&["list"]).unwrap(), run(&["--list"]).unwrap());
    assert_eq!(run(&[]).unwrap(), run(&["list", "output:text"]).unwrap());

    let listing: Value =
        serde_json::from_str(&run(&["list", "::", "output:json"]).unwrap()).unwrap();
    assert_eq!(
        listing,
        serde_json::from_str::<Value>(&run(&["list", "output:json"]).unwrap()).unwrap()
    );
    let greet = listing
        .as_array()
        .unwrap()
        .iter()
        .find(|task| task["name"] == "greet")
        .unwrap();
    assert_eq!(greet["parameters"][0]["name"], "name");
    assert_eq!(greet["parameters"][0]["positional"], true);
    assert_eq!(greet["parameters"][0]["option"], Value::Null);
    assert_eq!(greet["parameters"][1]["option"], "--excited");
    assert_eq!(greet["parameters"][1]["flag"], true);
    assert_eq!(greet["parameters"][2]["default"], "1");
    assert_eq!(greet["parameters"][2]["type"], "usize");

    let measure: Value =
        serde_json::from_str(&run(&["help", "measure", "::", "output:json"]).unwrap()).unwrap();
    assert_eq!(measure["name"], "measure");
    assert_eq!(measure["summary"], "Measure a target.");
    let package = &measure["parameters"][1];
    assert_eq!(package["option"], "--package");
    assert_eq!(package["help"], "Package to measure.");
    assert_eq!(package["default"], "app");
    assert_eq!(
        measure,
        serde_json::from_str::<Value>(&run(&["help", "measure", "output:json"]).unwrap()).unwrap()
    );

    assert!(
        run(&["help", "gret"])
            .unwrap_err()
            .to_string()
            .contains("did you mean \"greet\"?")
    );
    assert!(
        run(&["help"])
            .unwrap_err()
            .to_string()
            .contains("missing argument")
    );
    assert_eq!(
        run(&["help", "help"]).unwrap(),
        run(&["help", "--help"]).unwrap()
    );
    assert!(
        run(&["help", "help"])
            .unwrap()
            .contains("Usage: help <task>")
    );
}

#[test]
fn help_lists_the_values_of_parameters_with_choices() {
    assert_eq!(
        run(&["build", "release-with-debug"]).unwrap(),
        "release-with-debug Debug\n"
    );
    let error = run(&["build", "fast"]).unwrap_err().to_string();
    assert!(
        error.contains("unknown value \"fast\"; use debug, or release-with-debug"),
        "{error}"
    );
    let help = run(&["build", "--help"]).unwrap();
    assert!(
        help.contains("<profile: debug|release-with-debug>"),
        "{help}"
    );
    assert!(
        help.contains("--fallback <debug|release-with-debug>"),
        "{help}"
    );
    assert!(help.contains("[default: BuildProfile::Debug]"), "{help}");
    assert!(
        run(&["output", "--help"])
            .unwrap()
            .contains("--format <text|json|ndjson>")
    );

    let build: Value =
        serde_json::from_str(&run(&["help", "build", "::", "output:json"]).unwrap()).unwrap();
    assert_eq!(
        build["parameters"][0]["choices"],
        serde_json::json!(["debug", "release-with-debug"])
    );
    assert_eq!(build["parameters"][0]["type"], "BuildProfile");
    let greet: Value =
        serde_json::from_str(&run(&["help", "greet", "::", "output:json"]).unwrap()).unwrap();
    assert_eq!(greet["parameters"][0]["choices"], Value::Null);
}

#[test]
fn streamed_results_are_written_item_by_item() {
    let collected = serde_json::json!([
        {"index": 0, "name": "row 0"},
        {"index": 1, "name": "row 1"}
    ]);
    assert_eq!(
        run(&["rows", "2", "::", "output:json"]).unwrap(),
        format!("{}\n", serde_json::to_string_pretty(&collected).unwrap())
    );
    assert_eq!(run(&["rows", "0", "output:json"]).unwrap(), "[]\n");
    assert_eq!(
        run(&["rows", "2", "output:ndjson"]).unwrap(),
        "{\"index\":0,\"name\":\"row 0\"}\n{\"index\":1,\"name\":\"row 1\"}\n"
    );
    assert_eq!(run(&["mixed"]).unwrap(), "1\ntwo\n");

    // Any other following task receives the items collected.
    assert_eq!(
        serde_json::from_str::<Value>(&run(&["rows", "2", "previous", "output:json"]).unwrap())
            .unwrap(),
        collected
    );
    let mut context = registry().context(".");
    assert_eq!(context.call("rows", &["2"]).unwrap(), collected);
    assert_eq!(context.previous(), Some(&collected));

    // An output task that wrote a stream has used it up.
    assert_eq!(
        run(&["mixed", "output:ndjson", "output:json"]).unwrap(),
        "1\n\"two\"\nnull\n"
    );

    // A stream is read only when written: `null` discards it unread.
    let before = ROWS_READ.load(Ordering::SeqCst);
    assert_eq!(run(&["rows", "1000", "null"]).unwrap(), "");
    assert_eq!(ROWS_READ.load(Ordering::SeqCst), before);

    let directory = tempfile::tempdir().unwrap();
    registry()
        .run_arguments(
            directory.path(),
            &["rows", "2", "output:ndjson", "--file", "rows.ndjson"].map(String::from),
        )
        .unwrap();
    assert_eq!(
        std::fs::read_to_string(directory.path().join("rows.ndjson")).unwrap(),
        "{\"index\":0,\"name\":\"row 0\"}\n{\"index\":1,\"name\":\"row 1\"}\n"
    );
    let missing = registry()
        .run_arguments(
            directory.path(),
            &["rows", "2", "output:json", "--file", "missing/rows.json"].map(String::from),
        )
        .unwrap_err();
    assert!(
        missing.to_string().contains("missing/rows.json"),
        "{missing}"
    );
}
