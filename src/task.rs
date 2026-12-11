// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

use crate::outcome::Outcome;
use crate::{Arguments, Context, Parameter, Result, Value};

/// A function's command metadata and generated invocation adapter.
pub struct Task {
    pub(crate) name: String,
    pub(crate) description: String,
    pub(crate) parameters: Vec<Parameter>,
    pub(crate) handler: Handler,
    pub(crate) output: bool,
    pub(crate) reads_stream: bool,
    pub(crate) builtin: bool,
}

impl Task {
    pub fn new(
        name: impl Into<String>,
        description: impl Into<String>,
        parameters: Vec<Parameter>,
        invoke: fn(&mut Context, &Arguments) -> Result<Value>,
    ) -> Self {
        Self::with_handler(
            name.into(),
            description.into(),
            parameters,
            Handler::Value(invoke),
        )
    }

    /// A task whose generated adapter returns its outcome: its result, and
    /// the result's text form.
    pub(crate) fn generated(
        name: impl Into<String>,
        description: impl Into<String>,
        parameters: Vec<Parameter>,
        invoke: fn(&mut Context, &Arguments) -> Result<Outcome>,
    ) -> Self {
        Self::with_handler(
            name.into(),
            description.into(),
            parameters,
            Handler::Outcome(invoke),
        )
    }

    fn with_handler(
        name: String,
        description: String,
        parameters: Vec<Parameter>,
        handler: Handler,
    ) -> Self {
        Self {
            name,
            description,
            parameters,
            handler,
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

/// How a task runs: a function written by hand returns a value, and a
/// generated adapter its outcome.
#[derive(Clone, Copy)]
pub(crate) enum Handler {
    Value(fn(&mut Context, &Arguments) -> Result<Value>),
    Outcome(fn(&mut Context, &Arguments) -> Result<Outcome>),
}

impl Handler {
    pub(crate) fn invoke(self, context: &mut Context, arguments: &Arguments) -> Result<Outcome> {
        match self {
            Self::Value(invoke) => invoke(context, arguments).map(Outcome::value),
            Self::Outcome(invoke) => invoke(context, arguments),
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A task adapter that does nothing, for tests that only need metadata.
    pub(crate) fn handler(_: &mut Context, _: &Arguments) -> Result<Value> {
        Ok(Value::Null)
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
        task.handler
            .invoke(&mut context, &Arguments::default())
            .unwrap();

        let output_task = task.output();
        assert!(output_task.is_output());
    }
}
