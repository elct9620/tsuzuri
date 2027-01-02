use std::fs::{self, File, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};

use super::registry::{ScriptFile, ScriptOrigin};

/// Where a Project keeps what its runs of Scripts print, in a directory the Resource list never
/// reads.
const LOGS_DIR: [&str; 2] = [".tsuzuri", "logs"];
/// The extension added to a Script's own for the file holding what it prints.
const OUTPUT_EXTENSION: &str = "log";
/// What tells a Project's Script before that extension, which no Script's own name ends in.
const PROJECT_MARK: &str = "project";

/// Where `script` prints in the Project at `directory`, apart from a Script of the same name of the
/// other origin.
pub fn output_path(directory: &Path, script: &ScriptFile) -> PathBuf {
    let mut name = PathBuf::from(&script.name);
    if script.origin == ScriptOrigin::Project {
        name.add_extension(PROJECT_MARK);
    }
    name.add_extension(OUTPUT_EXTENSION);
    // Part by part, as Windows' explorer opens no path with a `/` in it.
    let mut path = directory.to_path_buf();
    path.extend(LOGS_DIR);
    path.push(name.file_name().unwrap_or_default());
    path
}

/// Removes what the last run printed to `path`, so the run about to start leaves only its own.
pub fn clear_output(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

/// What one run of a Script prints, kept in the Project it ran on. The app's log is no place for
/// it: users hand that to others, and a Script prints subtitles. A Macro run by another prints to
/// the same file while that one waits, so each writes after what is there.
pub struct ScriptOutput {
    path: PathBuf,
    /// None until the Script prints, as most never do.
    file: Option<File>,
}

impl ScriptOutput {
    pub fn new(path: PathBuf) -> ScriptOutput {
        ScriptOutput { path, file: None }
    }
}

/// Each write reaches the file at once, so a run that hangs or is stopped leaves what it printed.
impl io::Write for ScriptOutput {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let file = match &mut self.file {
            Some(file) => file,
            None => {
                if let Some(directory) = self.path.parent() {
                    fs::create_dir_all(directory)?;
                }
                let mut options = OpenOptions::new();
                options.append(true).create(true);
                self.file.insert(options.open(&self.path)?)
            }
        };
        file.write(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use super::*;
    use crate::test_support::TempDir;

    // @behavior SR-073
    #[test]
    fn starts_over_each_time_a_script_runs() {
        let dir = TempDir::new("script-output");
        let path = output_path(dir.path(), &ScriptFile::of_user("interview.rb"));
        clear_output(&path).unwrap();
        ScriptOutput::new(path.clone()).write_all(b"1").unwrap();
        let was_written = path.exists();

        clear_output(&path).unwrap();

        assert_eq!(
            (&path, was_written, path.exists()),
            (
                &dir.path().join(".tsuzuri/logs/interview.rb.log"),
                true,
                false
            )
        );
    }

    // @behavior SR-086
    #[test]
    fn stays_in_the_projects_logs_whatever_the_script_is_called() {
        let directory = Path::new("lecture");

        assert_eq!(
            ["../../run.rb", "/bin/run.sh"]
                .map(|script| output_path(directory, &ScriptFile::of_user(script))),
            ["run.rb.log", "run.sh.log"].map(|name| directory.join(".tsuzuri/logs").join(name))
        );
    }

    // @behavior SR-133
    #[test]
    fn keeps_what_scripts_of_one_name_print_apart() {
        let scripts = [
            ScriptFile::of_user("lab.rb"),
            ScriptFile::of_project("lab.rb"),
        ];

        assert_eq!(
            scripts.map(|script| output_path(Path::new("lecture"), &script)),
            ["lab.rb.log", "lab.rb.project.log"]
                .map(|name| Path::new("lecture/.tsuzuri/logs").join(name))
        );
    }

    // @behavior SR-074
    #[test]
    fn holds_what_is_printed_before_the_run_ends() {
        let dir = TempDir::new("script-output-at-once");
        let path = dir.path().join("logs/interview.rb.log");
        let mut output = ScriptOutput::new(path.clone());
        let was_made = path.exists();

        output.write_all("你好".as_bytes()).unwrap();

        assert_eq!(
            (was_made, fs::read_to_string(path).unwrap()),
            (false, "你好".to_string())
        );
    }
}
