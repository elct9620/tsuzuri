use tauri::{AppHandle, State};

use super::{TranscribeMode, Transcription, TranscriptionSettings, TranscriptionTools};
use crate::failure::Failure;
use crate::json_settings;
use crate::processes::Processes;
use crate::project::{CurrentProject, TranscriptionRequest, TranscriptionScope};
use crate::steps::commands::{begin_mode, work_directory};
use crate::steps::{run_mode, Mode, ModeLock};
use crate::toolchain::settings;
use crate::translation::ResidentLlama;

#[tauri::command]
#[specta::specta]
pub async fn transcribe(
    app: AppHandle,
    current: State<'_, CurrentProject>,
    mode_lock: State<'_, ModeLock>,
    processes: State<'_, Processes>,
    resident: State<'_, ResidentLlama>,
    overwrite: bool,
    scope: TranscriptionScope,
) -> Result<Transcription, Failure> {
    let (run, phases) = begin_mode(&app, &mode_lock, &processes, TranscribeMode::NAME).await;
    let tools = transcription_tools(&app, &resident)?;
    let work = work_directory(&app, TranscribeMode::NAME)?;
    let mode = TranscribeMode {
        executables: &tools.prepare(run.ports()).await?,
        models: &tools.model_settings,
        settings: tools.settings,
        request: TranscriptionRequest {
            is_overwrite_allowed: overwrite,
            scope,
        },
        work: &work,
    };
    run_mode(&mode, &run, current.inner(), phases).await
}

/// What the settings saved now transcribe with, `resident` making way for it.
pub fn transcription_tools<'a>(
    app: &AppHandle,
    resident: &'a ResidentLlama,
) -> Result<TranscriptionTools<'a>, Failure> {
    Ok(TranscriptionTools {
        resolver: settings::resolver(app)?,
        model_settings: settings::load_settings(app)?,
        settings: TranscriptionSettings::load(&json_settings::settings_dir(app)?)?,
        resident,
    })
}

#[tauri::command]
#[specta::specta]
pub fn transcription_settings(app: AppHandle) -> Result<TranscriptionSettings, Failure> {
    Ok(TranscriptionSettings::load(&json_settings::settings_dir(
        &app,
    )?)?)
}

#[tauri::command]
#[specta::specta]
pub fn save_transcription_settings(
    app: AppHandle,
    settings: TranscriptionSettings,
) -> Result<TranscriptionSettings, Failure> {
    settings.save(&json_settings::settings_dir(&app)?)?;
    Ok(settings)
}
