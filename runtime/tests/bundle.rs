use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
    time::{SystemTime, UNIX_EPOCH},
};

struct Workspace(PathBuf);

impl Workspace {
    fn new() -> Self {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path =
            std::env::temp_dir().join(format!("devlang-bundle-{}-{stamp}", std::process::id()));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}

impl Drop for Workspace {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn assert_success(output: Output) {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn executable_runs_with_runtime_modules_and_without_source_files() {
    let workspace = Workspace::new();
    let root = &workspace.0;
    let source = root.join("main.dev");
    let module = root.join("config");
    fs::create_dir(&module).unwrap();
    fs::write(
        module.join("labels.dev"),
        r#"fn prefix() str { return "k5 " }"#,
    )
    .unwrap();
    fs::write(
        &source,
        r#"
use "support/labels"
use "std/cli"
fn main(): i32 {
    let options = Vec<cli.Option>(cli.Option("label", "l", true))
    let parsed = cli.parse(cli.args(), options)
    print(labels.prefix() + parsed.values.get("label"))
    return 23
}
return main()
"#,
    )
    .unwrap();
    let executable = root
        .join("my app")
        .with_extension(std::env::consts::EXE_EXTENSION);
    let build = || {
        Command::new(env!("CARGO_BIN_EXE_devrun"))
            .arg("bundle")
            .arg(&source)
            .arg("--output")
            .arg(&executable)
            .arg("--module-dir")
            .arg(format!("support={}", module.display()))
            .output()
            .unwrap()
    };
    assert_success(build());
    let original = fs::read(&executable).unwrap();
    assert!(!build().status.success());
    assert_eq!(fs::read(&executable).unwrap(), original);

    fs::remove_file(source).unwrap();
    fs::remove_file(module.join("labels.dev")).unwrap();
    let output = Command::new(&executable)
        .current_dir(Path::new(root))
        .args(["--label", "สวัสดี"])
        .output()
        .unwrap();
    assert_eq!(
        output.status.code(),
        Some(23),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(String::from_utf8(output.stdout).unwrap().trim(), "k5 สวัสดี");
}
