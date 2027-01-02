use std::path::PathBuf;

use tauri::{AppHandle, Manager, State};

use super::library::{ScriptContentView, ScriptLibrary, SCRIPTS_DIR};
use super::output::{clear_output, output_path};
use super::registry::ScriptFile;
use super::trust::TrustedScripts;
use super::{ExportFormatRequest, MacroMode, ScannedScript, ScriptRegistry};
use crate::diarization::commands::diarization_tools;
use crate::failure::Failure;
use crate::json_settings::settings_dir;
use crate::processes::{AppPorts, Processes};
use crate::project::CurrentProject;
use crate::steps::commands::{begin_mode, work_directory};
use crate::steps::{run_mode, Mode, ModeLock};
use crate::system_opener::open_in_system;
use crate::transcription::commands::transcription_tools;
use crate::translation::commands::translation_tools;
use crate::translation::ResidentLlama;

/// What each of the user's own Scripts and the open Project's registers, loading again those
/// changed since the last scan, or every one when `is_forced`. A Project's Script the user does not
/// trust is listed without loading it.
#[tauri::command]
#[specta::specta]
pub async fn scan_scripts(
    app: AppHandle,
    current: State<'_, CurrentProject>,
    processes: State<'_, Processes>,
    registry: State<'_, ScriptRegistry>,
    is_forced: bool,
) -> Result<Vec<ScannedScript>, Failure> {
    let ports = AppPorts::new(&app, &processes);
    super::scan_and_announce(
        &app,
        &script_library(&app, &current)?,
        &registry,
        &ports,
        &std::env::current_exe()?,
        &work_directory(&app, "scan")?,
        is_forced,
    )
    .await
}

/// What `script` holds now, for the user to read.
#[tauri::command]
#[specta::specta]
pub fn script_content(
    app: AppHandle,
    current: State<'_, CurrentProject>,
    script: ScriptFile,
) -> Result<ScriptContentView, Failure> {
    Ok(script_library(&app, &current)?.content(&script)?.view())
}

/// Trusts a Project's Script on this machine as it was when `digest` was told of it, so a change
/// made since is not trusted unseen.
#[tauri::command]
#[specta::specta]
pub fn trust_script(app: AppHandle, digest: String) -> Result<(), Failure> {
    Ok(TrustedScripts::trust(&settings_dir(&app)?, digest)?)
}

/// Runs the Macro `id` of the Script `script` on the Current Resource, handing it the Checked
/// Segments at `checked_segments`.
#[tauri::command]
#[specta::specta]
pub async fn run_macro(
    app: AppHandle,
    current: State<'_, CurrentProject>,
    mode_lock: State<'_, ModeLock>,
    processes: State<'_, Processes>,
    script: ScriptFile,
    id: String,
    checked_segments: Vec<usize>,
) -> Result<(), Failure> {
    let library = script_library(&app, &current)?;
    let output = output_path(&current.directory().ok_or(Failure::NoProject)?, &script);
    clear_output(&output)?;
    let tsuzuri = std::env::current_exe()?;
    let work = work_directory(&app, MacroMode::NAME)?;
    let resident = app.state::<ResidentLlama>();
    let (run, phases) = begin_mode(&app, &mode_lock, &processes, MacroMode::NAME).await;
    let mode = MacroMode {
        tsuzuri: &tsuzuri,
        library: &library,
        script: &script,
        id: &id,
        registry: app.state::<ScriptRegistry>().inner(),
        checked_segments,
        work: &work,
        output: &output,
        transcription: &transcription_tools(&app, &resident)?,
        diarization: &diarization_tools(&app, &resident)?,
        translation: &translation_tools(&app, &resident)?,
        save_dialog: &app,
    };
    run_mode(&mode, &run, current.inner(), phases).await
}

/// Writes to `path` the text the Export Format `request` names makes of the Current Resource.
#[tauri::command]
#[specta::specta]
pub async fn run_export_format(
    app: AppHandle,
    current: State<'_, CurrentProject>,
    mode_lock: State<'_, ModeLock>,
    processes: State<'_, Processes>,
    request: ExportFormatRequest,
    path: PathBuf,
) -> Result<(), Failure> {
    let content = script_library(&app, &current)?.trusted_content(&request.script)?;
    let output = output_path(
        &current.directory().ok_or(Failure::NoProject)?,
        &request.script,
    );
    clear_output(&output)?;
    let input = current.export_input(request.has_speakers, request.has_blank_lines)?;
    let tsuzuri = std::env::current_exe()?;
    let work = work_directory(&app, "export")?;
    let (run, _phases) = begin_mode(&app, &mode_lock, &processes, "export").await;
    let text = run
        .run_until_cancelled(super::make_export_text(
            run.ports(),
            &tsuzuri,
            &content,
            &request.id,
            &input,
            &work,
            &output,
        ))
        .await?;
    Ok(std::fs::write(&path, text)?)
}

/// Where an Export Format saves the Current Resource unless the user picks elsewhere: its name,
/// ending in `extension`.
#[tauri::command]
#[specta::specta]
pub fn export_format_path(
    current: State<'_, CurrentProject>,
    extension: String,
) -> Result<PathBuf, Failure> {
    current.export_format_path(&extension)
}

/// Whether the last run of `script` in the Project at `directory` printed anything.
#[tauri::command]
#[specta::specta]
pub fn has_script_output(directory: PathBuf, script: ScriptFile) -> bool {
    output_path(&directory, &script).is_file()
}

/// Opens what the last run of `script` in the Project at `directory` printed.
#[tauri::command]
#[specta::specta]
pub fn open_script_output(directory: PathBuf, script: ScriptFile) -> Result<(), Failure> {
    let path = output_path(&directory, &script);
    // The opener says nothing about a file that is gone.
    std::fs::metadata(&path)?;
    open_in_system(&path)?;
    Ok(())
}

/// Opens this machine's Scripts folder, made first when it is not there yet.
#[tauri::command]
#[specta::specta]
pub fn open_scripts_directory(app: AppHandle) -> Result<(), Failure> {
    let dir = scripts_dir(&app)?;
    std::fs::create_dir_all(&dir)?;
    open_in_system(&dir)?;
    Ok(())
}

/// The Scripts a scan or a run started now may use.
fn script_library(app: &AppHandle, current: &CurrentProject) -> Result<ScriptLibrary, Failure> {
    Ok(ScriptLibrary::load(
        &settings_dir(app)?,
        current.directory().as_deref(),
    )?)
}

fn scripts_dir(app: &AppHandle) -> Result<PathBuf, Failure> {
    Ok(settings_dir(app)?.join(SCRIPTS_DIR))
}
