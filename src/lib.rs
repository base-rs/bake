// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

//! Composable development tasks with typed arguments and shared context.
//!
//! Task attributes generate a sibling `function_task()` descriptor while
//! preserving the original function for ordinary Rust calls. Descriptors contain
//! their compile-time command names. Collect them with [`Registry::discover`]
//! or register them explicitly, then call [`Registry::run`] from your task binary.
extern crate self as bake;

mod arguments;
mod choices;
mod context;
mod error;
mod help;
mod input;
mod input_format;
mod input_parameter;
mod options;
mod outcome;
mod outline;
mod output;
mod output_format;
mod parameter;
mod process;
mod registry;
mod stream;
mod task;
mod task_error;
mod task_name;

#[doc(hidden)]
pub mod __private {
    pub use crate::choices::{ChoicesOf, HasChoices, NoChoices, with_choices};
    pub use crate::input_parameter::Input;
    pub use crate::outcome::{
        DataResult, DisplayResult, ErrorStreamResult, MessageStreamResult, Outcome, OutcomeResult,
        ResultOf, StreamResult, ValueResult,
    };
    pub use crate::registry::{TASK_REGISTRATIONS, TaskRegistration};
    pub use crate::stream::reads_stream;
    pub use crate::task_error::{BakeKind, Kind, MessageKind, StdKind};
    pub use crate::task_name::TaskName;

    /// Mark a task as one of Bake's own.
    pub fn builtin(task: crate::Task) -> crate::Task {
        task.builtin()
    }

    /// A task whose generated adapter returns its outcome.
    pub fn task(
        name: &str,
        description: &str,
        parameters: Vec<crate::Parameter>,
        invoke: fn(&mut crate::Context, &crate::Arguments) -> crate::Result<Outcome>,
    ) -> crate::Task {
        crate::Task::generated(name, description, parameters, invoke)
    }
    pub use linkme;
}

pub use arguments::Arguments;
pub use bake_macros::{Choices, Options, task};
pub use choices::Choices;
pub use context::Context;
pub use error::{Error, Result};
pub use input_format::InputFormat;
pub use options::Options;
pub use output_format::OutputFormat;
pub use parameter::Parameter;
pub use process::main;
pub use registry::Registry;
pub use serde_json::Value;
pub use stream::Stream;
pub use task::Task;

/// Convert a task's output into the shared, serializable result format.
pub fn value(output: impl serde::Serialize) -> Result<Value> {
    serde_json::to_value(output).map_err(Error::from)
}
