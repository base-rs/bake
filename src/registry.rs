// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

use crate::arguments::{Extracted, requests_help};
use crate::error::Kind;
use crate::{Arguments, Context, Error, Result, Task, output};
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::io::{self, Write};
use std::path::PathBuf;
use std::sync::Arc;

/// Task registry with deterministic listing and collision errors.
pub struct Registry {
    pub(crate) tasks: BTreeMap<String, Task>,
}

/// What a command line asks for: tasks to run, or one task's help.
pub(crate) enum Plan {
    Run(Vec<Invocation>),
    Help(String),
}

pub(crate) struct Invocation {
    pub(crate) name: String,
    pub(crate) arguments: Arguments,
}

/// A task descriptor registered by `#[bake::task]` in a linked crate.
#[doc(hidden)]
pub struct TaskRegistration {
    pub factory: fn() -> Task,
    pub builtin: bool,
}

#[linkme::distributed_slice]
pub static TASK_REGISTRATIONS: [TaskRegistration];

fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.split(':').all(|part| {
            part.chars()
                .next()
                .is_some_and(|character| character.is_ascii_alphanumeric() || character == '_')
                && part.chars().all(|character| {
                    character.is_ascii_alphanumeric() || character == '_' || character == '-'
                })
        })
}

impl Registry {
    pub fn new() -> Self {
        let mut registry = Self {
            tasks: BTreeMap::new(),
        };
        for task in output::builtins()
            .into_iter()
            .chain(crate::help::builtins())
        {
            registry.tasks.insert(task.name.clone(), task);
        }
        registry
    }

    /// Discover task functions registered by `#[bake::task]` in this executable
    /// and its linked dependencies. Nested Rust modules become task namespaces.
    /// Library crates named `bake_*` also supply a default namespace, with the
    /// prefix removed and remaining underscores replaced by colons.
    /// Names are resolved at compile time in the generated descriptors, so
    /// manual registration uses the same names as discovery.
    ///
    /// A dependency that contributes tasks must be referenced by the executable
    /// (for example, `use bake_releases as _;`) so the linker includes it.
    pub fn discover() -> Result<Self> {
        Self::discover_from(&TASK_REGISTRATIONS)
    }

    fn discover_from(registrations: &[TaskRegistration]) -> Result<Self> {
        let mut registry = Self::new();
        for registration in registrations {
            if registration.builtin {
                continue;
            }
            let task = (registration.factory)();
            // A project's own `list`, `help`, or `output` replaces the
            // built-in; any other duplicate name is an error.
            if registry
                .tasks
                .get(&task.name)
                .is_some_and(|task| task.builtin)
            {
                let name = task.name.clone();
                registry.replace(&name, task)?;
            } else {
                registry.register(task)?;
            }
        }
        Ok(registry)
    }

    pub fn register(&mut self, task: Task) -> Result<&mut Self> {
        validate_task(&task)?;
        if self.tasks.contains_key(&task.name) {
            return Err(Error::new(format!("duplicate task {:?}", task.name)));
        }
        self.tasks.insert(task.name.clone(), task);
        Ok(self)
    }

    /// Replace an existing task explicitly, most often the default `output` task.
    pub fn replace(&mut self, name: &str, task: Task) -> Result<&mut Self> {
        validate_task(&task)?;
        if task.name != name {
            return Err(Error::new(format!(
                "replacement task name {:?} does not match {name:?}",
                task.name
            )));
        }
        if !self.tasks.contains_key(name) {
            return Err(Error::new(format!("cannot replace unknown task {name:?}")));
        }
        let task = if name == "output" {
            task.handles_output()
        } else {
            task
        };
        self.tasks.insert(name.to_owned(), task);
        Ok(self)
    }

    pub fn include(&mut self, namespace: &str, other: Registry) -> Result<&mut Self> {
        if !namespace.is_empty() && !valid_name(namespace) {
            return Err(Error::new("invalid task namespace"));
        }
        let tasks: Vec<_> = other
            .tasks
            .into_values()
            .filter(|task| !task.builtin)
            .map(|mut task| {
                if !namespace.is_empty() {
                    task.name = format!("{namespace}:{}", task.name);
                }
                task
            })
            .collect();
        for task in &tasks {
            if self.tasks.contains_key(&task.name) {
                return Err(Error::new(format!("duplicate task {:?}", task.name)));
            }
        }
        for task in tasks {
            self.tasks.insert(task.name.clone(), task);
        }
        Ok(self)
    }

    pub fn tasks(&self) -> impl Iterator<Item = &Task> {
        self.tasks.values()
    }

    /// Create an isolated execution context with this registry and a project root.
    pub fn context(self, root: impl Into<PathBuf>) -> Context {
        Context::new(root.into(), Arc::new(self))
    }

    pub(crate) fn plan(&self, tokens: &[String]) -> Result<Plan> {
        let mut invocations = Vec::new();
        let mut position = 0;
        while let Some(name) = tokens.get(position) {
            if name == "::" {
                return Err(Error::new("expected a task name, found a chain separator")
                    .with_kind(Kind::Argument, None));
            }
            let task = self.task(name)?;
            let rest = &tokens[position + 1..];
            // Help takes precedence over errors in the same task's arguments.
            let (arguments, consumed) = match Arguments::extract(name, &task.parameters, rest) {
                Ok(Extracted::Arguments(arguments, consumed)) => (arguments, consumed),
                Ok(Extracted::Help) => return Ok(Plan::Help(name.clone())),
                Err(_) if requests_help(&task.parameters, rest) => {
                    return Ok(Plan::Help(name.clone()));
                }
                Err(error) => {
                    return Err(Error::with_source(name.clone(), error.into_source())
                        .with_kind(Kind::Argument, Some(name)));
                }
            };
            invocations.push(Invocation {
                name: name.clone(),
                arguments,
            });
            position += 1 + consumed;
            if tokens.get(position).is_some_and(|token| token == "::") {
                position += 1;
                if position == tokens.len() {
                    return Err(
                        Error::new("expected a task after ::").with_kind(Kind::Argument, None)
                    );
                }
            }
        }
        Ok(Plan::Run(invocations))
    }

    pub fn help(&self, name: Option<&str>) -> Result<String> {
        match name {
            Some(name) => Ok(crate::help::task_text(self.task(name)?)),
            None => Ok(crate::help::list_text(self.tasks.values())),
        }
    }

    pub(crate) fn task(&self, name: &str) -> Result<&Task> {
        self.tasks.get(name).ok_or_else(|| {
            let names = self.tasks.keys().map(String::as_str);
            Error::new(match crate::help::suggestion(name, names) {
                Some(suggestion) => format!("unknown task {name:?}; did you mean {suggestion:?}?"),
                None => format!("unknown task {name:?}; use --list to see available tasks"),
            })
            .with_kind(Kind::Task, Some(name))
        })
    }

    /// Run the process command line and print its final result through `output`.
    pub fn run(self) -> Result<()> {
        self.run_with_process_environment(
            std::env::args_os(),
            std::env::var_os("BAKE_PROJECT_ROOT"),
            std::env::current_dir,
        )
    }

    fn run_with_process_environment(
        self,
        arguments: impl IntoIterator<Item = OsString>,
        configured_root: Option<OsString>,
        current_directory: fn() -> io::Result<PathBuf>,
    ) -> Result<()> {
        let tokens: Vec<_> = arguments
            .into_iter()
            .skip(1)
            .map(task_argument)
            .collect::<Result<_>>()?;
        let root = root_from_environment(configured_root, current_directory)?;
        // Not a locked handle: a task's other threads may write to stdout too.
        self.run_with(root, &tokens, Box::new(io::stdout()))
    }

    /// Run a command line, writing its output to `writer` as it is produced.
    fn run_with(self, root: PathBuf, tokens: &[String], writer: Box<dyn Write>) -> Result<()> {
        self.run_arguments_from(root, tokens, Some(writer))?;
        Ok(())
    }

    /// Execute a command line without writing directly to stdout. Parsing and
    /// type validation finish before any task starts. Tasks may write an output
    /// file or return captured output.
    pub fn run_arguments(self, root: impl Into<PathBuf>, tokens: &[String]) -> Result<String> {
        self.run_arguments_from(root.into(), tokens, None)
    }

    fn run_arguments_from(
        self,
        root: PathBuf,
        tokens: &[String],
        writer: Option<Box<dyn Write>>,
    ) -> Result<String> {
        let (json, tokens) = match tokens.split_first() {
            Some((flag, tokens)) if flag == "--json" => (true, tokens),
            _ => (false, tokens),
        };
        // The `--list` and `TASK --help` shortcuts run the `list` and `help`
        // tasks, so their results are written like any other.
        let listing = ["list".to_owned()];
        let tokens = if tokens.is_empty()
            || matches!(tokens, [flag] if flag == "--list" || flag == "--help" || flag == "-h")
        {
            &listing[..]
        } else {
            tokens
        };
        let invocations = match self.plan(tokens)? {
            Plan::Run(invocations) => invocations,
            Plan::Help(name) => match self.plan(&["help".to_owned(), name])? {
                Plan::Run(invocations) => invocations,
                Plan::Help(_) => unreachable!("a task name is not a help flag"),
            },
        };
        let final_task = invocations.last().map(|invocation| invocation.name.clone());
        // `output:json` already writing to stdout needs no second copy.
        let ends_with_json = invocations.last().is_some_and(|invocation| {
            invocation.name == "output:json" && !invocation.arguments.contains("file")
        });
        // `--json` ends every chain with `output:json`, since output tasks
        // return their input, except one ending with `null`. Otherwise the
        // default `output` task writes a result no output task has handled.
        let output = match final_task.as_deref() {
            Some("null") => None,
            _ if ends_with_json => None,
            _ if json => Some("output:json"),
            Some(name) if self.tasks.get(name).is_some_and(Task::produces_output) => None,
            _ => Some("output"),
        };
        let mut context = self.context(root);
        if let Some(writer) = writer {
            context.set_writer(writer);
        }
        for invocation in invocations {
            context.invoke(invocation)?;
        }
        if let Some(name) = output {
            context.invoke(Invocation {
                name: name.into(),
                arguments: Arguments::default(),
            })?;
        }
        context.take_output()
    }
}

fn root_from_environment(
    configured_root: Option<std::ffi::OsString>,
    current_directory: fn() -> io::Result<PathBuf>,
) -> Result<PathBuf> {
    configured_root
        .map(PathBuf::from)
        .map_or_else(current_directory, Ok)
        .map_err(Into::into)
}

impl Default for Registry {
    fn default() -> Self {
        Self::new()
    }
}

fn task_argument(token: OsString) -> Result<String> {
    token
        .into_string()
        .map_err(|_| Error::new("task arguments must be UTF-8").with_kind(Kind::Argument, None))
}

fn validate_task(task: &Task) -> Result<()> {
    if !valid_name(&task.name) {
        return Err(Error::new(format!("invalid task name {:?}", task.name)));
    }
    let mut parameters = BTreeSet::new();
    let mut positional_variadic_seen = false;
    for parameter in &task.parameters {
        if parameter.name.is_empty()
            || !parameter
                .name
                .chars()
                .all(|character| character.is_ascii_alphanumeric() || character == '_')
        {
            return Err(Error::new(format!(
                "task {:?}: invalid parameter name {:?}",
                task.name, parameter.name
            )));
        }
        if !parameter.positional && parameter.name == "help" {
            return Err(Error::new(format!(
                "task {:?}: --help shows a task's help, so a named option cannot be called help",
                task.name
            )));
        }
        if !parameters.insert(&parameter.name) {
            return Err(Error::new(format!(
                "task {:?}: duplicate parameter {:?}",
                task.name, parameter.name
            )));
        }
        if positional_variadic_seen && parameter.positional {
            return Err(Error::new(format!(
                "task {:?}: a positional variadic parameter must be the last positional argument",
                task.name
            )));
        }
        if parameter.positional && parameter.repeated {
            positional_variadic_seen = true;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn handler(_: &mut Context, _: &Arguments) -> Result<crate::Value> {
        Ok(crate::Value::Null)
    }

    fn failing_handler(_: &mut Context, _: &Arguments) -> Result<crate::Value> {
        Err(Error::new("output failure"))
    }

    fn invalid_task() -> Task {
        task("invalid task name", vec![])
    }

    struct FailingWriter;

    impl Write for FailingWriter {
        fn write(&mut self, _: &[u8]) -> io::Result<usize> {
            Err(io::Error::other("writer failed"))
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    fn task(name: &str, parameters: Vec<crate::Parameter>) -> Task {
        Task::new(name, "A test task.", parameters, handler)
    }

    fn inspection_task() -> Task {
        task(
            "inspect",
            vec![
                crate::Parameter::new::<String>("name").help("A person's name."),
                crate::Parameter::new::<bool>("excited")
                    .named()
                    .default("false")
                    .help("Add emphasis."),
                crate::Parameter::new::<String>("label")
                    .repeated()
                    .help("Repeat this option."),
            ],
        )
    }

    #[test]
    fn replacement_checks_names_and_marks_output_handlers() {
        let mut registry = Registry::new();

        assert!(registry.replace("output", task("wrong", vec![])).is_err());
        assert!(registry.replace("invalid", invalid_task()).is_err());
        assert!(
            registry
                .replace("missing", task("missing", vec![]))
                .is_err()
        );

        registry.register(task("custom", vec![])).unwrap();
        registry.replace("custom", task("custom", vec![])).unwrap();
        registry.replace("output", task("output", vec![])).unwrap();

        assert!(registry.tasks["output"].produces_output());
        assert_eq!(
            registry
                .context(PathBuf::from("."))
                .call("custom", &[])
                .unwrap(),
            crate::Value::Null
        );
    }

    #[test]
    fn default_registry_includes_builtins_and_rejects_invalid_metadata() {
        let mut registry = Registry::default();
        assert!(registry.tasks.contains_key("output"));
        assert!(registry.tasks.contains_key("null"));

        assert!(
            registry
                .include("invalid namespace", Registry::new())
                .is_err()
        );
        let invalid_parameter = crate::Parameter::new::<String>("invalid-name");
        assert!(
            registry
                .register(task("valid", vec![invalid_parameter]))
                .is_err()
        );

        let reserved = registry
            .register(task(
                "reserved",
                vec![crate::Parameter::new::<String>("help").named()],
            ))
            .err()
            .unwrap();
        assert!(reserved.to_string().contains("cannot be called help"));
        registry
            .register(task(
                "positional-help",
                vec![crate::Parameter::new::<String>("help")],
            ))
            .unwrap();

        let duplicate_parameters = vec![
            crate::Parameter::new::<String>("name"),
            crate::Parameter::new::<String>("name"),
        ];
        assert!(
            registry
                .register(task("duplicate-parameters", duplicate_parameters))
                .is_err()
        );

        registry.register(task("duplicate", vec![])).unwrap();
        assert!(registry.register(task("duplicate", vec![])).is_err());
    }

    #[test]
    fn positional_variadic_must_be_the_last_positional_parameter() {
        let task = task(
            "invalid_positional_variadic",
            vec![
                crate::Parameter::new::<String>("paths").variadic(),
                crate::Parameter::new::<String>("path"),
            ],
        );

        assert!(validate_task(&task).is_err());
    }

    #[test]
    fn discovers_tasks_and_includes_namespaces() {
        let discovered = Registry::discover().unwrap();
        assert!(discovered.tasks.contains_key("output"));
        assert!(discovered.tasks.contains_key("null"));
        assert!(discovered.tasks().count() >= 2);

        let mut source = Registry::new();
        source.register(task("inspect", vec![])).unwrap();
        let mut registry = Registry::new();
        registry.include("project", source).unwrap();
        assert!(registry.tasks.contains_key("project:inspect"));

        let mut unnamespaced = Registry::new();
        unnamespaced.register(task("unqualified", vec![])).unwrap();
        registry.include("", unnamespaced).unwrap();
        assert!(registry.tasks.contains_key("unqualified"));

        let mut duplicate = Registry::new();
        duplicate.register(task("inspect", vec![])).unwrap();
        assert!(registry.include("project", duplicate).is_err());
    }

    #[test]
    fn run_prints_help_when_no_task_is_given() {
        assert!(
            Registry::new()
                .run_with_process_environment(["bake".into()], None, std::env::current_dir)
                .is_ok()
        );
    }

    #[test]
    fn run_reads_the_process_arguments() {
        // The test harness's own arguments, such as `--quiet` or a filter,
        // reach `run`, so compare it with the same process environment rather
        // than assuming there are no arguments.
        assert_eq!(
            format!("{:?}", Registry::new().run()),
            format!(
                "{:?}",
                Registry::new().run_with_process_environment(
                    std::env::args_os(),
                    std::env::var_os("BAKE_PROJECT_ROOT"),
                    std::env::current_dir,
                )
            )
        );
    }

    #[test]
    fn reports_project_root_discovery_errors() {
        let error = Registry::new()
            .run_with_process_environment([], None, || {
                Err(io::Error::other("no current directory"))
            })
            .unwrap_err();

        assert!(error.to_string().contains("no current directory"));
    }

    #[test]
    fn runs_path_root_commands_and_reports_unknown_help_tasks() {
        let mut registry = Registry::new();
        registry.register(inspection_task()).unwrap();

        let help = registry.help(Some("inspect")).unwrap();
        assert!(help.contains("\n  <name: String>  A person's name.\n"));
        assert!(help.contains("\n  --excited [<bool>]   Add emphasis. [default: false]\n"));
        assert!(
            help.contains("\n  --label <String>...  Repeat this option.\n"),
            "{help}"
        );

        assert_eq!(
            registry
                .run_arguments(
                    PathBuf::from("."),
                    &["--json".into(), "inspect".into(), "Sam".into()],
                )
                .unwrap(),
            "null\n"
        );

        let mut invalid_arguments_registry = Registry::new();
        invalid_arguments_registry
            .register(inspection_task())
            .unwrap();
        assert!(
            invalid_arguments_registry
                .run_arguments(PathBuf::from("."), &["inspect".into()])
                .unwrap_err()
                .to_string()
                .contains("inspect: missing argument \"name\"")
        );

        let mut help_registry = Registry::new();
        help_registry.register(inspection_task()).unwrap();
        assert_eq!(
            help_registry
                .run_arguments(PathBuf::from("."), &["inspect".into(), "--help".into()])
                .unwrap(),
            help
        );
        assert!(Registry::new().help(Some("missing")).is_err());
        assert!(Registry::new().help(None).unwrap().starts_with("Tasks:\n"));
    }

    #[test]
    fn a_replaced_help_task_receives_the_task_name() {
        let mut registry = Registry::new();
        registry.register(inspection_task()).unwrap();
        registry
            .replace(
                "help",
                task(
                    "help",
                    vec![crate::Parameter::new::<String>("topic").named()],
                ),
            )
            .unwrap();
        let error = registry
            .run_arguments(PathBuf::from("."), &["inspect".into(), "--help".into()])
            .unwrap_err();
        assert!(
            error.to_string().contains("missing argument \"topic\""),
            "{error}"
        );
    }

    #[test]
    fn converts_process_arguments_and_rejects_non_utf8_values() {
        assert_eq!(task_argument("inspect".into()).unwrap(), "inspect");

        #[cfg(unix)]
        let invalid = {
            use std::os::unix::ffi::OsStringExt;
            OsString::from_vec(vec![0xff])
        };

        #[cfg(windows)]
        let invalid = {
            use std::os::windows::ffi::OsStringExt;
            OsString::from_wide(&[0xd800])
        };

        let error = task_argument(invalid.clone()).unwrap_err();
        assert_eq!(error.report().kind, Some("argument"));
        assert!(
            Registry::new()
                .run_with_process_environment(
                    [OsString::from("bake"), invalid],
                    None,
                    std::env::current_dir,
                )
                .is_err()
        );

        let error = Registry::new()
            .run_with_process_environment(
                [OsString::from("bake"), OsString::from("missing")],
                None,
                || Ok(PathBuf::from(".")),
            )
            .unwrap_err();
        assert!(error.to_string().contains("unknown task"));
    }

    #[test]
    fn propagates_discovery_output_and_writer_errors() {
        static INVALID_REGISTRATIONS: [TaskRegistration; 1] = [TaskRegistration {
            factory: invalid_task,
            builtin: false,
        }];
        assert!(Registry::discover_from(&INVALID_REGISTRATIONS).is_err());

        // A discovered task may replace a built-in, but only once.
        fn list() -> Task {
            Task::new("list", "A project listing.", vec![], handler)
        }
        let replacing = [TaskRegistration {
            factory: list,
            builtin: false,
        }];
        let registry = Registry::discover_from(&replacing).unwrap();
        assert_eq!(registry.tasks["list"].description(), "A project listing.");
        assert!(!registry.tasks["list"].builtin);
        let twice = [
            TaskRegistration {
                factory: list,
                builtin: false,
            },
            TaskRegistration {
                factory: list,
                builtin: false,
            },
        ];
        assert!(Registry::discover_from(&twice).is_err());
        fn invalid_list() -> Task {
            task("list", vec![crate::Parameter::new::<String>("bad-name")])
        }
        let invalid = [TaskRegistration {
            factory: invalid_list,
            builtin: false,
        }];
        assert!(Registry::discover_from(&invalid).is_err());
        let duplicate_registrations = [
            TaskRegistration {
                factory: inspection_task,
                builtin: false,
            },
            TaskRegistration {
                factory: inspection_task,
                builtin: false,
            },
        ];
        assert!(
            Registry::discover_from(&duplicate_registrations)
                .err()
                .unwrap()
                .to_string()
                .contains("duplicate task")
        );

        let mut registry = Registry::new();
        registry.register(task("inspect", vec![])).unwrap();
        registry
            .replace(
                "output",
                Task::new("output", "Fail.", vec![], failing_handler),
            )
            .unwrap();
        assert!(registry.run_arguments(".", &["inspect".into()]).is_err());

        assert!(
            Registry::new()
                .run_with(PathBuf::from("."), &[], Box::new(FailingWriter))
                .is_err()
        );
        assert!(FailingWriter.flush().is_ok());
        assert!(
            root_from_environment(None, || Err(io::Error::other("no current directory"))).is_err()
        );
        assert_eq!(
            root_from_environment(Some("project".into()), std::env::current_dir).unwrap(),
            PathBuf::from("project")
        );
    }

    #[test]
    fn classifies_command_line_and_task_errors() {
        let mut registry = Registry::new();
        registry.register(inspection_task()).unwrap();
        registry
            .register(Task::new("failing", "Fail.", vec![], failing_handler))
            .unwrap();
        let planned = |tokens: &[&str]| {
            let tokens: Vec<String> = tokens.iter().map(|token| (*token).to_owned()).collect();
            let error = registry.plan(&tokens).err().unwrap();
            let report = error.report();
            (report.kind, report.task, error.to_string())
        };
        assert_eq!(
            planned(&["inspct"]),
            (
                Some("task"),
                Some("inspct".into()),
                "unknown task \"inspct\"; did you mean \"inspect\"?".into()
            )
        );
        assert_eq!(
            planned(&["inspect"]),
            (
                Some("argument"),
                Some("inspect".into()),
                "inspect: missing argument \"name\"".into()
            )
        );
        assert_eq!(planned(&["::"]).0, Some("argument"));
        assert_eq!(planned(&["inspect", "Sam", "::"]).0, Some("argument"));

        let error = registry
            .run_arguments(PathBuf::from("."), &["failing".into()])
            .unwrap_err();
        let report = error.report();
        assert_eq!(report.kind, Some("failure"));
        assert_eq!(report.task.as_deref(), Some("failing"));
        assert_eq!(report.chain.to_string(), "output failure");
    }
}
