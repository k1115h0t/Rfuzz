use std::process::{Command, Output, Stdio};

fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_rfuzz"))
        .args(args)
        .stdin(Stdio::null())
        .output()
        .expect("rfuzz should start")
}

#[test]
fn help_and_version_remain_scriptable() {
    let version = run(&["--version"]);
    assert!(version.status.success());
    assert_eq!(
        String::from_utf8(version.stdout).unwrap().trim(),
        concat!("rfuzz ", env!("CARGO_PKG_VERSION"))
    );
    for args in [&["--help"][..], &["tui", "--help"], &["--tui", "-h"]] {
        let output = run(args);
        assert!(output.status.success());
        assert!(String::from_utf8(output.stdout)
            .unwrap()
            .contains("rfuzz tui"));
    }
}

#[test]
fn explicit_tui_never_writes_escape_sequences_to_a_pipe() {
    for (locale, message) in [("en", "interactive terminal"), ("zh", "交互式终端")] {
        let output = run(&["tui", "--lang", locale, "--demo"]);
        assert!(!output.status.success());
        assert!(output.stdout.is_empty());
        assert!(String::from_utf8(output.stderr).unwrap().contains(message));
    }
}

#[test]
fn bare_noninteractive_invocations_keep_the_cli_error() {
    let output = run(&[]);
    assert!(!output.status.success());
    assert!(!output.stdout.contains(&0x1b));
    let error = String::from_utf8(output.stderr).unwrap();
    assert!(!error.contains("interactive terminal") && !error.contains("交互式终端"));
}
