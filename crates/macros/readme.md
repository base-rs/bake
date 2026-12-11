# Bake task macros

Procedural macros for `bake`. Most users access the attribute through `#[bake::task]`, re-exported by the core library.

The attribute preserves the original synchronous function and generates a sibling `function_task()` returning a task descriptor. It also adds the descriptor to Bake's link-time registration table for `Registry::discover()`. For unnamed library tasks, a Rust crate name beginning with `bake_` supplies a default namespace: remove the prefix and replace remaining underscores with colons. Nested modules extend that namespace; matching module prefixes are included only once. Cargo binary targets keep their module-based names.

The macro emits constant-evaluated name construction using the defining `module_path!()`. The generated descriptor already contains the final name; manual registration and discovery use the same name. Discovery validates task metadata and detects collisions across linked crates.

Use `name = "namespace:task"` to override the entire command name. A short explicit name uses only the defining module's namespace, preserving existing aliases and root commands. Use `runtime = ::alias` if the core dependency was renamed from bake.

Use `#[bake::task(text)]` to give a task's result its `Display` output as its text form, which the default output prints instead of an outline; the result must be a value, not a stream. Use `#[bake::task(output)]` when a task handles its own user-facing output. Use `#[bake(input)] input: T` to receive the result from the preceding task, deserialized into `T`, which is `bake::Value` or any other type that implements `Deserialize`, or `#[bake(input)] items: bake::Stream<T>` to read it item by item.

`#[derive(bake::Choices)]` implements `bake::Choices`, `FromStr`, and `Display` for an enum whose variants have no fields, so help lists its values.

`#[derive(bake::Options)]` implements `bake::Options` for a struct with named fields, whose fields become named options of every task that adds the struct with `#[bake(flatten)]`. Fields take the same options as task parameters, except `positional`, `context`, and `input`.

Tasks accept owned FromStr arguments and an optional context reference. They return a `Result` whose successful value is a serializable value, an iterator of serializable items, or an iterator of `Result` items, and whose error converts into `Box<dyn std::error::Error + Send + Sync>` or implements `Display`. The macro rejects async, unsafe, foreign, generic, variadic, and receiver-based signatures.

See the [workspace documentation](https://github.com/base-rs/bake) for examples.
