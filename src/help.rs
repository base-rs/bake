// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

use crate::{Parameter, Task};

/// Help text wraps at this many columns.
const WIDTH: usize = 100;
/// Entries wider than this put their description on the following line.
const COLUMN: usize = 40;

/// List each task with the first paragraph of its description.
pub(crate) fn list<'a>(tasks: impl Iterator<Item = &'a Task>) -> String {
    let rows: Vec<_> = tasks
        .map(|task| (task.name.clone(), summary(&task.description)))
        .collect();
    let mut text = String::from("Tasks:\n");
    table(&mut text, &rows);
    text.push_str("\nUse TASK --help for a task's arguments. Chain tasks with ::.\n");
    text
}

/// Describe one task: its documentation, usage, arguments, and options.
pub(crate) fn task(task: &Task) -> String {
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
        format!("<{}: {}>{repeated}", parameter.name, parameter.type_name)
    } else {
        option_syntax(parameter)
    }
}

fn option_syntax(parameter: &Parameter) -> String {
    let name = parameter.name.replace('_', "-");
    if parameter.flag {
        format!("--{name} [<bool>]")
    } else if parameter.repeated {
        format!("--{name} <{}>...", parameter.type_name)
    } else {
        format!("--{name} <{}>", parameter.type_name)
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
            text.push_str(&wrap(&format!("  {entry:column$}  "), description, indent));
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

fn width(text: &str) -> usize {
    text.chars().count()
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
        let text = list(tasks.iter());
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
            self::task(&task),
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

        let bare = self::task(&Task::new("bare", "", vec![], handler));
        assert_eq!(bare, "Usage: bare\n");
        let named = self::task(&Task::new(
            "named",
            "Named.",
            vec![Parameter::new::<String>("value").named()],
            handler,
        ));
        assert!(!named.contains("[OPTIONS]") && !named.contains("Arguments:"));
    }
}
