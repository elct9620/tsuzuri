//! The script Step, run by the built app: what it tells the app on its output, apart from what its
//! Script prints, which a test within one process cannot tell from the test's own.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

/// A directory of its own for one test, removed when dropped.
struct RunDir(PathBuf);

impl RunDir {
    fn new(name: &str) -> RunDir {
        let path = std::env::temp_dir().join(format!("tsuzuri-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        RunDir(path)
    }

    fn write(&self, name: &str, content: &str) -> PathBuf {
        let path = self.0.join(name);
        std::fs::write(&path, content).unwrap();
        path
    }

    fn read(&self, name: &str) -> String {
        std::fs::read_to_string(self.0.join(name)).unwrap()
    }
}

impl Drop for RunDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

const GREETING: &str = r#"{"primary": "zh-TW", "languages": ["zh-TW"], "checked_segments": [],
    "segments": [{"start_ms": 0, "end_ms": 1000, "speaker": null, "texts": {"zh-TW": "你好"}}]}"#;

/// The built app, started as the script Step in `mode` on `script`.
fn tsuzuri_script(mode: &str, script: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_tsuzuri"));
    command.args(["script", mode]).arg(script);
    command
}

/// The exit code, output and error output of a run.
fn streams(output: &Output) -> (Option<i32>, String, String) {
    (
        output.status.code(),
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

/// The name of every file in `directory`, in order.
fn files_in(directory: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(directory)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

/// A Resource with no subtitle yet.
const UNTRANSCRIBED: &str =
    r#"{"primary": "zh-TW", "languages": ["zh-TW"], "checked_segments": [], "segments": []}"#;

/// Runs the Macro `print` of `script` on `snapshot` in `dir`, responding to what it asks for with
/// `GREETING` and one Speaker Turn.
fn run_macro(dir: &RunDir, script: &Path, snapshot: &str) -> Output {
    dir.write("snapshot.json", snapshot);
    dir.write(
        "response.json",
        &format!(
            r#"{{"snapshot": {GREETING}, "refusal": null,
                "speaker_turns": [{{"start_ms": 0, "end_ms": 900, "speaker": 0}}]}}"#
        ),
    );
    let mut child = tsuzuri_script("macro", script)
        .arg("print")
        .arg(&dir.0)
        .arg(dir.0.join("logs/print.rb.log"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(b"response\n")
        .unwrap();
    child.wait_with_output().unwrap()
}

// @behavior SR-072
#[test]
fn keeps_what_a_macro_prints_out_of_what_it_tells_the_app() {
    let dir = RunDir::new("script-output-macro");
    let script = dir.write(
        "print.rb",
        "Tsuzuri.macro :print do |context|
           print context.snapshot.segments[0].texts['zh-TW']
           context.edit(&:segments)
           p context.snapshot.segments.size
         end",
    );

    let output = run_macro(&dir, &script, GREETING);

    assert_eq!(
        (streams(&output), dir.read("logs/print.rb.log")),
        (
            (Some(0), "request\n".to_string(), String::new()),
            "你好1\n".to_string()
        )
    );
}

// @behavior SR-097
#[test]
fn asks_the_app_to_transcribe() {
    let dir = RunDir::new("script-step-transcribe");
    let script = dir.write(
        "print.rb",
        "Tsuzuri.macro(:print) { |context| p context.transcribe }",
    );

    let output = run_macro(&dir, &script, UNTRANSCRIBED);

    assert_eq!(
        (
            streams(&output),
            dir.read("request.json"),
            dir.read("logs/print.rb.log")
        ),
        (
            (Some(0), "request\n".to_string(), String::new()),
            r#"{"kind":"transcribe"}"#.to_string(),
            "[0]\n".to_string()
        )
    );
}

// @behavior SR-105
#[test]
fn asks_the_app_to_diarize() {
    let dir = RunDir::new("script-step-diarize");
    let script = dir.write(
        "print.rb",
        "Tsuzuri.macro(:print) { |context| p context.diarize.map(&:to_h) }",
    );

    let output = run_macro(&dir, &script, GREETING);

    assert_eq!(
        (
            streams(&output),
            dir.read("request.json"),
            dir.read("logs/print.rb.log")
        ),
        (
            (Some(0), "request\n".to_string(), String::new()),
            r#"{"kind":"diarize"}"#.to_string(),
            "[{start_ms: 0, end_ms: 900, speaker: \"Speaker 1\"}]\n".to_string()
        )
    );
}

// @behavior SR-122
#[test]
fn asks_the_app_to_run_another_macro() {
    let dir = RunDir::new("script-step-run");
    let script = dir.write(
        "print.rb",
        "Tsuzuri.macro(:print) { |context| p context.run(:merge_runs) }",
    );

    let output = run_macro(&dir, &script, GREETING);

    assert_eq!(
        (streams(&output), dir.read("request.json")),
        (
            (Some(0), "request\n".to_string(), String::new()),
            r#"{"kind":"run","id":"merge_runs"}"#.to_string()
        )
    );
}

// @behavior SR-129
#[test]
fn asks_the_app_to_export() {
    let dir = RunDir::new("script-step-export");
    let script = dir.write(
        "print.rb",
        "Tsuzuri.macro(:print) { |context| context.export(:tsv, blank_lines: false) }",
    );

    let output = run_macro(&dir, &script, GREETING);

    assert_eq!(
        (streams(&output), dir.read("request.json")),
        (
            (Some(0), "request\n".to_string(), String::new()),
            r#"{"kind":"export","id":"tsv","has_speakers":true,"has_blank_lines":false}"#
                .to_string()
        )
    );
}

// @behavior SR-076
#[test]
fn keeps_what_an_export_format_prints_out_of_its_text() {
    let dir = RunDir::new("script-output-format");
    let script = dir.write(
        "print.rb",
        "Tsuzuri.format :print do |snapshot, options|
           p snapshot.segments.size
           snapshot.segments.map { |segment| segment.texts['zh-TW'] }.join
         end",
    );
    let input = dir.write(
        "input.json",
        &format!(
            r#"{{"snapshot": {GREETING},
                "options": {{"has_speakers": true, "has_blank_lines": true, "speaker_names": {{}}}}}}"#
        ),
    );

    let output = tsuzuri_script("format", &script)
        .arg("print")
        .arg(input)
        .arg(dir.0.join("output.txt"))
        .arg(dir.0.join("logs/print.rb.log"))
        .output()
        .unwrap();

    assert_eq!(
        (
            streams(&output),
            dir.read("output.txt"),
            dir.read("logs/print.rb.log")
        ),
        (
            (Some(0), String::new(), String::new()),
            "你好".to_string(),
            "1\n".to_string()
        )
    );
}

// @behavior SR-077
#[test]
fn leaves_out_what_a_script_prints_as_it_is_scanned() {
    let dir = RunDir::new("script-output-scan");
    let script = dir.write(
        "print.rb",
        "print '你好'\nTsuzuri.macro(:print, label: 'Print') { |context| p 1 }",
    );

    let output = tsuzuri_script("scan", &script)
        .arg(dir.0.join("registrations.json"))
        .output()
        .unwrap();

    assert_eq!(
        (
            streams(&output),
            dir.read("registrations.json"),
            files_in(&dir.0)
        ),
        (
            (Some(0), String::new(), String::new()),
            r#"[{"kind":"macro","id":"print","label":"Print"}]"#.to_string(),
            vec!["print.rb".to_string(), "registrations.json".to_string()]
        )
    );
}
