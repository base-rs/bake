# Running Bake Tasks

Run a project's tasks with `cargo bake`, from scripts and coding agents as well as by hand. This guide covers how to find tasks, read their results, and handle failures. See [Structuring Bake Tasks in Crates](task-libraries.md) for writing tasks.

## Find tasks and their arguments

`cargo bake --list` lists the tasks with a summary of each, and `cargo bake TASK --help` shows one task's documentation, usage, arguments, and options. They are shortcuts for the `list` and `help` tasks; end the chain with `:: output:json` for data:

```sh
cargo bake list :: output:json
cargo bake help TASK :: output:json
```

The listing is an array of tasks, each with its `name`, `summary`, `description`, and `parameters`. Each parameter has its `name`, its command-line `option` (`null` for a positional argument), `type`, `positional`, `required`, `repeated`, `flag`, its `default` as written on the command line (the Rust expression, for a default that is not a string literal), its `choices` when it takes one of a fixed set of names, and `help`. Prefer this to parsing help text, whose layout may change.

Read a task's first sentence before running it. A task that acts outside the checkout, by pushing, opening pull requests, publishing, or changing repository settings, says so there. Where checking first is worthwhile, it offers a preview: a `--dry` option that reports what it would do, or a separate `:plan` task. See [Make side effects visible](task-libraries.md#make-side-effects-visible).

## Read results

End the chain with `:: output:json` whenever you need the result as data: standard output is then the final task's result as JSON, whatever the task. Without it, the default output prints a result's text form, which is meant for people: the `Display` output of a task that gives one, or an outline of `key: value` lines for structured data. Do not parse it. Output never depends on whether standard output is a terminal, so ending with `:: output:json` is the reliable way to get data even when a command runs in a pseudo-terminal. The `::` ends the previous task's arguments, so the output task is never taken as one of them.

To give a task data, start the chain with `input:json`, `input:ndjson`, `input:lines`, or `input:text`, which read standard input, or `--file PATH`, and pass the value on: `cat rows.ndjson | cargo bake input:ndjson :: TASK`.

`output:json`, `output:ndjson`, and `output:text` write a result in one format, to standard output or to `--file PATH`, and pass it on, so they can be chained: `cargo bake values :: output:ndjson`. A task that streams its result writes each item as it is produced; `output:ndjson` writes exactly one line per item, while text output writes string items as they are, which may span several lines.

## Handle failures

A command exits with a non-zero status when it fails, and a chain stops at the first error. Standard output is complete only when the command succeeds.

Errors and diagnostics go to standard error. When standard error is not a terminal, each is one line of JSON; set `CONSOLE_OUTPUT=json` to get JSON on a terminal too, as in a pseudo-terminal, or `CONSOLE_OUTPUT=text` for text. An error's fields include its `message` (`Unknown task`, `Invalid arguments`, or `Task failed`), the `task`, its `kind` (`task`, `argument`, or `failure`), and the `error` with its `message` and `causes`. Errors of kind `task` and `argument` are found before any task runs, so the command can be corrected and run again. After a `failure`, read the diagnostics that tasks logged as they worked, which record the side effects that happened before the failure, before running the command again.

Well-behaved tasks say how to fix what they report, as `license:check` names the command that updates license headers, and tasks that leave work for someone else return the next step, as `cargo:release:minor` returns `next`. Follow those instructions rather than guessing.
