// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use tempfile::TempDir;

const TASK_SOURCE: &str = r#"
fn main() {
    if std::env::args().any(|argument| argument == "exit-23") { std::process::exit(23); }
    println!("ROOT:{}", std::env::var("BAKE_PROJECT_ROOT").unwrap());
    println!("DIRECTORY:{}", std::env::current_dir().unwrap().canonicalize().unwrap().display());
    for argument in std::env::args().skip(1) { println!("ARG:{argument}"); }
}
"#;

fn write(root: &Path, path: &str, contents: &str) {
    let path = root.join(path);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, contents).unwrap();
}

fn project(task_directory: &str, workspace_configuration: &str) -> TempDir {
    let directory = tempfile::Builder::new()
        .prefix("bake project ")
        .tempdir()
        .unwrap();
    write(
        directory.path(),
        "Cargo.toml",
        &format!(
            "[workspace]\nmembers = [\"application\", \"{task_directory}\"]\nresolver = \"3\"\n{workspace_configuration}\n"
        ),
    );
    write(
        directory.path(),
        "application/Cargo.toml",
        "[package]\nname = \"application\"\nversion = \"0.0.0\"\nedition = \"2024\"\n",
    );
    write(
        directory.path(),
        "application/src/lib.rs",
        "pub fn application() {}\n",
    );
    write(
        directory.path(),
        &format!("{task_directory}/Cargo.toml"),
        "[package]\nname = \"project-tasks\"\nversion = \"0.0.0\"\nedition = \"2024\"\npublish = false\n",
    );
    write(
        directory.path(),
        &format!("{task_directory}/src/main.rs"),
        TASK_SOURCE,
    );
    directory
}

fn bake_source_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn launch(directory: &Path, arguments: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_cargo-bake"))
        .args(arguments)
        .current_dir(directory)
        .env_remove("CARGO_TARGET_DIR")
        .env("CARGO_NET_OFFLINE", "true")
        .output()
        .unwrap()
}

fn success(output: Output) -> String {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

#[test]
fn workspace_discovery_from_a_member_preserves_arguments_and_root() {
    let project = project("bake", "");
    let output = success(launch(
        &project.path().join("application/src"),
        &[
            "bake",
            "--offline",
            "greet",
            "a name with spaces",
            "--option",
            "value",
            "::",
            "second",
        ],
    ));
    let root = project.path().canonicalize().unwrap();
    assert!(output.contains(&format!("ROOT:{}\n", root.display())));
    assert!(output.contains(&format!("DIRECTORY:{}\n", root.display())));
    assert!(output.contains(
        "ARG:greet\nARG:a name with spaces\nARG:--option\nARG:value\nARG:::\nARG:second\n"
    ));
}

#[test]
fn manifest_option_and_workspace_metadata_override() {
    let project = project(
        "management",
        "[workspace.metadata.bake]\nmanifest = \"management/Cargo.toml\"",
    );
    let output = success(launch(
        project.path(),
        &[
            "--manifest-path",
            "application/Cargo.toml",
            "--offline",
            "--release",
            "--list",
        ],
    ));
    assert!(output.contains("ARG:--list\n"));
    assert!(project.path().join("target/release").is_dir());
}

#[test]
fn package_metadata_has_priority_and_uses_package_root() {
    let project = project(
        "bake",
        "[workspace.metadata.bake]\nmanifest = \"missing/Cargo.toml\"",
    );
    write(
        project.path(),
        "application/Cargo.toml",
        "[package]\nname = \"application\"\nversion = \"0.0.0\"\nedition = \"2024\"\n[package.metadata.bake]\nmanifest = \"../bake/Cargo.toml\"\n",
    );
    let output = success(launch(
        project.path(),
        &["--manifest-path", "application/Cargo.toml", "--offline"],
    ));
    assert!(output.contains(&format!(
        "ROOT:{}\n",
        project
            .path()
            .join("application")
            .canonicalize()
            .unwrap()
            .display()
    )));
}

#[test]
fn standalone_task_workspace_is_supported() {
    let project = project("bake", "");
    write(
        project.path(),
        "Cargo.toml",
        "[workspace]\nmembers = [\"application\"]\nexclude = [\"bake\"]\nresolver = \"3\"\n",
    );
    write(
        project.path(),
        "bake/Cargo.toml",
        "[workspace]\n[package]\nname = \"separate-tasks\"\nversion = \"0.0.0\"\nedition = \"2024\"\n",
    );
    assert!(
        success(launch(project.path(), &["--offline", "--json", "task"]))
            .contains("ARG:--json\nARG:task\n")
    );
    assert!(project.path().join("bake/Cargo.lock").is_file());
}

#[test]
fn ambiguous_binary_requires_default_run() {
    let project = project("bake", "");
    write(
        project.path(),
        "bake/src/bin/other.rs",
        "fn main() { println!(\"OTHER\"); }\n",
    );
    let output = launch(project.path(), &["--offline"]);
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("default-run"));
    write(
        project.path(),
        "bake/Cargo.toml",
        "[package]\nname = \"project-tasks\"\nversion = \"0.0.0\"\nedition = \"2024\"\ndefault-run = \"other\"\n",
    );
    assert_eq!(success(launch(project.path(), &["--offline"])), "OTHER\n");
}

#[test]
fn child_exit_code_is_preserved() {
    let project = project("bake", "");
    assert_eq!(
        launch(project.path(), &["--offline", "exit-23"])
            .status
            .code(),
        Some(23)
    );
}

#[cfg(unix)]
#[test]
fn maps_a_signaled_cargo_process_to_a_shell_exit_code() {
    use std::os::unix::fs::PermissionsExt;

    let project = project("bake", "");
    let fake_cargo = project.path().join("fake-cargo");
    write(
        project.path(),
        "fake-cargo",
        "#!/bin/sh\nif [ \"$1\" = metadata ]; then exec \"$REAL_CARGO\" \"$@\"; fi\nkill -TERM $$\n",
    );
    fs::set_permissions(&fake_cargo, fs::Permissions::from_mode(0o755)).unwrap();
    let real_cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());

    let output = Command::new(env!("CARGO_BIN_EXE_cargo-bake"))
        .args(["--offline"])
        .current_dir(project.path())
        .env_remove("CARGO_TARGET_DIR")
        .env("CARGO_NET_OFFLINE", "true")
        .env("CARGO", &fake_cargo)
        .env("REAL_CARGO", real_cargo)
        .output()
        .unwrap();

    assert_eq!(output.status.code(), Some(128 + 15));
}

#[test]
fn help_and_version_work_without_a_project() {
    let directory = tempfile::tempdir().unwrap();
    assert!(success(launch(directory.path(), &["bake", "--help"])).contains("Launcher options"));
    assert!(success(launch(directory.path(), &["--version"])).contains(env!("CARGO_PKG_VERSION")));
    assert!(!launch(directory.path(), &[]).status.success());
    assert!(
        !launch(directory.path(), &["--manifest-path"])
            .status
            .success()
    );
}

#[test]
fn regenerate_rejects_task_arguments() {
    let project = project("bake", "");
    let output = launch(project.path(), &["--regenerate", "greet"]);

    assert!(!output.status.success());
    assert!(
        String::from_utf8_lossy(&output.stderr)
            .contains("--regenerate cannot be combined with task arguments")
    );
}

#[test]
fn missing_task_manifest_has_actionable_error() {
    let project = project("management", "");
    let output = launch(project.path(), &["--offline"]);
    assert!(!output.status.success());
    assert!(
        String::from_utf8_lossy(&output.stderr)
            .contains("create an unpublished bake/ binary crate")
    );
}

#[test]
fn locked_mode_does_not_create_a_lockfile() {
    let project = project("bake", "");
    let output = launch(project.path(), &["--locked", "--offline"]);
    assert!(!output.status.success());
    assert!(!project.path().join("Cargo.lock").exists());
    success(launch(project.path(), &["--offline"]));
    let lockfile = fs::read(project.path().join("Cargo.lock")).unwrap();
    success(launch(project.path(), &["--locked", "--offline"]));
    assert_eq!(
        fs::read(project.path().join("Cargo.lock")).unwrap(),
        lockfile
    );
}

#[test]
fn malformed_metadata_is_reported() {
    let project = project("bake", "[workspace.metadata.bake]\nmanifest = 42");
    let output = launch(project.path(), &["--offline"]);
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("must be a nonempty path string"));
}

#[test]
fn regeneration_reports_an_invalid_package_workspace_path() {
    let project = project("bake", "");
    write(
        project.path(),
        "application/Cargo.toml",
        "[package]\nname = \"application\"\nversion = \"0.0.0\"\nedition = \"2024\"\nworkspace = \"../missing\"\n",
    );

    let output = launch(
        project.path(),
        &["--manifest-path", "application/Cargo.toml", "--regenerate"],
    );

    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    #[cfg(unix)]
    assert!(stderr.contains("os error 2"), "unexpected error: {stderr}");
    #[cfg(windows)]
    assert!(stderr.contains("os error 3"), "unexpected error: {stderr}");
}

#[cfg(unix)]
#[test]
fn regeneration_uses_manifest_metadata_when_cargo_metadata_fails() {
    use std::os::unix::fs::PermissionsExt;

    let project = project(
        "bake",
        "[workspace.metadata.bake]\nmanifest = \"bake/Cargo.toml\"",
    );
    let fake_cargo = project.path().join("fake-cargo");
    write(project.path(), "fake-cargo", "#!/bin/sh\nexit 1\n");
    let mut permissions = fs::metadata(&fake_cargo).unwrap().permissions();
    permissions.set_mode(0o755);
    fs::set_permissions(&fake_cargo, permissions).unwrap();

    let output = Command::new(env!("CARGO_BIN_EXE_cargo-bake"))
        .args(["--manifest-path", "application/Cargo.toml", "--offline"])
        .current_dir(project.path())
        .env_remove("CARGO_TARGET_DIR")
        .env("CARGO_NET_OFFLINE", "true")
        .env("CARGO", &fake_cargo)
        .output()
        .unwrap();

    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("cargo metadata failed"));

    let output = Command::new(env!("CARGO_BIN_EXE_cargo-bake"))
        .args(["--manifest-path", "application/Cargo.toml", "--regenerate"])
        .current_dir(project.path())
        .env_remove("CARGO_TARGET_DIR")
        .env("CARGO_NET_OFFLINE", "true")
        .env("CARGO", fake_cargo)
        .output()
        .unwrap();

    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("cargo metadata failed"));
}

#[test]
fn regeneration_respects_workspace_member_globs() {
    let bake_root = bake_source_root();

    for pattern in ["tools/*", "tools/bake*"] {
        let directory = tempfile::tempdir().unwrap();
        write(
            directory.path(),
            "Cargo.toml",
            &format!(
                "[workspace]\nmembers = [\"application\", {pattern:?}]\nresolver = \"3\"\n\n[workspace.metadata.bake]\nmanifest = \"tools/bake/Cargo.toml\"\n\n[patch.crates-io]\nbake = {{ path = {bake_root:?} }}\n"
            ),
        );
        write(
            directory.path(),
            "application/Cargo.toml",
            "[package]\nname = \"application\"\nversion = \"0.0.0\"\nedition = \"2024\"\n",
        );
        write(
            directory.path(),
            "application/src/lib.rs",
            "pub fn application() {}\n",
        );

        success(launch(directory.path(), &["--regenerate"]));
        assert!(directory.path().join("tools/bake/Cargo.toml").is_file());
    }
}

#[test]
fn regeneration_creates_a_standalone_task_package_when_excluded() {
    for (pattern, task_manifest) in [
        ("tools/**", "tools/bake/Cargo.toml"),
        ("*", "bake/Cargo.toml"),
        ("**", "bake/Cargo.toml"),
        ("**/*", "bake/Cargo.toml"),
    ] {
        let directory = tempfile::tempdir().unwrap();
        write(
            directory.path(),
            "Cargo.toml",
            &format!(
                "[workspace]\nmembers = []\nexclude = [{pattern:?}]\nresolver = \"3\"\n\n[workspace.metadata.bake]\nmanifest = {task_manifest:?}\n"
            ),
        );

        success(launch(directory.path(), &["--regenerate"]));

        let task_manifest = fs::read_to_string(directory.path().join(task_manifest)).unwrap();
        assert!(task_manifest.contains("\n[workspace]\n"));
    }
}

#[test]
fn regenerate_bootstraps_the_task_crate_and_refreshes_dependency_links() {
    let directory = tempfile::tempdir().unwrap();
    let bake_root = bake_source_root();
    write(
        directory.path(),
        "Cargo.toml",
        &format!(
            "[workspace]\nmembers = [\"task-provider\"]\nresolver = \"3\"\n\n[patch.crates-io]\nbake = {{ path = {:?} }}\n",
            bake_root.to_string_lossy()
        ),
    );
    write(
        directory.path(),
        "task-provider/Cargo.toml",
        "[package]\nname = \"task-provider\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
    );
    write(
        directory.path(),
        "task-provider/src/lib.rs",
        "pub fn task_provider() {}\n",
    );

    success(launch(directory.path(), &["--regenerate"]));
    let task_manifest_path = directory.path().join("bake/Cargo.toml");
    let bootstrap_source = directory.path().join("bake/src/main.rs");
    assert!(task_manifest_path.is_file());
    assert!(bootstrap_source.is_file());
    assert!(
        fs::read_to_string(directory.path().join("Cargo.toml"))
            .unwrap()
            .contains("members = [\"task-provider\", \"bake\"]")
    );

    let bake_path = bake_root.to_string_lossy().replace('\\', "/");
    let task_manifest_contents = format!(
        "[package]\nname = \"project-bake\"\nversion = \"0.0.0\"\nedition = \"2024\"\npublish = false\ndefault-run = \"tasks\"\n\n[dependencies]\nbake = {{ version = \"{}\", path = \"{}\" }}\ntask-provider = {{ path = \"../task-provider\" }}\n",
        env!("CARGO_PKG_VERSION"),
        bake_path,
    );
    write(directory.path(), "bake/Cargo.toml", &task_manifest_contents);
    write(
        directory.path(),
        "bake/src/main.rs",
        "fn main() -> bake::Result<()> {\n    bake::Registry::discover()?.run()\n}\n",
    );
    let task_source = directory.path().join("bake/src/bin/tasks.rs");
    write(
        directory.path(),
        "bake/src/bin/tasks.rs",
        "fn main() {}\n\n// Preserve project task source.\n\n#[path = \"__bake_generated_tasks/mod.rs\"]\nmod __bake_generated_tasks;\n",
    );
    write(
        directory.path(),
        "bake/src/bin/__bake_generated_tasks/mod.rs",
        "// Generated by `cargo bake --regenerate`; do not edit.\n\nuse task_provider as _;\n",
    );
    success(launch(directory.path(), &["--regenerate"]));

    let generated_source = directory
        .path()
        .join("bake/src/bin/bake_generated_tasks/mod.rs");
    let generated = fs::read_to_string(&generated_source).unwrap();
    assert!(generated.contains("use task_provider as _;"));
    let task_source_contents = fs::read_to_string(&task_source).unwrap();
    assert!(task_source_contents.contains("// Preserve project task source."));
    assert!(task_source_contents.contains("mod bake_generated_tasks;"));
    assert!(!task_source_contents.contains("__bake_generated_tasks"));
    assert!(
        !directory
            .path()
            .join("bake/src/bin/__bake_generated_tasks/mod.rs")
            .exists()
    );

    let output = Command::new("cargo")
        .args(["check", "--offline", "--manifest-path"])
        .arg(&task_manifest_path)
        .current_dir(directory.path())
        .env("CARGO_NET_OFFLINE", "true")
        .env_remove("CARGO_TARGET_DIR")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );

    let generated_before = fs::read_to_string(&generated_source).unwrap();
    let source_before = fs::read_to_string(&task_source).unwrap();
    success(launch(directory.path(), &["--regenerate"]));
    assert_eq!(
        fs::read_to_string(generated_source).unwrap(),
        generated_before
    );
    assert_eq!(fs::read_to_string(task_source).unwrap(), source_before);
}
