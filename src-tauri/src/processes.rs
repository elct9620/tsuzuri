use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};
use tauri::async_runtime::{self, Receiver, Sender};
use tauri::{AppHandle, Runtime};
use tauri_plugin_shell::process::{CommandChild, CommandEvent};
use tauri_plugin_shell::ShellExt;

use crate::progress::Progress;
use crate::steps::{StepEvent, Steps};
use crate::timing::Phase;

/// How many of a process's events wait to be read before the task forwarding them waits too.
const EVENT_CAPACITY: usize = 64;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct RecordedProcess {
    pid: u32,
    name: String,
}

struct RunningProcess {
    child: CommandChild,
    name: String,
}

/// Every Component process this launch started. The record on disk mirrors it so a crash leaves the PIDs behind for [`reap_strays`].
#[derive(Clone)]
pub struct Processes {
    running_processes: Arc<Mutex<HashMap<u32, RunningProcess>>>,
    record: PathBuf,
}

impl Processes {
    pub fn new(record: PathBuf) -> Processes {
        Processes {
            running_processes: Arc::default(),
            record,
        }
    }

    pub fn spawn<R: Runtime>(
        &self,
        app: &AppHandle<R>,
        program: &Path,
        args: &[String],
    ) -> Result<(Receiver<StepEvent>, u32), String> {
        let (events, child) = app
            .shell()
            .command(program)
            .args(args)
            .spawn()
            .map_err(|error| error.to_string())?;
        let pid = child.pid();
        let name = executable_name(&program.to_string_lossy());
        log::debug!("{name}: started as {} {args:?}", program.display());
        self.running_processes.lock().unwrap().insert(
            pid,
            RunningProcess {
                child,
                name: name.clone(),
            },
        );
        self.write_record();

        let (forward, received) = async_runtime::channel(EVENT_CAPACITY);
        let processes = self.clone();
        async_runtime::spawn(async move {
            forward_in_order(&name, events, forward).await;
            processes.forget(pid);
        });
        Ok((received, pid))
    }

    /// Writes `line` to the input of the running process `pid`.
    pub fn write_line(&self, pid: u32, line: &str) -> Result<(), String> {
        let mut running_processes = self.running_processes.lock().unwrap();
        let process = running_processes
            .get_mut(&pid)
            .ok_or_else(|| "the process has ended".to_string())?;
        process
            .child
            .write(format!("{line}\n").as_bytes())
            .map_err(|error| error.to_string())
    }

    pub fn kill(&self, pid: u32) {
        let process = self.running_processes.lock().unwrap().remove(&pid);
        if let Some(process) = process {
            end(process);
        }
        self.write_record();
    }

    pub fn kill_all(&self) {
        let processes: Vec<RunningProcess> = self
            .running_processes
            .lock()
            .unwrap()
            .drain()
            .map(|(_, process)| process)
            .collect();
        for process in processes {
            end(process);
        }
        self.write_record();
    }

    fn forget(&self, pid: u32) {
        self.running_processes.lock().unwrap().remove(&pid);
        self.write_record();
    }

    fn write_record(&self) {
        let records: Vec<RecordedProcess> = self
            .running_processes
            .lock()
            .unwrap()
            .iter()
            .map(|(pid, process)| RecordedProcess {
                pid: *pid,
                name: process.name.clone(),
            })
            .collect();
        if let Some(dir) = self.record.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Ok(json) = serde_json::to_vec(&records) {
            let _ = std::fs::write(&self.record, json);
        }
    }
}

/// Forwards the plugin's events as Step events with the exit last, logging each line of output under `name`.
/// The plugin sends the exit status as soon as the process exits, possibly ahead of lines its reader threads
/// have yet to send, and its channel closes once they have.
async fn forward_in_order(
    name: &str,
    mut events: Receiver<CommandEvent>,
    forward: Sender<StepEvent>,
) {
    let mut exit = None;
    while let Some(event) = events.recv().await {
        let event = match event {
            CommandEvent::Terminated(payload) => {
                match payload.code {
                    Some(code) => log::debug!("{name}: exited with code {code}"),
                    None => log::debug!("{name}: ended by a signal"),
                }
                exit = Some(StepEvent::Exit(payload.code));
                continue;
            }
            CommandEvent::Stdout(bytes) => StepEvent::Stdout(line_of(&bytes)),
            CommandEvent::Stderr(bytes) => StepEvent::Stderr(line_of(&bytes)),
            CommandEvent::Error(error) => StepEvent::Error(error),
            _ => continue,
        };
        if let StepEvent::Stdout(line) | StepEvent::Stderr(line) = &event {
            log::info!("{name}: {line}");
        }
        let _ = forward.send(event).await;
    }
    if let Some(exit) = exit {
        let _ = forward.send(exit).await;
    }
}

fn line_of(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).trim_end().to_string()
}

/// The ports a use case runs with under Tauri: progress told to the webview, and Steps run as
/// Components through the shell plugin, each recorded in `processes`.
pub struct AppPorts<'a, R: Runtime> {
    app: &'a AppHandle<R>,
    processes: &'a Processes,
    /// The PIDs of the Components started through these ports, the ones `stop_started` ends.
    started_pids: Mutex<Vec<u32>>,
}

impl<'a, R: Runtime> AppPorts<'a, R> {
    pub fn new(app: &'a AppHandle<R>, processes: &'a Processes) -> AppPorts<'a, R> {
        AppPorts {
            app,
            processes,
            started_pids: Mutex::default(),
        }
    }
}

impl<R: Runtime> Progress for AppPorts<'_, R> {
    fn report(&self, phase: Phase, percent: Option<u8>) {
        self.app.report(phase, percent);
    }

    fn report_count(&self, phase: Phase, done_count: usize, total: usize) {
        self.app.report_count(phase, done_count, total);
    }

    fn announce_project(&self) {
        self.app.announce_project();
    }
}

impl<R: Runtime> Steps for AppPorts<'_, R> {
    fn start(&self, program: &Path, args: &[String]) -> Result<(Receiver<StepEvent>, u32), String> {
        let (events, pid) = self.processes.spawn(self.app, program, args)?;
        self.started_pids.lock().unwrap().push(pid);
        Ok((events, pid))
    }

    fn write_line(&self, pid: u32, line: &str) -> Result<(), String> {
        self.processes.write_line(pid, line)
    }

    fn stop(&self, pid: u32) {
        self.processes.kill(pid);
    }

    fn stop_started(&self) {
        for pid in self.started_pids.lock().unwrap().drain(..) {
            self.processes.kill(pid);
        }
    }
}

/// Ends a running process with the processes it started: a llama-server router starts one per Model,
/// and Windows ends only the process it is told to.
fn end(process: RunningProcess) {
    #[cfg(windows)]
    kill_tree(process.child.pid());
    let _ = process.child.kill();
}

/// The file name of an executable without its directory, as both `ps` and `tasklist` report it.
fn executable_name(path: &str) -> String {
    path.rsplit(['/', '\\']).next().unwrap_or(path).to_string()
}

pub fn reap_strays(record: &Path) {
    let Ok(bytes) = std::fs::read(record) else {
        return;
    };
    let records: Vec<RecordedProcess> = serde_json::from_slice(&bytes).unwrap_or_default();
    // The diarize Step is the app itself, so a recorded name can match the app now launching.
    let own_pid = std::process::id();
    for stray in records {
        if stray.pid != own_pid
            && find_running_name(stray.pid).is_some_and(|name| name == stray.name)
        {
            kill_tree(stray.pid);
        }
    }
    let _ = std::fs::remove_file(record);
}

/// A command for `program` that opens no console window on Windows, as a GUI app's child would.
pub(crate) fn hidden_command(program: impl AsRef<std::ffi::OsStr>) -> std::process::Command {
    #[cfg_attr(not(windows), allow(unused_mut))]
    let mut command = std::process::Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}

#[cfg(windows)]
fn find_running_name(pid: u32) -> Option<String> {
    let output = hidden_command("tasklist")
        .args(["/FI", &format!("PID eq {pid}"), "/FO", "CSV", "/NH"])
        .output()
        .ok()?;
    let line = String::from_utf8_lossy(&output.stdout);
    let name = line.trim().strip_prefix('"')?.split('"').next()?;
    Some(name.to_string())
}

#[cfg(windows)]
fn kill_tree(pid: u32) {
    let _ = hidden_command("taskkill")
        .args(["/PID", &pid.to_string(), "/T", "/F"])
        .status();
}

#[cfg(unix)]
fn find_running_name(pid: u32) -> Option<String> {
    let output = std::process::Command::new("ps")
        .args(["-p", &pid.to_string(), "-o", "comm="])
        .output()
        .ok()?;
    let name = String::from_utf8_lossy(&output.stdout).trim().to_string();
    (!name.is_empty()).then(|| executable_name(&name))
}

#[cfg(unix)]
fn kill_tree(pid: u32) {
    let _ = std::process::Command::new("kill")
        .args(["-9", &pid.to_string()])
        .status();
}

#[cfg(all(test, unix))]
mod tests {
    use std::process::{Child, Command};
    use std::time::{Duration, Instant};

    use crate::test_support::build_mock_app;
    use tauri::test::mock_builder;
    use tauri_plugin_shell::process::TerminatedPayload;

    use super::*;
    use crate::failure::Failure;
    use crate::steps::{ModeLock, ModeRun, RunningStep};
    use crate::test_support::{captured_logs, TempDir};

    fn mock_app() -> tauri::App<tauri::test::MockRuntime> {
        build_mock_app(mock_builder().plugin(tauri_plugin_shell::init()))
    }

    fn sleep_path() -> PathBuf {
        PathBuf::from("/bin/sleep")
    }

    fn is_running(pid: u32) -> bool {
        find_running_name(pid).is_some()
    }

    fn wait_until_gone(pid: u32) -> bool {
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline {
            if !is_running(pid) {
                return true;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        false
    }

    fn sleeping_child() -> Child {
        Command::new(sleep_path()).arg("30").spawn().unwrap()
    }

    fn record(dir: &TempDir, pid: u32, name: &str) -> PathBuf {
        let record = dir.path().join("processes.json");
        let records = vec![RecordedProcess {
            pid,
            name: name.to_string(),
        }];
        std::fs::write(&record, serde_json::to_vec(&records).unwrap()).unwrap();
        record
    }

    // @behavior PR-001
    #[test]
    fn records_the_pid_and_name_of_a_launched_process() {
        let dir = TempDir::new("pr-record");
        let app = mock_app();
        let processes = Processes::new(dir.path().join("processes.json"));

        let (_, pid) = processes
            .spawn(app.handle(), &sleep_path(), &["30".to_string()])
            .unwrap();

        let records: Vec<RecordedProcess> =
            serde_json::from_slice(&std::fs::read(dir.path().join("processes.json")).unwrap())
                .unwrap();
        processes.kill_all();
        assert_eq!(
            records,
            vec![RecordedProcess {
                pid,
                name: "sleep".to_string()
            }]
        );
    }

    // @behavior PR-002
    #[test]
    fn kills_running_processes_at_exit() {
        let dir = TempDir::new("pr-exit");
        let app = mock_app();
        let processes = Processes::new(dir.path().join("processes.json"));
        let (_, pid) = processes
            .spawn(app.handle(), &sleep_path(), &["30".to_string()])
            .unwrap();

        processes.kill_all();

        assert!(wait_until_gone(pid));
    }

    // @behavior PR-003
    #[test]
    fn kills_a_stray_process_still_running_under_its_recorded_name() {
        let dir = TempDir::new("pr-stray");
        let mut child = sleeping_child();
        let record = record(&dir, child.id(), "sleep");

        reap_strays(&record);

        let _ = child.wait();
        assert!(!is_running(child.id()));
    }

    // @behavior PR-004
    #[test]
    fn spares_a_process_that_reused_a_recorded_pid() {
        let dir = TempDir::new("pr-reused");
        let mut child = sleeping_child();
        let record = record(&dir, child.id(), "whisper-cli");

        reap_strays(&record);

        let still_running = child.try_wait().unwrap().is_none();
        let _ = child.kill();
        let _ = child.wait();
        assert!(still_running);
    }

    // @behavior PR-010
    #[test]
    fn spares_the_app_when_a_recorded_pid_is_its_own() {
        let dir = TempDir::new("pr-own");
        let own_pid = std::process::id();
        let own_name = find_running_name(own_pid).unwrap();
        let record = record(&dir, own_pid, &own_name);

        reap_strays(&record);

        assert!(is_running(own_pid));
    }

    // @behavior PR-013
    #[tokio::test]
    async fn writes_a_line_to_a_running_component() {
        let dir = TempDir::new("pr-write-line");
        let app = mock_app();
        let processes = Processes::new(dir.path().join("processes.json"));
        let ports = AppPorts::new(app.handle(), &processes);
        let mut cat = RunningStep::start(&ports, "echo", Path::new("/bin/cat"), &[]).unwrap();

        cat.write_line("answer").unwrap();
        let line = cat.next_stdout_line(|_| {}).await;
        processes.kill_all();

        assert_eq!(line, Ok(Some("answer".to_string())));
    }

    // @behavior PR-005
    #[test]
    fn delivers_every_line_before_the_exit_status() {
        let (sender, events) = async_runtime::channel(8);
        let (forward, mut received) = async_runtime::channel(8);
        let line = |text: &str| CommandEvent::Stderr(text.as_bytes().to_vec());
        async_runtime::block_on(async move {
            sender.send(line("50%")).await.unwrap();
            // The shell plugin sends the exit status as soon as the process exits, even while a reader still holds its last lines.
            sender
                .send(CommandEvent::Terminated(TerminatedPayload {
                    code: Some(0),
                    signal: None,
                }))
                .await
                .unwrap();
            sender.send(line("100%")).await.unwrap();
        });

        async_runtime::block_on(forward_in_order("whisper-cli", events, forward));

        let mut order = Vec::new();
        while let Some(event) = received.blocking_recv() {
            order.push(match event {
                StepEvent::Stderr(line) => line,
                StepEvent::Exit(_) => "exit".to_string(),
                _ => "other".to_string(),
            });
        }
        assert_eq!(order, vec!["50%", "100%", "exit"]);
    }

    // @behavior OB-003
    #[test]
    fn logs_each_output_line_under_the_executable_name() {
        let (sender, events) = async_runtime::channel(8);
        let (forward, _received) = async_runtime::channel(8);
        async_runtime::block_on(async move {
            sender
                .send(CommandEvent::Stderr(b"load time = 1384 ms\n".to_vec()))
                .await
                .unwrap();
        });

        let logs = captured_logs(|| {
            async_runtime::block_on(forward_in_order("whisper-cli", events, forward))
        });

        assert_eq!(logs, vec!["whisper-cli: load time = 1384 ms"]);
    }

    // @behavior OB-022
    #[test]
    fn logs_how_a_component_was_started_and_how_it_ended() {
        let dir = TempDir::new("ob-component-debug");
        let app = mock_app();
        let processes = Processes::new(dir.path().join("processes.json"));
        let (sender, events) = async_runtime::channel(8);
        let (forward, _received) = async_runtime::channel(8);
        async_runtime::block_on(async move {
            sender
                .send(CommandEvent::Terminated(TerminatedPayload {
                    code: Some(0),
                    signal: None,
                }))
                .await
                .unwrap();
        });

        let logs = captured_logs(|| {
            processes
                .spawn(app.handle(), &sleep_path(), &["60".to_string()])
                .unwrap();
            async_runtime::block_on(forward_in_order("sleep", events, forward));
        });
        processes.kill_all();

        assert_eq!(
            logs.into_iter()
                .filter(|line| line.starts_with("sleep:"))
                .collect::<Vec<_>>(),
            vec![
                r#"sleep: started as /bin/sleep ["60"]"#,
                "sleep: exited with code 0"
            ]
        );
    }

    /// A Component that sleeps for a minute, started through `steps`, by its PID.
    fn sleep_through(steps: &impl Steps) -> u32 {
        steps.start(&sleep_path(), &["60".to_string()]).unwrap().1
    }

    /// Cancels the Mode Run `run` once `start` hands over the PID it waits for, answering how the
    /// run ended and that PID.
    async fn cancel_once_started<R: Runtime>(
        lock: &ModeLock,
        run: &ModeRun<'_, AppPorts<'_, R>>,
        start: impl FnOnce() -> u32,
    ) -> (Result<(), Failure>, u32) {
        let (pid_tx, pid_rx) = tokio::sync::oneshot::channel();
        let task = async {
            pid_tx.send(start()).unwrap();
            std::future::pending::<Result<(), Failure>>().await
        };
        let cancel = async {
            let pid = pid_rx.await.unwrap();
            lock.cancel();
            pid
        };
        let (result, pid) = tokio::join!(run.run_until_cancelled(task), cancel);
        tokio::time::sleep(Duration::from_millis(200)).await;
        (result, pid)
    }

    // @behavior PR-007
    #[tokio::test]
    async fn stops_what_a_cancelled_mode_started() {
        let dir = TempDir::new("pr-cancel");
        let app = mock_app();
        let processes = Processes::new(dir.path().join("processes.json"));
        let before = sleep_through(&AppPorts::new(app.handle(), &processes));
        let lock = ModeLock::default();
        let run = lock.begin(AppPorts::new(app.handle(), &processes)).await;

        let (result, started) =
            cancel_once_started(&lock, &run, || sleep_through(run.ports())).await;

        assert_eq!(
            (result, is_running(started), is_running(before)),
            (Err(Failure::ModeCancelled), false, true)
        );
        processes.kill_all();
    }

    // @behavior PR-009
    #[tokio::test]
    async fn leaves_a_component_started_beside_a_cancelled_mode() {
        let dir = TempDir::new("pr-cancel-beside");
        let app = mock_app();
        let processes = Processes::new(dir.path().join("processes.json"));
        let lock = ModeLock::default();
        let run = lock.begin(AppPorts::new(app.handle(), &processes)).await;

        let (_, beside) = cancel_once_started(&lock, &run, || {
            sleep_through(&AppPorts::new(app.handle(), &processes))
        })
        .await;

        assert!(is_running(beside));
        processes.kill_all();
    }
}
