// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

//! The text form of a structured result that has no `Display` text form: an
//! outline that people can read, while `output:json` gives the data.
//!
//! - An object writes one `key: value` line per entry. A nested object or
//!   list, or a string of several lines, follows its `key:` line indented by
//!   two spaces.
//! - A list writes one `- item` line per item; an item that takes several
//!   lines continues on the following lines, indented by two spaces.
//! - Strings are written as they are, an empty string as `""`, and `null`,
//!   booleans, and numbers as in JSON. An empty object or list is `{}` or
//!   `[]`.

use crate::Value;

/// The outline of `value`, ending with a newline unless it is empty.
pub(crate) fn outline(value: &Value) -> String {
    let mut output = String::new();
    for line in lines(value) {
        output.push_str(line.trim_end());
        output.push('\n');
    }
    output
}

fn lines(value: &Value) -> Vec<String> {
    match value {
        Value::Object(entries) if !entries.is_empty() => {
            let mut lines = Vec::new();
            for (key, value) in entries {
                match inline(value) {
                    Some(text) => lines.push(format!("{key}: {text}")),
                    None => {
                        lines.push(format!("{key}:"));
                        lines.extend(self::lines(value).into_iter().map(indent));
                    }
                }
            }
            lines
        }
        Value::Array(items) if !items.is_empty() => {
            let mut lines = Vec::new();
            for item in items {
                let mut item_lines = self::lines(item).into_iter();
                let first = item_lines.next().unwrap_or_default();
                lines.push(format!("- {first}"));
                lines.extend(item_lines.map(indent));
            }
            lines
        }
        Value::String(text) if text.contains('\n') => text.lines().map(str::to_owned).collect(),
        value => vec![inline(value).unwrap_or_default()],
    }
}

/// A value that fits on its `key:` line, or `None` for one that needs a block.
fn inline(value: &Value) -> Option<String> {
    match value {
        Value::Null => Some("null".to_owned()),
        Value::Bool(value) => Some(value.to_string()),
        Value::Number(value) => Some(value.to_string()),
        Value::String(text) if text.is_empty() => Some("\"\"".to_owned()),
        Value::String(text) if !text.contains('\n') => Some(text.clone()),
        Value::Object(entries) if entries.is_empty() => Some("{}".to_owned()),
        Value::Array(items) if items.is_empty() => Some("[]".to_owned()),
        _ => None,
    }
}

fn indent(line: String) -> String {
    format!("  {line}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn writes_objects_as_key_value_lines() {
        let value = json!({
            "branch": "release-v0.24.0",
            "packages": ["bake", "bake-macros"],
            "pull_request": "https://github.com/base-rs/bake/pull/67",
            "dry": false,
            "count": 2,
            "ratio": 0.5,
            "missing": null,
            "empty": "",
            "none": [],
            "nothing": {},
        });
        assert_eq!(
            outline(&value),
            "branch: release-v0.24.0\n\
             count: 2\n\
             dry: false\n\
             empty: \"\"\n\
             missing: null\n\
             none: []\n\
             nothing: {}\n\
             packages:\n  - bake\n  - bake-macros\n\
             pull_request: https://github.com/base-rs/bake/pull/67\n\
             ratio: 0.5\n"
        );
    }

    #[test]
    fn indents_nested_values() {
        let value = json!({
            "packages": [
                {"name": "bake", "version": "0.24.0"},
                {"name": "bake-macros", "steps": ["package", "publish"]},
            ],
            "release": {"tag": "v0.24.0", "notes": "First line.\n\nThird line.\n"},
            "matrix": [[1, 2], []],
        });
        assert_eq!(
            outline(&value),
            "matrix:\n\
             \x20 - - 1\n\
             \x20   - 2\n\
             \x20 - []\n\
             packages:\n\
             \x20 - name: bake\n\
             \x20   version: 0.24.0\n\
             \x20 - name: bake-macros\n\
             \x20   steps:\n\
             \x20     - package\n\
             \x20     - publish\n\
             release:\n\
             \x20 notes:\n\
             \x20   First line.\n\
             \n\
             \x20   Third line.\n\
             \x20 tag: v0.24.0\n"
        );
    }

    #[test]
    fn writes_scalars_and_empty_values_on_one_line() {
        assert_eq!(outline(&json!(3)), "3\n");
        assert_eq!(outline(&json!(3.0)), "3.0\n");
        assert_eq!(outline(&json!(true)), "true\n");
        assert_eq!(outline(&json!(null)), "null\n");
        assert_eq!(outline(&json!([])), "[]\n");
        assert_eq!(outline(&json!({})), "{}\n");
        assert_eq!(outline(&json!(["", "a\nb"])), "- \"\"\n- a\n  b\n");
    }
}
