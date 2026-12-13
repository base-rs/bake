# `bake`

Write project tasks as ordinary Rust functions, then run them with `cargo bake`. Task functions have typed arguments, generated help, automatic discovery, and a shared project context. Reusable task libraries are ordinary Cargo dependencies.

This is an initial implementation inspired by [Ruby Bake](https://github.com/ioquatix/bake), [Bake Releases](https://github.com/ioquatix/bake-releases), and Cargo's [xtask pattern](https://github.com/matklad/cargo-xtask).

## Try this repository

Install the [`cargo-bake`](https://github.com/base-rs/cargo-bake) launcher, then run the project tasks:

```sh
cargo install cargo-bake --locked
cargo bake --list
cargo bake greet Samuel --excited --labels Rust
cargo bake greet --help
cargo bake add 20 22 :: result
cargo bake releases:notes Unreleased
cargo bake cargo:packages
cargo bake license:update
```

The task crate is [bake/](bake/src/main.rs). Cargo compiles it on demand and caches the build. `--offline` and `--locked` are available before the task name.

The `bake` package provides the task library. The separate `cargo-bake` package provides the `cargo-bake` executable, available as `cargo bake`, and is versioned independently. If you installed the launcher from `bake` 0.20 or from `socketry-cargo-bake`, uninstall that package first with `cargo uninstall bake` or `cargo uninstall socketry-cargo-bake`; Cargo refuses to install a binary that another installed package provides.

The earlier `socketry-bake` package remains available for existing projects; use `bake` for new projects.

## Add tasks to a project

Create the private task package:

```sh
cargo bake --regenerate
```

The launcher creates an unpublished `bake/` binary that depends on the `bake` library, and adds it to your workspace; `Cargo.lock` records the selected version. Add task libraries with `cargo add --manifest-path bake/Cargo.toml NAME`, prefix the requirement it writes with `>=` so that the task package and its task libraries keep resolving to one `bake`, then run `cargo bake --regenerate` again to link them.

In `bake/src/main.rs`:

```rust
use bake::Result;
use std::process::ExitCode;

/// Greet someone, optionally with extra enthusiasm.
#[bake::task]
fn greet(name: String, #[bake(default = false)] excited: bool) -> Result<String> {
    Ok(format!("Hello, {name}{}", if excited { "!" } else { "." }))
}

fn main() -> ExitCode {
    bake::main()
}
```

`#[bake::task]` preserves `greet` and generates `greet_task()`, which describes the arguments and adapts command-line input to the original function. It also adds the descriptor to Bake's link-time registration table. `bake::main()` collects tasks from the executable and linked task libraries with `Registry::discover()`, runs the command line, and reports any error. Keep `main` to that one call, so improvements to how task binaries run arrive with Bake updates. Nested Rust modules form namespaces by default. Library crate names beginning with `bake_` supply a prefix too: `bake_releases::notes` registers as `releases:notes`. A fully qualified name such as `#[bake::task(name = "releases:notes")]` overrides inference. Project binary targets keep their existing module-based names. Names are resolved at compile time, so generated descriptors contain the same final names whether registered manually or collected by `Registry::discover()`.

## Arguments and results

| Rust parameter | Command-line behavior |
| --- | --- |
| `name: String` | Required positional, also accepts `--name value` |
| `#[bake(named)] name: String` | Required named argument |
| `#[bake(default = 3)] count: usize` | Optional named argument with a typed default |
| `#[bake(default = "releases.md")] path: PathBuf` | String literal converted to the parameter type |
| `output: Option<PathBuf>` | Optional named argument, defaults to `None` |
| `labels: Vec<String>` | Repeatable named argument, defaults to an empty vector |
| `#[bake(positional)] paths: Vec<PathBuf>` | Variadic positional arguments, consumed through `::` or the end of the command |
| `#[bake(default = false)] verbose: bool` | `--verbose`, `--verbose true` or `--verbose false` |
| `context: &mut Context` | Injected execution context, omitted from command-line arguments |
| `#[bake(input)] input: T` | The preceding task's result, deserialized into `T`: `Value` as it is, or any type that implements `Deserialize`, such as a saved plan or `Option<u64>` |
| `#[bake(input)] items: Stream<T>` | The preceding task's result read item by item, each deserialized into `T`, which defaults to `Value` |
| `#[bake(flatten)] target: Target` | The named options of a `#[derive(bake::Options)]` group |

Values implement `FromStr`, with a displayable error. Custom argument types can implement that trait. For a parameter that takes one of a fixed set of names, derive `bake::Choices` for an enum whose variants have no fields: it implements `FromStr` and `Display` with each variant's name in kebab case, and help shows the names, as in `--profile <debug|release>`. Defaults other than string literals must produce the parameter's type. Defaults are evaluated when invoking the task. Parameter help comes from `#[bake(help = "...")]`; task help comes from Rust documentation comments, and `--list` shows the first paragraph of each. `--list` and `TASK --help` are shortcuts for the built-in `list` and `help TASK` tasks, whose results are data with a text form: `cargo bake list :: output:json` gives every task's name, description, and parameters, including each parameter's type, default as written on the command line, and command-line option, for scripts and agents. An explicitly marked `#[bake(context)]` parameter may have another name.

Named arguments use two tokens: `--name value`. This also applies to repeatable arguments. A named `bool` is a flag: `--verbose` alone means `true`, and it takes the next token as its value only when that token is `true` or `false`. Equals signs are not a named-argument separator; flag names accept hyphens in place of underscores. Use `--` before positional values that look like options. `--help` or `-h` among a task's arguments shows that task's help instead of running anything, even when another of its arguments is invalid, so a positional `-h` also needs `--` before it, and a named option cannot be called `help`. An unknown task or argument suggests the closest name. `::` is reserved as a task separator. UTF-8 task arguments are required.

By default, `Vec<T>` parameters are repeatable named options. Add `#[bake(positional)]` to make a `Vec<T>` consume bare positional values instead. It must be the last positional parameter in its task. Since it cannot infer where a following task starts, use `::` before another task:

```sh
cargo bake files:normalize path/one.md path/two.md :: output
```

When several tasks take the same options, declare them once as an option group and flatten it into each task. Every field becomes one of the task's named options, with the same defaults, help, and types as a task parameter; a field's documentation comment is its help, unless `help` gives other text. A scalar field without a default is a required named option, so give `bool` flags a default such as `false`:

```rust,ignore
#[derive(bake::Options)]
struct Target {
    #[bake(default = "app", help = "Package to measure.")]
    package: String,
    #[bake(help = "Cases to measure; repeat for more than one.")]
    cases: Vec<String>,
}

#[bake::task(name = "measure:callgrind")]
fn callgrind(#[bake(flatten)] target: Target, #[bake(default = 6)] samples: usize) -> Result<()> {
    // ...
}
```

`cargo bake measure:callgrind --package app --cases parse --samples 3` fills both. The group's options appear in the task's help, and a group can flatten another group. An option name used twice, by two groups or by a group and the task, is reported when the task is registered.

Task functions return `Result<T, E>`, for which `bake::Result<T>` is an alias. The result's type `T` alone decides what the following task receives:

- An iterator of `Result` items is a fallible stream: each `Ok` value is an item, and an `Err` fails the command when it is read.
- Any other iterator is a stream, read item by item.
- A `bake::Outcome` is passed on as it is, so a task can choose when it runs: `Outcome::value(value)`, `Outcome::with_text(value, text)` for a value with a text form, or `Outcome::stream(items)` for a stream of `bake::Result<Value>` items.
- Anything else is a value.

Items and values must implement `serde::Serialize`. An error, a task's own or a stream item's, keeps its sources when it converts into `Box<dyn std::error::Error + Send + Sync>`, as `bake::Error`, any `Send + Sync` standard error, a boxed error, `anyhow::Error`, and `String` do: a failed task reports its name, the error, and each cause (`notes: releases.md: No such file or directory (os error 2)`), and `source()` returns the task's error for callers that inspect it. Any other error must implement `Display`, and keeps its message only. A result that is none of these, such as a type without `Serialize`, is a compile error at the task's return type. `Error::with_source(message, error)` adds context to an error without losing it.

After the final task, Bake invokes its registered `output` task unless that task handled output itself. The default `output` task prints a result's text form when it has one, a string as it is, `()` silently, and any other value as an outline. A task marked `#[bake::task(text)]` gives its result a text form, its `Display` output, so a result struct that implements both `Serialize` and `Display` prints readably while `output:json` still gives its data. Without `text`, a result has no text form, whatever its type implements; `text` requires a value, so a stream never has one. The outline has one `key: value` line per field, one `- item` line per list item, and nested values indented by two spaces, so `{"tag": "v0.24.0", "packages": ["bake"]}` prints as `packages:`, `  - bake`, and `tag: v0.24.0`. Only the result being written counts; output tasks pass it on unchanged, and custom output tasks can read it with `Context::previous_text()`. End a chain with `:: output:json` to write its result as JSON, whatever the task; `--json` was removed in its favour. Errors and diagnostics go to stderr: terminal text when stderr is a terminal and newline-delimited JSON otherwise, and `CONSOLE_OUTPUT=json` or `CONSOLE_OUTPUT=text` chooses instead. Each error reports a summary, the failing task, its kind (`task` for an unknown task, `argument` for an invalid command line, or `failure` for a task that failed), and its causes. A chain stops at the first error, and stdout is complete only when the command succeeds. Tasks should use stderr for diagnostics when callers need machine-readable stdout.

A task can stream a large result by returning an iterator whose items implement `Serialize`, such as `Result<impl Iterator<Item = Row>>`. Output tasks write each item as it is produced, without holding the whole result: for `text`, a string item as it is and any other item as one line of JSON, so a stream of strings prints plain lines such as log lines; for `ndjson`, exactly one line of JSON per item; and for `json`, an array written element by element. Use `ndjson` when each item must be one line, since a string item can contain line breaks. A stream prints differently from the same items returned whole as a `Vec`, which the `text` format writes as an outline of `- item` lines, and its items' `Display` output is never used. Its items are produced only as a following task reads them, after the task has returned, so the iterator must own what it uses (`'static`), and a stream that fails partway has already written the items before its error: `output:json` leaves its array unclosed. Any other following task, or a caller using `Context::call`, receives the items collected into an array. An output task that writes a stream uses it up, so a task after it receives `null`, and `null` discards a stream without reading it.

A task reads a stream item by item with a `#[bake(input)] items: bake::Stream<T>` parameter, which yields `bake::Result<T>`: a stream arrives unread, an array as its elements, and `null`, as at the start of a chain, as no items, while any other result is an error. Each item is deserialized into `T` as it is read, and one that does not fit is an error naming the task and the item. A task that returns an iterator of `Result` items, with any error type that converts into `Box<dyn std::error::Error + Send + Sync>`, keeping its sources, or implements `Display`, streams each `Ok` value and fails the command at the first `Err` that is read, so a filter passes its input's errors on and memory stays flat from one end of the chain to the other. Wherever it is read, an item's error is reported against the task that produced the stream, as long as the tasks it passes through return it as a `bake::Error` or a boxed error, `Box<dyn std::error::Error + Send + Sync>`; converted to another error type, such as `anyhow::Error`, it keeps its message but is reported against the task that converted it:

```rust
#[bake::task]
fn errors(
    #[bake(input)] events: bake::Stream<Event>,
) -> bake::Result<impl Iterator<Item = bake::Result<Event>>> {
    Ok(events.filter(|event| event.as_ref().map_or(true, |event| event.level == "error")))
}
```

```sh
cargo bake input:ndjson --file events.ndjson :: errors :: output:ndjson
```

A task with a `bake::Value` input still receives a stream read into an array, and `Context::call` returns a streamed result as an array. Inside a task that reads a stream, `Context::previous()` is `None`, since the items are in the stream, and a task it calls that reads the previous result, whole, as a stream, or to write or discard it, fails, rather than receiving `null`; when the previous result was an array, it stays the previous value. Items a task does not read are not read at all, so their errors are not reported, as with `head`.

The built-in `output` task also works in a chain. Its input is the previous task's result, and it returns that result for further processing:

```sh
cargo bake greet Samuel output --format json
cargo bake releases:notes Unreleased output --file notes.txt
```

Use `--format text`, `--format json`, or `--format ndjson`, or the shorthand tasks `output:text`, `output:json`, and `output:ndjson`, which also accept `--file`: `cargo bake values output:ndjson`. Output tasks return their input, so `output:text --file report.txt output:json` writes both. JSON and NDJSON file extensions also select a format, and text is the default for other file extensions. Output files are relative to the project root, and their parent directories must exist. The `null` task consumes a result without printing it. Mark a custom task with `#[bake::task(output)]` if it handles output, or replace the default formatter by defining a task named `output`, which discovery uses in place of the built-in, or with `registry.replace("output", custom_output_task())`. A project task named `list` or `help` replaces those built-ins the same way.

The built-in input tasks are their counterparts: `input:text`, `input:lines`, `input:json`, and `input:ndjson` read standard input, or `--file PATH`, until its end, and return it for the following task: the whole input as a string, a stream of one string per line without its line ending, one JSON value, or a stream of one JSON value per line, skipping blank lines, so a large file is processed item by item. `input` infers the format from a JSON or NDJSON file extension and otherwise reads text, or takes `--format text`, `lines`, `json`, or `ndjson`, an `InputFormat`. A saved result can be read back later, and Bake can take data in a pipeline:

```sh
cargo bake cargo:setup:github:plan :: output:json --file plan.json
cargo bake input --file plan.json :: TASK
cat rows.ndjson | cargo bake input:ndjson :: TASK
```

An error names the file, or standard input, and for NDJSON the line, and items before an invalid line have already been passed on.

## Composition and hooks

Chain tasks with `::`. Bare task names also start a new task once the preceding task's positional arguments are filled. An unbounded positional `Vec<T>` consumes all bare arguments through the end of its invocation, so an explicit `::` is required before another task. Explicit separators make intent clearer:

```sh
cargo bake add 20 22 :: result
```

The entire chain is parsed and supplied values are type-checked before the first task runs. Execution stops at the first error. Validation calls `FromStr` before the adapter converts values again; argument parsers should be free of side effects.

Each invocation receives the same `Context`. It provides:

- `root()` — the project root determined by the launcher.
- `previous()` — the previous successful task's result, or `None` when it is a stream the running task is reading item by item; a task's `#[bake(input)]` parameter is the way to receive it.
- `insert`, `get`, `get_mut` — shared state indexed by Rust type.
- `call("task:name", &["--argument", "value"])` — invoke one task by its full registered name.
- `call_if_registered("task:name", &[...])` — invoke an optional task, returning `None` if it is not registered.
- `command("cargo")` — a `std::process::Command` configured to run in the project root.

A task can also be registered without the attribute, such as a test's stand-in for another task: `registry.register(Task::new(name, description, parameters, invoke))`, where `invoke` is a `fn(&mut Context, &Arguments) -> bake::Result<Outcome>` that reads its arguments with `Arguments::required` and its kin and returns, for example, `Ok(value.into())`.

Hooks are ordinary calls around an operation. For example, this repository's `release:prepare` task calls `build:check`, then `releases:notes`. Direct Rust function calls are also available when registry dispatch is unnecessary; they do not automatically update `previous()`.

Reusable tasks can invoke project-local hooks through the shared registry. The `bake-cargo` version tasks optionally call `cargo:after_version_bump`, passing the new workspace version. A project can define that task in its private `bake/` crate; if it is absent, the version bump continues without a hook.

## Reusable task libraries

Give the library a semantic Rust API, then expose its operations with the task attribute. Small adapters can resolve project-relative paths and translate command arguments. For example, a `bake_releases` library with a `read_notes` operation could expose a task directly from its crate root:

```rust,ignore
// src/lib.rs
#[bake::task]
pub fn notes(
    context: &mut bake::Context,
    version: String,
    #[bake(default = "releases.md")] path: std::path::PathBuf,
) -> bake::Result<String> {
    read_notes(&context.root().join(path), &version)
}
```

Keep the main Rust API accessible at the crate root, with modules for meaningful domain concepts. This function would be called as `bake_releases::notes` in Rust and `releases:notes` through Bake. Bake removes the leading `bake_` and converts remaining crate-name underscores to colons, so `bake_agent_context` supplies `agent:context`. Nested modules extend that namespace, with module-name underscores converted to hyphens. A matching namespace already expressed by wrapper modules is included only once. An operation whose signature already suits Bake can be annotated directly.

Explicit names retain their existing behavior: `name = "namespace:task"` specifies the entire name, while a short name uses only the defining module's namespace. This lets libraries preserve names such as a root `test` command. See the [migration guidance](context/task-libraries.md#align-an-existing-library) for existing library tasks whose default names gain a crate prefix.

Add the library as a Cargo dependency and reference it from the task binary so Rust includes its registration entries in the link:

```rust,ignore
use bake_releases as _;

fn main() -> std::process::ExitCode {
    bake::main()
}
```

This removes per-task registration and namespace boilerplate. Explicit `Registry::register` and `Registry::include` remain available when a project needs to assemble names dynamically. Duplicate discovered names are errors. The [Bake Releases](https://github.com/base-rs/bake-releases) library provides:

```sh
cargo bake releases:notes Unreleased
cargo bake releases:update v0.1.0
cargo bake releases:notes v0.1.0 --path releases.md
```

`update` renames the `Unreleased` heading in the file. It does not change package versions, commit, tag, or publish. Release headings use the documented ATX format such as `## v0.1.0`.

The companion [Bake Cargo](https://github.com/base-rs/bake-cargo) library provides Cargo workspace tasks, GitHub release creation, publishing workflow generation, GitHub release protections, and crates.io trusted publishers. Its shared version tasks optionally invoke `cargo:after_version_bump` with the new version. Base Rust projects use `base-project` in their private task package to supply the shared hook for license, release-note, and readme updates. `cargo:release` validates and packages a candidate for a reviewed release pull request. After the pull request merges, the workflow waits for the `crates-io` environment approval, publishes the workspace through trusted publishing, and creates the `vVERSION` tag after all uploads succeed. The initial publish can be followed by trusted-publisher setup with the explicit `cargo:bootstrap PACKAGE` task. Review its effects and package contents before invoking it.

The separately reusable [Bake License](https://github.com/base-rs/bake-license) library tracks Git authorship, refreshes `license.md`, removes the README License section, and updates Rust source copyright headers.

See the [task library guide](context/task-libraries.md) for more details on structuring and using reusable task libraries, and [Running Bake Tasks](context/running-tasks.md) for finding tasks, reading results, and handling failures from scripts and coding agents.

## Discovery and configuration

The `cargo-bake` launcher finds the task package through Cargo metadata. From a workspace member it defaults to the workspace's `bake/Cargo.toml`. Override the path with:

```toml
[workspace.metadata.bake]
manifest = "development/Cargo.toml"
```

`[package.metadata.bake]` takes precedence for the selected package; its path and execution root are relative to that package. Launcher options such as `--manifest-path PATH`, `--offline`, `--locked`, and `--release` go before the task name, and everything from the first task argument onward is forwarded to the task binary. See the [`cargo-bake` readme](https://github.com/base-rs/cargo-bake) for discovery rules and launcher options.

## Packages

| Published package | Rust library / executable | Purpose |
| --- | --- | --- |
| `bake` | `bake` | Task library: registry, arguments, context, and output |
| `cargo-bake` | `cargo-bake` | Cargo launcher for the private task package ([repository](https://github.com/base-rs/cargo-bake)) |
| `bake-macros` | `bake_macros` | Function attribute, re-exported by `bake` |
| `bake-releases` | `bake_releases` | Release-document tasks ([repository](https://github.com/base-rs/bake-releases)) |
| `bake-cargo` | `bake_cargo` | Cargo project and release tasks ([repository](https://github.com/base-rs/bake-cargo)) |
| `bake-license` | `bake_license` | License and copyright maintenance tasks ([repository](https://github.com/base-rs/bake-license)) |
| `bake-agent-context` | `bake_agent_context` | Dependency context tasks ([repository](https://github.com/base-rs/bake-agent-context)) |

For local development of the task binary, check out the task repositories beside this repository as `../bake-releases`, `../bake-cargo`, and `../bake-license`.

Tasks are synchronous in this initial implementation. An individual task can start a runtime or a subprocess; Bake imposes no async runtime dependency.

## Releasing

Prepare a release with `cargo bake cargo:release:patch` (or `minor`, `major`, or `bump --version X.Y.Z`) from a clean checkout of `main`; it bumps the version, commits with the `Release: vVERSION` trailer, validates the candidate, and opens the pull request. After review and merge, GitHub Actions publishes the release when the configured `crates-io` environment approves it, then creates or updates the matching GitHub Release from `releases.md`. Follow the shared [Releasing skill](https://github.com/base-rs/base-project/blob/main/context/releasing.md) for the standard process.

## Releases

<!-- bake-readme:releases:start -->

See [releases.md](releases.md) for the full release history.

### v0.29.0

- Show the task that produces a stream on the diagnostics it emits while producing its items, which showed the task reading them, such as `output`.
- Give a result a text form only when its task is marked `#[bake::task(text)]`, rather than whenever its type implements `Display`, so implementing `Display` for a type no longer changes how the tasks returning it print. Mark the tasks whose results should print readably, such as a result struct that implements `Display`. `text` requires a value, so a stream never has a text form, and `text` on an output task, whose text form is its input's, is an error.
- Choose what a task's result is by its type alone: an iterator of `Result` items is a fallible stream, any other iterator a stream, and anything else a value. A fallible stream's error, like a task's own, keeps its sources when it converts into a boxed error, and otherwise must implement `Display`; one that does neither is now a compile error, where its items were written as `{"Ok": ...}` and `{"Err": ...}` values.
- Report a result or error that cannot be a task's, such as a result without `Serialize`, at the task's return type, and a `text` task's result that is a stream or lacks `Display` at `text`, naming what is wrong, rather than at the attribute.
- Give a result a text form only when its task is marked text, and choose the rest by the result's type alone. ([#89](https://github.com/base-rs/bake/pull/89))
- Show the task that produces a stream on the diagnostics it emits while producing its items. ([#90](https://github.com/base-rs/bake/pull/90))

### v0.28.0

- Stop accepting `output --format raw`, the former name of `text`; use `text`. `OutputFormat` and `InputFormat` now come from `#[derive(bake::Choices)]`, so an unknown format reports `unknown value "..."; use ...`, as for other choices.
- Rename `Task::handles_output()` to `Task::output()` and `Task::produces_output()` to `Task::is_output()`, after `#[bake::task(output)]`.
- Remove `Registry::help()`, which duplicated the `help` and `list` tasks: run `help TASK` or `list` instead, as `cargo bake TASK --help` and `cargo bake --list` do.
- Remove the error that a leading `--json` gave since 0.24; it is now an unknown task like any other.
- When a task called with `Context::call` returns a stream that fails as the call reads it, restore the previous result's text form along with the result, instead of leaving the called task's.
- Return a task's outcome from its adapter instead of recording its text form and stream in the context. ([#86](https://github.com/base-rs/bake/pull/86))
- Write arrays whole through the stream writer, so each output format has one implementation. ([#87](https://github.com/base-rs/bake/pull/87))
- Split the macro crate into modules, and break up the task expansion. ([#85](https://github.com/base-rs/bake/pull/85))
- Name the output flag after the attribute, and remove Registry::help, the --json error, and a running wrapper. ([#84](https://github.com/base-rs/bake/pull/84))
- Derive the format enums with Choices, and stop accepting output --format raw. ([#83](https://github.com/base-rs/bake/pull/83))
- Declare built-in tasks once, with the builtin attribute alone. ([#82](https://github.com/base-rs/bake/pull/82))

### v0.27.0

- Return `Option<&Value>` from `Context::previous()`, which is `None` when the previous result was a stream that has already been read, where it was `null`. A task that reads the previous result, called while a stream is being read item by item, now fails with "the previous result was a stream that has already been read" rather than receiving `null`, and a called task whose stream fails while it is read whole leaves the previous result as it was, rather than `null`. Use a `#[bake(input)]` parameter to receive the previous result in a task.
- Fail a stream at an item that is an `Err` of any error type: one that converts into `Box<dyn std::error::Error + Send + Sync>`, such as `bake::Error`, a `Send + Sync` standard error, a boxed error, `anyhow::Error`, or `String`, keeps its sources, and any other that implements `Display` becomes an error with its message. A stream whose error type was also `Serialize`, such as `String` or `serde_json::Value`, was written as `{"Ok": ...}` and `{"Err": ...}` data. A `Vec` of `Result` items is still data; return an iterator to stream it.
- Keep the sources of a task's own error when it is a boxed error or `anyhow::Error`, which converted to their message alone. A boxed error that holds a stream item's error is now reported against the task that produced the stream, as a `bake::Error` is.
- Show each cause of an error once when an error shows its cause after its own message and `": "`, as `io::Error::other` and `anyhow` do, or shows only its cause, as a transparent wrapper does; causes were repeated. Leave out an empty message, so an error that only shows its cause no longer starts with `: `, and do not treat a message as already shown when it would split an ASCII word, so `std_outer` with the cause `outer` shows both.
- Let a task's `#[bake(input)]` parameter have any type that implements `Deserialize`, such as a plan read back with `input --file plan.json`, and name `bake::Stream` through an alias. A previous result that does not fit the type fails the task before it runs, naming the task. Input parameters were recognised by the names `Value` and `Stream`; references, `impl Trait`, and `_` are still rejected.
- Give a project's own output task a streamed result read whole, as other tasks receive it; it received `null`.
- Choose the `input` task's format with the new `bake::InputFormat`, which includes `lines`, so `input --format lines` works; it took an `OutputFormat`, which has no `lines`. `input --format raw`, which worked only because of that, is no longer accepted; use `text`.
- Mark `OutputFormat` and `InputFormat` `#[non_exhaustive]`, so formats can be added without breaking a `match`, and derive `Hash` for them.
- Remove `bake::Format`, the former name of `OutputFormat`, which next to `InputFormat` no longer said which format it was.
- Fail streams at an Err of any error type, not only bake::Error. ([#79](https://github.com/base-rs/bake/pull/79))
- Hold the previous result as a value or a stream, and return None from previous() while it is a stream. ([#80](https://github.com/base-rs/bake/pull/80))
- Give stream item errors to their producer without depending on call depth. ([#78](https://github.com/base-rs/bake/pull/78))
- Choose the input format with an InputFormat that includes lines. ([#77](https://github.com/base-rs/bake/pull/77))
- Take #\[bake(input)] parameters of any deserializable type through a bake::Input trait. ([#76](https://github.com/base-rs/bake/pull/76))

<!-- bake-readme:releases:end -->

## See Also

- [`base-project`](https://github.com/base-rs/base-project).
- [`bake-agent-context`](https://github.com/base-rs/bake-agent-context).

## Contributing

Please open an issue or pull request on [GitHub](https://github.com/base-rs/bake).

### Agent Context

Run `cargo bake agent:context:install` to install shared context and skills. Use `cargo bake agent:context:list` and `cargo bake agent:context:show` to discover relevant guides, follow `agents.md` if present, and apply skills under `.agents/skills/`. The installer preserves repository-owned `agents.md`; it does not create or regenerate that file.
