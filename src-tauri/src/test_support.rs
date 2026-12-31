use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use tauri::test::{mock_context, noop_assets, MockRuntime};
use tauri::{App, Builder};

use crate::language::Language;
use crate::project::{CurrentResource, Project, ProjectOptions, Resource};
use crate::transcript::{Segment, Transcript};

/// A Project in `zh-TW` of one Resource, `lecture`, current and holding `segments`.
pub fn project_of(segments: Vec<Segment>) -> Project {
    Project {
        directory: PathBuf::from("/talks"),
        language: Language::TraditionalChinese,
        translation_language: None,
        translation_glossary: None,
        options: ProjectOptions::default(),
        undo_histories: Default::default(),
        backups: Default::default(),
        resources: vec![Resource {
            name: "lecture".to_string(),
            media: None,
            subtitle: None,
            translations: vec![],
        }],
        current: Some(CurrentResource {
            name: "lecture".to_string(),
            transcript: Transcript { segments },
            translation: None,
            known_subtitles: Vec::new(),
        }),
    }
}

/// A Segment from `start_ms` to `end_ms` reading `text`, with no Speaker or translation.
pub fn segment(start_ms: u64, end_ms: u64, text: &str) -> Segment {
    Segment {
        start_ms,
        end_ms,
        speaker: None,
        text: text.to_string(),
        translation: None,
    }
}

/// A Current Project open on `dir` in `zh-TW`.
pub fn project_in(dir: &TempDir) -> crate::project::CurrentProject {
    let current = crate::project::CurrentProject::default();
    current.replace(Project::open(dir.path().to_path_buf(), Language::TraditionalChinese).unwrap());
    current
}

/// A temp directory `name` holding each `(file name, content)` of `files`.
pub fn directory_of(name: &str, files: &[(&str, &str)]) -> TempDir {
    let dir = TempDir::new(name);
    for (file_name, content) in files {
        fs::write(dir.path().join(file_name), content).unwrap();
    }
    dir
}

/// A directory under the system temp dir, unique to this test process and removed when dropped.
pub struct TempDir(PathBuf);

impl TempDir {
    pub fn new(name: &str) -> TempDir {
        let path = std::env::temp_dir().join(format!("tsuzuri-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        TempDir(path)
    }

    pub fn path(&self) -> &Path {
        &self.0
    }

    pub fn file(&self, name: &str) -> PathBuf {
        let path = self.0.join(name);
        fs::write(&path, b"weights").unwrap();
        path
    }

    /// An executable script named `name` running `body`, standing in for a Component.
    #[cfg(unix)]
    pub fn script(&self, name: &str, body: &str) -> PathBuf {
        let path = self.0.join(name);
        write_executable(&path, body);
        path
    }
}

/// An ffmpeg that records its arguments beside itself and writes 64 044 zero bytes as its WAV.
#[cfg(unix)]
pub const RECORDING_FFMPEG: &str = "#!/bin/sh\necho \"$@\" > \"$0.args\"\nfor last; do :; done\nhead -c 64044 /dev/zero > \"$last\"\n";

/// An ffmpeg that cannot read its input.
#[cfg(unix)]
pub const FAILING_FFMPEG: &str =
    "#!/bin/sh\necho 'Invalid data found when processing input' >&2\nexit 1\n";

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Writes an executable script at `path` through a `cp` child rather than from this process.
/// On Linux, a child another test thread forks while this process holds the file open for
/// writing keeps that descriptor until it execs, and running the script meanwhile fails with
/// ETXTBSY; a file this process never opens for writing cannot be caught that way.
#[cfg(unix)]
pub fn write_executable(path: &Path, body: &str) {
    use std::os::unix::fs::PermissionsExt;

    let file_name = path.file_name().unwrap().to_string_lossy();
    let source = path.with_file_name(format!(".{file_name}.source"));
    fs::write(&source, body).unwrap();
    let copy_status = std::process::Command::new("cp")
        .arg(&source)
        .arg(path)
        .status()
        .unwrap();
    assert!(
        copy_status.success(),
        "cp could not write {}",
        path.display()
    );
    fs::remove_file(&source).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

pub struct Request {
    pub method: String,
    pub path: String,
    pub body: Vec<u8>,
}

#[derive(Default)]
pub struct Response {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

/// An HTTP/1.1 server on a random local port answering each request with `handler`, one connection at a time;
/// a HEAD request gets the headers the body would carry, without the body.
pub struct FakeHttp {
    pub base_url: String,
}

impl FakeHttp {
    pub fn serve(handler: impl Fn(&Request) -> Response + Send + 'static) -> FakeHttp {
        use std::io::{BufRead, BufReader, Read, Write};

        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let base_url = format!("http://{}", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let mut reader = BufReader::new(&stream);
                let mut request_line = String::new();
                // A caller cancelled while it connects leaves without sending a whole request.
                if !matches!(reader.read_line(&mut request_line), Ok(1..)) {
                    continue;
                }
                let mut request_parts = request_line.split_whitespace();
                let method = request_parts.next().unwrap_or_default().to_string();
                let path = request_parts.next().unwrap_or_default().to_string();
                let mut headers = Vec::new();
                loop {
                    let mut line = String::new();
                    if reader.read_line(&mut line).is_err() || line.trim().is_empty() {
                        break;
                    }
                    if let Some((key, value)) = line.trim().split_once(':') {
                        headers.push((key.trim().to_string(), value.trim().to_string()));
                    }
                }
                let length = headers
                    .iter()
                    .find(|(key, _)| key.eq_ignore_ascii_case("content-length"))
                    .and_then(|(_, value)| value.parse().ok())
                    .unwrap_or(0usize);
                let mut body = vec![0; length];
                if reader.read_exact(&mut body).is_err() {
                    continue;
                }
                let is_head = method == "HEAD";
                let response = handler(&Request { method, path, body });
                let extra_headers: String = response
                    .headers
                    .iter()
                    .map(|(key, value)| format!("{key}: {value}\r\n"))
                    .collect();
                let head = format!(
                    "HTTP/1.1 {} X\r\nContent-Length: {}\r\n{extra_headers}Connection: close\r\n\r\n",
                    response.status,
                    response.body.len()
                );
                let mut stream = &stream;
                let _ = stream.write_all(head.as_bytes());
                if !is_head {
                    let _ = stream.write_all(&response.body);
                }
            }
        });
        FakeHttp { base_url }
    }
}

thread_local! {
    static LOGGED: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Keeps each log line on the thread that wrote it, so tests running in parallel read only their own.
struct CaptureLogger;

impl log::Log for CaptureLogger {
    fn enabled(&self, _: &log::Metadata) -> bool {
        true
    }

    fn log(&self, record: &log::Record) {
        LOGGED.with(|lines| lines.borrow_mut().push(record.args().to_string()));
    }

    fn flush(&self) {}
}

static CAPTURE_LOGGER: CaptureLogger = CaptureLogger;

/// The log lines `run` writes on the calling thread.
pub fn captured_logs(run: impl FnOnce()) -> Vec<String> {
    static INSTALL: std::sync::Once = std::sync::Once::new();
    INSTALL.call_once(|| {
        log::set_logger(&CAPTURE_LOGGER).unwrap();
        log::set_max_level(log::LevelFilter::Trace);
    });
    LOGGED.with(|lines| lines.borrow_mut().clear());
    run();
    LOGGED.with(|lines| lines.take())
}

/// Only Linux refuses to run a script another process holds open for writing.
#[cfg(all(test, target_os = "linux"))]
mod tests {
    use std::process::Command;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;

    use super::*;

    #[test]
    fn runs_a_written_executable_while_other_threads_fork() {
        let dir = TempDir::new("executable-busy");
        let is_done = Arc::new(AtomicBool::new(false));
        let forkers: Vec<_> = (0..2)
            .map(|_| {
                let is_done = Arc::clone(&is_done);
                std::thread::spawn(move || {
                    while !is_done.load(Ordering::Relaxed) {
                        let _ = Command::new("true").status();
                    }
                })
            })
            .collect();

        let busy_runs = (0..100)
            .filter(|attempt| {
                let tool = dir.path().join(format!("tool{attempt}"));
                write_executable(&tool, "#!/bin/sh\nexit 0\n");
                matches!(Command::new(&tool).status(), Err(error) if error.raw_os_error() == Some(26))
            })
            .count();
        is_done.store(true, Ordering::Relaxed);
        for forker in forkers {
            forker.join().unwrap();
        }

        assert_eq!(busy_runs, 0, "runs refused as a busy text file (ETXTBSY)");
    }
}

/// The content of each Backup in `directory`'s history, with its file name, in name order.
pub fn backups(directory: &std::path::Path) -> Vec<(String, String)> {
    let Ok(entries) = std::fs::read_dir(directory.join(crate::project::HISTORY_DIR)) else {
        return Vec::new();
    };
    let mut backups: Vec<(String, String)> = entries
        .map(|entry| {
            let path = entry.unwrap().path();
            (
                path.file_name().unwrap().to_string_lossy().into_owned(),
                std::fs::read_to_string(&path).unwrap(),
            )
        })
        .collect();
    backups.sort();
    backups
}

/// The Backups in the history of `directory` that keep a subtitle written over, as `backups` reads them.
pub fn overwrite_backups(directory: &std::path::Path) -> Vec<(String, String)> {
    backups(directory)
        .into_iter()
        .filter(|(file, _)| !file.ends_with(".output.srt"))
        .collect()
}

/// The Backups in the history of `directory` that keep what a Mode wrote, as `backups` reads them.
pub fn output_backups(directory: &std::path::Path) -> Vec<(String, String)> {
    backups(directory)
        .into_iter()
        .filter(|(file, _)| file.ends_with(".output.srt"))
        .collect()
}

/// A mock app that runs Components and holds the Current Project, as a Mode needs.
pub fn mode_app() -> App<MockRuntime> {
    build_mock_app(
        tauri::test::mock_builder()
            .plugin(tauri_plugin_shell::init())
            .manage(crate::project::CurrentProject::default()),
    )
}

/// A Mode's test: a mock app that runs Components and holds the Current Project, with a
/// directory of its own for the Project, the run's processes and its intermediate files.
pub struct ModeFixture {
    pub dir: TempDir,
    pub app: App<MockRuntime>,
}

impl ModeFixture {
    pub fn new(name: &str) -> ModeFixture {
        ModeFixture {
            dir: TempDir::new(name),
            app: mode_app(),
        }
    }

    pub fn project(&self) -> tauri::State<'_, crate::project::CurrentProject> {
        tauri::Manager::state(&self.app)
    }

    #[cfg(unix)]
    /// The directory the Project is opened in, made on first ask.
    pub fn project_dir(&self) -> PathBuf {
        let directory = self.dir.path().join("project");
        fs::create_dir_all(&directory).unwrap();
        directory
    }

    #[cfg(unix)]
    pub fn work_dir(&self) -> PathBuf {
        self.dir.path().join("work")
    }

    /// Runs `mode` on the Current Project in a Mode Run of its own, as its command does.
    pub async fn run<M: crate::steps::Mode>(
        &self,
        mode: &M,
    ) -> Result<M::Outcome, crate::failure::Failure> {
        let processes = crate::processes::Processes::new(self.dir.path().join("processes.json"));
        let lock = crate::steps::ModeLock::default();
        let run = lock
            .begin(crate::processes::AppPorts::new(
                self.app.handle(),
                &processes,
            ))
            .await;
        crate::steps::run_mode(
            mode,
            &run,
            self.project().inner(),
            crate::timing::Phases::start(M::NAME, crate::timing::Phase::Preparation),
        )
        .await
    }
}

/// The `pipeline-progress` payloads `app` sends from now on, as JSON.
pub fn progress_payloads(app: &App<MockRuntime>) -> Arc<Mutex<Vec<String>>> {
    let payloads = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&payloads);
    tauri::Listener::listen_any(
        app,
        <crate::progress::PipelineProgress as tauri_specta::Event>::NAME,
        move |event| {
            sink.lock().unwrap().push(event.payload().to_string());
        },
    );
    payloads
}

/// What `read` takes from the Project's view each time `app` announces the Project changed, from
/// now on.
pub fn announced_readings<T: Send + 'static>(
    app: &App<MockRuntime>,
    read: impl Fn(&crate::project::ProjectView) -> T + Send + Sync + 'static,
) -> Arc<Mutex<Vec<T>>> {
    let readings = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&readings);
    let handle = app.handle().clone();
    <crate::progress::ProjectChanged as tauri_specta::Event>::listen_any(app, move |_| {
        let view = tauri::Manager::state::<crate::project::CurrentProject>(&handle)
            .view()
            .unwrap();
        sink.lock().unwrap().push(read(&view));
    });
    readings
}

/// Builds a mock app with the app's events mounted, as the app mounts them before it runs, so a
/// test can emit them.
pub fn build_mock_app(builder: Builder<MockRuntime>) -> App<MockRuntime> {
    let app = builder.build(mock_context(noop_assets())).unwrap();
    tauri_specta::Builder::<MockRuntime>::new()
        .events(crate::bindings::events())
        .mount_events(&app);
    app
}
