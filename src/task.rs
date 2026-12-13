// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

use crate::{Arguments, Context, Outcome, Parameter, Result};

/// A task: its name, description, and parameters, and the function that runs
/// it.
pub struct Task {
    pub(crate) name: String,
    pub(crate) description: String,
    pub(crate) parameters: Vec<Parameter>,
    pub(crate) invoke: fn(&mut Context, &Arguments) -> Result<Outcome>,
    pub(crate) output: bool,
    pub(crate) reads_stream: bool,
    pub(crate) builtin: bool,
}

impl Task {
    /// A task that runs `invoke` with its arguments. `#[bake::task]` makes
    /// one for a function, with an `invoke` that reads its arguments and
    /// returns its result's [`Outcome`]; one written by hand, such as a
    /// test's stand-in for another task, returns an outcome itself.
    pub fn new(
        name: impl Into<String>,
        description: impl Into<String>,
        parameters: Vec<Parameter>,
        invoke: fn(&mut Context, &Arguments) -> Result<Outcome>,
    ) -> Self {
        Self {
            name: name.into(),
            description: description.into(),
            parameters,
            invoke,
            output: false,
            reads_stream: false,
            builtin: false,
        }
    }

    /// Mark a task as an output task, responsible for its own user-facing
    /// output, as `#[bake::task(output)]` does: a chain that ends with one is
    /// not written again by the default `output` task, and the text form of
    /// its input stays the text form of its result.
    pub fn output(mut self) -> Self {
        self.output = true;
        self
    }

    /// Mark a task as reading the previous result as a stream, so a streamed
    /// result reaches it unread instead of collected into an array. Tasks with
    /// a `#[bake(input)]` [`Stream`](crate::Stream) parameter are marked.
    pub(crate) fn reads_stream(mut self) -> Self {
        self.reads_stream = true;
        self
    }

    /// Mark a task as one of Bake's own, which the registry starts with and a
    /// project's task of the same name replaces.
    pub(crate) fn builtin(mut self) -> Self {
        self.builtin = true;
        self
    }

    pub fn name(&self) -> &str {
        &self.name
    }
    pub fn description(&self) -> &str {
        &self.description
    }
    pub fn parameters(&self) -> &[Parameter] {
        &self.parameters
    }
    /// Whether this is an output task.
    pub fn is_output(&self) -> bool {
        self.output
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::Value;

    /// A task adapter that does nothing, for tests that only need metadata.
    pub(crate) fn handler(_: &mut Context, _: &Arguments) -> Result<Outcome> {
        Ok(Value::Null.into())
    }

    #[test]
    fn exposes_task_metadata_and_output_behavior() {
        let parameter = Parameter::new::<String>("name");
        let task = Task::new("greet", "Greet someone.", vec![parameter], handler);
        assert_eq!(task.name(), "greet");
        assert_eq!(task.description(), "Greet someone.");
        assert_eq!(task.parameters()[0].name(), "name");
        assert!(!task.is_output());

        let mut context = crate::Registry::new().context(".");
        (task.invoke)(&mut context, &Arguments::default()).unwrap();

        let output_task = task.output();
        assert!(output_task.is_output());
    }
}
