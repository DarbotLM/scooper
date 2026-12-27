use std::io::Write;
use std::process::{Command, Output, Stdio};

fn native() -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_scooper"));
    command
        .args(["bun", "--native"])
        .env("PATH", "")
        .env_remove("COMPLETE");
    command
}

fn printed(source: &str) -> String {
    let output = native().args(["-p", source]).output().unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout)
        .unwrap()
        .trim_end()
        .to_owned()
}

#[test]
fn escape_html_matches_bun_1_4_5() {
    assert_eq!(
        printed("Bun.escapeHTML(String.fromCharCode(34,38,39,60,62))"),
        "&quot;&amp;&#x27;&lt;&gt;"
    );
    assert_eq!(
        printed(
            r#"JSON.stringify([Bun.escapeHTML(), Bun.escapeHTML(null), Bun.escapeHTML(true), Bun.escapeHTML(-0), Bun.escapeHTML([1,2]), Bun.escapeHTML({toString() {return '<tag>'}})])"#
        ),
        r#"["undefined","null","true","0","1,2","&lt;tag&gt;"]"#
    );
    assert_eq!(
        printed(r#"JSON.stringify(Bun.escapeHTML("雪🦀\u0000\ud800&"))"#),
        r#""雪🦀\u0000\ud800&amp;""#
    );
    assert_eq!(printed(r#"Bun.escapeHTML("&amp;")"#), "&amp;amp;");
}

#[test]
fn eval_print_and_stdin_use_the_embedded_engine() {
    assert_eq!(
        printed("Promise.resolve().then(() => console.log('microtask')); 'sync'"),
        "microtask\nsync"
    );
    assert_eq!(
        printed("[1,2,3].map(x => x * 2).reduce((a,b) => a + b)"),
        "12"
    );
    let quiet = native().args(["--eval", "40 + 2"]).output().unwrap();
    assert!(quiet.status.success());
    assert!(quiet.stdout.is_empty());

    let mut child = native()
        .args(["run", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(
        "console.error('診断'); Promise.resolve().then(() => console.log(Bun.escapeHTML('<ok>')))".as_bytes()
    ).unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success());
    assert_eq!(
        String::from_utf8(out.stdout).unwrap().trim_end(),
        "&lt;ok&gt;"
    );
    assert_eq!(String::from_utf8(out.stderr).unwrap().trim_end(), "診断");
}

#[test]
fn native_errors_stop_before_external_fallback() {
    fn failed(output: Output, message: &str) {
        assert!(!output.status.success());
        assert!(output.stdout.is_empty());
        assert!(String::from_utf8_lossy(&output.stderr).contains(message));
    }
    failed(
        native()
            .args(["-e", "throw new Error('fixture-error')"])
            .output()
            .unwrap(),
        "fixture-error",
    );
    failed(
        native()
            .args(["-e", "Bun.escapeHTML(Symbol('x'))"])
            .output()
            .unwrap(),
        "TypeError",
    );
    failed(
        native().args(["--eval", "const ="]).output().unwrap(),
        "SyntaxError",
    );
    failed(native().arg("--foo").output().unwrap(), "--native");
}
