//! `-h` and `--help` print the option list and exit before raw mode.

#[test]
fn help_flag_prints_options_and_exits() {
    let exe = env!("CARGO_BIN_EXE_rust-edit");
    let out = std::process::Command::new(exe)
        .arg("--help")
        .output()
        .expect("run rust-edit --help");
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let text = String::from_utf8(out.stdout).expect("utf-8");
    assert!(text.contains(env!("CARGO_PKG_DESCRIPTION")));
    for needle in [
        "--bas2prg",
        "--step",
        "--strip-rem",
        "-o",
        "--idun",
        "--version",
    ] {
        assert!(text.contains(needle), "{needle} missing from {text}");
    }
}
