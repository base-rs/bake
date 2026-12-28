# Releases

## v0.30.1

- Run CI only on Linux, since nothing in Bake runs only on Windows now that the launcher lives in cargo-bake. ([#96](https://github.com/base-rs/bake/pull/96))
- Publish each release when its pull request merges, using Bake Cargo 0.15.0. ([#94](https://github.com/base-rs/bake/pull/94))

## v0.30.0

**Breaking changes**

- a function given to `Task::new` returns `Ok(value.into())` where it returned `Ok(value)`. Across base-rs, only tests do this: here, and in base-project and bake-test, which will change with their bake 0.30 update. ([#92](https://github.com/base-rs/bake/pull/92))

**Changes**

- Take a function returning a `bake::Outcome`, rather than a `Value`, in `Task::new`, so a task registered by hand can return a stream or a text form as any other can: return `Ok(value.into())` where it returned `Ok(value)`. A task has one kind of function, whether `#[bake::task]` generates it or it is written by hand.
- Let a `#[bake::task]` function return a `bake::Outcome`, now public, to choose between a value and a stream when it runs: `Outcome::value`, `Outcome::with_text` for a value with a text form, or `Outcome::stream`.
- Make Outcome public and the one thing a task's function returns, by hand or generated. ([#92](https://github.com/base-rs/bake/pull/92))

## v0.29.0

- Show the task that produces a stream on the diagnostics it emits while producing its items, which showed the task reading them, such as `output`.
- Give a result a text form only when its task is marked `#[bake::task(text)]`, rather than whenever its type implements `Display`, so implementing `Display` for a type no longer changes how the tasks returning it print. Mark the tasks whose results should print readably, such as a result struct that implements `Display`. `text` requires a value, so a stream never has a text form, and `text` on an output task, whose text form is its input's, is an error.
- Choose what a task's result is by its type alone: an iterator of `Result` items is a fallible stream, any other iterator a stream, and anything else a value. A fallible stream's error, like a task's own, keeps its sources when it converts into a boxed error, and otherwise must implement `Display`; one that does neither is now a compile error, where its items were written as `{"Ok": ...}` and `{"Err": ...}` values.
- Report a result or error that cannot be a task's, such as a result without `Serialize`, at the task's return type, and a `text` task's result that is a stream or lacks `Display` at `text`, naming what is wrong, rather than at the attribute.
- Give a result a text form only when its task is marked text, and choose the rest by the result's type alone. ([#89](https://github.com/base-rs/bake/pull/89))
- Show the task that produces a stream on the diagnostics it emits while producing its items. ([#90](https://github.com/base-rs/bake/pull/90))

## v0.28.0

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

## v0.27.0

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

## v0.26.0

- Add the built-in `input`, `input:text`, `input:json`, and `input:ndjson` tasks, the counterparts of the output tasks: they read standard input, or `--file PATH`, as text, one JSON value, or a stream of one JSON value per line, and pass it to the following task, so saved results can be read back and data piped into a chain.
- Let a task read the previous result item by item with a `#[bake(input)] items: bake::Stream<T>` parameter, which deserializes each item into `T`, `bake::Value` by default, as it is read, so a chain of tasks processes a stream with flat memory. A stream reaches such a task unread, an array as its elements, and `null` as no items.
- Let a task stream fallible items by returning an iterator of `bake::Result` items: each `Ok` value is an item, and an `Err` fails the command when it is read. An item's error, including one from reading `input:ndjson`, is now reported against the task that produced the stream, rather than the task that read it.
- Add the built-in `input:lines` task, which reads standard input, or `--file PATH`, as a stream of one string per line.
- Let tasks read a stream item by item with bake::Stream, stream fallible items, and add input:lines. ([#74](https://github.com/base-rs/bake/pull/74))
- Add input tasks that read standard input or a file into a chain. ([#73](https://github.com/base-rs/bake/pull/73))
- Update the task tooling to bake 0.25, bake-cargo 0.13.1, and base-project 0.1.16. ([#72](https://github.com/base-rs/bake/pull/72))

## v0.25.0

- Say that text output writes a streamed string item as it is, which may span several lines, and that `output:ndjson` is the format with exactly one line per item.
- Print a structured result that has no text form, including a `bake::Value`, as an outline of `key: value` lines, `- item` lines, and indented nested values instead of pretty JSON, so the default output of tasks that return data is readable. Use `:: output:json` for JSON, as before.
- Warn when `RUST_LOG` is not a valid filter, instead of silently showing the default diagnostics, `info` and above.

## v0.24.0

- Remove the leading `--json` flag: end a chain with `:: output:json` to write its result as JSON, which works for every task, including `list` and `help`. A leading `--json` now fails with that advice. Errors and diagnostics on stderr follow [`base-console`](https://github.com/base-rs/base-console): text on a terminal and newline-delimited JSON otherwise, or as `CONSOLE_OUTPUT=json` or `CONSOLE_OUTPUT=text` chooses. Requires `base-console` 0.1.2.
- Stream results: a task can return an iterator whose items implement `Serialize`, and output tasks write each item as it is produced, one line each for `text` and `ndjson` and element by element for `json`, so a large result never has to fit in memory. Other following tasks and `Context::call` receive the items collected. Output is now written to stdout as it is produced rather than when the command finishes.
- Measure help text by display width, so names and descriptions with wide characters, such as most CJK text, align and wrap correctly.
- Show the values of parameters that take one of a fixed set of names in help, as in `--format <text|json|ndjson>`, and as `choices` in the task listing. Derive `bake::Choices` for an enum whose variants have no fields to get its `FromStr` and `Display` with kebab-case names, or implement the trait by hand.
- Use the first paragraph of an option group field's documentation comment as its help, unless `#[bake(help = "...")]` gives other text.
- Recommend how task libraries make side effects visible: tasks that act outside the checkout say so in their first sentence, log each side effect with `tracing`, and offer a `--dry` option or a `:plan` task when someone would want to check first.
- Add [Running Bake Tasks](context/running-tasks.md), installed with the other context, which tells scripts and coding agents to end a chain with `:: output:json` for data and how to read errors, and recommend that tasks say how to fix what they report and return the next step when they leave work for someone else.
- Report errors with a summary, the failing task, and its kind as fields: `task` for an unknown task, `argument` for an invalid command line, and `failure` for a task that returned an error. The error's message and causes no longer repeat the task name.
- Let a project task named like a built-in, `list`, `help`, `output`, or `null`, replace the built-in when tasks are discovered, as `Registry::replace` does, rather than failing discovery with a duplicate task.
- Add the built-in `list` and `help` tasks, which `--list` and `TASK --help` now run. Their text forms are the task list and task help as before, and their data describes each task: its name, summary, description, and parameters, with each parameter's type, command-line option, default, and help. `cargo bake list :: output:json` and `cargo bake help greet :: output:json` give it to scripts and agents. A project task named `list` or `help` replaces the built-in.
- Give results a text form: when a task's result type implements `Display`, and is not `bake::Value`, the `text` format, the default, prints its `Display` output, while `output:json` still gives its data. Strings and numbers print as before. Output tasks pass the text form on, and `Context::previous_text()` exposes it to custom output tasks.
- Add the built-in tasks `output:text`, `output:json`, and `output:ndjson`, shorthands for `output --format ...` that also accept `--file`, so a chain reads `cargo bake values output:ndjson`.
- Rename the default output format from `raw` to `text`, including the Rust variant: `OutputFormat::Raw` is now `OutputFormat::Text`, which breaks code that names it. `--format raw` is still accepted.
- Add `bake::main()`, so a task binary's `main` is `fn main() -> ExitCode { bake::main() }`. It discovers the linked tasks, runs the command line, and reports any error through [`base-console`](https://github.com/base-rs/base-console): terminal text when stderr is a terminal, and newline-delimited JSON otherwise, with each cause listed once. `RUST_LOG` selects diagnostics, defaulting to `info`, but never hides the error that fails the command. Each task runs in a `tracing` span named `task`, so diagnostics show which task emitted them. `Registry::run()` still returns errors to callers that report them themselves.
- Print a `bake::Error` the same way with `Debug` as with `Display`, so a task binary whose `main` returns `bake::Result` reports `Error: greet: missing argument "name"` rather than `Error: Error { message: "greet: missing argument \"name\"" }`.

## v0.23.0

- Reformat task help: the task's documentation comes first, then a usage line, then positional arguments and named options in separate aligned sections, such as `--repeat <usize>    [default: 1]`. Each entry notes only what differs from the usual case for its kind, and empty sections are omitted. Lines longer than 100 columns wrap, keeping the documentation's own line breaks, lists, and code blocks.
- Align `--list` to the longest task name and show the first paragraph of each task's documentation, wrapped, instead of its first line.
- Accept `--help` and `-h` anywhere among a task's arguments, including in a chain or after an invalid argument, and `-h` on its own for the task list. A positional `-h` now needs `--` before it, and a named option can no longer be called `help`: the task attribute rejects it, and so does registering a task built by hand. A positional parameter called `help` still works.
- Suggest the closest task or argument name when one is unknown, such as `did you mean "test:coverage"?`, and otherwise point to `--list` or the task's `--help`.
- Let a task parameter share its task function's name, which failed to compile with `expected function` (E0618) because the generated adapter's local variable hid the function. The task library guidelines now recommend naming parameters and option groups for what they hold instead.

## v0.22.0

- Recommend open-ended minimum requirements, such as `bake = ">=0.20"`, for task libraries and task binaries, instead of `bake = "0"`: a requirement that excludes the `bake` a task binary selects makes Cargo link a second `bake`, whose tasks are not discovered.
- Add option groups: `#[derive(bake::Options)]` on a struct makes its fields named options, and `#[bake(flatten)] target: Target` adds them to a task, so tasks that share options declare their names, defaults, and help once. Fields take the same options as task parameters, except `positional`, `context`, and `input`, and a group can flatten another. A name used twice in one task is reported when the task is registered.
- Name the task in errors about its parameters, such as `task "measure": duplicate parameter "package"`, which reported only the parameter.

## v0.21.0

- Keep the sources of task errors. A task error that implements `std::error::Error + Send + Sync` is no longer flattened to its message: a failed task reports each cause (`task: error: cause`), and `source()` returns the task's error. `bake::Error` keeps the error it wraps in its `From` conversions and gains `Error::with_source`. Errors that only implement `Display` are reported by their message, as before.
- Let a named `bool` argument be a flag: `--verbose` alone means `true`. `--verbose true` and `--verbose false` still work, since a flag takes the next token only when it is `true` or `false`. Task help shows such arguments as `--verbose [true|false]`, and argument errors name the flag as typed, such as `argument --repeat requires a value` and `unknown argument --unknown-flag`.
- Move the `cargo-bake` launcher to the separate [`cargo-bake`](https://github.com/base-rs/cargo-bake) package, versioned independently of the library, and stop providing the executable from `bake`. Install it with `cargo install cargo-bake --locked`, after `cargo uninstall bake` if you installed the launcher from `bake` 0.20; task packages keep depending on the `bake` library as before.

## v0.20.2

- Show parameter types without module paths in task help and argument errors, such as `String` instead of `alloc::string::String`.
- Declare Rust 1.88 as the minimum supported version of `bake` and `bake-macros` in `rust-version`, for the let-chains in `bake-macros`, and check it in CI.

## v0.20.1

- Update project tooling, repository links, and task-library guidance for the `base-rs` organization and `base-project`.

## v0.20.0

- Ship the `cargo-bake` launcher in the `bake` package, installed with `cargo install bake --locked`. Stop publishing a separate `socketry-cargo-bake` package; existing users should uninstall it before installing the combined package.

## v0.19.2

- Give `Parameter` and `OutputFormat` dedicated source files; preserve `Format` as a compatibility alias and refresh dependency setup examples.

## v0.19.1

- Keep generated dependency skills out of the tracked repository.

- Adopt `socketry-project` 0.3.7 for shared project tasks and Markdown normalization.

- Require the aggregate test and coverage result for pull request merges.

- Refresh dependency examples and repository-owned agent guidance.

## v0.19.0

- Support unbounded positional `Vec<T>` task arguments with `#[bake(positional)]`. Require `::` before chaining another task.

## v0.18.0

- Derive default task namespaces from `bake_*` library crate names, stripping `bake_` and translating remaining underscores to colons. Preserve explicit names, project binary names, and matching module prefixes. Existing unnamed library tasks outside those prefixes gain a namespace; use explicit names to retain their previous commands.
- Use `bake = "0"` for reusable task libraries so linked crates resolve one Bake 0.x version and share its task registry.
- Resolve task names at compile time. Generated descriptors now include their full namespaces, making manual registration and automatic discovery agree. Manual registries that added those namespaces with `Registry::include` should register the descriptors directly to avoid repeating the prefix.
- Document semantic task-library APIs, crate-derived namespaces, and testing conventions aligned with `socketry-project`.

## v0.17.4

- Use the shared `socketry-project` Releasing skill for the standard release process and remove references to the duplicate Bake Cargo publishing context.

## v0.17.3

- Align the Readme's contribution guidance with Bake Readme conventions.
- Remove the local Bake alias and install the launcher explicitly for repository tasks.
- Require complete line coverage in CI with the standard Bake coverage task.

## v0.17.2

- Add `cargo bake --regenerate` to create and synchronize a project's private task crate.
- Integrate project release, license, agent-context, Readme, and external-test tasks.
- Add external tests for six downstream Socketry projects.

## v0.17.1

- Create or update GitHub Releases after successful crates.io publication.
- Resolve the local task crate during version updates.

## v0.17.0

- Publish the core library under the `bake` package name.
- Publish task authoring and development guides under `context/`.
- Add Bake Agent Context tasks to the project task executable.
- Move repository-only conventions and release instructions under `.agents/`.

## v0.2.1

- Add optional namespaced task hooks for composing project-specific automation.

## v0.2.0

- Separate Cargo release tasks into `bake-cargo` and add reusable Rust license maintenance in `bake-license`.
- Publish from reviewed release changes and create version tags after successful crate uploads.
- Document release candidate checks and the required crates.io environment approval.

## v0.1.0

- Add a Cargo launcher for compiled project-local task crates.
- Generate task descriptors, typed arguments, defaults, and help from Rust functions.
- Support explicit namespaces, reusable task libraries, chained results, and shared context.
- Add release-note extraction and updates for releases.md documents.
- Establish Rust conventions, agent context, and cross-platform continuous integration.
- Add GitHub Actions publishing to crates.io through trusted publishing.
