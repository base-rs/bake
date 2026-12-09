// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

use crate::{Arguments, Parameter, Result};

/// A group of named options that several tasks share.
///
/// Derive it for a struct with named fields, then add the struct to a task with `#[bake(flatten)]`. Each field becomes one of the task's named options, with the same options and conversions as a task parameter: `#[bake(default = ...)]`, `#[bake(help = "...")]`, `Option` and `Vec` fields, and `bool` flags. A scalar field without a default is a required named option; fields cannot be positional. A field can itself be another group with `#[bake(flatten)]`.
///
/// ```
/// #[derive(bake::Options)]
/// struct Target {
///     #[bake(default = "app", help = "Package to measure.")]
///     package: String,
///     #[bake(help = "Cases to measure; repeat for more than one.")]
///     cases: Vec<String>,
/// }
///
/// /// Measure the target under Callgrind.
/// #[bake::task]
/// fn callgrind(#[bake(flatten)] target: Target, #[bake(default = 6)] samples: usize) -> bake::Result<String> {
///     Ok(format!("{} {:?} {samples}", target.package, target.cases))
/// }
/// # let task = callgrind_task();
/// # assert_eq!(task.parameters().iter().map(bake::Parameter::name).collect::<Vec<_>>(), ["package", "cases", "samples"]);
/// ```
///
/// The group's options are listed in the task's help like its own parameters. A name used by both a group and the task, or by two groups, makes the task invalid, and registering or discovering it fails with a duplicate parameter error.
pub trait Options: Sized {
    /// The group's named options, in field order.
    fn parameters() -> Vec<Parameter>;

    /// Read the group from a task invocation's parsed arguments.
    fn from_arguments(arguments: &Arguments) -> Result<Self>;
}
