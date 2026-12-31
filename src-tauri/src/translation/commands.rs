use std::path::PathBuf;

use tauri::{AppHandle, Manager, State};

use super::llama::READY_TIMEOUT;
use super::method::{TranslationCapabilities, TranslationMethod};
use super::{
    ResidentLlama, TranslateMode, Translation, TranslationOptions, TranslationPlan,
    TranslationScope, TranslationSettings, TranslationTools,
};
use crate::failure::Failure;
use crate::json_settings;
use crate::language::Language;
use crate::processes::{AppPorts, Processes};
use crate::project::CurrentProject;
use crate::steps::commands::begin_mode;
use crate::steps::{run_mode, Mode, ModeLock};
use crate::toolchain::{self, settings, ModelSlot};

#[tauri::command]
#[specta::specta]
pub async fn translate(
    app: AppHandle,
    target: Language,
    options: TranslationOptions,
) -> Result<Translation, Failure> {
    run_translation(&app, target, options, TranslationScope::Whole).await
}

#[tauri::command]
#[specta::specta]
pub async fn retranslate(
    app: AppHandle,
    current: State<'_, CurrentProject>,
    indexes: Vec<usize>,
    options: TranslationOptions,
) -> Result<Translation, Failure> {
    let target = current.shown_translation()?;
    run_translation(
        &app,
        target,
        TranslationOptions {
            summary_word_limit: None,
            ..options
        },
        TranslationScope::of_segments(indexes),
    )
    .await
}

/// Translates the Current Resource as `scope` says once no other Mode runs, on the Resident
/// llama-server or one started for it, until it ends or is cancelled.
async fn run_translation(
    app: &AppHandle,
    target: Language,
    options: TranslationOptions,
    scope: TranslationScope,
) -> Result<Translation, Failure> {
    let mode_lock = app.state::<ModeLock>();
    let processes = app.state::<Processes>().inner().clone();
    let (run, phases) = begin_mode(app, &mode_lock, &processes, TranslateMode::NAME).await;
    let resident = app.state::<ResidentLlama>();
    let tools = translation_tools(app, &resident)?;
    let [llama] =
        toolchain::find_ready_executables(tools.resolver.clone(), [toolchain::LLAMA]).await?;
    let plan = TranslationPlan {
        target,
        options,
        settings: tools.settings,
        scope,
    };
    let mode = TranslateMode {
        llama: &llama,
        model_settings: &tools.model_settings,
        plan: &plan,
        server: &tools.server(),
        ready_timeout: tools.ready_timeout,
    };
    run_mode(&mode, &run, app.state::<CurrentProject>().inner(), phases).await
}

/// What the settings saved now translate with, on `resident` unless it is turned off.
pub fn translation_tools<'a>(
    app: &AppHandle,
    resident: &'a ResidentLlama,
) -> Result<TranslationTools<'a>, Failure> {
    Ok(TranslationTools {
        resolver: settings::resolver(app)?,
        model_settings: settings::load_settings(app)?,
        settings: TranslationSettings::load(&json_settings::settings_dir(app)?)?,
        preset_dir: preset_dir(app)?,
        resident,
        ready_timeout: READY_TIMEOUT,
    })
}

#[tauri::command]
#[specta::specta]
pub fn translation_settings(app: AppHandle) -> Result<TranslationSettings, Failure> {
    Ok(TranslationSettings::load(&json_settings::settings_dir(
        &app,
    )?)?)
}

/// What the Model the Project translates with can do, the Project Model when there is one.
#[tauri::command]
#[specta::specta]
pub fn translation_capabilities(
    app: AppHandle,
    current: State<'_, CurrentProject>,
) -> Result<TranslationCapabilities, Failure> {
    let project_model = current
        .view()
        .and_then(|view| view.options().models.translation.clone());
    let model_settings =
        settings::load_settings(&app)?.with_project_model(ModelSlot::Translation, project_model);
    Ok(TranslationMethod::from_model_settings(&model_settings).capabilities())
}

/// Saves the settings, stopping the Resident llama-server when it is turned off and starting it when turned on.
#[tauri::command]
#[specta::specta]
pub async fn save_translation_settings(
    app: AppHandle,
    mode_lock: State<'_, ModeLock>,
    processes: State<'_, Processes>,
    resident: State<'_, ResidentLlama>,
    settings: TranslationSettings,
) -> Result<TranslationSettings, Failure> {
    let saved_settings = settings.save(&json_settings::settings_dir(&app)?)?;
    if saved_settings.has_resident_llama {
        start_resident_llama(&app);
    } else {
        // A translation still running keeps its llama-server until it ends.
        let _turn = mode_lock.wait_turn().await;
        resident.stop(&AppPorts::new(&app, &processes)).await;
    }
    Ok(saved_settings)
}

/// Starts the Resident llama-server in the background once llama-server and the translation Model
/// are both ready, so the first translation only waits for its Model to load.
pub fn start_resident_llama(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let start = async {
            let [llama] =
                toolchain::find_ready_executables(settings::resolver(&app)?, [toolchain::LLAMA])
                    .await?;
            let model_settings = settings::load_settings(&app)?;
            let model_path = model_settings.ready_path(ModelSlot::Translation)?;
            let model = TranslationMethod::from_model_file(&model_path).served_model(model_path);
            let processes = app.state::<Processes>().inner().clone();
            app.state::<ResidentLlama>()
                .start(
                    &AppPorts::new(&app, &processes),
                    &llama,
                    &model,
                    &preset_dir(&app)?,
                    READY_TIMEOUT,
                )
                .await
        };
        if let Err(failure) = start.await {
            log::info!("the Resident llama-server waits for the first translation: {failure:?}");
        }
    });
}

/// Where the Resident llama-server's preset naming the translation Model is written.
fn preset_dir(app: &AppHandle) -> Result<PathBuf, Failure> {
    Ok(app.path().app_data_dir()?)
}
