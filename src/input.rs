// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

//! Built-in tasks that read a value into a chain, from standard input or a
//! file, for the tasks after them: the counterparts of the output tasks.

use crate::outcome::Outcome;
use crate::stream::Items;
use crate::{Context, Error, InputFormat, Result, Value};
use std::fs::File;
use std::io::{BufRead, BufReader, Read};
use std::path::PathBuf;

/// Read a value from standard input, or from `--file PATH`, for the following
/// task.
///
/// With no explicit `format`, JSON and NDJSON filename extensions select those
/// formats. Other sources are read as text.
#[crate::task(builtin)]
pub fn input(
    context: &mut Context,
    file: Option<PathBuf>,
    format: Option<InputFormat>,
) -> Result<Outcome> {
    let format = format
        .or_else(|| file.as_deref().and_then(InputFormat::inferred))
        .unwrap_or(InputFormat::Text);
    read(context, file, format)
}

/// Read standard input, or `--file PATH`, as one string for the following
/// task.
#[crate::task(name = "input:text", builtin)]
pub fn text(context: &mut Context, file: Option<PathBuf>) -> Result<Outcome> {
    read(context, file, InputFormat::Text)
}

/// Read one JSON value from standard input, or from `--file PATH`, for the
/// following task.
#[crate::task(name = "input:json", builtin)]
pub fn json(context: &mut Context, file: Option<PathBuf>) -> Result<Outcome> {
    read(context, file, InputFormat::Json)
}

/// Read standard input, or `--file PATH`, as a stream of one string per line,
/// without its line ending, for the following tasks.
#[crate::task(name = "input:lines", builtin)]
pub fn lines(context: &mut Context, file: Option<PathBuf>) -> Result<Outcome> {
    read(context, file, InputFormat::Lines)
}

/// Read one JSON value per line from standard input, or from `--file PATH`,
/// as a stream, so the following tasks receive each item as it is read.
/// Blank lines are skipped.
#[crate::task(name = "input:ndjson", builtin)]
pub fn ndjson(context: &mut Context, file: Option<PathBuf>) -> Result<Outcome> {
    read(context, file, InputFormat::Ndjson)
}

fn read(context: &mut Context, file: Option<PathBuf>, format: InputFormat) -> Result<Outcome> {
    let (source, reader) = open(context, file)?;
    parse(source, reader, format)
}

/// Standard input, or the file, with the name errors give it.
fn open(context: &Context, file: Option<PathBuf>) -> Result<(String, Box<dyn BufRead>)> {
    Ok(match file {
        Some(file) => {
            let path = context.root().join(file);
            let source = path.display().to_string();
            let file =
                File::open(&path).map_err(|error| Error::new(format!("{source}: {error}")))?;
            (source, Box::new(BufReader::new(file)))
        }
        None => (
            "standard input".to_owned(),
            // Read without holding the lock, which is not reentrant, so a
            // task reading this stream can still read standard input without
            // deadlocking; the two then share it by buffer, not by line.
            Box::new(BufReader::new(std::io::stdin())),
        ),
    })
}

fn parse(source: String, mut reader: Box<dyn BufRead>, format: InputFormat) -> Result<Outcome> {
    Ok(match format {
        InputFormat::Text => {
            let mut text = String::new();
            reader
                .read_to_string(&mut text)
                .map_err(|error| Error::new(format!("{source}: {error}")))?;
            Outcome::value(Value::String(text))
        }
        InputFormat::Lines => Outcome::stream(Box::new(reader.lines().enumerate().map(
            move |(index, line)| {
                line.map(Value::String)
                    .map_err(|error| Error::new(format!("{source}:{}: {error}", index + 1)))
            },
        ))),
        InputFormat::Json => Outcome::value(
            serde_json::from_reader(reader)
                .map_err(|error| Error::new(format!("{source}: {error}")))?,
        ),
        InputFormat::Ndjson => Outcome::stream(json_lines(source, reader)),
    })
}

/// Each nonblank line as a JSON value, read as the stream is; an unreadable or
/// invalid line ends the stream with an error naming its line.
fn json_lines(source: String, reader: Box<dyn BufRead>) -> Items {
    Box::new(reader.lines().enumerate().filter_map(move |(index, line)| {
        let number = index + 1;
        let parsed = line
            .map_err(|error| Error::new(format!("{source}:{number}: {error}")))
            .and_then(|line| {
                if line.trim().is_empty() {
                    return Ok(None);
                }
                serde_json::from_str(&line)
                    .map(Some)
                    .map_err(|error| Error::new(format!("{source}:{number}: {error}")))
            });
        parsed.transpose()
    }))
}

pub(crate) fn builtins() -> Vec<crate::Task> {
    vec![
        input_task(),
        text_task(),
        lines_task(),
        json_task(),
        ndjson_task(),
    ]
}
