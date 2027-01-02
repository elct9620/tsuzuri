//! The script Step: the app's own executable started as a child process, so a user's Script
//! runs, and fails or hangs, apart from the window, and is ended by stopping the process.

use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};

use super::exchange::{read_json, write_json, MacroExchange, MacroRequest, REQUEST_LINE};
use super::interpreter::ScriptInterpreter;
use super::output::ScriptOutput;
use super::registry::ScriptFailure;
use super::snapshot::ExportInput;

/// The first argument that starts the script Step instead of the app.
pub const SCRIPT_ARGUMENT: &str = "script";

/// Runs the script Step when `args` (the program first) ask for it, answering its exit code. A
/// Macro tells the app on `stdout` when it asks for something, and reads on `stdin` when the app
/// has responded. What the Script prints goes to neither, but to the file named last; a scan runs
/// for no Project, and leaves it out.
pub fn run_script_subcommand(
    args: &[String],
    stdin: &mut impl BufRead,
    stdout: &mut impl Write,
    stderr: &mut impl Write,
) -> Option<i32> {
    if args.get(1).map(String::as_str) != Some(SCRIPT_ARGUMENT) {
        return None;
    }
    let outcome = match &args[2..] {
        [mode, script, output] if mode == "scan" => write_registrations(script, output),
        [mode, script, id, input, text, output] if mode == "format" => {
            write_formatted_text(script, id, input, text, output)
        }
        [mode, script, id, directory, output] if mode == "macro" => {
            run_macro_in(directory, script, id, output, stdin, stdout)
        }
        _ => {
            let _ = writeln!(
                stderr,
                "usage: {SCRIPT_ARGUMENT} scan <script.rb> <registrations.json>\n       \
                 {SCRIPT_ARGUMENT} format <script.rb> <id> <input.json> <text> <output.log>\n       \
                 {SCRIPT_ARGUMENT} macro <script.rb> <id> <directory> <output.log>"
            );
            return Some(1);
        }
    };
    match outcome {
        Ok(()) => Some(0),
        Err(message) => {
            let _ = writeln!(stderr, "{message}");
            Some(1)
        }
    }
}

/// Loads the Script at `script`, which prints to `output`.
fn load_interpreter(
    script: &str,
    output: impl Write + Send + 'static,
) -> Result<ScriptInterpreter, String> {
    let source = std::fs::read_to_string(script).map_err(|error| error.to_string())?;
    let filename = Path::new(script)
        .file_name()
        .unwrap_or_default()
        .to_string_lossy();
    ScriptInterpreter::load(&source, &filename, output).map_err(failure_message)
}

fn write_registrations(script: &str, output: &str) -> Result<(), String> {
    let registrations = load_interpreter(script, std::io::sink())?
        .registrations()
        .map_err(failure_message)?;
    write_json(Path::new(output), &registrations).map_err(|error| error.to_string())
}

fn write_formatted_text(
    script: &str,
    id: &str,
    input: &str,
    text: &str,
    output: &str,
) -> Result<(), String> {
    let interpreter = load_interpreter(script, ScriptOutput::new(PathBuf::from(output)))?;
    let input: ExportInput = read_json(Path::new(input)).map_err(|error| error.to_string())?;
    let formatted = interpreter
        .format_text(id, &input.snapshot, &input.options)
        .map_err(failure_message)?;
    std::fs::write(text, formatted).map_err(|error| error.to_string())
}

/// Runs the Macro `id` through the files in `directory`, stopping at each thing it asks for until
/// the app has responded.
fn run_macro_in(
    directory: &str,
    script: &str,
    id: &str,
    output: &str,
    stdin: &mut impl BufRead,
    stdout: &mut impl Write,
) -> Result<(), String> {
    let interpreter = load_interpreter(script, ScriptOutput::new(PathBuf::from(output)))?;
    let exchange = MacroExchange::new(Path::new(directory));
    let io_message = |error: std::io::Error| error.to_string();
    let snapshot = exchange.snapshot().map_err(io_message)?;
    let mut request = interpreter
        .start_macro(id, &snapshot)
        .map_err(failure_message)?;
    while let Some(asked_request) = request {
        exchange.write_request(&asked_request).map_err(io_message)?;
        writeln!(stdout, "{REQUEST_LINE}")
            .and_then(|()| stdout.flush())
            .map_err(io_message)?;
        if asked_request == MacroRequest::Fail {
            break;
        }
        if stdin.read_line(&mut String::new()).map_err(io_message)? == 0 {
            return Err("Tsuzuri ended before it responded to the Macro".to_string());
        }
        let response = exchange.response().map_err(io_message)?;
        request = interpreter
            .resume_macro(&response)
            .map_err(failure_message)?;
    }
    Ok(())
}

/// The message the app reads from the script Step's error output; a Script only raises here, as
/// its declaration and its Segments are checked by the app.
fn failure_message(failure: ScriptFailure) -> String {
    match failure {
        ScriptFailure::Raised { message } => message,
        other => format!("{other:?}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::script::registry::Registration;
    use crate::test_support::TempDir;

    fn args(rest: &[&str]) -> Vec<String> {
        std::iter::once("tsuzuri")
            .chain(std::iter::once(SCRIPT_ARGUMENT))
            .chain(rest.iter().copied())
            .map(String::from)
            .collect()
    }

    fn path(dir: &TempDir, name: &str) -> String {
        dir.path().join(name).to_string_lossy().into_owned()
    }

    /// The exit code and the error output of the script Step started with `rest`.
    fn run(rest: &[&str]) -> (Option<i32>, String) {
        let mut stderr = Vec::new();
        let code = run_script_subcommand(
            &args(rest),
            &mut std::io::empty(),
            &mut std::io::sink(),
            &mut stderr,
        );
        (code, String::from_utf8(stderr).unwrap())
    }

    // @behavior SR-015
    #[test]
    fn writes_what_a_script_registers_as_a_child_of_the_app() {
        let dir = TempDir::new("script-scan");
        let script = path(&dir, "macro.rb");
        let output = path(&dir, "registrations.json");
        std::fs::write(&script, "Tsuzuri.macro(:a) {}").unwrap();

        let (code, _) = run(&["scan", &script, &output]);

        let registrations: Vec<Registration> = read_json(Path::new(&output)).unwrap();
        assert_eq!(
            (code, registrations),
            (
                Some(0),
                vec![Registration::Macro {
                    id: "a".to_string(),
                    label: "a".to_string()
                }]
            )
        );
    }

    // @behavior SR-016
    #[test]
    fn reports_a_failing_script_on_its_error_output() {
        let dir = TempDir::new("script-scan-failure");
        let script = path(&dir, "broken.rb");
        std::fs::write(&script, "raise 'boom'").unwrap();

        assert_eq!(
            run(&["scan", &script, &path(&dir, "registrations.json")]),
            (Some(1), "broken.rb:1: boom\n".to_string())
        );
    }

    #[test]
    fn writes_the_text_of_an_export_format() {
        let dir = TempDir::new("script-format");
        let script = path(&dir, "format.rb");
        let input = path(&dir, "input.json");
        let output = path(&dir, "output.txt");
        std::fs::write(
            &script,
            "Tsuzuri.format(:count) { |s, o| s.segments.size.to_s }",
        )
        .unwrap();
        std::fs::write(
            &input,
            r#"{"snapshot": {"primary": "en", "languages": ["en"], "segments": [], "checked_segments": []},
                "options": {"has_speakers": true, "has_blank_lines": true, "speaker_names": {}}}"#,
        )
        .unwrap();

        let (code, _) = run(&[
            "format",
            &script,
            "count",
            &input,
            &output,
            &path(&dir, "format.rb.log"),
        ]);

        assert_eq!(
            (code, std::fs::read_to_string(&output).unwrap()),
            (Some(0), "0".to_string())
        );
    }

    #[test]
    fn leaves_the_app_to_start_without_the_script_argument() {
        let code = run_script_subcommand(
            &["tsuzuri".to_string()],
            &mut std::io::empty(),
            &mut std::io::sink(),
            &mut std::io::sink(),
        );
        assert_eq!(code, None);
    }

    #[test]
    fn refuses_a_script_call_missing_its_arguments() {
        assert_eq!(run(&["scan"]).0, Some(1));
    }

    const GREETING: &str = r#"{"primary": "zh-TW", "languages": ["zh-TW"], "checked_segments": [],
        "segments": [{"start_ms": 0, "end_ms": 1000, "speaker": null, "texts": {"zh-TW": "你好"}}]}"#;

    /// The exit code, output and error output of a Macro whose one edit leaves `GREETING` as it is,
    /// given `stdin`, with the directory it ran in.
    fn run_macro_with_stdin(name: &str, stdin: &str) -> (Option<i32>, String, String, TempDir) {
        let dir = TempDir::new(name);
        let script = path(&dir, "macro.rb");
        std::fs::write(
            &script,
            "Tsuzuri.macro(:same) { |context| context.edit(&:segments) }",
        )
        .unwrap();
        std::fs::write(path(&dir, "snapshot.json"), GREETING).unwrap();
        std::fs::write(
            path(&dir, "response.json"),
            format!(r#"{{"snapshot": {GREETING}, "refusal": null}}"#),
        )
        .unwrap();
        let (mut stdout, mut stderr) = (Vec::new(), Vec::new());
        let code = run_script_subcommand(
            &args(&[
                "macro",
                &script,
                "same",
                &path(&dir, ""),
                &path(&dir, "macro.rb.log"),
            ]),
            &mut stdin.as_bytes(),
            &mut stdout,
            &mut stderr,
        );
        (
            code,
            String::from_utf8(stdout).unwrap(),
            String::from_utf8(stderr).unwrap(),
            dir,
        )
    }

    // @behavior SR-058
    #[test]
    fn asks_for_an_edit_without_writing_its_text_to_the_output() {
        let (code, stdout, stderr, dir) = run_macro_with_stdin("script-macro", "response\n");

        let request = std::fs::read_to_string(path(&dir, "request.json")).unwrap();
        assert_eq!(
            (code, stdout.as_str(), stderr.as_str()),
            (Some(0), "request\n", "")
        );
        assert!(request.contains("你好"), "{request}");
    }

    #[test]
    fn ends_a_macro_the_app_no_longer_responds_to() {
        let (code, _, stderr, _dir) = run_macro_with_stdin("script-macro-no-response", "");

        assert_eq!(
            (code, stderr.as_str()),
            (Some(1), "Tsuzuri ended before it responded to the Macro\n")
        );
    }
}
