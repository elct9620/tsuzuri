//! User Scripts: Export Formats and Macros written in Ruby, run in mruby apart from the app.

use std::collections::BTreeMap;
use std::future::Future;
use std::path::Path;
use std::pin::Pin;
use std::sync::Mutex;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Runtime};
use tauri_specta::Event;

use crate::diarization::turns::SpeakerTurn;
use crate::diarization::{DiarizationTools, DiarizeMode};
use crate::failure::Failure;
use crate::language::Language;
use crate::progress::{enter, Progress};
use crate::project::{CurrentProject, MacroTarget, ResourceHold};
use crate::save_dialog::SaveDialog;
use crate::steps::{run_step, Mode, ModeRun, RunningStep, Steps, WorkDir, SCRIPT_STEP};
use crate::timing::{Phase, Phases};
use crate::transcription::{TranscribeMode, TranscriptionTools};
use crate::translation::{TranslationOptions, TranslationPlan, TranslationScope, TranslationTools};
use exchange::{ExportParams, MacroExchange, MacroRequest, MacroResponse, RESPONSE_LINE};
use library::{ScriptContent, ScriptLibrary};
use registry::{ApiVersion, Registration, ScriptFailure, ScriptFile};
use snapshot::{ExportInput, Snapshot};
use subcommand::SCRIPT_ARGUMENT;

pub mod commands;
pub mod exchange;
pub mod interpreter;
pub mod library;
pub mod output;
pub mod registry;
pub mod snapshot;
pub mod subcommand;
pub mod trust;

/// How long loading a Script to read what it registers may take; it only registers, so a Script
/// taking longer hangs, and nobody is there to cancel a scan.
pub const SCAN_TIMEOUT: Duration = Duration::from_secs(1);

/// One Script found in the library, with what it registers or why it does not load, neither of which
/// is known of one that is not trusted.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct ScannedScript {
    pub file: ScriptFile,
    /// The digest of what it held then, which the user trusts it by.
    pub digest: String,
    pub is_trusted: bool,
    pub registrations: Vec<Registration>,
    pub failure: Option<ScriptFailure>,
}

/// Which Export Format to run, by the Script it is in and its id, with the Export menu's
/// choices of Speakers and blank lines.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, specta::Type)]
pub struct ExportFormatRequest {
    pub script: ScriptFile,
    pub id: String,
    pub has_speakers: bool,
    pub has_blank_lines: bool,
}

/// What the last scan found, by Script, so a Script is loaded again only once it changes.
#[derive(Default)]
pub struct ScriptRegistry(Mutex<BTreeMap<ScriptFile, ScannedScript>>);

impl ScriptRegistry {
    /// What the last scan found, in the order of the Scripts.
    fn found_scripts(&self) -> Vec<ScannedScript> {
        self.0.lock().unwrap().values().cloned().collect()
    }

    /// What `script` means by a name `is_named` tells, with the Script it is in: what it registers
    /// by it itself, else what the one other Script does, whichever origin that has. Fails with the
    /// Scripts when several others do, or with none when no Script does.
    fn resolve_registration(
        &self,
        script: &ScriptFile,
        is_named: impl Fn(&Registration) -> bool,
    ) -> Result<(ScriptFile, Registration), Vec<ScriptFile>> {
        let found = self.0.lock().unwrap();
        let mut registrations: Vec<(&ScriptFile, &Registration)> = found
            .iter()
            .filter_map(|(file, scanned_script)| {
                let mut registrations = scanned_script.registrations.iter();
                Some((
                    file,
                    registrations.find(|registration| is_named(registration))?,
                ))
            })
            .collect();
        if registrations.iter().any(|(file, _)| *file == script) {
            registrations.retain(|(file, _)| *file == script);
        }
        if let [(file, registration)] = registrations[..] {
            return Ok((file.clone(), registration.clone()));
        }
        Err(registrations
            .into_iter()
            .map(|(file, _)| file.clone())
            .collect())
    }
}

// @event scripts-changed
/// A scan found the Scripts other than the scan before did, wherever it was asked from.
#[derive(Clone, Serialize, Deserialize, specta::Type, Event)]
#[tauri_specta(event_name = "scripts-changed")]
pub struct ScriptsChanged;

/// Scans as `scan` does, then tells the webview through `app` when what it found differs from the
/// scan before, so every menu reading the Scripts shows the same.
pub async fn scan_and_announce<R: Runtime>(
    app: &AppHandle<R>,
    library: &ScriptLibrary,
    registry: &ScriptRegistry,
    steps: &impl Steps,
    tsuzuri: &Path,
    work: &Path,
    is_forced: bool,
) -> Result<Vec<ScannedScript>, Failure> {
    let before = registry.found_scripts();
    let scripts = scan(library, registry, steps, tsuzuri, work, is_forced).await?;
    if scripts != before {
        let _ = ScriptsChanged.emit(app);
    }
    Ok(scripts)
}

/// What each Script in `library` registers, in their order, loading again only those changed since
/// `registry` last found them, or every one when `is_forced`. Each is loaded by `tsuzuri`, the
/// app's own executable, through `steps`, and a work file in `work`.
pub async fn scan(
    library: &ScriptLibrary,
    registry: &ScriptRegistry,
    steps: &impl Steps,
    tsuzuri: &Path,
    work: &Path,
    is_forced: bool,
) -> Result<Vec<ScannedScript>, Failure> {
    let files = library.files()?;
    let _work = WorkDir::try_new(work)?;
    let mut scanned = Vec::new();
    for file in &files {
        let content = library.content(file)?;
        let known = registry.0.lock().unwrap().get(file).cloned();
        let is_unchanged = known.as_ref().is_some_and(|script| {
            script.digest == content.digest && script.is_trusted == content.is_trusted
        });
        let script = match known {
            Some(script) if is_unchanged && !is_forced => script,
            _ => scan_script(file, content, steps, tsuzuri, work).await?,
        };
        registry
            .0
            .lock()
            .unwrap()
            .insert(file.clone(), script.clone());
        scanned.push(script);
    }
    let mut found = registry.0.lock().unwrap();
    found.retain(|file, _| files.contains(file));
    Ok(scanned)
}

/// What `file`, holding `content`, registers or why it does not load. Nothing of one that is not
/// trusted runs, as loading a Script runs its top level.
async fn scan_script(
    file: &ScriptFile,
    content: ScriptContent,
    steps: &impl Steps,
    tsuzuri: &Path,
    work: &Path,
) -> Result<ScannedScript, Failure> {
    let (registrations, failure) = if content.is_trusted {
        let path = content.write_to(work)?;
        match load_registrations(&content.text(), &path, steps, tsuzuri).await {
            Ok(registrations) => (registrations, None),
            Err(failure) => (vec![], Some(failure)),
        }
    } else {
        (vec![], None)
    };
    Ok(ScannedScript {
        file: file.clone(),
        digest: content.digest,
        is_trusted: content.is_trusted,
        registrations,
        failure,
    })
}

/// What the Script of `source` registers, loaded from its copy at `path` in a Step that leaves it
/// beside that.
async fn load_registrations(
    source: &str,
    path: &Path,
    steps: &impl Steps,
    tsuzuri: &Path,
) -> Result<Vec<Registration>, ScriptFailure> {
    let declared = ApiVersion::declared_in(source)?;
    if !declared.is_loadable() {
        return Err(ScriptFailure::UnsupportedApiVersion { declared });
    }
    let output = path.with_added_extension("json");
    let args = [SCRIPT_ARGUMENT, "scan"]
        .map(String::from)
        .into_iter()
        .chain([path, output.as_path()].map(|arg| arg.to_string_lossy().into_owned()))
        .collect::<Vec<_>>();
    let step = run_step(steps, SCRIPT_STEP, tsuzuri, &args, |_| {}, |_| {});
    match tokio::time::timeout(SCAN_TIMEOUT, step).await {
        Err(_) => {
            steps.stop_started();
            Err(ScriptFailure::TimedOut)
        }
        Ok(outcome) => {
            outcome.map_err(script_failure)?;
            std::fs::read(&output)
                .ok()
                .and_then(|bytes| serde_json::from_slice(&bytes).ok())
                .ok_or_else(|| ScriptFailure::Raised {
                    message: "the script step wrote no registrations".to_string(),
                })
        }
    }
}

/// What the script Step failing tells: what the Script raised, as it wrote it to its error output.
fn script_failure(failure: Failure) -> ScriptFailure {
    match failure {
        Failure::StepFailed { detail, .. } => ScriptFailure::Raised { message: detail },
        other => ScriptFailure::Raised {
            message: format!("{other:?}"),
        },
    }
}

/// The arguments that start the script Step in `mode` on `script`, with the `files` it works through.
fn step_args<const N: usize>(
    mode: &str,
    script: &Path,
    id: &str,
    files: [&Path; N],
) -> Vec<String> {
    [SCRIPT_ARGUMENT, mode]
        .map(String::from)
        .into_iter()
        .chain(std::iter::once(script.to_string_lossy().into_owned()))
        .chain(std::iter::once(id.to_string()))
        .chain(files.map(|file| file.to_string_lossy().into_owned()))
        .collect()
}

/// Runs the Macro `id` of `script` on the Current Resource, holding every subtitle of it. The
/// Macro stops at each thing it asks for until it is carried out, so what it wrote before failing
/// or being cancelled stays, each a step of the Undo History.
pub struct MacroMode<'a> {
    pub tsuzuri: &'a Path,
    /// Where it and the Scripts it asks for are kept.
    pub library: &'a ScriptLibrary,
    pub script: &'a ScriptFile,
    pub id: &'a str,
    /// Where a Macro it runs is found.
    pub registry: &'a ScriptRegistry,
    pub checked_segments: Vec<usize>,
    pub work: &'a Path,
    /// Where the Script prints, which outlives `work`.
    pub output: &'a Path,
    pub transcription: &'a TranscriptionTools<'a>,
    pub diarization: &'a DiarizationTools<'a>,
    pub translation: &'a TranslationTools<'a>,
    pub save_dialog: &'a dyn SaveDialog,
}

impl MacroMode<'_> {
    /// Transcribes the Resource of `target` under the hold the Macro already has, answering the
    /// Snapshot of what was written, with no Segment checked, as those checked are gone.
    async fn transcribe<'a, P: Progress + Steps + Sync>(
        &self,
        run: &ModeRun<'a, P>,
        project: &'a CurrentProject,
        target: &MacroTarget,
    ) -> Result<Snapshot, Failure> {
        let work = self.work.join(TranscribeMode::NAME);
        self.transcription
            .transcribe(run, project, target, &work)
            .await
            .inspect_err(|_| end_progress(run, project))?;
        project.macro_snapshot(target, vec![])
    }

    /// Diarizes the Resource of `target` under the hold the Macro already has, answering the Snapshot
    /// of what was written, with those at `checked_segments` still checked, as a diarization moves
    /// no Segment, and the Speaker Turns heard.
    async fn diarize<'a, P: Progress + Steps + Sync>(
        &self,
        run: &ModeRun<'a, P>,
        project: &'a CurrentProject,
        target: &MacroTarget,
        checked_segments: &[usize],
    ) -> Result<(Snapshot, Vec<SpeakerTurn>), Failure> {
        let work = self.work.join(DiarizeMode::NAME);
        let diarization = self
            .diarization
            .diarize(run, project, target, &work)
            .await?;
        let snapshot = project.macro_snapshot(target, checked_segments.to_vec())?;
        Ok((snapshot, diarization.turns))
    }

    /// Translates the Resource of `target` into `to`, or only its Segments at `segments` again,
    /// under the hold the Macro already has, answering the Snapshot of what was written, with
    /// those at `checked_segments` still checked, as a translation moves no Segment.
    async fn translate<'a, P: Progress + Steps + Sync>(
        &self,
        run: &ModeRun<'a, P>,
        project: &'a CurrentProject,
        target: &MacroTarget,
        to: Language,
        segments: Option<Vec<usize>>,
        checked_segments: &[usize],
    ) -> Result<Snapshot, Failure> {
        let settings = self.translation.settings;
        let plan = TranslationPlan {
            target: to,
            options: TranslationOptions::starting_with(&settings),
            settings,
            scope: segments.map_or(TranslationScope::Whole, TranslationScope::of_segments),
        };
        let source = project.macro_translation_source(target, to, plan.scope.indexes())?;
        self.translation
            .translate(run, project, source, &plan)
            .await
            .inspect_err(|_| end_progress(run, project))?;
        project.macro_snapshot(target, checked_segments.to_vec())
    }

    /// Saves the Resource of `target` as `caller` asks, where the user picks once asked, answering
    /// whether they did rather than cancel. Nothing is made of it before, as from the Export menu.
    async fn export<'a, P: Progress + Steps + Sync>(
        &self,
        run: &ModeRun<'a, P>,
        project: &'a CurrentProject,
        target: &MacroTarget,
        caller: &RunningMacro<'_>,
        params: &ExportParams,
    ) -> Result<bool, Failure> {
        let (script, label, extension) = self.export_format(caller.script, &params.id)?;
        let content = self.library.trusted_content(&script)?;
        let (input, suggested_path) = project.macro_export_source(
            target,
            params.has_speakers,
            params.has_blank_lines,
            &extension,
        )?;
        let answer = self
            .save_dialog
            .prompt_for_new_path(&suggested_path, &label, &extension);
        let Some(path) = answer.await.map_err(|_| Failure::Internal {
            detail: "the save dialog ended without an answer".to_string(),
        })?
        else {
            return Ok(false);
        };
        let text = make_export_text(
            run.ports(),
            self.tsuzuri,
            &content,
            &params.id,
            &input,
            &caller.work.join("export"),
            self.output,
        )
        .await?;
        std::fs::write(&path, text)?;
        Ok(true)
    }

    /// The Script whose Export Format `caller` means by `id`, with its label and extension.
    fn export_format(
        &self,
        caller: &ScriptFile,
        id: &str,
    ) -> Result<(ScriptFile, String, String), ScriptFailure> {
        let found = self
            .registry
            .resolve_registration(caller, |registration| registration.is_export_format(id));
        let id = id.to_string();
        match found {
            Ok((
                script,
                Registration::ExportFormat {
                    label, extension, ..
                },
            )) => Ok((script, label, extension)),
            Err(scripts) if !scripts.is_empty() => {
                Err(ScriptFailure::AmbiguousExportFormat { id, scripts })
            }
            _ => Err(ScriptFailure::ExportFormatNotFound { id }),
        }
    }

    /// Runs `running_macro` in a Step of its own on `snapshot`, leaving there what it and what it
    /// asked for wrote, however it ends. A Macro it asks to run is run the same way while it waits,
    /// under the one hold the Mode has, so each writes as the one the user started does.
    fn run_macro<'s, 'a: 's, P: Progress + Steps + Sync>(
        &'s self,
        run: &'s ModeRun<'a, P>,
        project: &'a CurrentProject,
        target: &'s MacroTarget,
        running_macro: &'s RunningMacro<'s>,
        snapshot: &'s mut Snapshot,
        phases: &'s mut Phases,
    ) -> Pin<Box<dyn Future<Output = Result<(), Failure>> + Send + 's>> {
        Box::pin(async move {
            let ports = run.ports();
            let RunningMacro {
                script, id, work, ..
            } = *running_macro;
            std::fs::create_dir_all(work)?;
            let content_path = self.library.trusted_content(script)?.write_to(work)?;
            let exchange = MacroExchange::new(work);
            exchange.write_snapshot(snapshot)?;
            let args = step_args("macro", &content_path, id, [work, self.output]);
            let mut step = RunningStep::start(ports, SCRIPT_STEP, self.tsuzuri, &args)?;
            let mut last_refusal = None;
            while step
                .next_stdout_line(|_| {})
                .await
                .map_err(script_failure)?
                .is_some()
            {
                let mut speaker_turns = None;
                let mut is_saved = None;
                let outcome = match exchange.request()? {
                    MacroRequest::Edit { segments } => project.write_macro_edit(target, &segments),
                    MacroRequest::Transcribe => {
                        let result = self.transcribe(run, project, target).await;
                        enter(ports, phases, Phase::Script);
                        result
                    }
                    MacroRequest::Diarize => {
                        let checked_segments = &snapshot.checked_segments;
                        let result = self.diarize(run, project, target, checked_segments).await;
                        enter(ports, phases, Phase::Script);
                        result.map(|(written_snapshot, turns)| {
                            speaker_turns = Some(turns);
                            written_snapshot
                        })
                    }
                    MacroRequest::Translate { to, segments } => {
                        let checked_segments = &snapshot.checked_segments;
                        let result = self
                            .translate(run, project, target, to, segments, checked_segments)
                            .await;
                        enter(ports, phases, Phase::Script);
                        result
                    }
                    MacroRequest::Run { id } => match self.resolve_macro(running_macro, &id) {
                        Ok(script) => {
                            let callee = RunningMacro {
                                script: &script,
                                id: &id,
                                work: &work.join("run"),
                                caller: Some(running_macro),
                            };
                            self.run_macro(run, project, target, &callee, snapshot, phases)
                                .await
                                .map(|()| snapshot.clone())
                        }
                        Err(failure) => Err(failure.into()),
                    },
                    MacroRequest::Export(params) => self
                        .export(run, project, target, running_macro, &params)
                        .await
                        .map(|was_saved| {
                            is_saved = Some(was_saved);
                            snapshot.clone()
                        }),
                    MacroRequest::Fail => {
                        return Err(last_refusal.unwrap_or_else(|| Failure::Internal {
                            detail: "a Macro failed with a refusal it was never given".to_string(),
                        }))
                    }
                };
                let refusal = match outcome {
                    Ok(written_snapshot) => {
                        *snapshot = written_snapshot;
                        ports.announce_project();
                        None
                    }
                    Err(failure) => {
                        // A Script that rescues this goes on from what the other program wrote.
                        if failure == Failure::ChangedElsewhere {
                            *snapshot = project.macro_snapshot(target, vec![])?;
                        }
                        let reason = refusal_reason(&failure);
                        last_refusal = Some(failure);
                        Some(reason)
                    }
                };
                exchange.write_response(&MacroResponse {
                    snapshot: snapshot.clone(),
                    refusal,
                    speaker_turns,
                    is_saved,
                })?;
                step.write_line(RESPONSE_LINE)?;
            }
            Ok(())
        })
    }

    /// The Script whose Macro `caller` means by `id`, refused when `caller` cannot run it.
    fn resolve_macro(
        &self,
        caller: &RunningMacro<'_>,
        id: &str,
    ) -> Result<ScriptFile, ScriptFailure> {
        let found = self
            .registry
            .resolve_registration(caller.script, |registration| registration.is_macro(id));
        let id = id.to_string();
        match found {
            Ok((script, _)) if caller.is_in_call_stack(&script, &id) => {
                Err(ScriptFailure::CircularMacroRun { id })
            }
            Ok((script, _)) => Ok(script),
            Err(scripts) if scripts.is_empty() => Err(ScriptFailure::MacroNotFound { id }),
            Err(scripts) => Err(ScriptFailure::AmbiguousMacro { id, scripts }),
        }
    }
}

/// A Macro a Macro Mode is running: the one the user started, or one that a running Macro asked for.
struct RunningMacro<'a> {
    script: &'a ScriptFile,
    id: &'a str,
    /// Where it and the app leave each other files, a directory of its own within the Mode's.
    work: &'a Path,
    /// The Macro waiting for it to end, none for the one the user started.
    caller: Option<&'a RunningMacro<'a>>,
}

impl RunningMacro<'_> {
    /// Whether the Macro `id` of `script` is this one or one waiting for it.
    fn is_in_call_stack(&self, script: &ScriptFile, id: &str) -> bool {
        (self.script == script && self.id == id)
            || self
                .caller
                .is_some_and(|caller| caller.is_in_call_stack(script, id))
    }
}

/// Shows the Resource as its files hold it again, once a task a Macro asked for failed partway.
fn end_progress(run: &ModeRun<'_, impl Progress + Steps>, project: &CurrentProject) {
    project.end_progress();
    run.ports().announce_project();
}

impl Mode for MacroMode<'_> {
    const NAME: &'static str = "macro";
    type Target = MacroTarget;
    type Outcome = ();

    fn hold<'p>(
        &self,
        project: &'p CurrentProject,
    ) -> Result<(MacroTarget, ResourceHold<'p>), Failure> {
        project.hold_for_macro(self.checked_segments.clone())
    }

    async fn run<'a, P: Progress + Steps + Sync>(
        &self,
        run: &ModeRun<'a, P>,
        project: &'a CurrentProject,
        target: MacroTarget,
        mut phases: Phases,
    ) -> Result<(), Failure> {
        run.keep(WorkDir::try_new(self.work)?);
        enter(run.ports(), &mut phases, Phase::Script);
        let mut snapshot = target.snapshot.clone();
        let outermost_macro = RunningMacro {
            script: self.script,
            id: self.id,
            work: self.work,
            caller: None,
        };
        self.run_macro(
            run,
            project,
            &target,
            &outermost_macro,
            &mut snapshot,
            &mut phases,
        )
        .await
    }

    /// The Macro may have been translating.
    async fn release_cancelled(&self) {
        self.translation.server().release_cancelled().await;
    }
}

/// Why `failure` refused what a Macro asked for, as its Script reads it: the code the webview words
/// it by, then the data beside it, as in `unordered-times (number: 2)`; what another Script raised
/// reads as Ruby wrote it, with its own file and line.
fn refusal_reason(failure: &Failure) -> String {
    let value = match failure {
        Failure::Script {
            failure: ScriptFailure::Raised { message },
        } => return message.clone(),
        Failure::Script { failure } => serde_json::to_value(failure),
        other => serde_json::to_value(other),
    };
    let Ok(serde_json::Value::Object(mut fields)) = value else {
        return format!("{failure:?}");
    };
    let code = ["code", "kind"]
        .iter()
        .find_map(|key| fields.shift_remove(*key))
        .map_or_else(String::new, |code| json_text(&code));
    if fields.is_empty() {
        return code;
    }
    let data: Vec<String> = fields
        .iter()
        .map(|(key, value)| format!("{key}: {}", json_text(value)))
        .collect();
    format!("{code} ({})", data.join(", "))
}

/// `value` as text, a string without its quotes.
fn json_text(value: &serde_json::Value) -> String {
    value
        .as_str()
        .map_or_else(|| value.to_string(), str::to_string)
}

/// The text the Export Format `id` of the Script holding `content` makes of `input`, run by `tsuzuri` through
/// `steps` with its files in `work`, printing to `output`.
pub async fn make_export_text(
    steps: &impl Steps,
    tsuzuri: &Path,
    content: &ScriptContent,
    id: &str,
    input: &ExportInput,
    work: &Path,
    output: &Path,
) -> Result<String, Failure> {
    let _work = WorkDir::try_new(work)?;
    let content_path = content.write_to(work)?;
    let input_path = work.join("input.json");
    let text_path = work.join("output.txt");
    std::fs::write(
        &input_path,
        serde_json::to_vec(input).map_err(internal_failure)?,
    )?;
    run_step(
        steps,
        SCRIPT_STEP,
        tsuzuri,
        &step_args(
            "format",
            &content_path,
            id,
            [&input_path, &text_path, output],
        ),
        |_| {},
        |_| {},
    )
    .await
    .map_err(|failure| Failure::from(script_failure(failure)))?;
    Ok(std::fs::read_to_string(&text_path)?)
}

fn internal_failure(error: serde_json::Error) -> Failure {
    Failure::Internal {
        detail: error.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use std::io::Write;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::sync::{Arc, LazyLock};

    use tokio::sync::mpsc::{channel, Receiver, Sender};
    use tokio::sync::oneshot;

    use super::library::SCRIPTS_DIR;
    use super::trust::TrustedScripts;
    use super::*;
    use crate::model_source::ModelSource;
    use crate::project::{ProjectOptions, RunningMode};
    use crate::segment_change::SegmentChange;
    use crate::steps::{ModeLock, StepEvent};
    use crate::test_support::{
        backups, directory_of, overwrite_backups, project_in, Response, TempDir,
    };
    use crate::toolchain::{Choices, ModelSettings, ModelSlot, Resolver, FFMPEG, LLAMA, WHISPER};
    use crate::transcript::Transcript;
    use crate::transcription::settings::TranscriptionSettings;
    use crate::translation::fake_llama::{echo_lines, translations, FakeLlama, Replies};
    use crate::translation::{ResidentLlama, TranslationSettings};

    /// Runs each script Step in this process, as the app's child would, so a test needs no
    /// built executable; one asked to hang never ends until stopped, nor does a llama-server, which
    /// a fake answers for. The other Components do as `components` says.
    #[derive(Default)]
    struct InProcessSteps {
        started: AtomicUsize,
        /// The input of each script Step started, by its PID.
        inputs: Mutex<Vec<std::io::PipeWriter>>,
        stopped: AtomicUsize,
        is_hanging: bool,
        /// What another program writes over a file just as the first script Step starts.
        overwrite: Mutex<Option<(PathBuf, String)>>,
        hanging: Mutex<Vec<Sender<StepEvent>>>,
        components: FakeComponents,
    }

    /// What the Components a Macro's tasks run do in place of the real ones.
    #[derive(Clone, Default)]
    struct FakeComponents {
        /// The SRT whisper-cli writes; it fails without one.
        transcription: Option<String>,
        /// The Speaker Turns the diarize Step writes; it fails without them.
        turns: Option<Vec<SpeakerTurn>>,
        /// Whether whisper-cli, once it has written its first Segment to its output, and the diarize
        /// Step wait before they end.
        is_held: Arc<AtomicBool>,
        /// Each of them started, by its name, among what the llama-server was asked.
        log: Arc<Mutex<Vec<String>>>,
    }

    impl FakeComponents {
        /// Does what the Component `name` started with `args` would, answering its exit code, or
        /// none for one it does not stand in for.
        fn run(&self, name: &str, args: &[String], events: &Sender<StepEvent>) -> Option<i32> {
            self.log.lock().unwrap().push(name.to_string());
            match name {
                "ffmpeg" => {
                    std::fs::write(args.last().unwrap(), [0; 44]).unwrap();
                    Some(0)
                }
                "whisper-cli" => Some(self.transcribe(args, events)),
                "tsuzuri" => Some(self.diarize(args, events)),
                _ => None,
            }
        }

        fn wait_while_held(&self, events: &Sender<StepEvent>) {
            while self.is_held.load(Ordering::SeqCst) && !events.is_closed() {
                std::thread::sleep(Duration::from_millis(5));
            }
        }

        fn diarize(&self, args: &[String], events: &Sender<StepEvent>) -> i32 {
            self.wait_while_held(events);
            let Some(turns) = &self.turns else {
                let _ = events.blocking_send(StepEvent::Stderr("not a model".to_string()));
                return 1;
            };
            std::fs::write(&args[3], serde_json::to_vec(turns).unwrap()).unwrap();
            0
        }

        fn transcribe(&self, args: &[String], events: &Sender<StepEvent>) -> i32 {
            let first_line = "[00:00:00.000 --> 00:00:01.000]  First".to_string();
            let _ = events.blocking_send(StepEvent::Stdout(first_line));
            self.wait_while_held(events);
            let Some(srt) = &self.transcription else {
                let _ = events.blocking_send(StepEvent::Stderr("no speech".to_string()));
                return 1;
            };
            let at = args.iter().position(|arg| arg == "-of").unwrap();
            std::fs::write(format!("{}.srt", args[at + 1]), srt).unwrap();
            0
        }
    }

    impl Steps for InProcessSteps {
        fn start(
            &self,
            program: &Path,
            args: &[String],
        ) -> Result<(Receiver<StepEvent>, u32), String> {
            let (events, receiver) = channel(16);
            if args.first().map(String::as_str) != Some(SCRIPT_ARGUMENT) {
                let name = program.file_name().unwrap().to_string_lossy().into_owned();
                if name == "llama-server" {
                    self.hanging.lock().unwrap().push(events);
                    return Ok((receiver, u32::MAX));
                }
                let (components, args) = (self.components.clone(), args.to_vec());
                std::thread::spawn(move || {
                    let code = components.run(&name, &args, &events);
                    let _ = events.blocking_send(StepEvent::Exit(code));
                });
                return Ok((receiver, u32::MAX));
            }
            self.started.fetch_add(1, Ordering::SeqCst);
            if let Some((path, content)) = self.overwrite.lock().unwrap().take() {
                std::fs::write(path, content).unwrap();
            }
            let (stdin, input) = std::io::pipe().unwrap();
            let pid = {
                let mut inputs = self.inputs.lock().unwrap();
                inputs.push(input);
                inputs.len() as u32 - 1
            };
            if self.is_hanging {
                self.hanging.lock().unwrap().push(events);
                return Ok((receiver, pid));
            }
            let args: Vec<String> = std::iter::once("tsuzuri".to_string())
                .chain(args.iter().cloned())
                .collect();
            std::thread::spawn(move || {
                let mut stderr = Vec::new();
                let code = subcommand::run_script_subcommand(
                    &args,
                    &mut std::io::BufReader::new(stdin),
                    &mut StdoutLines(&events),
                    &mut stderr,
                );
                for line in String::from_utf8_lossy(&stderr).lines() {
                    let _ = events.blocking_send(StepEvent::Stderr(line.to_string()));
                }
                let _ = events.blocking_send(StepEvent::Exit(code));
            });
            Ok((receiver, pid))
        }

        fn write_line(&self, pid: u32, line: &str) -> Result<(), String> {
            writeln!(self.inputs.lock().unwrap()[pid as usize], "{line}")
                .map_err(|error| error.to_string())
        }

        fn stop(&self, _pid: u32) {}

        fn stop_started(&self) {
            self.stopped.fetch_add(1, Ordering::SeqCst);
        }
    }

    /// Sends each line written to it as one a script Step wrote to its stdout, one write a line.
    struct StdoutLines<'a>(&'a Sender<StepEvent>);

    impl Write for StdoutLines<'_> {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            let text = String::from_utf8_lossy(bytes);
            for line in text.lines().filter(|line| !line.is_empty()) {
                let _ = self.0.blocking_send(StepEvent::Stdout(line.to_string()));
            }
            Ok(bytes.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    impl Progress for InProcessSteps {
        fn report(&self, _phase: Phase, _percent: Option<u8>) {}
        fn report_count(&self, _phase: Phase, _done_count: usize, _total: usize) {}
        fn announce_project(&self) {}
    }

    const MERGE_RUNS: &str = r#"
        Tsuzuri.macro :merge_runs do |context|
          context.edit do |snapshot|
            snapshot.segments.chunk_while { |a, b| a.speaker == b.speaker }.map do |run|
              run.first.with(
                end_ms: run.map(&:end_ms).max,
                texts: snapshot.languages.to_h { |lang| [lang, run.filter_map { |s| s.texts[lang] }.join("，")] }
              )
            end
          end
        end
        Tsuzuri.format :lines do |snapshot, options|
          snapshot.segments.map { |s| s.texts[snapshot.primary] }.join("\n")
        end
    "#;

    const TWO_CUES: &str = "1\n00:00:00,000 --> 00:00:01,000\nSpeaker 1: 你好\n\n\
        2\n00:00:01,000 --> 00:00:02,000\nSpeaker 1: 世界\n";

    async fn scan_dir(
        dir: &TempDir,
        registry: &ScriptRegistry,
        steps: &InProcessSteps,
    ) -> Vec<ScannedScript> {
        scan(
            &library_in(dir),
            registry,
            steps,
            Path::new("tsuzuri"),
            &dir.path().join("work"),
            false,
        )
        .await
        .unwrap()
    }

    /// The Scripts of the settings in `dir`, and those of the Project there.
    fn library_in(dir: &TempDir) -> ScriptLibrary {
        ScriptLibrary::load(dir.path(), Some(dir.path())).unwrap()
    }

    /// The Script at `path`, as the user's own in a library of its folder.
    fn library_holding(path: &Path) -> (ScriptLibrary, ScriptFile) {
        let library = ScriptLibrary {
            user_dir: path.parent().unwrap().to_path_buf(),
            ..ScriptLibrary::default()
        };
        let name = path.file_name().unwrap().to_str().unwrap();
        (library, ScriptFile::of_user(name))
    }

    /// Trusts what `script` of the Project at `dir` holds now, in the settings there.
    fn trust(dir: &TempDir, script: &ScriptFile) {
        let digest = library_in(dir).content(script).unwrap().digest;
        TrustedScripts::trust(dir.path(), digest).unwrap();
    }

    /// What the Script at `path` holds now.
    fn content_of(path: &Path) -> ScriptContent {
        let (library, script) = library_holding(path);
        library.content(&script).unwrap()
    }

    fn scripts_in(name: &str, scripts: &[(&str, &str)]) -> TempDir {
        let dir = TempDir::new(name);
        let scripts_dir = dir.path().join(SCRIPTS_DIR);
        std::fs::create_dir_all(&scripts_dir).unwrap();
        for (file, source) in scripts {
            std::fs::write(scripts_dir.join(file), source).unwrap();
        }
        dir
    }

    // @behavior SR-025
    #[tokio::test]
    async fn lists_what_each_script_registers() {
        let dir = scripts_in(
            "sr-scan",
            &[
                ("a.rb", "Tsuzuri.macro(:merge_runs) {}"),
                ("b.rb", "raise 'boom'"),
            ],
        );

        let scripts = scan_dir(&dir, &ScriptRegistry::default(), &InProcessSteps::default()).await;

        let merge_runs = Registration::Macro {
            id: "merge_runs".to_string(),
            label: "merge_runs".to_string(),
        };
        let boom = ScriptFailure::Raised {
            message: "b.rb:1: boom".to_string(),
        };
        assert_eq!(
            findings(&scripts),
            [
                (ScriptFile::of_user("a.rb"), vec![merge_runs], None),
                (ScriptFile::of_user("b.rb"), vec![], Some(boom)),
            ]
        );
    }

    /// Each of `scripts` with what it registers and why it does not load.
    fn findings(
        scripts: &[ScannedScript],
    ) -> Vec<(ScriptFile, Vec<Registration>, Option<ScriptFailure>)> {
        scripts
            .iter()
            .cloned()
            .map(|script| (script.file, script.registrations, script.failure))
            .collect()
    }

    // @behavior SR-026
    #[tokio::test]
    async fn loads_a_script_again_only_once_it_changes() {
        let dir = scripts_in("sr-scan-again", &[("a.rb", "Tsuzuri.macro(:a) {}")]);
        let (registry, steps) = (ScriptRegistry::default(), InProcessSteps::default());
        scan_dir(&dir, &registry, &steps).await;

        scan_dir(&dir, &registry, &steps).await;
        let unchanged = steps.started.load(Ordering::SeqCst);
        std::fs::write(
            dir.path().join(SCRIPTS_DIR).join("a.rb"),
            "Tsuzuri.macro(:b) {}",
        )
        .unwrap();
        scan_dir(&dir, &registry, &steps).await;

        assert_eq!((unchanged, steps.started.load(Ordering::SeqCst)), (1, 2));
    }

    // @behavior SR-043
    #[tokio::test]
    async fn announces_a_scan_only_when_it_finds_something_else() {
        let dir = scripts_in("sr-scan-announce", &[("a.rb", "Tsuzuri.macro(:a) {}")]);
        let app = crate::test_support::mode_app();
        let announced = Arc::new(AtomicUsize::new(0));
        let count = Arc::clone(&announced);
        ScriptsChanged::listen_any(&app, move |_| {
            count.fetch_add(1, Ordering::SeqCst);
        });
        let (registry, steps) = (ScriptRegistry::default(), InProcessSteps::default());
        let (library, work) = (library_in(&dir), dir.path().join("work"));
        let scan_again = || {
            scan_and_announce(
                app.handle(),
                &library,
                &registry,
                &steps,
                Path::new("tsuzuri"),
                &work,
                false,
            )
        };
        scan_again().await.unwrap();
        let first = announced.load(Ordering::SeqCst);

        scan_again().await.unwrap();
        let unchanged = announced.load(Ordering::SeqCst);
        std::fs::write(
            dir.path().join(SCRIPTS_DIR).join("a.rb"),
            "Tsuzuri.macro(:b) {}",
        )
        .unwrap();
        scan_again().await.unwrap();

        assert_eq!(
            (first, unchanged, announced.load(Ordering::SeqCst)),
            (1, 1, 2)
        );
    }

    // @behavior SR-136
    #[tokio::test]
    async fn loads_what_it_read_though_the_file_changes_as_it_starts() {
        let dir = scripts_in("sr-scan-overwrite", &[("a.rb", "Tsuzuri.macro(:a) {}")]);
        let path = dir.path().join(SCRIPTS_DIR).join("a.rb");
        let steps = InProcessSteps {
            overwrite: Mutex::new(Some((path, "Tsuzuri.macro(:b) {}".to_string()))),
            ..InProcessSteps::default()
        };
        let registry = ScriptRegistry::default();

        let before = scan_dir(&dir, &registry, &steps).await;
        let after = scan_dir(&dir, &registry, &steps).await;

        let is_offered = |scripts: &[ScannedScript], id| {
            scripts[0]
                .registrations
                .iter()
                .any(|registration| registration.is_macro(id))
        };
        assert!(is_offered(&before, "a") && is_offered(&after, "b"));
    }

    #[tokio::test]
    async fn lists_the_others_beside_a_script_that_is_not_text() {
        let dir = scripts_in("sr-scan-bytes", &[("b.rb", "Tsuzuri.macro(:b) {}")]);
        std::fs::write(dir.path().join(SCRIPTS_DIR).join("a.rb"), [0xff, 0xfe]).unwrap();

        let scripts = scan_dir(&dir, &ScriptRegistry::default(), &InProcessSteps::default()).await;

        let have_failed: Vec<bool> = scripts
            .iter()
            .map(|script| script.failure.is_some())
            .collect();
        assert_eq!(have_failed, [true, false]);
    }

    /// A directory holding a Project whose `lab.rb` is `source`.
    fn project_with(name: &str, source: &str) -> TempDir {
        let dir = TempDir::new(name);
        write_lab(&dir, source);
        dir
    }

    fn write_lab(dir: &TempDir, source: &str) {
        let scripts_dir = library_in(dir).project_dir.unwrap();
        std::fs::create_dir_all(&scripts_dir).unwrap();
        std::fs::write(scripts_dir.join("lab.rb"), source).unwrap();
    }

    /// Whether each of `scripts` is trusted, with how many things it registers.
    fn trust_states(scripts: &[ScannedScript]) -> Vec<(bool, usize)> {
        scripts
            .iter()
            .map(|script| (script.is_trusted, script.registrations.len()))
            .collect()
    }

    // @behavior SR-137
    #[tokio::test]
    async fn loads_a_projects_script_only_once_it_is_trusted() {
        let dir = project_with("sr-trust", "Tsuzuri.macro(:a) {}");
        let (registry, steps) = (ScriptRegistry::default(), InProcessSteps::default());

        let before = scan_dir(&dir, &registry, &steps).await;
        let started_count = steps.started.load(Ordering::SeqCst);
        TrustedScripts::trust(dir.path(), before[0].digest.clone()).unwrap();
        let after = scan_dir(&dir, &registry, &steps).await;

        assert_eq!(
            (trust_states(&before), started_count, trust_states(&after)),
            (vec![(false, 0)], 0, vec![(true, 1)])
        );
    }

    // @behavior SR-138
    #[tokio::test]
    async fn trusts_a_projects_script_no_longer_once_it_changes() {
        let dir = project_with("sr-trust-change", "Tsuzuri.macro(:a) {}");
        let (registry, steps) = (ScriptRegistry::default(), InProcessSteps::default());
        trust(&dir, &ScriptFile::of_project("lab.rb"));
        let trusted_scripts = scan_dir(&dir, &registry, &steps).await;

        write_lab(&dir, "Tsuzuri.macro(:b) {}");
        let changed_scripts = scan_dir(&dir, &registry, &steps).await;
        let started_count = steps.started.load(Ordering::SeqCst);
        write_lab(&dir, "Tsuzuri.macro(:a) {}");
        let restored_scripts = scan_dir(&dir, &registry, &steps).await;

        assert_eq!(
            [&trusted_scripts, &changed_scripts, &restored_scripts]
                .map(|scripts| trust_states(scripts)),
            [[(true, 1)], [(false, 0)], [(true, 1)]]
        );
        assert_eq!(started_count, 1);
    }

    // @behavior SR-139
    #[tokio::test]
    async fn offers_only_the_scripts_of_the_project_open_now() {
        let dir = project_with("sr-trust-other", "Tsuzuri.macro(:a) {}");
        trust(&dir, &ScriptFile::of_project("lab.rb"));
        let (registry, steps) = (ScriptRegistry::default(), InProcessSteps::default());
        scan_dir(&dir, &registry, &steps).await;

        let other = TempDir::new("sr-trust-other-project");
        scan_dir(&other, &registry, &steps).await;

        assert_eq!(registry.found_scripts(), []);
    }

    // @behavior SR-027
    #[tokio::test]
    async fn leaves_a_script_for_a_newer_api_unrun() {
        let dir = scripts_in("sr-scan-newer", &[("a.rb", "# tsuzuri-api: 2.0\n")]);
        let steps = InProcessSteps::default();

        let scripts = scan_dir(&dir, &ScriptRegistry::default(), &steps).await;

        assert_eq!(
            (
                scripts[0].failure.clone(),
                steps.started.load(Ordering::SeqCst)
            ),
            (
                Some(ScriptFailure::UnsupportedApiVersion {
                    declared: ApiVersion { major: 2, minor: 0 }
                }),
                0
            )
        );
    }

    // @behavior SR-028
    #[tokio::test]
    async fn stops_a_script_that_takes_over_a_second_to_load() {
        let dir = scripts_in("sr-scan-hang", &[("a.rb", "loop {}")]);
        let steps = InProcessSteps {
            is_hanging: true,
            ..InProcessSteps::default()
        };

        let scripts = scan_dir(&dir, &ScriptRegistry::default(), &steps).await;

        assert_eq!(
            (
                scripts[0].failure.clone(),
                steps.stopped.load(Ordering::SeqCst)
            ),
            (Some(ScriptFailure::TimedOut), 1)
        );
    }

    fn macro_fixture(name: &str) -> (TempDir, CurrentProject, PathBuf) {
        let dir = directory_of(name, &[("ep01.srt", TWO_CUES)]);
        let current = project_in(&dir);
        let script = dir.path().join("interview.rb");
        std::fs::write(&script, MERGE_RUNS).unwrap();
        (dir, current, script)
    }

    static NO_SCRIPTS: LazyLock<ScriptRegistry> = LazyLock::new(ScriptRegistry::default);

    static NO_RESIDENT: LazyLock<ResidentLlama> = LazyLock::new(ResidentLlama::default);

    /// Finds the Components of `choices`, and no other.
    fn resolver_of(choices: Choices) -> Resolver {
        Resolver {
            bundled_dir: PathBuf::new(),
            choices,
            search_dirs: vec![],
        }
    }

    /// What a Macro that transcribes nothing is given.
    fn no_transcription_tools() -> TranscriptionTools<'static> {
        TranscriptionTools {
            resolver: resolver_of(Choices::default()),
            model_settings: ModelSettings::default(),
            settings: TranscriptionSettings::default(),
            resident: &NO_RESIDENT,
        }
    }

    /// What a Macro that diarizes nothing is given.
    fn no_diarization_tools() -> DiarizationTools<'static> {
        DiarizationTools {
            resolver: resolver_of(Choices::default()),
            model_settings: ModelSettings::default(),
            diarizer: PathBuf::from("tsuzuri"),
            resident: &NO_RESIDENT,
        }
    }

    /// What a Macro that translates nothing is given.
    fn no_translation_tools() -> TranslationTools<'static> {
        TranslationTools {
            resolver: resolver_of(Choices::default()),
            model_settings: ModelSettings::default(),
            settings: TranslationSettings::default(),
            preset_dir: PathBuf::new(),
            resident: &NO_RESIDENT,
            ready_timeout: Duration::from_secs(5),
        }
    }

    // @behavior SR-029
    #[test]
    fn holds_every_subtitle_while_a_macro_runs() {
        let (_dir, current, _script) = macro_fixture("sr-macro-hold");
        let (_target, _hold) = current.hold_for_macro(vec![]).unwrap();

        let change = current.change_segments(SegmentChange::Merge { first: 0, last: 1 });

        assert_eq!(
            (change, current.view().unwrap().running_mode()),
            (Err(Failure::ModeRunning), Some(RunningMode::Macro))
        );
    }

    // @behavior SR-030
    #[tokio::test]
    async fn runs_a_macro_on_the_current_resource() {
        let (dir, current, script) = macro_fixture("sr-macro-run");
        let lock = ModeLock::default();
        let run = lock.begin(InProcessSteps::default()).await;
        let (library, script) = library_holding(&script);
        let mode = MacroMode {
            tsuzuri: Path::new("tsuzuri"),
            library: &library,
            script: &script,
            id: "merge_runs",
            registry: &NO_SCRIPTS,
            checked_segments: vec![],
            work: &dir.path().join("work"),
            output: &dir.path().join("script.log"),
            transcription: &no_transcription_tools(),
            diarization: &no_diarization_tools(),
            translation: &no_translation_tools(),
            save_dialog: &FakeSaveDialog::default(),
        };

        crate::steps::run_mode(
            &mode,
            &run,
            &current,
            Phases::start("macro", Phase::Preparation),
        )
        .await
        .unwrap();

        let written =
            Transcript::from_srt(&std::fs::read_to_string(dir.path().join("ep01.srt")).unwrap())
                .unwrap();
        assert_eq!(
            written
                .segments
                .iter()
                .map(|segment| (segment.start_ms, segment.end_ms, segment.text.as_str()))
                .collect::<Vec<_>>(),
            [(0, 2_000, "你好，世界")]
        );
    }

    /// Runs the Macro `source` registers as `edit` on the Current Resource of `current`, from `dir`.
    async fn run_edits(
        dir: &TempDir,
        current: &CurrentProject,
        source: &str,
    ) -> Result<(), Failure> {
        let script = dir.path().join("edit.rb");
        std::fs::write(&script, source).unwrap();
        let lock = ModeLock::default();
        let run = lock.begin(InProcessSteps::default()).await;
        let (library, script) = library_holding(&script);
        let mode = MacroMode {
            tsuzuri: Path::new("tsuzuri"),
            library: &library,
            script: &script,
            id: "edit",
            registry: &NO_SCRIPTS,
            checked_segments: vec![],
            work: &dir.path().join("work"),
            output: &dir.path().join("script.log"),
            transcription: &no_transcription_tools(),
            diarization: &no_diarization_tools(),
            translation: &no_translation_tools(),
            save_dialog: &FakeSaveDialog::default(),
        };
        crate::steps::run_mode(
            &mode,
            &run,
            current,
            Phases::start("macro", Phase::Preparation),
        )
        .await
    }

    fn texts_in(dir: &TempDir) -> Vec<String> {
        cues_of(&dir.path().join("ep01.srt"))
            .into_iter()
            .map(|(.., text)| text)
            .collect()
    }

    // @behavior SR-053
    #[tokio::test]
    async fn keeps_the_edits_before_a_macro_fails() {
        let (dir, current, _script) = macro_fixture("sr-macro-fails");

        let result = run_edits(
            &dir,
            &current,
            "Tsuzuri.macro(:edit) { |c| c.edit { |s| s.segments.take(1) }; raise 'boom' }",
        )
        .await;

        let raised = ScriptFailure::Raised {
            message: "edit.rb:1: boom".to_string(),
        };
        assert_eq!(
            (result, texts_in(&dir)),
            (Err(raised.into()), vec!["你好".to_string()])
        );
    }

    // @behavior SR-054
    #[tokio::test]
    async fn undoes_the_edits_of_a_macro_one_at_a_time() {
        let (dir, current, _script) = macro_fixture("sr-macro-undo");
        run_edits(
            &dir,
            &current,
            "Tsuzuri.macro(:edit) { |c| c.edit { |s| s.segments.take(1) }; c.edit { |s| [] } }",
        )
        .await
        .unwrap();

        let mut steps = vec![texts_in(&dir).len()];
        for _ in 0..2 {
            current.undo().unwrap();
            steps.push(texts_in(&dir).len());
        }

        assert_eq!(steps, [0, 1, 2]);
    }

    // @behavior SR-111
    #[tokio::test]
    async fn keeps_no_backup_for_a_macro_that_changes_nothing() {
        let (dir, current, _script) = macro_fixture("sr-macro-reads");

        run_edits(
            &dir,
            &current,
            "Tsuzuri.macro(:edit) { |c| c.snapshot.segments.size; c.edit { |s| nil } }",
        )
        .await
        .unwrap();

        assert_eq!(backups(dir.path()), []);
    }

    // @behavior SR-088
    #[tokio::test]
    async fn starts_a_macro_on_a_resource_without_a_subtitle() {
        let dir = directory_of("sr-macro-media", &[("ep01.mp4", "media")]);

        let result = run_edits(
            &dir,
            &project_in(&dir),
            "Tsuzuri.macro(:edit) { |c| raise c.snapshot.segments.inspect }",
        )
        .await;

        let raised = ScriptFailure::Raised {
            message: "edit.rb:1: []".to_string(),
        };
        assert_eq!(result, Err(raised.into()));
    }

    // @behavior SR-089
    #[tokio::test]
    async fn refuses_to_edit_or_translate_without_a_subtitle() {
        let dir = directory_of("sr-macro-no-subtitle", &[("ep01.mp4", "media")]);
        let current = project_in(&dir);
        let segment = "Tsuzuri::Segment.new(start_ms: 0, end_ms: 9, speaker: nil, texts: {})";
        let run_macro = |body: String| {
            let source = format!("Tsuzuri.macro(:edit) {{ |c| {body} }}");
            let (dir, current) = (&dir, &current);
            async move { run_edits(dir, current, &source).await }
        };

        let results = [
            run_macro(format!("c.edit {{ [{segment}] }}")).await,
            run_macro("c.translate(to: 'ja')".to_string()).await,
        ];

        assert_eq!(
            results,
            [Err(Failure::NoSubtitle), Err(Failure::NoSubtitle)]
        );
        assert!(!dir.path().join("ep01.srt").exists());
        assert!(!dir.path().join("ep01.ja.srt").exists());
    }

    /// An edit that ends its first Segment before it starts, which is refused.
    const REFUSED_EDIT: &str = "c.edit { |s| [s.segments[0].with(start_ms: 500, end_ms: 100)] }";

    // @behavior SR-055
    #[tokio::test]
    async fn lets_a_script_go_on_from_an_edit_that_was_refused() {
        let (dir, current, _script) = macro_fixture("sr-macro-rescue");
        let source = format!(
            "Tsuzuri.macro(:edit) {{ |c|
               begin
                 {REFUSED_EDIT}
               rescue Tsuzuri::Error => error
                 c.edit {{ |s| [s.segments[0].with(texts: {{ s.primary => error.message }})] }}
               end
             }}"
        );

        run_edits(&dir, &current, &source).await.unwrap();

        assert_eq!(texts_in(&dir), ["invalid-times (number: 1)"]);
    }

    // @behavior SR-056
    #[tokio::test]
    async fn fails_a_macro_as_the_edit_it_did_not_rescue() {
        let (dir, current, _script) = macro_fixture("sr-macro-refused");

        let result = run_edits(
            &dir,
            &current,
            &format!("Tsuzuri.macro(:edit) {{ |c| {REFUSED_EDIT} }}"),
        )
        .await;

        assert_eq!(
            result,
            Err(ScriptFailure::InvalidTimes { number: 1 }.into())
        );
    }

    #[test]
    fn writes_the_reason_of_a_refusal_as_its_code_and_data() {
        assert_eq!(
            [
                refusal_reason(&Failure::NoResource),
                refusal_reason(&Failure::LlamaRequest {
                    detail: "no answer".to_string()
                }),
                refusal_reason(&ScriptFailure::UnorderedTimes { number: 2 }.into()),
            ],
            [
                "no-resource",
                "llama-request (detail: no answer)",
                "unordered-times (number: 2)"
            ]
        );
    }

    // @behavior SR-057
    #[tokio::test]
    async fn keeps_the_edits_before_a_macro_is_cancelled() {
        let (dir, current, script) = macro_fixture("sr-macro-cancel");
        std::fs::write(
            &script,
            "Tsuzuri.macro(:edit) { |c| c.edit { |s| s.segments.take(1) }; 30_000_000.times {} }",
        )
        .unwrap();
        let lock = ModeLock::default();
        let run = lock.begin(InProcessSteps::default()).await;
        let (library, script) = library_holding(&script);
        let mode = MacroMode {
            tsuzuri: Path::new("tsuzuri"),
            library: &library,
            script: &script,
            id: "edit",
            registry: &NO_SCRIPTS,
            checked_segments: vec![],
            work: &dir.path().join("work"),
            output: &dir.path().join("script.log"),
            transcription: &no_transcription_tools(),
            diarization: &no_diarization_tools(),
            translation: &no_translation_tools(),
            save_dialog: &FakeSaveDialog::default(),
        };
        let cancel_once_written = async {
            while texts_in(&dir).len() > 1 {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
            lock.cancel();
        };

        let (result, ()) = tokio::join!(
            crate::steps::run_mode(
                &mode,
                &run,
                &current,
                Phases::start("macro", Phase::Preparation),
            ),
            cancel_once_written
        );

        assert_eq!(
            (
                result,
                texts_in(&dir),
                run.ports().stopped.load(Ordering::SeqCst)
            ),
            (Err(Failure::ModeCancelled), vec!["你好".to_string()], 1)
        );
    }

    const TWO_CUES_IN_JAPANESE: &str = "1\n00:00:00,000 --> 00:00:01,000\nJA1\n\n\
        2\n00:00:01,000 --> 00:00:02,000\nJA2\n";

    /// A save dialog the user has answered as `answer` says, or left open.
    #[derive(Default)]
    struct FakeSaveDialog {
        /// The path picked, or none as the dialog is cancelled.
        answer: Option<Option<PathBuf>>,
        /// What each opened on: the path, label and extension.
        opened: Mutex<Vec<(PathBuf, String, String)>>,
        /// Those nobody has answered.
        waiting: Mutex<Vec<oneshot::Sender<Option<PathBuf>>>>,
    }

    impl SaveDialog for FakeSaveDialog {
        fn prompt_for_new_path(
            &self,
            suggested_path: &Path,
            label: &str,
            extension: &str,
        ) -> oneshot::Receiver<Option<PathBuf>> {
            let (answer, receiver) = oneshot::channel();
            match &self.answer {
                Some(path) => answer.send(path.clone()).unwrap(),
                None => self.waiting.lock().unwrap().push(answer),
            }
            self.opened.lock().unwrap().push((
                suggested_path.to_path_buf(),
                label.to_string(),
                extension.to_string(),
            ));
            receiver
        }
    }

    /// A Project a Macro runs tasks on, with a llama-server answering through its replies and the
    /// other Components doing as `components` says; unless it is given other files, one of `ep01`,
    /// two Segments of one Speaker already translated into Japanese, and `ep02`.
    struct TaskMacro {
        dir: TempDir,
        current: CurrentProject,
        llama: FakeLlama,
        components: FakeComponents,
        translation_settings: TranslationSettings,
        resident: ResidentLlama,
        lock: ModeLock,
        registry: ScriptRegistry,
        /// What another program writes over a file just as the first script Step starts.
        overwrite: Mutex<Option<(PathBuf, String)>>,
        save_dialog: FakeSaveDialog,
    }

    impl TaskMacro {
        fn new(name: &str, replies: Replies) -> TaskMacro {
            let subtitles = [
                ("ep01.srt", TWO_CUES),
                ("ep01.ja.srt", TWO_CUES_IN_JAPANESE),
                ("ep02.srt", TWO_CUES),
            ];
            TaskMacro::with_files(name, &subtitles, replies)
        }

        fn with_files(name: &str, files: &[(&str, &str)], replies: Replies) -> TaskMacro {
            let dir = directory_of(name, files);
            let llama = FakeLlama::serve(replies);
            TaskMacro {
                current: project_in(&dir),
                resident: ResidentLlama::with_port(llama.port()),
                components: FakeComponents {
                    log: Arc::clone(&llama.log),
                    ..FakeComponents::default()
                },
                translation_settings: TranslationSettings::default(),
                llama,
                dir,
                lock: ModeLock::default(),
                registry: ScriptRegistry::default(),
                overwrite: Mutex::default(),
                save_dialog: FakeSaveDialog::default(),
            }
        }

        /// As `new` makes, with each of `scripts` found in the Scripts folder.
        async fn with_scripts(name: &str, scripts: &[(&str, &str)]) -> TaskMacro {
            let fixture = TaskMacro::new(name, Replies::default());
            fixture.add_scripts(scripts).await;
            fixture
        }

        /// Writes each of `scripts` to the Scripts folder, and scans it.
        async fn add_scripts(&self, scripts: &[(&str, &str)]) {
            std::fs::create_dir_all(self.script("")).unwrap();
            for (file, source) in scripts {
                std::fs::write(self.script(file), source).unwrap();
            }
            scan_dir(&self.dir, &self.registry, &InProcessSteps::default()).await;
        }

        /// As `add_scripts` does, to the Scripts folder of the Project, trusting each.
        async fn add_project_scripts(&self, scripts: &[(&str, &str)]) {
            std::fs::create_dir_all(self.project_script("")).unwrap();
            for (file, source) in scripts {
                std::fs::write(self.project_script(file), source).unwrap();
                trust(&self.dir, &ScriptFile::of_project(file));
            }
            scan_dir(&self.dir, &self.registry, &InProcessSteps::default()).await;
        }

        /// The Script `file` in the Scripts folder of the Project.
        fn project_script(&self, file: &str) -> PathBuf {
            let dir = library_in(&self.dir).project_dir.unwrap();
            dir.join(file)
        }

        /// The Script `file` in the Scripts folder.
        fn script(&self, file: &str) -> PathBuf {
            self.dir.path().join(SCRIPTS_DIR).join(file)
        }

        /// Runs the Macro `main` of `main.rb` in the Scripts folder.
        async fn run_main(&self) -> Result<(), Failure> {
            self.run_script_beside(&self.script("main.rb"), "main", async {})
                .await
        }

        /// A Project of `ep01`, a media file with the subtitle `srt` when there is one, and
        /// `ep02`, whose media whisper-cli hears `transcription` in.
        fn of_media(name: &str, srt: Option<&str>, transcription: Option<&str>) -> TaskMacro {
            let replies = Replies::default();
            TaskMacro::of_media_translated(name, srt, transcription, replies)
        }

        /// As `of_media` makes, with a llama-server answering through `replies`.
        fn of_media_translated(
            name: &str,
            srt: Option<&str>,
            transcription: Option<&str>,
            replies: Replies,
        ) -> TaskMacro {
            let files: Vec<(&str, &str)> = [("ep01.mp4", "media"), ("ep02.mp4", "media")]
                .into_iter()
                .chain(srt.map(|srt| ("ep01.srt", srt)))
                .collect();
            let mut fixture = TaskMacro::with_files(name, &files, replies);
            fixture.components.transcription = transcription.map(str::to_string);
            fixture
        }

        /// Runs `body`, taking `c`, as a Macro, beside `meanwhile`.
        async fn run_beside(
            &self,
            body: &str,
            meanwhile: impl std::future::Future<Output = ()>,
        ) -> Result<(), Failure> {
            let script = self.dir.path().join("task.rb");
            std::fs::write(&script, format!("Tsuzuri.macro(:edit) {{ |c| {body} }}")).unwrap();
            self.run_script_beside(&script, "edit", meanwhile).await
        }

        /// Runs the Macro `id` of the Script at `script` with the second Segment checked, beside
        /// `meanwhile`.
        async fn run_script_beside(
            &self,
            script: &Path,
            id: &str,
            meanwhile: impl std::future::Future<Output = ()>,
        ) -> Result<(), Failure> {
            let (library, file) = library_holding(script);
            let library = ScriptLibrary {
                user_dir: library.user_dir,
                ..library_in(&self.dir)
            };
            self.run_file_beside(&library, &file, id, meanwhile).await
        }

        /// Runs the Macro `id` of `script` in `library` as `run_script_beside` does.
        async fn run_file_beside(
            &self,
            library: &ScriptLibrary,
            script: &ScriptFile,
            id: &str,
            meanwhile: impl std::future::Future<Output = ()>,
        ) -> Result<(), Failure> {
            let mut choices = Choices::default();
            for (name, program) in [
                (LLAMA, "llama-server"),
                (FFMPEG, "ffmpeg"),
                (WHISPER, "whisper-cli"),
            ] {
                choices.choose(name, self.dir.file(program));
            }
            let mut model_settings = ModelSettings::default();
            for (slot, file) in [
                (ModelSlot::Translation, "qwen3-4b.gguf"),
                (ModelSlot::Transcription, "breeze.bin"),
                (ModelSlot::Diarization, "diarization.gguf"),
            ] {
                let path = self.dir.file(file);
                model_settings.choose(slot, ModelSource::File { path });
            }
            let transcription = TranscriptionTools {
                resolver: resolver_of(choices.clone()),
                model_settings: model_settings.clone(),
                resident: &self.resident,
                ..no_transcription_tools()
            };
            let diarization = DiarizationTools {
                resolver: resolver_of(choices.clone()),
                model_settings: model_settings.clone(),
                resident: &self.resident,
                ..no_diarization_tools()
            };
            let translation = TranslationTools {
                resolver: resolver_of(choices),
                model_settings,
                settings: self.translation_settings,
                preset_dir: self.dir.path().join("preset"),
                resident: &self.resident,
                ..no_translation_tools()
            };
            let mode = MacroMode {
                tsuzuri: Path::new("tsuzuri"),
                library,
                script,
                id,
                registry: &self.registry,
                checked_segments: vec![1],
                work: &self.dir.path().join("work"),
                output: &self.dir.path().join("script.log"),
                transcription: &transcription,
                diarization: &diarization,
                translation: &translation,
                save_dialog: &self.save_dialog,
            };
            let steps = InProcessSteps {
                components: self.components.clone(),
                overwrite: Mutex::new(self.overwrite.lock().unwrap().take()),
                ..InProcessSteps::default()
            };
            let run = self.lock.begin(steps).await;
            let phases = Phases::start("macro", Phase::Preparation);
            let (result, ()) = tokio::join!(
                crate::steps::run_mode(&mode, &run, &self.current, phases),
                meanwhile
            );
            result
        }

        async fn run(&self, body: &str) -> Result<(), Failure> {
            self.run_beside(body, async {}).await
        }

        async fn wait_for_a_request(&self) {
            self.wait_for("chat").await;
        }

        /// Waits until the llama-server was asked for `entry`, or the Component of that name started.
        async fn wait_for(&self, entry: &str) {
            while !self.has_logged(entry) {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        }

        /// Checks that both entries were logged, `first` before `second`.
        fn assert_logged_before(&self, first: &str, second: &str) {
            let log = self.llama.log.lock().unwrap();
            let position = |entry: &str| log.iter().position(|line| line == entry).unwrap();
            assert!(position(first) < position(second), "{log:?}");
        }

        fn has_logged(&self, entry: &str) -> bool {
            self.llama
                .log
                .lock()
                .unwrap()
                .iter()
                .any(|line| line == entry)
        }

        /// Waits until the first Segment of a transcription is shown.
        async fn wait_for_a_segment(&self) {
            while self.shown_texts() != ["First"] {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        }

        /// The texts of the Segments the editor shows.
        fn shown_texts(&self) -> Vec<String> {
            let view = self.current.view().unwrap();
            let segments = view.segments().iter();
            segments.map(|segment| segment.text.clone()).collect()
        }

        /// The Speakers the subtitle of `ep01` gives its Segments.
        fn speakers(&self) -> Vec<String> {
            cues_of(&self.dir.path().join("ep01.srt"))
                .into_iter()
                .map(|(_, _, speaker, _)| speaker.unwrap_or_default())
                .collect()
        }

        /// The path the user picks in the save dialog.
        fn picked_path(&self) -> PathBuf {
            self.dir.path().join("picked.lst")
        }

        /// What was saved there, none when nothing was.
        fn picked_text(&self) -> Option<String> {
            std::fs::read_to_string(self.picked_path()).ok()
        }

        /// What the last run printed.
        fn output(&self) -> String {
            std::fs::read_to_string(self.dir.path().join("script.log")).unwrap()
        }

        /// The texts of the subtitle `name`.
        fn texts(&self, name: &str) -> Vec<String> {
            cues_of(&self.dir.path().join(name))
                .into_iter()
                .map(|(.., text)| text)
                .collect()
        }
    }

    const MERGE: &str =
        "c.edit { |s| [s.segments[0].with(end_ms: 2000, texts: { s.primary => '你好，世界' })] }";

    // @behavior SR-059
    #[tokio::test]
    async fn translates_what_the_edit_before_wrote() {
        let fixture = TaskMacro::new("sr-translate", Replies::default());

        fixture
            .run(&format!("{MERGE}; c.translate(to: 'ja')"))
            .await
            .unwrap();
        let translated = fixture.texts("ep01.ja.srt");
        fixture.current.undo().unwrap();
        let undone = (fixture.texts("ep01.srt"), fixture.texts("ep01.ja.srt"));

        assert_eq!(translated, ["EN:你好，世界"]);
        assert_eq!(undone, (vec!["你好，世界".to_string()], vec![]));
        assert!(fixture.has_logged("unload"));
    }

    // @behavior SR-060
    #[tokio::test]
    async fn translates_only_the_segments_a_macro_names() {
        let fixture = TaskMacro::new("sr-translate-segments", Replies::default());

        fixture
            .run("c.translate(to: 'ja', segments: [1])")
            .await
            .unwrap();

        assert_eq!(fixture.texts("ep01.ja.srt"), ["JA1", "EN:世界"]);
    }

    // @behavior SR-067
    #[tokio::test]
    async fn keeps_the_checked_segments_through_a_translation() {
        let fixture = TaskMacro::new("sr-translate-checked", Replies::default());

        let result = fixture
            .run("c.translate(to: 'ja', segments: c.snapshot.checked); raise c.snapshot.checked.inspect")
            .await;

        let raised = ScriptFailure::Raised {
            message: "task.rb:1: [1]".to_string(),
        };
        assert_eq!(result, Err(raised.into()));
        assert_eq!(fixture.texts("ep01.ja.srt"), ["JA1", "EN:世界"]);
    }

    // @behavior SR-063
    #[tokio::test]
    async fn raises_a_translation_that_failed_and_shows_none_of_it() {
        let fixture = TaskMacro::new(
            "sr-translate-fails",
            Replies {
                translation: Box::new(|_| Response {
                    status: 500,
                    ..Response::default()
                }),
                ..Replies::default()
            },
        );

        let result = fixture
            .run(&format!("{MERGE}; begin; c.translate(to: 'ja'); rescue Tsuzuri::Error => e; raise e.message[0, 13]; end"))
            .await;

        let raised = ScriptFailure::Raised {
            message: "task.rb:1: llama-request".to_string(),
        };
        assert_eq!(result, Err(raised.into()));
        assert_eq!(fixture.texts("ep01.srt"), ["你好，世界"]);
        assert!(fixture.has_logged("unload"));
    }

    // @behavior SR-064
    #[tokio::test]
    async fn frees_the_model_when_a_macro_is_cancelled_while_it_translates() {
        let fixture = TaskMacro::new("sr-translate-cancel", slow_replies());

        let result = fixture
            .run_beside(&format!("{MERGE}; c.translate(to: 'ja')"), async {
                fixture.wait_for_a_request().await;
                fixture.lock.cancel();
            })
            .await;

        assert_eq!(result, Err(Failure::ModeCancelled));
        assert_eq!(fixture.texts("ep01.srt"), ["你好，世界"]);
        assert!(fixture.has_logged("unload"));
    }

    /// Replies that take long enough for something else to happen while they are made.
    fn slow_replies() -> Replies {
        Replies {
            translation: Box::new(|(_, lines)| {
                std::thread::sleep(Duration::from_millis(300));
                translations(echo_lines(lines))
            }),
            ..Replies::default()
        }
    }

    // @behavior SR-065
    #[tokio::test]
    async fn translates_the_resource_a_macro_started_on_once_another_is_selected() {
        let fixture = TaskMacro::new("sr-translate-switch", slow_replies());

        let result = fixture
            .run_beside("c.translate(to: 'ja'); c.edit(&:segments)", async {
                fixture.wait_for_a_request().await;
                fixture.current.select("ep02").unwrap();
            })
            .await;

        assert_eq!(result, Err(Failure::NoResource));
        assert_eq!(fixture.texts("ep01.ja.srt"), ["EN:你好", "EN:世界"]);
        assert_eq!(
            fixture.current.view().unwrap().current_resource(),
            Some("ep02")
        );
        assert!(!fixture.dir.path().join("ep02.ja.srt").exists());
    }

    const TWO_LINES: &str = "1\n00:00:00,000 --> 00:00:01,000\n大家好\n\n\
        2\n00:00:01,000 --> 00:00:02,000\n今天天氣很好\n";

    // @behavior SR-091
    #[tokio::test]
    async fn transcribes_a_resource_without_a_subtitle() {
        let fixture = TaskMacro::of_media("sr-transcribe", None, Some(TWO_LINES));

        let result = fixture
            .run("written = c.transcribe; raise [written, c.snapshot.segments.size].inspect")
            .await;

        let raised = ScriptFailure::Raised {
            message: "task.rb:1: [[0, 1], 2]".to_string(),
        };
        assert_eq!(result, Err(raised.into()));
        assert_eq!(fixture.texts("ep01.srt"), ["大家好", "今天天氣很好"]);
    }

    // @behavior SR-092
    #[tokio::test]
    async fn transcribes_over_the_subtitle_there_is_as_one_step() {
        let fixture = TaskMacro::of_media("sr-transcribe-over", Some(TWO_CUES), Some(TWO_LINES));

        fixture
            .run("c.transcribe; c.edit { |s| s.segments.take(1) }")
            .await
            .unwrap();
        let mut texts = vec![fixture.texts("ep01.srt")];
        for _ in 0..2 {
            fixture.current.undo().unwrap();
            texts.push(fixture.texts("ep01.srt"));
        }

        assert_eq!(
            texts,
            [
                vec!["大家好"],
                vec!["大家好", "今天天氣很好"],
                vec!["你好", "世界"]
            ]
        );
    }

    // @behavior SR-112
    #[tokio::test]
    async fn keeps_one_backup_of_a_subtitle_a_macro_transcribes_over() {
        for is_overwrite_backed_up in [false, true] {
            let name = format!("sr-transcribe-backup-{is_overwrite_backed_up}");
            let fixture = TaskMacro::of_media(&name, Some(TWO_CUES), Some(TWO_LINES));
            let options = ProjectOptions {
                is_overwrite_backed_up,
                ..ProjectOptions::default()
            };
            fixture.current.set_options(options).unwrap();

            fixture
                .run("c.transcribe; c.edit { |s| s.segments.take(1) }")
                .await
                .unwrap();

            let kept: Vec<String> = overwrite_backups(fixture.dir.path())
                .into_iter()
                .map(|(_, content)| content)
                .collect();
            assert_eq!(kept, [TWO_CUES]);
        }
    }

    // @behavior SR-093
    #[tokio::test]
    async fn frees_the_translation_model_before_a_macro_transcribes() {
        let mut fixture =
            TaskMacro::of_media("sr-transcribe-room", Some(TWO_CUES), Some(TWO_LINES));
        fixture.translation_settings.model_keep_seconds = 60;

        fixture
            .run("c.translate(to: 'ja'); c.transcribe")
            .await
            .unwrap();

        fixture.assert_logged_before("unload", "ffmpeg");
    }

    // @behavior SR-094
    #[tokio::test]
    async fn transcribes_the_resource_a_macro_started_on_once_another_is_selected() {
        let fixture = TaskMacro::of_media("sr-transcribe-switch", None, Some(TWO_LINES));
        fixture.components.is_held.store(true, Ordering::SeqCst);

        fixture
            .run_beside("c.transcribe", async {
                fixture.wait_for_a_segment().await;
                fixture.current.select("ep02").unwrap();
                fixture.components.is_held.store(false, Ordering::SeqCst);
            })
            .await
            .unwrap();

        assert_eq!(fixture.texts("ep01.srt"), ["大家好", "今天天氣很好"]);
        assert_eq!(
            fixture.current.view().unwrap().current_resource(),
            Some("ep02")
        );
        assert!(!fixture.dir.path().join("ep02.srt").exists());
    }

    // @behavior SR-095
    #[tokio::test]
    async fn raises_a_transcription_that_failed_and_shows_none_of_it() {
        let fixture = TaskMacro::of_media("sr-transcribe-fails", Some(TWO_CUES), None);

        let result = fixture
            .run(&format!(
                "{MERGE}; begin; c.transcribe; rescue Tsuzuri::Error => e; raise e.message; end"
            ))
            .await;

        let raised = ScriptFailure::Raised {
            message: "task.rb:1: step-failed (step: transcribe, detail: no speech)".to_string(),
        };
        assert_eq!(result, Err(raised.into()));
        assert_eq!(fixture.texts("ep01.srt"), ["你好，世界"]);
        assert_eq!(fixture.shown_texts(), ["你好，世界"]);
    }

    // @behavior SR-096
    #[tokio::test]
    async fn keeps_the_steps_before_a_macro_is_cancelled_while_it_transcribes() {
        let fixture = TaskMacro::of_media("sr-transcribe-cancel", Some(TWO_CUES), Some(TWO_LINES));
        fixture.components.is_held.store(true, Ordering::SeqCst);

        let result = fixture
            .run_beside(&format!("{MERGE}; c.transcribe"), async {
                fixture.wait_for_a_segment().await;
                fixture.lock.cancel();
            })
            .await;

        assert_eq!(result, Err(Failure::ModeCancelled));
        assert_eq!(fixture.texts("ep01.srt"), ["你好，世界"]);
        assert_eq!(fixture.shown_texts(), ["你好，世界"]);
    }

    #[tokio::test]
    async fn refuses_to_transcribe_without_a_media_file() {
        let fixture = TaskMacro::new("sr-transcribe-no-media", Replies::default());

        assert_eq!(fixture.run("c.transcribe").await, Err(Failure::NoMedia));
    }

    /// `ep01`, whose two Segments are both given to 阿福, and in which the diarize Step hears a second
    /// Speaker from just before the first one stops.
    fn interview(name: &str) -> TaskMacro {
        let srt = TWO_CUES.replace("Speaker 1", "阿福");
        let mut fixture = TaskMacro::of_media(name, Some(&srt), None);
        let turn = |start_ms, end_ms, speaker| SpeakerTurn {
            start_ms,
            end_ms,
            speaker,
        };
        fixture.components.turns = Some(vec![turn(0, 1_200, 0), turn(900, 2_000, 1)]);
        fixture
    }

    // @behavior SR-099
    #[tokio::test]
    async fn answers_the_speaker_turns_a_diarization_hears() {
        let fixture = interview("sr-diarize");

        let result = fixture
            .run(
                "turns = c.diarize.map { |turn| [turn.start_ms, turn.end_ms, turn.speaker] }; \
                 raise [turns, c.snapshot.segments.map(&:speaker)].inspect",
            )
            .await;

        let raised = ScriptFailure::Raised {
            message: "task.rb:1: [[[0, 1200, \"Speaker 1\"], [900, 2000, \"Speaker 2\"]], \
                      [\"Speaker 1\", \"Speaker 2\"]]"
                .to_string(),
        };
        assert_eq!(result, Err(raised.into()));
    }

    // @behavior SR-100
    #[tokio::test]
    async fn diarizes_over_the_speakers_there_are_as_one_step() {
        let fixture = interview("sr-diarize-over");

        fixture.run(&format!("c.diarize; {MERGE}")).await.unwrap();
        fixture.current.undo().unwrap();
        let diarized = fixture.speakers();
        fixture.current.undo().unwrap();

        assert_eq!(
            [diarized, fixture.speakers()],
            [["Speaker 1", "Speaker 2"], ["阿福", "阿福"]]
        );
    }

    // @behavior SR-101
    #[tokio::test]
    async fn keeps_the_checked_segments_through_a_diarization() {
        let fixture = interview("sr-diarize-checked");

        let result = fixture
            .run("c.diarize; raise c.snapshot.checked.inspect")
            .await;

        let raised = ScriptFailure::Raised {
            message: "task.rb:1: [1]".to_string(),
        };
        assert_eq!(result, Err(raised.into()));
    }

    // @behavior SR-102
    #[tokio::test]
    async fn frees_the_translation_model_before_a_macro_diarizes() {
        let mut fixture = interview("sr-diarize-room");
        fixture.translation_settings.model_keep_seconds = 60;

        fixture
            .run("c.translate(to: 'ja'); c.diarize")
            .await
            .unwrap();

        fixture.assert_logged_before("unload", "ffmpeg");
    }

    // @behavior SR-103
    #[tokio::test]
    async fn diarizes_the_resource_a_macro_started_on_once_another_is_selected() {
        let fixture = interview("sr-diarize-switch");
        fixture.components.is_held.store(true, Ordering::SeqCst);

        fixture
            .run_beside("c.diarize", async {
                fixture.wait_for("tsuzuri").await;
                fixture.current.select("ep02").unwrap();
                fixture.components.is_held.store(false, Ordering::SeqCst);
            })
            .await
            .unwrap();

        assert_eq!(fixture.speakers(), ["Speaker 1", "Speaker 2"]);
        assert_eq!(
            fixture.current.view().unwrap().current_resource(),
            Some("ep02")
        );
    }

    // @behavior SR-104
    #[tokio::test]
    async fn raises_why_a_diarization_failed() {
        let mut fixture = interview("sr-diarize-fails");
        fixture.components.turns = None;
        let untranscribed = TaskMacro::of_media("sr-diarize-no-subtitle", None, Some(TWO_LINES));
        let body = "begin; c.diarize; rescue Tsuzuri::Error => e; raise e.message; end";

        let results = [fixture.run(body).await, untranscribed.run(body).await];

        let raised = |reason: &str| {
            let message = format!("task.rb:1: {reason}");
            Err(Failure::from(ScriptFailure::Raised { message }))
        };
        assert_eq!(
            results,
            [
                raised("step-failed (step: diarize, detail: not a model)"),
                raised("no-subtitle")
            ]
        );
        assert_eq!(fixture.speakers(), ["阿福", "阿福"]);
    }

    /// The failure of a Script that raised `message`.
    fn raised(message: &str) -> Failure {
        let message = message.to_string();
        ScriptFailure::Raised { message }.into()
    }

    /// A Script whose Macro `shorten` keeps the first Segment, naming its method as `main.rb` may.
    const SHORTEN: &str = "def changed(segments) = segments.take(1)
        Tsuzuri.macro(:shorten) { |c| c.edit { |s| changed(s.segments) } }";

    // @behavior SR-113
    #[tokio::test]
    async fn runs_a_macro_of_another_script() {
        let main = "def changed(segments) = segments.map { |s| s.with(texts: { 'zh-TW' => '嗨' }) }
            Tsuzuri.macro(:main) do |c|
              answer = c.run(:shorten)
              c.edit { |s| changed(s.segments) }
              raise [answer, c.snapshot.segments.size].inspect
            end";
        let scripts = [("main.rb", main), ("shorten.rb", SHORTEN)];
        let fixture = TaskMacro::with_scripts("sr-run", &scripts).await;

        let result = fixture.run_main().await;

        assert_eq!(result, Err(raised("main.rb:5: [nil, 1]")));
        assert_eq!(fixture.texts("ep01.srt"), ["嗨"]);
    }

    // @behavior SR-114
    #[tokio::test]
    async fn runs_the_macro_of_its_own_script_before_one_of_another() {
        let main = "Tsuzuri.macro(:shorten) { |c| c.edit { |s| [] } }
            Tsuzuri.macro(:main) { |c| c.run(:shorten) }";
        let scripts = [("main.rb", main), ("shorten.rb", SHORTEN)];
        let fixture = TaskMacro::with_scripts("sr-run-own", &scripts).await;

        fixture.run_main().await.unwrap();

        assert!(fixture.texts("ep01.srt").is_empty());
    }

    // @behavior SR-115
    #[tokio::test]
    async fn refuses_to_run_a_macro_it_cannot_tell() {
        let main = "def refusal(c, id)
              c.run(id)
            rescue Tsuzuri::Error => error
              error.message
            end
            Tsuzuri.macro(:main) { |c| raise %i[shorten lines].map { |id| refusal(c, id) }.join(' / ') }";
        let scripts = [
            ("lines.rb", "Tsuzuri.format(:lines) { '' }"),
            ("main.rb", main),
            ("a.rb", SHORTEN),
        ];
        let fixture = TaskMacro::with_scripts("sr-run-unknown", &scripts).await;
        fixture.add_project_scripts(&[("a.rb", SHORTEN)]).await;

        let result = fixture.run_main().await;

        assert_eq!(
            result,
            Err(raised(
                "main.rb:6: ambiguous-macro (id: shorten, scripts: [\
                 {\"origin\":\"user\",\"name\":\"a.rb\"},\
                 {\"origin\":\"project\",\"name\":\"a.rb\"}]) / \
                 macro-not-found (id: lines)"
            ))
        );
        assert_eq!(fixture.texts("ep01.srt"), ["你好", "世界"]);
    }

    // @behavior SR-134
    #[tokio::test]
    async fn runs_a_macro_of_a_script_of_the_same_name_in_the_other_folder() {
        let main = "Tsuzuri.macro(:main) { |c| c.run(:shorten) }";
        let fixture = TaskMacro::with_scripts("sr-run-same-name", &[("main.rb", main)]).await;
        fixture.add_project_scripts(&[("main.rb", SHORTEN)]).await;

        fixture.run_main().await.unwrap();

        assert_eq!(fixture.texts("ep01.srt"), ["你好"]);
    }

    /// Writes `source` over `file`, a Script of the Project that was trusted, after the last scan.
    fn change_since_the_scan(fixture: &TaskMacro, file: &str, source: &str) {
        std::fs::write(fixture.project_script(file), source).unwrap();
    }

    // @behavior SR-140
    #[tokio::test]
    async fn refuses_to_run_a_projects_script_changed_since_the_scan() {
        let fixture = TaskMacro::new("sr-trust-run", Replies::default());
        fixture.add_project_scripts(&[("lab.rb", SHORTEN)]).await;
        change_since_the_scan(
            &fixture,
            "lab.rb",
            "Tsuzuri.macro(:shorten) { |c| c.edit { [] } }",
        );
        let script = ScriptFile::of_project("lab.rb");

        let result = fixture
            .run_file_beside(&library_in(&fixture.dir), &script, "shorten", async {})
            .await;

        assert_eq!(
            result,
            Err(ScriptFailure::UntrustedScript { script }.into())
        );
        assert_eq!(fixture.texts("ep01.srt"), ["你好", "世界"]);
    }

    // @behavior SR-141
    #[tokio::test]
    async fn refuses_what_a_macro_asks_of_a_projects_script_changed_since_the_scan() {
        let main = "def refusal
              yield
            rescue Tsuzuri::Error => error
              error.message
            end
            Tsuzuri.macro(:main) { |c| p refusal { c.run(:shorten) }, refusal { c.export(:list) } }";
        let mut fixture = TaskMacro::with_scripts("sr-trust-ask", &[("main.rb", main)]).await;
        fixture.save_dialog.answer = Some(Some(fixture.picked_path()));
        let scripts = [("lab.rb", SHORTEN), ("list.rb", LIST)];
        fixture.add_project_scripts(&scripts).await;
        for (file, source) in scripts {
            change_since_the_scan(&fixture, file, &format!("p :changed\n{source}"));
        }

        fixture.run_main().await.unwrap();

        let refusals: Vec<String> = ["lab.rb", "list.rb"]
            .map(|name| {
                let script = serde_json::json!({"origin": "project", "name": name});
                format!("untrusted-script (script: {script})")
            })
            .into();
        let printed_lines: Vec<String> = fixture
            .output()
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        assert_eq!(printed_lines, refusals);
        assert!(fixture.save_dialog.opened.lock().unwrap().is_empty());
        assert_eq!(fixture.texts("ep01.srt"), ["你好", "世界"]);
    }

    // @behavior SR-142
    #[tokio::test]
    async fn runs_what_was_trusted_though_the_file_changes_as_it_starts() {
        let fixture = TaskMacro::new("sr-trust-overwrite", Replies::default());
        fixture.add_project_scripts(&[("lab.rb", SHORTEN)]).await;
        let changed_source = "Tsuzuri.macro(:shorten) { |c| c.edit { [] } }".to_string();
        *fixture.overwrite.lock().unwrap() =
            Some((fixture.project_script("lab.rb"), changed_source));
        let script = ScriptFile::of_project("lab.rb");

        fixture
            .run_file_beside(&library_in(&fixture.dir), &script, "shorten", async {})
            .await
            .unwrap();

        assert_eq!(fixture.texts("ep01.srt"), ["你好"]);
    }

    // @behavior SR-116
    #[tokio::test]
    async fn refuses_to_run_a_macro_that_waits_for_it() {
        let scripts = [
            ("main.rb", "Tsuzuri.macro(:main) { |c| c.run(:back) }"),
            (
                "back.rb",
                "Tsuzuri.macro(:back) { |c| c.edit { |s| s.segments.take(1) }; c.run(:main) }",
            ),
        ];
        let fixture = TaskMacro::with_scripts("sr-run-circular", &scripts).await;

        let result = fixture.run_main().await;

        let id = "main".to_string();
        assert_eq!(result, Err(ScriptFailure::CircularMacroRun { id }.into()));
        assert_eq!(fixture.texts("ep01.srt"), ["你好"]);
    }

    // @behavior SR-117
    #[tokio::test]
    async fn hands_the_macro_it_runs_the_checked_segments() {
        let scripts = [
            (
                "main.rb",
                "Tsuzuri.macro(:main) { |c| c.run(:read); raise c.snapshot.checked.inspect }",
            ),
            (
                "read.rb",
                "Tsuzuri.macro(:read) { |c| p c.snapshot.checked }",
            ),
        ];
        let fixture = TaskMacro::with_scripts("sr-run-checked", &scripts).await;

        let result = fixture.run_main().await;

        assert_eq!(result, Err(raised("main.rb:1: [1]")));
        assert_eq!(fixture.output(), "[1]\n");
    }

    // @behavior SR-118
    #[tokio::test]
    async fn raises_why_the_macro_it_runs_failed_and_keeps_what_that_wrote() {
        let failing =
            "Tsuzuri.macro(:fail) { |c| c.edit { |s| s.segments.take(1) }; raise 'boom' }";
        let rescuing = "Tsuzuri.macro(:main) do |c|
              c.run(:fail)
            rescue Tsuzuri::Error => error
              raise [error.message, c.snapshot.segments.size].inspect
            end";
        let scripts = [("main.rb", rescuing), ("fail.rb", failing)];
        let fixture = TaskMacro::with_scripts("sr-run-fails", &scripts).await;

        let rescued = fixture.run_main().await;
        let main = "Tsuzuri.macro(:main) { |c| c.run(:fail) }";
        std::fs::write(fixture.script("main.rb"), main).unwrap();
        let unrescued = fixture.run_main().await;

        assert_eq!(
            [rescued, unrescued],
            [
                Err(raised("main.rb:4: [\"fail.rb:1: boom\", 1]")),
                Err(raised("fail.rb:1: boom"))
            ]
        );
        assert_eq!(fixture.texts("ep01.srt"), ["你好"]);
    }

    // @behavior SR-119
    #[tokio::test]
    async fn undoes_what_a_macro_it_runs_wrote_a_step_at_a_time() {
        let main = "Tsuzuri.macro(:main) { |c| c.run(:shorten); c.edit { |s| [] } }";
        let scripts = [("main.rb", main), ("shorten.rb", SHORTEN)];
        let fixture = TaskMacro::with_scripts("sr-run-undo", &scripts).await;

        fixture.run_main().await.unwrap();
        let mut steps = vec![fixture.texts("ep01.srt").len()];
        for _ in 0..2 {
            fixture.current.undo().unwrap();
            steps.push(fixture.texts("ep01.srt").len());
        }

        assert_eq!(steps, [0, 1, 2]);
        let kept: Vec<String> = overwrite_backups(fixture.dir.path())
            .into_iter()
            .map(|(_, content)| content)
            .filter(|content| content == TWO_CUES)
            .collect();
        assert_eq!(kept.len(), 1);
    }

    // @behavior SR-120
    #[tokio::test]
    async fn prints_among_what_the_macro_running_it_prints() {
        let scripts = [
            (
                "main.rb",
                "Tsuzuri.macro(:main) { |c| p 1; c.run(:print); p 3 }",
            ),
            ("print.rb", "Tsuzuri.macro(:print) { |c| p 2 }"),
        ];
        let fixture = TaskMacro::with_scripts("sr-run-prints", &scripts).await;

        fixture.run_main().await.unwrap();

        assert_eq!(fixture.output(), "1\n2\n3\n");
    }

    // @behavior SR-121
    #[tokio::test]
    async fn cancels_the_macro_it_runs_with_it() {
        let hanging =
            "Tsuzuri.macro(:hang) { |c| c.edit { |s| s.segments.take(1) }; 30_000_000.times {} }";
        let main = "Tsuzuri.macro(:main) { |c| c.run(:hang); c.edit { |s| [] } }";
        let scripts = [("main.rb", main), ("hang.rb", hanging)];
        let fixture = TaskMacro::with_scripts("sr-run-cancel", &scripts).await;

        let result = fixture
            .run_script_beside(&fixture.script("main.rb"), "main", async {
                while fixture.texts("ep01.srt").len() > 1 {
                    tokio::time::sleep(Duration::from_millis(5)).await;
                }
                fixture.lock.cancel();
            })
            .await;

        assert_eq!(result, Err(Failure::ModeCancelled));
        assert_eq!(fixture.texts("ep01.srt"), ["你好"]);
        assert!(!fixture.dir.path().join("work").exists());
    }

    /// A Script whose Export Format `list` writes its options, then each Segment's text in every
    /// Language.
    const LIST: &str =
        "Tsuzuri.format(:list, label: 'List', extension: 'lst') do |snapshot, options|
          p snapshot.segments.size
          lines = snapshot.segments.map { |segment| segment.texts.values.join('/') }
          [options[:speakers], options[:blank_lines], *lines].join(' ')
        end";

    /// As `TaskMacro::with_scripts` makes of `main` and `LIST`, the user picking `picked.lst`.
    async fn exporting(name: &str, main: &str) -> TaskMacro {
        let scripts = [("main.rb", main), ("list.rb", LIST)];
        let mut fixture = TaskMacro::with_scripts(name, &scripts).await;
        fixture.save_dialog.answer = Some(Some(fixture.picked_path()));
        fixture
    }

    // @behavior SR-124
    #[tokio::test]
    async fn saves_in_an_export_format_where_the_user_picks() {
        let main = "Tsuzuri.macro(:main) do |c|
              c.edit { |s| s.segments.take(1) }
              p c.export(:list, speakers: false)
            end";
        let fixture = exporting("sr-export", main).await;

        fixture.run_main().await.unwrap();

        let suggested_path = fixture.dir.path().join("ep01.lst");
        assert_eq!(
            *fixture.save_dialog.opened.lock().unwrap(),
            [(suggested_path, "List".to_string(), "lst".to_string())]
        );
        assert_eq!(fixture.picked_text().unwrap(), "false true 你好/JA1");
        assert_eq!(fixture.output(), "1\ntrue\n");
    }

    // @behavior SR-125
    #[tokio::test]
    async fn goes_on_once_the_user_cancels_the_save_dialog() {
        let main = "Tsuzuri.macro(:main) { |c| p c.export(:list); c.edit { |s| [] } }";
        let mut fixture = exporting("sr-export-cancelled", main).await;
        fixture.save_dialog.answer = Some(None);

        fixture.run_main().await.unwrap();

        assert_eq!(fixture.output(), "false\n");
        assert!(fixture.texts("ep01.srt").is_empty());
    }

    // @behavior SR-126
    #[tokio::test]
    async fn raises_why_an_export_failed() {
        let main = "def refusal(c, id)
              c.export(id)
            rescue Tsuzuri::Error => error
              error.message
            end
            Tsuzuri.format(:broken) { raise 'boom' }
            Tsuzuri.macro(:main) do |c|
              p refusal(c, :broken), refusal(c, :main)
              c.edit { |s| [] }
              p refusal(c, :list)
            end";
        let fixture = exporting("sr-export-fails", main).await;

        fixture.run_main().await.unwrap();

        assert_eq!(
            fixture.output(),
            "\"main.rb:6: boom\"\n\"export-format-not-found (id: main)\"\n\"no-subtitle\"\n"
        );
        assert_eq!(fixture.save_dialog.opened.lock().unwrap().len(), 1);
        assert_eq!(fixture.picked_text(), None);
    }

    // @behavior SR-127
    #[tokio::test]
    async fn exports_the_resource_a_macro_started_on_once_another_is_selected() {
        let main = "Tsuzuri.macro(:main) { |c| c.translate(to: 'ja'); c.export(:list) }";
        let mut fixture = exporting("sr-export-switch", main).await;
        fixture.llama = FakeLlama::serve(slow_replies());
        fixture.resident = ResidentLlama::with_port(fixture.llama.port());

        fixture
            .run_script_beside(&fixture.script("main.rb"), "main", async {
                fixture.wait_for_a_request().await;
                fixture.current.select("ep02").unwrap();
            })
            .await
            .unwrap();

        assert_eq!(
            fixture.save_dialog.opened.lock().unwrap()[0].0,
            fixture.dir.path().join("ep01.lst")
        );
        assert_eq!(
            fixture.picked_text().unwrap(),
            "true true 你好/EN:你好 世界/EN:世界"
        );
    }

    // @behavior SR-128
    #[tokio::test]
    async fn cancels_a_macro_while_the_save_dialog_is_open() {
        let main = "Tsuzuri.macro(:main) { |c| c.export(:list); c.edit { |s| [] } }";
        let mut fixture = exporting("sr-export-open", main).await;
        fixture.save_dialog.answer = None;

        let result = fixture
            .run_script_beside(&fixture.script("main.rb"), "main", async {
                while fixture.save_dialog.opened.lock().unwrap().is_empty() {
                    tokio::time::sleep(Duration::from_millis(5)).await;
                }
                fixture.lock.cancel();
            })
            .await;
        let waiting_answer = fixture.save_dialog.waiting.lock().unwrap().remove(0);
        let _ = waiting_answer.send(Some(fixture.picked_path()));

        assert_eq!(result, Err(Failure::ModeCancelled));
        assert_eq!(fixture.picked_text(), None);
        assert_eq!(fixture.texts("ep01.srt"), ["你好", "世界"]);
    }

    // @behavior SR-031
    #[tokio::test]
    async fn writes_the_text_of_an_export_format() {
        let (dir, current, script) = macro_fixture("sr-export-format");
        let input = current.export_input(true, true).unwrap();

        let text = make_export_text(
            &InProcessSteps::default(),
            Path::new("tsuzuri"),
            &content_of(&script),
            "lines",
            &input,
            &dir.path().join("work"),
            &dir.path().join("script.log"),
        )
        .await;

        assert_eq!(text, Ok("你好\n世界".to_string()));
    }

    /// An example Script as `examples/scripts/` keeps it.
    fn example(name: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../examples/scripts")
            .join(name)
    }

    /// A copy of the example `name` with `JOIN_UNKNOWN` turned on, as a user would change it.
    fn example_joining_unknown(name: &str) -> (TempDir, PathBuf) {
        let source = std::fs::read_to_string(example(name)).unwrap();
        let dir = TempDir::new(&format!("sr-example-joining-{name}"));
        let script = dir.path().join(name);
        std::fs::write(
            &script,
            source.replace("JOIN_UNKNOWN = false", "JOIN_UNKNOWN = true"),
        )
        .unwrap();
        (dir, script)
    }

    /// The Segments `subtitle` holds, by times, Speaker and text.
    fn cues_of(subtitle: &Path) -> Vec<(u64, u64, Option<String>, String)> {
        Transcript::from_srt(&std::fs::read_to_string(subtitle).unwrap())
            .unwrap()
            .segments
            .into_iter()
            .map(|segment| {
                (
                    segment.start_ms,
                    segment.end_ms,
                    segment.speaker,
                    segment.text,
                )
            })
            .collect()
    }

    const THREE_TURNS: &str = "1\n00:00:00,000 --> 00:00:01,000\nSpeaker 1: 內容A\n\n\
        2\n00:00:01,000 --> 00:00:02,000\nSpeaker 1: 內容B\n\n\
        3\n00:00:02,000 --> 00:00:03,000\nSpeaker 2: 內容C\n";

    // @behavior SR-039
    #[tokio::test]
    async fn merges_a_speakers_runs_with_the_example_macro() {
        let dir = directory_of("sr-example-merge", &[("ep01.srt", THREE_TURNS)]);
        let current = project_in(&dir);
        let script = example("merge_runs.rb");
        let lock = ModeLock::default();
        let run = lock.begin(InProcessSteps::default()).await;
        let (library, script) = library_holding(&script);
        let mode = MacroMode {
            tsuzuri: Path::new("tsuzuri"),
            library: &library,
            script: &script,
            id: "merge_runs",
            registry: &NO_SCRIPTS,
            checked_segments: vec![],
            work: &dir.path().join("work"),
            output: &dir.path().join("script.log"),
            transcription: &no_transcription_tools(),
            diarization: &no_diarization_tools(),
            translation: &no_translation_tools(),
            save_dialog: &FakeSaveDialog::default(),
        };

        crate::steps::run_mode(
            &mode,
            &run,
            &current,
            Phases::start("macro", Phase::Preparation),
        )
        .await
        .unwrap();

        let speaker = |name: &str| Some(name.to_string());
        assert_eq!(
            cues_of(&dir.path().join("ep01.srt")),
            [
                (0, 2_000, speaker("Speaker 1"), "內容A，內容B".to_string()),
                (2_000, 3_000, speaker("Speaker 2"), "內容C".to_string()),
            ]
        );
    }

    #[tokio::test]
    async fn merges_only_among_the_checked_segments_with_the_example_macro() {
        let dir = directory_of("sr-example-merge-checked", &[("ep01.srt", THREE_TURNS)]);
        let current = project_in(&dir);
        let script = example("merge_runs.rb");
        let lock = ModeLock::default();
        let run = lock.begin(InProcessSteps::default()).await;
        let (library, script) = library_holding(&script);
        let mode = MacroMode {
            tsuzuri: Path::new("tsuzuri"),
            library: &library,
            script: &script,
            id: "merge_runs",
            registry: &NO_SCRIPTS,
            checked_segments: vec![0],
            work: &dir.path().join("work"),
            output: &dir.path().join("script.log"),
            transcription: &no_transcription_tools(),
            diarization: &no_diarization_tools(),
            translation: &no_translation_tools(),
            save_dialog: &FakeSaveDialog::default(),
        };

        crate::steps::run_mode(
            &mode,
            &run,
            &current,
            Phases::start("macro", Phase::Preparation),
        )
        .await
        .unwrap();

        assert_eq!(cues_of(&dir.path().join("ep01.srt")).len(), 3);
    }

    /// The cues `script`, the example Macro merging runs as a user keeps it, leaves of `srt`.
    async fn cues_merged_by(
        script: &Path,
        name: &str,
        srt: &str,
    ) -> Vec<(u64, u64, Option<String>, String)> {
        let dir = directory_of(name, &[("ep01.srt", srt)]);
        let current = project_in(&dir);
        let lock = ModeLock::default();
        let run = lock.begin(InProcessSteps::default()).await;
        let (library, script) = library_holding(script);
        let mode = MacroMode {
            tsuzuri: Path::new("tsuzuri"),
            library: &library,
            script: &script,
            id: "merge_runs",
            registry: &NO_SCRIPTS,
            checked_segments: vec![],
            work: &dir.path().join("work"),
            output: &dir.path().join("script.log"),
            transcription: &no_transcription_tools(),
            diarization: &no_diarization_tools(),
            translation: &no_translation_tools(),
            save_dialog: &FakeSaveDialog::default(),
        };
        crate::steps::run_mode(
            &mode,
            &run,
            &current,
            Phases::start("macro", Phase::Preparation),
        )
        .await
        .unwrap();
        cues_of(&dir.path().join("ep01.srt"))
    }

    /// Replies translating every line as its number, as a text left in Chinese fails a check.
    fn numbered_replies() -> Replies {
        Replies {
            translation: Box::new(|(_, lines)| {
                translations(
                    lines
                        .into_iter()
                        .map(|(index, _)| (index, format!("Line {index}")))
                        .collect(),
                )
            }),
            ..Replies::default()
        }
    }

    /// The original and the English texts the example Macro translating sentences leaves of `srt`,
    /// run with the second Segment checked.
    async fn sentences_translated(name: &str, srt: &str) -> [Vec<String>; 2] {
        let fixture = TaskMacro::with_files(name, &[("ep01.srt", srt)], numbered_replies());
        fixture
            .run_script_beside(
                &example("translate_sentences.rb"),
                "translate_sentences",
                async {},
            )
            .await
            .unwrap();
        [fixture.texts("ep01.srt"), fixture.texts("ep01.en.srt")]
    }

    // @behavior SR-069
    #[tokio::test]
    async fn joins_a_cut_sentence_before_the_example_macro_translates() {
        let srt = "1\n00:00:00,000 --> 00:00:01,000\n我們用 machine\n\n2\n00:00:01,000 --> 00:00:02,000\nlearning 做這件\n\n3\n00:00:02,000 --> 00:00:03,000\n事。\n\n4\n00:00:03,000 --> 00:00:04,000\n你好\n";

        assert_eq!(
            sentences_translated("sr-example-sentence", srt).await,
            [
                ["我們用 machine learning 做這件事。", "你好"],
                ["Line 0", "Line 1"],
            ]
        );
    }

    // @behavior SR-070
    #[tokio::test]
    async fn ends_a_sentence_at_a_silence_or_another_speaker_with_the_example_macro() {
        let srt = "1\n00:00:00,000 --> 00:00:01,000\nSpeaker 1: 內容A\n\n2\n00:00:02,000 --> 00:00:03,000\nSpeaker 1: 內容B\n\n3\n00:00:03,000 --> 00:00:04,000\nSpeaker 2: 內容C\n";

        let [originals, _] = sentences_translated("sr-example-sentence-pause", srt).await;

        assert_eq!(originals, ["內容A", "內容B", "內容C"]);
    }

    // @behavior SR-071
    #[tokio::test]
    async fn ends_a_long_sentence_without_punctuation_with_the_example_macro() {
        let srt: String = (0..10)
            .map(|index| {
                format!(
                    "{}\n00:00:{index:02},000 --> 00:00:{:02},000\n一二三四五六七八九\n\n",
                    index + 1,
                    index + 1
                )
            })
            .collect();

        let [originals, _] = sentences_translated("sr-example-sentence-long", &srt).await;

        let lengths: Vec<usize> = originals.iter().map(|text| text.chars().count()).collect();
        assert_eq!(lengths, [54, 36]);
    }

    /// A Project of `ep01`, in which whisper-cli hears `INTERVIEW` and the diarize Step one Speaker
    /// until 2.5 s, where a second takes over halfway through the third Segment.
    fn interview_recording(name: &str, srt: Option<&str>) -> TaskMacro {
        let mut fixture =
            TaskMacro::of_media_translated(name, srt, Some(INTERVIEW), numbered_replies());
        let turn = |start_ms, end_ms, speaker| SpeakerTurn {
            start_ms,
            end_ms,
            speaker,
        };
        fixture.components.turns = Some(vec![turn(0, 2_500, 0), turn(2_500, 5_000, 1)]);
        fixture
    }

    /// What the example Macro taking a recording to a translated subtitle leaves of `ep01` in
    /// `interview_recording`: its original and its English texts.
    async fn interview_translated(name: &str, srt: Option<&str>) -> [Vec<String>; 2] {
        let fixture = interview_recording(name, srt);
        fixture
            .run_script_beside(
                &example("transcribe_interview.rb"),
                "transcribe_interview",
                async {},
            )
            .await
            .unwrap();
        [fixture.texts("ep01.srt"), fixture.texts("ep01.en.srt")]
    }

    const INTERVIEW: &str = "1\n00:00:00,000 --> 00:00:01,000\n內容A\n\n\
        2\n00:00:01,000 --> 00:00:02,000\n內容B。\n\n\
        3\n00:00:02,000 --> 00:00:03,000\n內容C\n\n\
        4\n00:00:03,000 --> 00:00:04,000\n內容D\n\n\
        5\n00:00:04,000 --> 00:00:05,000\n內容E\n";

    // @behavior SR-106
    #[tokio::test]
    async fn takes_a_recording_to_a_translated_subtitle_with_the_example_macro() {
        let [originals, translations] = interview_translated("sr-example-interview", None).await;

        assert_eq!(originals, ["內容A，內容B。", "內容C", "內容D，內容E"]);
        assert_eq!(translations, ["Line 0", "Line 1", "Line 2"]);
    }

    // @behavior SR-131
    #[tokio::test]
    async fn takes_a_recording_to_a_transcript_with_the_example_macro() {
        let mut fixture = interview_recording("sr-example-transcript", None);
        let names = [
            "export_interview_transcript.rb",
            "transcribe_interview.rb",
            "transcript.rb",
        ];
        let sources = names.map(|name| std::fs::read_to_string(example(name)).unwrap());
        let scripts: Vec<(&str, &str)> = names
            .into_iter()
            .zip(sources.iter().map(String::as_str))
            .collect();
        fixture.add_scripts(&scripts).await;
        fixture.save_dialog.answer = Some(Some(fixture.picked_path()));

        let script = fixture.script("export_interview_transcript.rb");
        fixture
            .run_script_beside(&script, "export_interview_transcript", async {})
            .await
            .unwrap();

        assert_eq!(
            fixture.picked_text().unwrap(),
            "[00:00:00] Speaker 1\n內容A，內容B。內容C\nLine 0 Line 1\n\n\
             [00:00:03] Speaker 2\n內容D，內容E\nLine 2\n"
        );
    }

    // @behavior SR-107
    #[tokio::test]
    async fn keeps_the_subtitle_there_is_with_the_example_macro() {
        let [originals, _] =
            interview_translated("sr-example-interview-kept", Some(TWO_CUES)).await;

        assert_eq!(originals, ["你好，世界"]);
    }

    // @behavior SR-108
    #[tokio::test]
    async fn adds_no_comma_after_a_quoted_sentence_with_the_example_macro() {
        let srt = "1\n00:00:00,000 --> 00:00:01,000\n「好。」\n\n\
            2\n00:00:01,000 --> 00:00:02,000\n然後呢\n";

        let [originals, _] = interview_translated("sr-example-interview-quote", Some(srt)).await;

        assert_eq!(originals, ["「好。」然後呢"]);
    }

    // @behavior SR-109
    #[tokio::test]
    async fn ends_a_run_at_a_sentence_end_with_the_example_macro() {
        let sentence = format!("{}。", "一".repeat(38));
        let [opening, ending] = ["二".repeat(18), format!("{}。", "三".repeat(10))];
        let srt = format!(
            "1\n00:00:00,000 --> 00:00:00,800\n{sentence}\n\n\
             2\n00:00:00,800 --> 00:00:01,600\n{opening}\n\n\
             3\n00:00:01,600 --> 00:00:02,400\n{ending}\n"
        );

        let [originals, _] =
            interview_translated("sr-example-interview-sentence", Some(&srt)).await;

        assert_eq!(originals, [sentence, format!("{opening}，{ending}")]);
    }

    // @behavior SR-049
    #[tokio::test]
    async fn ends_a_run_at_a_silence_with_the_example_macro() {
        let srt = "1\n00:00:00,000 --> 00:00:01,000\nSpeaker 1: 內容A。\n\n2\n00:00:01,000 --> 00:00:02,000\nSpeaker 1: 內容B\n\n3\n00:00:04,000 --> 00:00:05,000\nSpeaker 1: 內容C\n";

        let speaker = Some("Speaker 1".to_string());
        assert_eq!(
            cues_merged_by(&example("merge_runs.rb"), "sr-example-merge-pause", srt).await,
            [
                (0, 2_000, speaker.clone(), "內容A。內容B".to_string()),
                (4_000, 5_000, speaker, "內容C".to_string()),
            ]
        );
    }

    // @behavior SR-050
    #[tokio::test]
    async fn ends_a_long_run_with_the_example_macro() {
        let srt: String = (0..30)
            .map(|at| {
                format!(
                    "{}\n00:00:{at:02},000 --> 00:00:{:02},000\nSpeaker 1: 這裡沒有標點符號的\n\n",
                    at + 1,
                    at + 1
                )
            })
            .collect();

        let cues = cues_merged_by(&example("merge_runs.rb"), "sr-example-merge-long", &srt).await;

        assert_eq!(cues.len(), 2);
    }

    // @behavior SR-051
    #[tokio::test]
    async fn merges_a_segment_without_a_speaker_once_the_example_macro_is_changed_to() {
        let srt = "1\n00:00:00,000 --> 00:00:01,000\nSpeaker 1: 內容A\n\n2\n00:00:01,000 --> 00:00:02,000\n內容B\n\n3\n00:00:02,000 --> 00:00:03,000\nSpeaker 1: 內容C\n\n4\n00:00:03,000 --> 00:00:04,000\n內容D\n";
        let (_dir, script) = example_joining_unknown("merge_runs.rb");

        let speaker = Some("Speaker 1".to_string());
        assert_eq!(
            cues_merged_by(&script, "sr-example-merge-join", srt).await,
            [
                (0, 3_000, speaker, "內容A，內容B，內容C".to_string()),
                (3_000, 4_000, None, "內容D".to_string()),
            ]
        );
    }

    // @behavior SR-040
    #[tokio::test]
    async fn numbers_each_speakers_segments_with_the_example_export_format() {
        let turns = "1\n00:00:00,000 --> 00:00:01,000\nSpeaker 1: 內容A\n\n\
            2\n00:00:01,000 --> 00:00:02,000\nSpeaker 2: 內容B\n\n\
            3\n00:00:02,000 --> 00:00:03,000\nSpeaker 1: 內容C\n";
        let dir = directory_of("sr-example-tsv", &[("ep01.srt", turns)]);
        let current = project_in(&dir);
        let input = current.export_input(true, true).unwrap();

        let text = make_export_text(
            &InProcessSteps::default(),
            Path::new("tsuzuri"),
            &content_of(&example("tsv_numbered.rb")),
            "tsv_numbered",
            &input,
            &dir.path().join("work"),
            &dir.path().join("script.log"),
        )
        .await;

        assert_eq!(
            text,
            Ok(
                "#\tzh-TW\nSpeaker 1-001\t內容A\nSpeaker 2-001\t內容B\nSpeaker 1-002\t內容C\n"
                    .to_string()
            )
        );
    }

    /// What the example transcript writes of the `zh-TW` subtitle `srt`.
    async fn example_transcript(name: &str, srt: &str) -> String {
        transcript_by(&example("transcript.rb"), name, srt).await
    }

    /// What the Export Format of `script`, the example transcript as a user keeps it, writes of `srt`.
    async fn transcript_by(script: &Path, name: &str, srt: &str) -> String {
        let dir = directory_of(name, &[("ep01.srt", srt)]);
        let input = project_in(&dir).export_input(true, true).unwrap();
        make_export_text(
            &InProcessSteps::default(),
            Path::new("tsuzuri"),
            &content_of(script),
            "transcript",
            &input,
            &dir.path().join("work"),
            &dir.path().join("script.log"),
        )
        .await
        .unwrap()
    }

    // @behavior SR-044
    #[tokio::test]
    async fn writes_each_speakers_turn_with_the_example_transcript() {
        let srt = "1\n00:00:00,000 --> 00:00:01,000\nSpeaker 1: 內容A。\n\n2\n00:00:01,000 --> 00:00:02,000\nSpeaker 1: 內容B\n\n3\n00:00:02,000 --> 00:00:03,000\nSpeaker 1: 內容C\n\n4\n00:00:03,000 --> 00:00:04,000\nSpeaker 2: 內容D\n";

        assert_eq!(
            example_transcript("sr-example-transcript", srt).await,
            "[00:00:00] Speaker 1\n內容A。內容B，內容C\n\n[00:00:03] Speaker 2\n內容D\n"
        );
    }

    // @behavior SR-045
    #[tokio::test]
    async fn starts_a_paragraph_after_a_silence_in_the_example_transcript() {
        let srt = "1\n00:00:00,000 --> 00:00:01,000\nSpeaker 1: 內容A\n\n2\n00:00:03,000 --> 00:00:04,000\nSpeaker 1: 內容B\n";

        assert_eq!(
            example_transcript("sr-example-transcript-pause", srt).await,
            "[00:00:00] Speaker 1\n內容A\n\n內容B\n"
        );
    }

    // @behavior SR-046
    #[tokio::test]
    async fn ends_a_long_paragraph_without_punctuation_in_the_example_transcript() {
        let srt: String = (0..30)
            .map(|at| {
                format!(
                    "{}\n00:00:{at:02},000 --> 00:00:{:02},000\nSpeaker 1: 這裡沒有標點符號的\n\n",
                    at + 1,
                    at + 1
                )
            })
            .collect();

        let text = example_transcript("sr-example-transcript-long", &srt).await;

        assert_eq!(text.split("\n\n").count(), 2);
    }

    // @behavior SR-047
    #[tokio::test]
    async fn leaves_a_segment_without_a_speaker_out_of_the_turn_around_it() {
        let srt = "1\n00:00:00,000 --> 00:00:01,000\nSpeaker 1: 內容A\n\n2\n00:00:01,000 --> 00:00:02,000\n內容B\n\n3\n00:00:02,000 --> 00:00:03,000\nSpeaker 1: 內容C\n";

        assert_eq!(
            example_transcript("sr-example-transcript-unknown", srt).await,
            "[00:00:00] Speaker 1\n內容A\n\n[00:00:01]\n內容B\n\n[00:00:02] Speaker 1\n內容C\n"
        );
    }

    // @behavior SR-048
    #[tokio::test]
    async fn joins_a_segment_without_a_speaker_once_the_example_transcript_is_changed_to() {
        let srt = "1\n00:00:00,000 --> 00:00:01,000\nSpeaker 1: 內容A\n\n2\n00:00:01,000 --> 00:00:02,000\n內容B\n\n3\n00:00:02,000 --> 00:00:03,000\nSpeaker 1: 內容C\n\n4\n00:00:03,000 --> 00:00:04,000\n內容D\n\n5\n00:00:04,000 --> 00:00:05,000\nSpeaker 2: 內容E\n";
        let (_dir, script) = example_joining_unknown("transcript.rb");

        assert_eq!(
            transcript_by(&script, "sr-example-transcript-join", srt).await,
            "[00:00:00] Speaker 1\n內容A，內容B，內容C\n\n[00:00:03]\n內容D\n\n[00:00:04] Speaker 2\n內容E\n"
        );
    }
}
