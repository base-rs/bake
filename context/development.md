# Development Context

This guide summarizes the implementation and task composition in the Bake repository. It complements the public usage guides in this directory.

## Purpose

Bake is a Cargo-compatible task runner inspired by Samuel Williams's Ruby Bake. The project-local task binary contains ordinary typed Rust functions. The separate [`cargo-bake`](https://github.com/base-rs/cargo-bake) launcher discovers and runs that binary through Cargo. `#[bake::task]` registers functions for `Registry::discover()`. Library crates named `bake_*` supply default task prefixes, extended by nested Rust modules. Project binaries keep module-based naming. Task library dependencies must be referenced by the executable to make the linker include them.

## Source map

- src/arguments.rs: typed validation and command-line parsing.
- src/parameter.rs: task parameter metadata and builders.
- src/choices.rs: the `Choices` trait for types with a fixed set of names, which help shows, and its detection in the task adapter.
- src/options.rs: the `Options` trait for option groups, which `#[derive(bake::Options)]` implements and `#[bake(flatten)]` adds to a task.
- src/task.rs: task descriptor and handler interface: a hand-written function returns a value, and a generated adapter its outcome.
- src/task_name.rs: constant-evaluated crate and module namespace inference.
- src/registry.rs: registration, namespace imports, command planning, and output.
- src/process.rs: `bake::main()`, which installs `base-console`, runs the discovered tasks, and reports errors.
- src/help.rs: the built-in `list` and `help` tasks and their data, the task list and task help text, text wrapping, and suggestions for mistyped names.
- src/output_format.rs: supported output formats and their names.
- src/input_parameter.rs: the internal `Input` trait, which decides how the previous result reaches a task's `#[bake(input)]` parameter: deserialized whole, or as a `bake::Stream`.
- src/outcome.rs: a task's outcome, its result as a value or a stream with the text form a `#[bake::task(text)]` task gives it, and the generated adapter's compile-time choice of it: a fallible stream for an iterator of `Result` items, a stream for any other iterator, and a value for anything else.
- src/stream.rs: `bake::Stream`, which a task's `#[bake(input)]` parameter reads a previous result through, item by item.
- src/input.rs: the `input` and `input:*` tasks, which read standard input or a file into a chain.
- src/input_format.rs: the formats the input tasks read, and their names.
- src/output.rs: replaceable default output, text/JSON/NDJSON formatting, the `output:*` shorthand tasks, and null sink.
- src/outline.rs: the outline of `key: value` lines that the `text` format writes for structured results without a text form.
- src/context.rs: shared state, project root, the previous outcome, nested calls.
- crates/macros/: task attribute and generated adapters; re-exported by bake.
- [bake-releases](https://github.com/base-rs/bake-releases): release-document parsing and reusable notes/update tasks.
- [bake-cargo](https://github.com/base-rs/bake-cargo): Cargo workspace, version, GitHub release, and publishing tasks.
- [bake-license](https://github.com/base-rs/bake-license): license documents and Rust source copyright maintenance.
- [bake-agent-context](https://github.com/base-rs/bake-agent-context): dependency context discovery, inspection, and installation.
- bake/: this repository's task binary and examples of composition.

The task binary links reusable task libraries through dependencies declared in `bake/Cargo.toml`; each library must be referenced by the executable so its registered tasks are linked into the binary.

## Important boundaries

- Task registration uses linkme's linker inventory. It is static, not a dynamic plugin ABI. Dependencies that contribute tasks must be referenced in the task binary, e.g. `use bake_releases as _;`.
- The macro resolves names through Rust constant evaluation. Generated descriptors have their final names before discovery; the registry validates and collects them.
- The `cargo-bake` launcher lives in its own repository and is versioned independently. It does not link this library: it runs the task binary through Cargo, with the project root as the working directory and in `BAKE_PROJECT_ROOT`, which `Registry` reads for `Context::root()`. Keep that variable compatible.
- Package-level configuration takes precedence over workspace-level configuration.
- The core is synchronous. An async runtime can be owned by an individual task.
- A chain shares one Context. Nested calls use full registered names and update previous() on success. Calls are limited to 64 nested invocations.
- The previous result is one state in `Context`: a value; a stream not yet read, which `invoke` reads whole for any task not marked as reading streams; or a stream the running task has taken to read item by item, which `previous()` reports as `None` and reading it whole reports as an error. A called task that fails leaves the previous result as it left it: a value it did not read, or the outcome of a call it made before failing. A called task whose stream fails while `Context::call` reads it restores the previous outcome, with its text form.
- The registry includes `output` and `null`. It invokes `output` after the last task unless that task handles output. Reusable namespace imports skip these built-ins.
- `#[bake(input)] value: T` injects the previous result through the internal `Input` trait: any deserializable type, such as `bake::Value`, reads it whole, and `bake::Stream<T>` item by item, which `Input::READS_STREAM` tells the generated code, so the task is marked as reading streams and a stream reaches it unread. The built-in output tasks are marked too, and every other task, including a project's own output tasks, receives a stream read whole. An item's error belongs to the task that produced the stream: `Context::invoke` marks it so when it takes the stream on, and the tasks it passes through leave it so, while `Context::call` hands an error in a called task's stream to its caller as an ordinary failure of that task. The default output task returns that result after writing it, so later tasks can reuse it.
- Supplied values are validated before execution, then parsed by generated adapters. Default expressions run at invocation time.
- Required scalars are positional; `Option` and `Vec` are named by default. The opt-in positional `Vec` is unbounded and ends only at `::` or the end of the invocation, so it must be the last positional argument.
- Release documents use unindented ATX headings and fenced code blocks. This is a deliberate narrow document format, not a complete CommonMark parser.
- The release updater replaces the document through a temporary file in the same directory, preserving file permissions. It follows an existing symlink to its target.

## Useful commands

Install the launcher before running the Bake commands below:

```sh
cargo install cargo-bake --locked
```

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo bake --locked test --all-targets true
cargo bake --locked test:coverage --all-targets true
cargo bake --locked --list
cargo bake --locked test:external
cargo bake --locked greet Samuel --excited
cargo bake --locked releases:notes Unreleased
```

The private task binary links `bake-test`, which registers `test` and `test:external`. Selected downstream Bake projects are listed in the root `Cargo.toml` under `[workspace.metadata.bake.test.external]`. The external task checks those projects against the local workspace crates and keeps their checkouts under the ignored `external/` directory. The External Tests workflow runs the same task on pushes and pull requests.

The Test workflow runs `cargo bake --locked test` on macOS and the coverage task on Ubuntu. Windows skips `cargo bake --locked test` because the task binary is part of this workspace and Windows cannot replace its executable while it is running; the Windows coverage job runs the tests. The Ubuntu job also runs formatting and Clippy. Coverage runs workspace and documentation tests, invokes the optional `test:before` hook, and requires 100% line coverage. The External Tests workflow is separate because this workspace lists selected downstream projects in `[workspace.metadata.bake.test.external]`.

Follow the current session's instructions about adding or running tests. Use --offline with a populated Cargo cache when network access is unavailable.

Inspect actual workflow results before claiming verification on another platform.

For release preparation and registry setup, follow the shared [Releasing skill](https://github.com/base-rs/base-project/blob/main/context/releasing.md). Publishing must be explicitly requested; ordinary development commands do not release anything.
