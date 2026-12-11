// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

use crate::outline::outline;
use crate::stream::Items;
use crate::{Context, Error, OutputFormat, Result, Value};
use std::fs;
use std::io::Write;
use std::path::Path;
use std::path::PathBuf;

/// A value written whole. An array is written as JSON or NDJSON as a stream
/// of its elements would be.
fn format_value(value: &Value, format: OutputFormat) -> Result<String> {
    match (format, value) {
        (OutputFormat::Text, Value::String(text)) => Ok(format_text(text)),
        (OutputFormat::Text, Value::Null) => Ok(String::new()),
        (OutputFormat::Text, value) => Ok(format_text(&outline(value))),
        (OutputFormat::Json | OutputFormat::Ndjson, Value::Array(values)) => {
            let mut output = String::new();
            emit(
                Box::new(values.clone().into_iter().map(Ok)),
                format,
                &mut |text| {
                    output.push_str(text);
                    Ok(())
                },
            )
            .unwrap_or_else(|error| unreachable!("values always write to a string: {error}"));
            Ok(output)
        }
        (OutputFormat::Json, value) => Ok(format_text(&pretty_json(value))),
        (OutputFormat::Ndjson, _) => Err(Error::new("ndjson output requires an array result")),
    }
}

fn format_text(text: &str) -> String {
    let mut output = text.to_owned();
    if !output.is_empty() && !output.ends_with('\n') {
        output.push('\n');
    }
    output
}

fn pretty_json(value: &Value) -> String {
    serde_json::to_string_pretty(value)
        .unwrap_or_else(|error| unreachable!("JSON values always serialize: {error}"))
}

fn compact_json(value: &Value) -> String {
    serde_json::to_string(value)
        .unwrap_or_else(|error| unreachable!("JSON values always serialize: {error}"))
}

/// A file's extension, in lowercase, for choosing its format.
pub(crate) fn extension(file: &Path) -> Option<String> {
    Some(file.extension()?.to_str()?.to_ascii_lowercase())
}

pub(crate) fn inferred_format(file: &Path) -> Option<OutputFormat> {
    match extension(file)?.as_str() {
        "json" => Some(OutputFormat::Json),
        "ndjson" => Some(OutputFormat::Ndjson),
        "txt" | "text" => Some(OutputFormat::Text),
        _ => None,
    }
}

/// Format or write the value returned by the previous task.
///
/// With no explicit `format`, JSON and NDJSON filename extensions select those
/// formats. Other destinations use text. The input value is returned so
/// further chained tasks can inspect it.
#[crate::task(output, builtin)]
pub fn output(
    context: &mut Context,
    file: Option<PathBuf>,
    format: Option<OutputFormat>,
) -> Result<Value> {
    write(context, file, format)
}

/// Write the value returned by the previous task as text: its text form, or
/// for a structured value without one, an outline of `key: value` lines.
#[crate::task(name = "output:text", output, builtin)]
pub fn text(context: &mut Context, file: Option<PathBuf>) -> Result<Value> {
    write(context, file, Some(OutputFormat::Text))
}

/// Write the value returned by the previous task as indented JSON.
#[crate::task(name = "output:json", output, builtin)]
pub fn json(context: &mut Context, file: Option<PathBuf>) -> Result<Value> {
    write(context, file, Some(OutputFormat::Json))
}

/// Write the value returned by the previous task, which must be an array, as
/// one compact JSON value per line.
#[crate::task(name = "output:ndjson", output, builtin)]
pub fn ndjson(context: &mut Context, file: Option<PathBuf>) -> Result<Value> {
    write(context, file, Some(OutputFormat::Ndjson))
}

fn write(
    context: &mut Context,
    file: Option<PathBuf>,
    format: Option<OutputFormat>,
) -> Result<Value> {
    let format = format
        .or_else(|| file.as_deref().and_then(inferred_format))
        .unwrap_or(OutputFormat::Text);
    if let Some(stream) = context.take_stream() {
        write_stream(context, stream, file, format)?;
        // The stream is used up: keeping its items would hold them all.
        return Ok(Value::Null);
    }
    let input = context.previous_value()?.clone();
    let contents = match (format, context.previous_text()) {
        (OutputFormat::Text, Some(text)) => format_text(text),
        _ => format_value(&input, format)?,
    };

    if let Some(file) = file {
        let path = context.root().join(file);
        fs::write(&path, contents.as_bytes())
            .map_err(|error| Error::new(format!("{}: {error}", path.display())))?;
    } else {
        context.write_output(&contents);
    }

    Ok(input)
}

/// Write a stream's items as they are read: for `text`, a string as it is and
/// anything else as one line of JSON; for `ndjson`, one line of JSON each; and
/// for `json`, one array, element by element.
fn write_stream(
    context: &mut Context,
    stream: Items,
    file: Option<PathBuf>,
    format: OutputFormat,
) -> Result<()> {
    match file {
        Some(file) => {
            let path = context.root().join(file);
            let failure =
                |error: std::io::Error| Error::new(format!("{}: {error}", path.display()));
            let mut writer = std::io::BufWriter::new(fs::File::create(&path).map_err(failure)?);
            emit(stream, format, &mut |text| {
                writer.write_all(text.as_bytes()).map_err(failure)
            })?;
            writer.flush().map_err(failure)
        }
        None => emit(stream, format, &mut |text| context.write(text)),
    }
}

fn emit(
    stream: Items,
    format: OutputFormat,
    write: &mut dyn FnMut(&str) -> Result<()>,
) -> Result<()> {
    if format == OutputFormat::Json {
        write("[")?;
    }
    let mut empty = true;
    for item in stream {
        let item = item?;
        match format {
            OutputFormat::Json => {
                let indented = pretty_json(&item).replace('\n', "\n  ");
                write(&format!("{}\n  {indented}", if empty { "" } else { "," }))?;
            }
            OutputFormat::Ndjson => write(&format!("{}\n", compact_json(&item)))?,
            OutputFormat::Text => match &item {
                Value::String(text) => write(&format_text(text))?,
                item => write(&format!("{}\n", compact_json(item)))?,
            },
        }
        empty = false;
    }
    if format == OutputFormat::Json {
        write(if empty { "]\n" } else { "\n]\n" })?;
    }
    Ok(())
}

/// Consume a previous result without writing it: a value is passed on, and a
/// stream is discarded without being read.
#[crate::task(output, builtin)]
pub fn null(context: &mut Context) -> Result<Value> {
    if context.take_stream().is_some() {
        return Ok(Value::Null);
    }
    context.previous_value().cloned()
}

pub(crate) fn builtins() -> Vec<crate::Task> {
    vec![
        // They take the stream themselves, to write it item by item, or for
        // `null`, to discard it unread.
        output_task().reads_stream(),
        text_task().reads_stream(),
        json_task().reads_stream(),
        ndjson_task().reads_stream(),
        null_task().reads_stream(),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_have_stable_names() {
        assert_eq!(OutputFormat::Text.to_string(), "text");
        assert_eq!("text".parse::<OutputFormat>().unwrap(), OutputFormat::Text);
        assert_eq!(OutputFormat::Json.to_string(), "json");
        assert_eq!(OutputFormat::Ndjson.to_string(), "ndjson");
        assert!("raw".parse::<OutputFormat>().is_err());
        assert_eq!("json".parse::<OutputFormat>().unwrap(), OutputFormat::Json);
        assert_eq!(
            "ndjson".parse::<OutputFormat>().unwrap(),
            OutputFormat::Ndjson
        );
        assert!("yaml".parse::<OutputFormat>().is_err());
    }

    #[test]
    fn unknown_file_extensions_do_not_select_a_format() {
        assert_eq!(inferred_format(Path::new("releases.md")), None);
        assert_eq!(inferred_format(Path::new("notes.csv")), None);
        assert_eq!(
            inferred_format(Path::new("notes.txt")),
            Some(OutputFormat::Text)
        );
        assert_eq!(
            inferred_format(Path::new("notes.text")),
            Some(OutputFormat::Text)
        );
        assert_eq!(
            inferred_format(Path::new("notes.ndjson")),
            Some(OutputFormat::Ndjson)
        );
    }

    #[test]
    fn non_utf8_file_extensions_do_not_select_a_format() {
        #[cfg(unix)]
        let path = {
            use std::os::unix::ffi::OsStringExt;
            PathBuf::from(std::ffi::OsString::from_vec(vec![
                b'n', b'o', b't', b'e', b'.', 0xff,
            ]))
        };
        #[cfg(windows)]
        let path = {
            use std::os::windows::ffi::OsStringExt;
            PathBuf::from(std::ffi::OsString::from_wide(&[
                b'n' as u16,
                b'o' as u16,
                b't' as u16,
                b'e' as u16,
                b'.' as u16,
                0xd800,
            ]))
        };
        assert_eq!(inferred_format(&path), None);
    }

    #[test]
    fn arrays_are_written_as_json_values_are() {
        for value in [
            serde_json::json!([]),
            serde_json::json!([1, "two\nlines", null]),
            serde_json::json!([[], {}, [1, [2]], {"a": {"b": [3, {}]}}]),
        ] {
            assert_eq!(
                format_value(&value, OutputFormat::Json).unwrap(),
                format!("{}\n", serde_json::to_string_pretty(&value).unwrap())
            );
        }
    }

    #[test]
    fn text_forms_end_with_one_newline() {
        assert_eq!(format_text("3 packages"), "3 packages\n");
        assert_eq!(format_text("3 packages\n"), "3 packages\n");
        assert_eq!(format_text(""), "");
    }

    #[test]
    fn reports_output_file_write_errors() {
        let directory = tempfile::tempdir().unwrap();
        let destination = directory.path().join("directory");
        fs::create_dir(&destination).unwrap();
        let mut context = crate::Registry::new().context(directory.path());

        assert!(output(&mut context, Some(destination), None).is_err());
    }

    fn items(values: Vec<Result<Value>>) -> Items {
        Box::new(values.into_iter())
    }

    /// Emit a stream into a sink that fails on its `failing`th write.
    fn emitted(values: Vec<Result<Value>>, format: OutputFormat, failing: usize) -> Result<String> {
        let mut text = String::new();
        let mut writes = 0;
        emit(items(values), format, &mut |piece| {
            writes += 1;
            if writes == failing {
                return Err(Error::new("sink failed"));
            }
            text.push_str(piece);
            Ok(())
        })
        .map(|()| text)
    }

    #[test]
    fn emitting_a_stream_reports_item_and_write_errors() {
        let one = || vec![Ok(Value::from(1))];
        assert_eq!(
            emitted(one(), OutputFormat::Json, 0).unwrap(),
            "[\n  1\n]\n"
        );
        for (format, failing) in [
            (OutputFormat::Json, 1),
            (OutputFormat::Json, 2),
            (OutputFormat::Json, 3),
            (OutputFormat::Ndjson, 1),
            (OutputFormat::Text, 1),
        ] {
            assert!(
                emitted(one(), format, failing).is_err(),
                "{format} {failing}"
            );
        }
        assert!(emitted(vec![Ok(Value::from("word"))], OutputFormat::Text, 1).is_err());
        assert!(emitted(vec![Err(Error::new("bad item"))], OutputFormat::Ndjson, 0).is_err());

        let directory = tempfile::tempdir().unwrap();
        let mut context = crate::Registry::new().context(directory.path());
        let failure = write_stream(
            &mut context,
            items(vec![Err(Error::new("bad item"))]),
            Some("items.ndjson".into()),
            OutputFormat::Ndjson,
        );
        assert!(failure.unwrap_err().to_string().contains("bad item"));
    }
}
