// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

use crate::{Context, Parameter, Result, Task};
use serde::Serialize;
use std::fmt;

/// Help text wraps at this many columns.
const WIDTH: usize = 100;
/// Entries wider than this put their description on the following line.
const COLUMN: usize = 40;

/// A task's interface as data, as `list` and `help` return it.
#[derive(Serialize)]
pub(crate) struct TaskDescription {
    name: String,
    /// The first paragraph of the description, on one line.
    summary: String,
    description: String,
    parameters: Vec<ParameterDescription>,
}

/// A parameter as data. `option` is how a named option is written on the
/// command line; positional arguments have none.
#[derive(Serialize)]
struct ParameterDescription {
    name: String,
    option: Option<String>,
    #[serde(rename = "type")]
    type_name: String,
    positional: bool,
    required: bool,
    repeated: bool,
    flag: bool,
    default: Option<String>,
    /// The names a value can take, when its type has a fixed set.
    choices: Option<Vec<String>>,
    help: Option<String>,
}

impl TaskDescription {
    fn of(task: &Task) -> Self {
        Self {
            name: task.name.clone(),
            summary: summary(&task.description),
            description: task.description.trim().to_owned(),
            parameters: task
                .parameters
                .iter()
                .map(|parameter| ParameterDescription {
                    name: parameter.name.clone(),
                    option: (!parameter.positional)
                        .then(|| format!("--{}", parameter.name.replace('_', "-"))),
                    type_name: parameter.type_name.clone(),
                    positional: parameter.positional,
                    required: parameter.required,
                    repeated: parameter.repeated,
                    flag: parameter.flag,
                    default: parameter.default.as_deref().map(default_value),
                    choices: Some(parameter.choices.clone()).filter(|choices| !choices.is_empty()),
                    help: Some(parameter.description.trim().to_owned())
                        .filter(|help| !help.is_empty()),
                })
                .collect(),
        }
    }
}

/// A default as it would be written on the command line: a string literal's
/// value, or another default's Rust expression, such as `1` or `false`.
fn default_value(expression: &str) -> String {
    serde_json::from_str::<String>(expression).unwrap_or_else(|_| expression.to_owned())
}

/// Every task as data, whose text form is the task list.
pub(crate) struct Listing {
    tasks: Vec<TaskDescription>,
    text: String,
}

impl Serialize for Listing {
    fn serialize<S: serde::Serializer>(
        &self,
        serializer: S,
    ) -> std::result::Result<S::Ok, S::Error> {
        self.tasks.serialize(serializer)
    }
}

impl fmt::Display for Listing {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.text)
    }
}

/// One task as data, whose text form is its help.
pub(crate) struct Help {
    task: TaskDescription,
    text: String,
}

impl Serialize for Help {
    fn serialize<S: serde::Serializer>(
        &self,
        serializer: S,
    ) -> std::result::Result<S::Ok, S::Error> {
        self.task.serialize(serializer)
    }
}

impl fmt::Display for Help {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.text)
    }
}

/// List the tasks, with the first paragraph of each one's documentation.
///
/// Ending the chain with `:: output:json` writes every task's name,
/// description, and parameters.
#[crate::task(builtin)]
pub(crate) fn list(context: &mut Context) -> Result<Listing> {
    let tasks = &context.registry().tasks;
    Ok(Listing {
        tasks: tasks.values().map(TaskDescription::of).collect(),
        text: list_text(tasks.values()),
    })
}

/// Show a task's documentation, usage, arguments, and options.
///
/// Ending the chain with `:: output:json` writes the task's name,
/// description, and parameters.
#[crate::task(builtin)]
pub(crate) fn help(context: &mut Context, task: String) -> Result<Help> {
    let task = context.registry().task(&task)?;
    Ok(Help {
        task: TaskDescription::of(task),
        text: task_text(task),
    })
}

pub(crate) fn builtins() -> Vec<Task> {
    vec![list_task().builtin(), help_task().builtin()]
}

/// List each task with the first paragraph of its description.
pub(crate) fn list_text<'a>(tasks: impl Iterator<Item = &'a Task>) -> String {
    let rows: Vec<_> = tasks
        .map(|task| (task.name.clone(), summary(&task.description)))
        .collect();
    let mut text = String::from("Tasks:\n");
    table(&mut text, &rows);
    text.push_str("\nUse TASK --help for a task's arguments. Chain tasks with ::.\n");
    text
}

/// Describe one task: its documentation, usage, arguments, and options.
pub(crate) fn task_text(task: &Task) -> String {
    let mut text = String::new();
    let description = task.description.trim();
    if !description.is_empty() {
        text.push_str(&wrap_description(description));
        text.push('\n');
    }
    let (positional, named): (Vec<_>, Vec<_>) = task
        .parameters
        .iter()
        .partition(|parameter| parameter.positional);
    let mut usage = format!("Usage: {}", task.name);
    for parameter in named.iter().filter(|parameter| parameter.required) {
        usage.push(' ');
        usage.push_str(&option_syntax(parameter));
    }
    if named.iter().any(|parameter| !parameter.required) {
        usage.push_str(" [OPTIONS]");
    }
    for parameter in &positional {
        usage.push_str(&match (parameter.repeated, parameter.required) {
            (true, _) => format!(" [<{}>...]", parameter.name),
            (false, true) => format!(" <{}>", parameter.name),
            (false, false) => format!(" [<{}>]", parameter.name),
        });
    }
    text.push_str(&usage);
    text.push('\n');
    for (heading, parameters) in [("Arguments", positional), ("Options", named)] {
        if parameters.is_empty() {
            continue;
        }
        let rows: Vec<_> = parameters
            .iter()
            .map(|parameter| (syntax(parameter), details(parameter)))
            .collect();
        text.push_str(&format!("\n{heading}:\n"));
        table(&mut text, &rows);
    }
    text
}

/// The closest of `candidates` to a mistyped `name`: one that ends with
/// `:name`, or one within a third of its length in edits.
pub(crate) fn suggestion<'a>(
    name: &str,
    candidates: impl IntoIterator<Item = &'a str>,
) -> Option<&'a str> {
    let limit = (name.chars().count() / 3).max(1);
    let suffix = format!(":{name}");
    candidates
        .into_iter()
        .map(|candidate| {
            let distance = if candidate.ends_with(&suffix) {
                0
            } else {
                distance(name, candidate)
            };
            (distance, candidate)
        })
        .filter(|(distance, _)| *distance <= limit)
        .min_by_key(|(distance, _)| *distance)
        .map(|(_, candidate)| candidate)
}

/// The number of single-character insertions, deletions, and substitutions
/// that turn `from` into `to`.
fn distance(from: &str, to: &str) -> usize {
    let to: Vec<char> = to.chars().collect();
    let mut previous: Vec<usize> = (0..=to.len()).collect();
    for (row, from) in from.chars().enumerate() {
        let mut current = vec![row + 1];
        for (column, to) in to.iter().enumerate() {
            let substitution = previous[column] + usize::from(from != *to);
            current.push(
                substitution
                    .min(previous[column + 1] + 1)
                    .min(current[column] + 1),
            );
        }
        previous = current;
    }
    previous[to.len()]
}

/// A parameter as written on the command line, with its type.
fn syntax(parameter: &Parameter) -> String {
    if parameter.positional {
        let repeated = if parameter.repeated { "..." } else { "" };
        format!(
            "<{}: {}>{repeated}",
            parameter.name,
            value_syntax(parameter)
        )
    } else {
        option_syntax(parameter)
    }
}

fn option_syntax(parameter: &Parameter) -> String {
    let name = parameter.name.replace('_', "-");
    if parameter.flag {
        format!("--{name} [<bool>]")
    } else if parameter.repeated {
        format!("--{name} <{}>...", value_syntax(parameter))
    } else {
        format!("--{name} <{}>", value_syntax(parameter))
    }
}

/// A parameter's values: its choices when it has a fixed set, or its type.
fn value_syntax(parameter: &Parameter) -> String {
    if parameter.choices.is_empty() {
        parameter.type_name.clone()
    } else {
        parameter.choices.join("|")
    }
}

/// A parameter's help, followed by whatever differs from the usual case for
/// its kind: positional arguments are required and options are optional.
fn details(parameter: &Parameter) -> String {
    let note = match &parameter.default {
        Some(default) => format!("[default: {default}]"),
        None if parameter.required && !parameter.positional => "[required]".into(),
        None if !parameter.required && parameter.positional && !parameter.repeated => {
            "[optional]".into()
        }
        None => String::new(),
    };
    [parameter.description.trim(), &note]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// The first paragraph of a description, on one line.
fn summary(description: &str) -> String {
    description
        .lines()
        .skip_while(|line| line.trim().is_empty())
        .take_while(|line| !line.trim().is_empty())
        .flat_map(str::split_whitespace)
        .collect::<Vec<_>>()
        .join(" ")
}

/// Rows of two aligned columns, wrapping the second.
fn table(text: &mut String, rows: &[(String, String)]) {
    let column = rows
        .iter()
        .map(|(entry, _)| width(entry))
        .filter(|width| *width <= COLUMN)
        .max()
        .unwrap_or(0);
    let indent = column + 4;
    for (entry, description) in rows {
        if description.is_empty() {
            text.push_str(&format!("  {entry}\n"));
        } else if width(entry) > column {
            text.push_str(&format!("  {entry}\n"));
            text.push_str(&wrap(&" ".repeat(indent), description, indent));
        } else {
            // Pad by display width, which `{:width$}` does not measure.
            let padding = " ".repeat(column - width(entry));
            text.push_str(&wrap(&format!("  {entry}{padding}  "), description, indent));
        }
    }
}

/// Wrap long lines of a task's documentation, keeping its line breaks,
/// indentation, list items, and fenced or indented code blocks.
fn wrap_description(description: &str) -> String {
    let mut text = String::new();
    let mut fenced = false;
    for line in description.lines() {
        let content = line.trim_start();
        let fence = content.starts_with("```");
        fenced ^= fence;
        let code = width(line) - width(content) >= 4;
        if fence || fenced || code || width(line) <= WIDTH {
            text.push_str(line);
            text.push('\n');
            continue;
        }
        let prefix = &line[..line.len() - content.len()];
        text.push_str(&wrap(prefix, content, width(prefix) + marker(content)));
    }
    text
}

/// The width of a list item's marker, such as `- ` or `12. `, so that its
/// wrapped lines align with its text.
fn marker(content: &str) -> usize {
    let digits = content.chars().take_while(char::is_ascii_digit).count();
    if content.starts_with("- ") || content.starts_with("* ") {
        2
    } else if digits > 0 && content[digits..].starts_with(". ") {
        digits + 2
    } else {
        0
    }
}

/// Fill words after `first` up to the help width, starting each following
/// line with `indent` spaces. A word longer than a line stays whole.
fn wrap(first: &str, words: &str, indent: usize) -> String {
    let mut text = String::new();
    let mut line = first.to_owned();
    let mut empty = true;
    for word in words.split_whitespace() {
        if !empty && width(&line) + 1 + width(word) > WIDTH {
            text.push_str(line.trim_end());
            text.push('\n');
            line = " ".repeat(indent);
            empty = true;
        }
        if !empty {
            line.push(' ');
        }
        line.push_str(word);
        empty = false;
    }
    text.push_str(line.trim_end());
    text.push('\n');
    text
}

/// The number of terminal columns `text` occupies: two for a wide character,
/// such as most CJK characters, and none for a combining mark.
fn width(text: &str) -> usize {
    unicode_width::UnicodeWidthStr::width(text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::task::tests::handler;

    #[test]
    fn suggests_close_names_and_namespaced_tasks() {
        let names = [
            "add",
            "greet",
            "test",
            "test:coverage",
            "cargo:release:detect",
        ];
        assert_eq!(suggestion("test:coverag", names), Some("test:coverage"));
        assert_eq!(suggestion("coverage", names), Some("test:coverage"));
        assert_eq!(suggestion("gret", names), Some("greet"));
        assert_eq!(suggestion("ad", names), Some("add"));
        assert_eq!(suggestion("tset", names), None);
        assert_eq!(suggestion("publish", names), None);
        assert_eq!(suggestion("", names), None);
        assert_eq!(distance("kitten", "sitting"), 3);
        assert_eq!(distance("", "abc"), 3);
    }

    #[test]
    fn lists_summaries_in_aligned_wrapped_columns() {
        let long = "a".repeat(COLUMN + 1);
        let tasks = [
            Task::new(
                "add",
                "\nAdd numbers\ntogether.\n\nMore detail.",
                vec![],
                handler,
            ),
            Task::new("quiet", "", vec![], handler),
            Task::new("talk", "word ".repeat(30), vec![], handler),
            Task::new(&long, "Long name.", vec![], handler),
        ];
        let text = list_text(tasks.iter());
        assert!(
            text.contains("\n  add    Add numbers together.\n"),
            "{text}"
        );
        assert!(!text.contains("More detail."));
        assert!(text.contains("\n  quiet\n"));
        let talk = text
            .lines()
            .find(|line| line.starts_with("  talk"))
            .unwrap();
        assert!(width(talk) <= WIDTH);
        assert!(text.contains(&format!("\n         {}", "word ".repeat(5).trim())));
        assert!(
            text.contains(&format!("\n  {long}\n         Long name.\n")),
            "{text}"
        );
    }

    #[test]
    fn wraps_long_description_lines_but_not_code_blocks() {
        let words = "word ".repeat(30);
        let code = format!("    {}", "x".repeat(WIDTH + 1));
        let description = format!(
            "{words}\n- {words}\n  {words}\n12. {words}\n1.5 {words}\n```\n{words}\n```\n{code}\nshort\n{}",
            "y".repeat(WIDTH + 1)
        );
        let text = wrap_description(&description);
        let lines: Vec<_> = text.lines().collect();
        assert!(lines[0].starts_with("word") && width(lines[0]) <= WIDTH);
        assert!(text.contains("\n- word"));
        assert!(text.contains("\n12. word"));
        assert!(text.contains("\n    word"));
        assert!(text.contains("\n1.5 word"));
        assert!(text.contains("\n  word"));
        assert!(text.contains(&format!("\n```\n{words}\n```\n")));
        assert!(text.contains(&code));
        assert!(text.contains("\nshort\n"));
        assert!(text.ends_with(&format!("{}\n", "y".repeat(WIDTH + 1))));
        assert!(
            lines
                .iter()
                .filter(|line| line.contains("word"))
                .all(|line| { width(line) <= WIDTH || *line == words })
        );
    }

    #[test]
    fn describes_arguments_and_options() {
        let task = Task::new(
            "measure",
            "Measure a target.",
            vec![
                Parameter::new::<String>("name").help("Target name."),
                Parameter::new::<String>("label").optional(),
                Parameter::new::<String>("profile").named(),
                Parameter::new::<bool>("verbose").default("false"),
                Parameter::new::<String>("cases")
                    .repeated()
                    .help("Cases to run."),
                Parameter::new::<std::path::PathBuf>("dry_run")
                    .named()
                    .optional(),
                Parameter::new::<String>("files").variadic(),
            ],
            handler,
        );
        assert_eq!(
            task_text(&task),
            "Measure a target.

Usage: measure --profile <String> [OPTIONS] <name> [<label>] [<files>...]

Arguments:
  <name: String>      Target name.
  <label: String>     [optional]
  <files: String>...

Options:
  --profile <String>   [required]
  --verbose [<bool>]   [default: false]
  --cases <String>...  Cases to run.
  --dry-run <PathBuf>
"
        );

        let bare = task_text(&Task::new("bare", "", vec![], handler));
        assert_eq!(bare, "Usage: bare\n");
        let named = task_text(&Task::new(
            "named",
            "Named.",
            vec![Parameter::new::<String>("value").named()],
            handler,
        ));
        assert!(!named.contains("[OPTIONS]") && !named.contains("Arguments:"));
    }

    #[test]
    fn measures_wide_characters_by_their_display_width() {
        assert_eq!(width("測定"), 4);
        assert_eq!(width("e\u{301}"), 1);
        let rows = [
            ("測定".to_owned(), "Measure.".to_owned()),
            ("abcde".to_owned(), "Five.".to_owned()),
        ];
        let mut text = String::new();
        table(&mut text, &rows);
        assert_eq!(text, "  測定   Measure.\n  abcde  Five.\n");
        let wrapped = wrap("", &"測定 ".repeat(30), 0);
        assert!(
            wrapped.lines().all(|line| width(line) <= WIDTH),
            "{wrapped}"
        );
        assert!(wrapped.lines().count() > 1);
    }
}
