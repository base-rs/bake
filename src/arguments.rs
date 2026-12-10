// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

use crate::{Error, Parameter, Result};
use std::collections::BTreeMap;
use std::fmt::Display;
use std::str::FromStr;

pub(crate) fn parse<Value: FromStr>(value: &str) -> Result<Value>
where
    Value::Err: Display,
{
    value.parse().map_err(|error| {
        Error::new(format!(
            "invalid {} value {value:?}: {error}",
            crate::parameter::type_name::<Value>()
        ))
    })
}

/// The result of reading one task's arguments from a command line.
pub(crate) enum Extracted {
    /// The task's arguments, and how many tokens they used.
    Arguments(Arguments, usize),
    /// `--help` or `-h` appeared among the task's options.
    Help,
}

/// Whether a task's tokens, up to the next task or `--`, ask for its help.
/// The token after an option that takes a value is that option's value.
pub(crate) fn requests_help(parameters: &[Parameter], tokens: &[String]) -> bool {
    let mut tokens = tokens
        .iter()
        .take_while(|token| *token != "::" && *token != "--");
    while let Some(token) = tokens.next() {
        if is_help(token) {
            return true;
        }
        let takes_value = token.strip_prefix("--").is_some_and(|name| {
            parameters
                .iter()
                .any(|parameter| !parameter.flag && parameter.name == name.replace('-', "_"))
        });
        if takes_value {
            tokens.next();
        }
    }
    false
}

fn is_help(token: &str) -> bool {
    token == "--help" || token == "-h"
}

/// Validated command-line values, converted to Rust types by the task adapter.
#[derive(Default, Debug)]
pub struct Arguments(BTreeMap<String, Vec<String>>);

impl Arguments {
    /// Whether the command line gave a value for `name`.
    pub(crate) fn contains(&self, name: &str) -> bool {
        self.0.contains_key(name)
    }

    pub fn required<Value: FromStr>(&self, name: &str) -> Result<Value>
    where
        Value::Err: Display,
    {
        self.optional(name)?
            .ok_or_else(|| Error::new(format!("missing argument {name:?}")))
    }
    pub fn optional<Value: FromStr>(&self, name: &str) -> Result<Option<Value>>
    where
        Value::Err: Display,
    {
        self.0
            .get(name)
            .and_then(|values| values.first())
            .map(|value| parse(value))
            .transpose()
    }
    pub fn repeated<Value: FromStr>(&self, name: &str) -> Result<Vec<Value>>
    where
        Value::Err: Display,
    {
        self.0
            .get(name)
            .into_iter()
            .flatten()
            .map(|value| parse(value))
            .collect()
    }

    fn insert(&mut self, parameter: &Parameter, value: &str) -> Result<()> {
        if !parameter.repeated && self.0.contains_key(&parameter.name) {
            return Err(Error::new(format!(
                "argument {:?} was supplied more than once",
                parameter.name
            )));
        }
        (parameter.validate)(value)
            .map_err(|error| Error::new(format!("{}: {error}", parameter.name)))?;
        self.0
            .entry(parameter.name.clone())
            .or_default()
            .push(value.into());
        Ok(())
    }

    pub(crate) fn extract(
        task: &str,
        parameters: &[Parameter],
        tokens: &[String],
    ) -> Result<Extracted> {
        let mut arguments = Self::default();
        let mut consumed = 0;
        let mut options = true;
        while let Some(token) = tokens.get(consumed) {
            if token == "::" {
                break;
            }
            if options && token == "--" {
                options = false;
                consumed += 1;
                continue;
            }
            if options && is_help(token) {
                return Ok(Extracted::Help);
            }
            let named = if options {
                token.strip_prefix("--")
            } else {
                None
            };
            if let Some(name) = named {
                if name.contains('=') {
                    return Err(Error::new(
                        "named arguments use separate `--name value` tokens",
                    ));
                }
                let parameter = parameters
                    .iter()
                    .find(|parameter| parameter.name == name.replace('-', "_"))
                    .ok_or_else(|| unknown_argument(task, parameters, token))?;
                consumed += 1;
                let value = tokens
                    .get(consumed)
                    .filter(|value| value.as_str() != "::" && value.as_str() != "--");
                let value = match value {
                    // A flag takes the next token only when it is a boolean.
                    Some(value)
                        if !parameter.flag || matches!(value.as_str(), "true" | "false") =>
                    {
                        consumed += 1;
                        value.as_str()
                    }
                    _ if parameter.flag => "true",
                    _ => {
                        return Err(Error::new(format!(
                            "argument --{} requires a value",
                            parameter.name.replace('_', "-")
                        )));
                    }
                };
                arguments.insert(parameter, value)?;
            } else if let Some(parameter) = parameters.iter().find(|parameter| {
                parameter.positional
                    && (parameter.repeated || !arguments.0.contains_key(&parameter.name))
            }) {
                arguments.insert(parameter, token)?;
                consumed += 1;
            } else {
                break;
            }
        }
        for parameter in parameters {
            if parameter.required && !arguments.0.contains_key(&parameter.name) {
                return Err(Error::new(format!("missing argument {:?}", parameter.name)));
            }
        }
        Ok(Extracted::Arguments(arguments, consumed))
    }
}

fn unknown_argument(task: &str, parameters: &[Parameter], token: &str) -> Error {
    let names: Vec<_> = parameters
        .iter()
        .map(|parameter| format!("--{}", parameter.name.replace('_', "-")))
        .collect();
    match crate::help::suggestion(token, names.iter().map(String::as_str)) {
        Some(name) => Error::new(format!("unknown argument {token}; did you mean {name}?")),
        None => Error::new(format!(
            "unknown argument {token}; use `{task} --help` to see its arguments"
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parameter_exposes_its_name() {
        let parameter = Parameter::new::<String>("project-name");

        assert_eq!(parameter.name(), "project-name");
    }

    #[test]
    fn converts_required_optional_and_repeated_values() {
        let mut arguments = Arguments::default();
        assert!(arguments.required::<usize>("missing").is_err());
        assert_eq!(arguments.optional::<usize>("missing").unwrap(), None);
        assert_eq!(
            arguments.repeated::<usize>("missing").unwrap(),
            Vec::<usize>::new()
        );

        arguments
            .0
            .insert("count".to_owned(), vec!["12".to_owned()]);
        assert_eq!(arguments.required::<usize>("count").unwrap(), 12);
        assert_eq!(arguments.optional::<usize>("count").unwrap(), Some(12));
        assert_eq!(arguments.repeated::<usize>("count").unwrap(), vec![12]);

        arguments
            .0
            .insert("invalid".to_owned(), vec!["many".to_owned()]);
        assert!(arguments.required::<usize>("invalid").is_err());
        assert!(arguments.optional::<usize>("invalid").is_err());
        assert!(arguments.repeated::<usize>("invalid").is_err());
    }

    #[test]
    fn validates_and_inserts_repeated_arguments() {
        let parameter = Parameter::new::<usize>("count");
        let mut arguments = Arguments::default();

        arguments.insert(&parameter, "1").unwrap();
        assert!(arguments.insert(&parameter, "2").is_err());

        let repeated = parameter.repeated();
        arguments.insert(&repeated, "2").unwrap();
        arguments.insert(&repeated, "3").unwrap();
        assert_eq!(arguments.repeated::<usize>("count").unwrap(), vec![1, 2, 3]);
        assert!(arguments.insert(&repeated, "not a number").is_err());

        assert!(
            Arguments::extract(
                "count",
                &[Parameter::new::<usize>("count")],
                &["not a number".to_owned()],
            )
            .is_err()
        );
    }
}
