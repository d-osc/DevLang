use std::{fs, process::Command};

#[test]
fn while_len_index_compares_across_widths() {
    let dir = std::env::temp_dir().join(format!("devlang-while-len-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let source = dir.join("main.dev");
    fs::write(
        &source,
        r#"fn main(): i32 {
    let v = Vec<i64>(10, 20, 30)
    let i = 0
    while i < v.len() {
        print(v[i])
        i = i + 1
    }
    if v.len() >= i && v.len() == 3 { print("done") }
    return 0
}
return main()
"#,
    )
    .unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_devrun"))
        .arg(&source)
        .output()
        .unwrap();
    let _ = fs::remove_dir_all(&dir);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        "10\n20\n30\ndone\n"
    );
}
