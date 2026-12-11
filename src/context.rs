// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

use crate::error::Kind;
use crate::registry::{Invocation, Plan};
use crate::stream::Items;
use crate::{Error, Registry, Result, Value};
use std::any::{Any, TypeId};
use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

/// The previous task's result: a value, or a stream until it is read.
enum Previous {
    /// A result read whole.
    Value(Value),
    /// A streamed result, not yet read.
    Stream(Items),
    /// A streamed result that the running task has taken to read item by
    /// item, so it cannot also be read whole.
    Read,
}

/// Execution state shared by a chain of tasks and their nested calls.
///
/// A context is synchronous and confined to its caller. No global current
/// directory or environment changes are needed for task execution.
pub struct Context {
    root: PathBuf,
    registry: Arc<Registry>,
    previous: Previous,
    /// The previous result's text form, if its type implements `Display`.
    previous_text: Option<String>,
    /// The text form the running task's adapter recorded, and its call depth.
    pending_text: Option<(usize, Option<String>)>,
    state: HashMap<TypeId, Box<dyn Any>>,
    depth: usize,
    terminal_output: String,
    /// Where output goes as it is written, for a command run as a process;
    /// otherwise output is collected in `terminal_output`.
    writer: Option<Box<dyn Write>>,
    /// The first error writing to `writer` from `write_output`.
    write_error: Option<Error>,
    /// The stream the running task's adapter recorded, and its call depth.
    pending_stream: Option<(usize, Items)>,
}

impl Context {
    pub(crate) fn new(root: PathBuf, registry: Arc<Registry>) -> Self {
        Self {
            root,
            registry,
            previous: Previous::Value(Value::Null),
            previous_text: None,
            pending_text: None,
            state: HashMap::new(),
            depth: 0,
            terminal_output: String::new(),
            writer: None,
            write_error: None,
            pending_stream: None,
        }
    }
    pub(crate) fn registry(&self) -> &Registry {
        &self.registry
    }
    pub fn root(&self) -> &Path {
        &self.root
    }
    /// The previous task's result, or `None` when it is a stream that the
    /// running task has taken to read item by item, as a task with a
    /// `#[bake(input)]` [`Stream`](crate::Stream) parameter does. Any other
    /// task receives a streamed result read whole, so it sees `Some`.
    pub fn previous(&self) -> Option<&Value> {
        match &self.previous {
            Previous::Value(value) => Some(value),
            Previous::Stream(_) | Previous::Read => None,
        }
    }
    /// The previous result's text form: its `Display` output, when the task's
    /// result type implements `Display` and is not a [`Value`]. The `text`
    /// output format writes it instead of the data.
    pub fn previous_text(&self) -> Option<&str> {
        self.previous_text.as_deref()
    }
    pub(crate) fn set_text(&mut self, text: Option<String>) {
        self.pending_text = Some((self.depth, text));
    }
    /// Add user-facing output to the command result. Task diagnostics should use stderr.
    ///
    /// When the command runs as a process, output is written to stdout at
    /// once; an error writing it fails the command when its tasks finish.
    pub fn write_output(&mut self, output: &str) {
        if let Err(error) = self.write(output)
            && self.write_error.is_none()
        {
            self.write_error = Some(error);
        }
    }
    pub(crate) fn write(&mut self, output: &str) -> Result<()> {
        match &mut self.writer {
            Some(writer) => writer.write_all(output.as_bytes()).map_err(Error::from),
            None => {
                self.terminal_output.push_str(output);
                Ok(())
            }
        }
    }
    pub(crate) fn set_writer(&mut self, writer: Box<dyn Write>) {
        self.writer = Some(writer);
    }
    /// The output collected so far, after flushing any writer and reporting
    /// an error from writing to it.
    pub(crate) fn take_output(&mut self) -> Result<String> {
        if let Some(error) = self.write_error.take() {
            return Err(error);
        }
        if let Some(writer) = &mut self.writer {
            writer.flush()?;
        }
        Ok(std::mem::take(&mut self.terminal_output))
    }
    pub(crate) fn set_stream(&mut self, stream: Items) {
        self.pending_stream = Some((self.depth, stream));
    }
    /// Take the previous result's stream to read item by item, if it is one
    /// not yet read.
    pub(crate) fn take_stream(&mut self) -> Option<Items> {
        match std::mem::replace(&mut self.previous, Previous::Read) {
            Previous::Stream(items) => Some(items),
            previous => {
                self.previous = previous;
                None
            }
        }
    }
    /// Read a stream left by the previous task into its result. If an item
    /// fails, the stream stays read, with no result, for the caller to
    /// restore what it replaced.
    fn collect_stream(&mut self) -> Result<()> {
        if let Some(items) = self.take_stream() {
            self.previous = Previous::Value(Value::Array(items.collect::<Result<_>>()?));
        }
        Ok(())
    }
    /// The previous result read whole; a stream that has already been read
    /// cannot be.
    pub(crate) fn previous_value(&self) -> Result<&Value> {
        self.previous().ok_or_else(|| {
            Error::new("the previous result was a stream that has already been read")
        })
    }
    pub fn insert<State: Any>(&mut self, state: State) {
        self.state.insert(TypeId::of::<State>(), Box::new(state));
    }
    pub fn get<State: Any>(&self) -> Option<&State> {
        self.state.get(&TypeId::of::<State>())?.downcast_ref()
    }
    pub fn get_mut<State: Any>(&mut self) -> Option<&mut State> {
        self.state.get_mut(&TypeId::of::<State>())?.downcast_mut()
    }

    /// Start a process in the project root. Arguments go directly to the process;
    /// shell parsing is only used if a task explicitly invokes a shell.
    pub fn command(&self, program: impl AsRef<std::ffi::OsStr>) -> Command {
        let mut command = Command::new(program);
        command.current_dir(&self.root);
        command
    }

    /// Invoke one registered task and store its successful output as `previous`.
    /// Explicit calls support composition and project-defined hooks.
    pub fn call(&mut self, name: &str, arguments: &[&str]) -> Result<Value> {
        let tokens: Vec<_> = std::iter::once(name)
            .chain(arguments.iter().copied())
            .map(str::to_owned)
            .collect();
        let Plan::Run(mut invocations) = self.registry.plan(&tokens)? else {
            return Err(Error::new(format!(
                "{name}: help is only available from the command line"
            )));
        };
        if invocations.len() != 1 {
            return Err(Error::new("Context::call accepts exactly one task"));
        }
        // A task called from Rust returns its whole result, even a stream,
        // and an error in it is the called task's failure, for the caller to
        // report as it would any other; like any failed call, it leaves the
        // previous result as it was.
        let replaced = self.invoke_replacing(invocations.remove(0))?;
        if let Err(error) = self.collect_stream() {
            self.previous = replaced;
            return Err(error.disowned());
        }
        self.previous_value().cloned()
    }

    /// Invoke a registered task if it exists, returning `None` when it is absent.
    /// Errors from a registered task are returned unchanged.
    pub fn call_if_registered(&mut self, name: &str, arguments: &[&str]) -> Result<Option<Value>> {
        if !self.registry.tasks.contains_key(name) {
            return Ok(None);
        }

        self.call(name, arguments).map(Some)
    }

    pub(crate) fn invoke(&mut self, invocation: Invocation) -> Result<()> {
        self.invoke_replacing(invocation).map(drop)
    }

    /// Invoke a task, returning the previous result its own replaced.
    fn invoke_replacing(&mut self, invocation: Invocation) -> Result<Previous> {
        if self.depth >= 64 {
            return Err(Error::new(
                "task call depth exceeded 64; check for recursive hooks",
            ));
        }
        let task = self
            .registry
            .tasks
            .get(&invocation.name)
            .ok_or_else(|| Error::new(format!("unknown task {:?}", invocation.name)))?;
        let (handler, handles_output) = (task.invoke, task.produces_output());
        // Tasks that read a stream, such as the built-in output tasks, receive
        // it unread; other tasks, including a project's own output tasks,
        // receive it read.
        if !task.reads_stream {
            self.collect_stream()?;
        }
        self.depth += 1;
        // Diagnostics a task emits show which task, and which calling tasks,
        // they came from.
        let span = tracing::info_span!("task", name = %invocation.name).entered();
        let result = handler(self, &invocation.arguments);
        drop(span);
        // Only this task's own adapter sets its text form; a task called from
        // it recorded its own at a deeper level, already taken.
        let text = match self.pending_text.take() {
            Some((depth, text)) if depth == self.depth => text,
            _ => None,
        };
        let stream = match self.pending_stream.take() {
            Some((depth, stream)) if depth == self.depth => Some(stream),
            _ => None,
        };
        self.depth -= 1;
        // A streamed item's error that reached this task stays with the task
        // that produced it.
        let result = result.map_err(|error| {
            if error.owned() {
                return error;
            }
            Error::with_source(invocation.name.clone(), error.into_source())
                .with_kind(Kind::Failure, Some(&invocation.name))
        })?;
        // Output tasks return their input, so its text form still applies.
        if !handles_output {
            self.previous_text = text;
        }
        // A stream is left unread until a following task needs it; an output
        // task that wrote it has used it up. An item's error belongs to this
        // task, wherever it is read.
        let previous = match stream {
            Some(items) => {
                let name = invocation.name.clone();
                Previous::Stream(Box::new(
                    items.map(move |item| item.map_err(|error| error.produced_by(&name))),
                ))
            }
            None => Previous::Value(result),
        };
        Ok(std::mem::replace(&mut self.previous, previous))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::registry::Invocation;
    use crate::{Arguments, Task};

    fn value_task(_: &mut Context, _: &Arguments) -> Result<Value> {
        Ok(Value::Null)
    }

    fn failing_stream() -> Items {
        Box::new(std::iter::once(Err(Error::new("bad item"))))
    }

    fn streaming_task(context: &mut Context, _: &Arguments) -> Result<Value> {
        context.set_stream(failing_stream());
        Ok(Value::Null)
    }

    struct FlushFails;

    impl Write for FlushFails {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            Ok(bytes.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Err(std::io::Error::other("flush failed"))
        }
    }

    #[test]
    fn stream_and_writer_errors_are_reported() {
        let mut registry = Registry::new();
        registry
            .register(Task::new("streaming", "Stream.", vec![], streaming_task))
            .unwrap();
        registry
            .register(Task::new("value", "Value.", vec![], value_task))
            .unwrap();
        let mut context = registry.context(".");
        // Collecting for a caller, or for a following task, reads the items.
        assert!(
            context
                .call("streaming", &[])
                .unwrap_err()
                .to_string()
                .contains("bad item")
        );
        context.previous = Previous::Stream(failing_stream());
        assert!(
            context
                .call("value", &[])
                .unwrap_err()
                .to_string()
                .contains("bad item")
        );

        context.set_writer(Box::new(FlushFails));
        context.write_output("written");
        assert!(
            context
                .take_output()
                .unwrap_err()
                .to_string()
                .contains("flush failed")
        );
        context.write_error = Some(Error::new("write failed"));
        context.write_output("again");
        assert!(
            context
                .take_output()
                .unwrap_err()
                .to_string()
                .contains("write failed")
        );
    }

    fn relay_task(context: &mut Context, _: &Arguments) -> Result<Value> {
        context.call("streaming", &[])
    }

    fn output_task(context: &mut Context, _: &Arguments) -> Result<Value> {
        let items = context.take_stream().unwrap();
        items.collect::<Result<Vec<_>>>().map(Value::Array)
    }

    #[test]
    fn stream_errors_are_reported_against_the_task_that_produced_them() {
        let failure = |arguments: &[&str]| {
            let mut registry = Registry::new();
            for task in [
                Task::new("streaming", "Stream.", vec![], streaming_task),
                Task::new("relay", "Call streaming.", vec![], relay_task),
                Task::new("value", "Value.", vec![], value_task),
                Task::new("write", "Write.", vec![], output_task)
                    .handles_output()
                    .reads_stream(),
            ] {
                registry.register(task).unwrap();
            }
            let arguments: Vec<_> = arguments
                .iter()
                .map(|argument| (*argument).to_owned())
                .collect();
            let report = registry
                .run_arguments(".", &arguments)
                .unwrap_err()
                .report();
            (report.task, report.kind, report.chain.to_string())
        };
        // Read by an output task, by a task taking the whole value, or by the
        // default output, an item's error is the producer's.
        let produced = (
            Some("streaming".to_owned()),
            Some("failure"),
            "bad item".to_owned(),
        );
        assert_eq!(failure(&["streaming", "::", "write"]), produced);
        assert_eq!(failure(&["streaming", "::", "value"]), produced);
        assert_eq!(failure(&["streaming"]), produced);
        // Read for a task that called the producer, it is reported against
        // that task, with the producer as its cause.
        assert_eq!(
            failure(&["relay"]),
            (
                Some("relay".to_owned()),
                Some("failure"),
                "streaming".to_owned()
            )
        );
    }

    #[test]
    fn exposes_root_previous_output_and_typed_state() {
        let mut context = Registry::new().context("project");
        assert_eq!(context.root(), Path::new("project"));
        assert_eq!(context.previous(), Some(&Value::Null));
        assert!(context.get::<usize>().is_none());
        assert!(context.get_mut::<usize>().is_none());

        context.insert(40usize);
        assert_eq!(context.get::<usize>(), Some(&40));
        *context.get_mut::<usize>().unwrap() += 2;
        assert_eq!(context.get::<usize>(), Some(&42));
        assert!(context.get::<String>().is_none());

        context.write_output("hello");
        assert_eq!(context.take_output().unwrap(), "hello");
        assert_eq!(context.take_output().unwrap(), "");
    }

    #[test]
    fn reports_invalid_and_unknown_task_calls() {
        let mut registry = Registry::new();
        registry
            .register(Task::new("value", "Return null.", Vec::new(), value_task))
            .unwrap();
        let mut context = registry.context(".");

        assert_eq!(context.call("value", &[]).unwrap(), Value::Null);
        assert!(context.call("missing", &[]).is_err());
        assert!(context.call("value", &["::", "value"]).is_err());
        assert!(
            context
                .call_if_registered("missing", &[])
                .unwrap()
                .is_none()
        );
        assert!(
            context
                .invoke(Invocation {
                    name: "missing".to_owned(),
                    arguments: Arguments::default(),
                })
                .is_err()
        );
    }
}
