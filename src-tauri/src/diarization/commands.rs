use tauri::{AppHandle, State};

use super::{Diarization, DiarizationTools, DiarizeMode};
use crate::failure::Failure;
use crate::processes::Processes;
use crate::project::CurrentProject;
use crate::steps::commands::{begin_mode, work_directory};
use crate::steps::{run_mode, Mode, ModeLock};
use crate::toolchain::settings;
use crate::translation::ResidentLlama;

#[tauri::command]
#[specta::specta]
pub async fn diarize(
    app: AppHandle,
    current: State<'_, CurrentProject>,
    mode_lock: State<'_, ModeLock>,
    processes: State<'_, Processes>,
    resident: State<'_, ResidentLlama>,
) -> Result<Diarization, Failure> {
    let (run, phases) = begin_mode(&app, &mode_lock, &processes, DiarizeMode::NAME).await;
    let tools = diarization_tools(&app, &resident)?;
    let work = work_directory(&app, DiarizeMode::NAME)?;
    let mode = DiarizeMode {
        executables: &tools.prepare(run.ports()).await?,
        models: &tools.model_settings,
        work: &work,
    };
    run_mode(&mode, &run, current.inner(), phases).await
}

/// What the settings saved now diarize with, `resident` making way for it.
pub fn diarization_tools<'a>(
    app: &AppHandle,
    resident: &'a ResidentLlama,
) -> Result<DiarizationTools<'a>, Failure> {
    Ok(DiarizationTools {
        resolver: settings::resolver(app)?,
        model_settings: settings::load_settings(app)?,
        diarizer: std::env::current_exe()?,
        resident,
    })
}
