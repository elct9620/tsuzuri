use std::path::PathBuf;

use hf_hub::HFClient;
use serde::Serialize;
use tauri::{AppHandle, Manager, State};
use tauri_specta::Event;

use super::hub::{self, hub_client, hub_token, DownloadProgress, ModelDownloads, RepositoryFile};
use super::model_licenses::{registration_page, AcceptedLicenses, ModelLicense};
use super::presets::PresetModel;
use super::settings::{self, load_settings};
use super::{
    find_statuses_off_the_main_thread, Choices, ComponentStatus, ModelSettingsView, ModelSlot,
};
use crate::failure::Failure;
use crate::json_settings::settings_dir;
use crate::model_source::ModelSource;
use crate::system_opener::open_in_system;

/// How much of a Model being downloaded has arrived.
// @event model-download-progress
#[derive(Clone, Serialize, specta::Type, Event)]
#[serde(transparent)]
#[tauri_specta(event_name = "model-download-progress")]
pub struct ModelDownloadProgress(DownloadProgress);

#[tauri::command]
#[specta::specta]
pub async fn component_statuses(app: AppHandle) -> Result<Vec<ComponentStatus>, Failure> {
    find_statuses_off_the_main_thread(settings::resolver(&app)?).await
}

/// Saves the Choices `change` leaves behind and finds every Component with them.
async fn change_choices(
    app: &AppHandle,
    change: impl FnOnce(&mut Choices),
) -> Result<Vec<ComponentStatus>, Failure> {
    let mut resolver = settings::resolver(app)?;
    change(&mut resolver.choices);
    resolver.choices.save(&settings_dir(app)?)?;
    find_statuses_off_the_main_thread(resolver).await
}

#[tauri::command]
#[specta::specta]
pub async fn choose_component(
    app: AppHandle,
    name: String,
    path: PathBuf,
) -> Result<Vec<ComponentStatus>, Failure> {
    change_choices(&app, |choices| choices.choose(&name, path)).await
}

#[tauri::command]
#[specta::specta]
pub async fn forget_component(
    app: AppHandle,
    name: String,
) -> Result<Vec<ComponentStatus>, Failure> {
    change_choices(&app, |choices| choices.forget(&name)).await
}

#[tauri::command]
#[specta::specta]
pub fn model_settings(app: AppHandle) -> Result<ModelSettingsView, Failure> {
    Ok(load_settings(&app)?.view())
}

#[tauri::command]
#[specta::specta]
pub fn choose_model(
    app: AppHandle,
    slot: ModelSlot,
    source: ModelSource,
) -> Result<ModelSettingsView, Failure> {
    let mut settings = load_settings(&app)?;
    settings.choose(slot, source);
    settings.save(&settings_dir(&app)?)?;
    Ok(settings.view())
}

#[tauri::command]
#[specta::specta]
pub fn pending_model_license(
    app: AppHandle,
    repo: String,
) -> Result<Option<ModelLicense>, Failure> {
    Ok(AcceptedLicenses::load(&settings_dir(&app)?)?.pending_license(&repo))
}

#[tauri::command]
#[specta::specta]
pub fn accept_model_license(app: AppHandle, id: String) -> Result<(), Failure> {
    let dir = settings_dir(&app)?;
    let mut licenses = AcceptedLicenses::load(&dir)?;
    licenses.add(id);
    Ok(licenses.save(&dir)?)
}

#[tauri::command]
#[specta::specta]
pub fn open_license_registration(id: String) -> Result<(), Failure> {
    let page = registration_page(&id).ok_or_else(|| Failure::Internal {
        detail: format!("no licence goes by {id}"),
    })?;
    open_in_system(page)?;
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub async fn download_model(
    app: AppHandle,
    downloads: State<'_, ModelDownloads>,
    repo: String,
    file: String,
    revision: Option<String>,
) -> Result<ModelSource, Failure> {
    let client = app_hub_client(&app)?;
    let progress_app = app.clone();
    downloads
        .download(client, repo, file, revision, move |progress| {
            let _ = ModelDownloadProgress(progress).emit(&progress_app);
        })
        .await
}

#[tauri::command]
#[specta::specta]
pub fn cancel_model_download(downloads: State<'_, ModelDownloads>, repo: String, file: String) {
    downloads.cancel(&repo, &file);
}

#[tauri::command]
#[specta::specta]
pub async fn repository_files(
    app: AppHandle,
    repo: String,
    slot: ModelSlot,
) -> Result<Vec<RepositoryFile>, Failure> {
    let client = app_hub_client(&app)?;
    Ok(slot_model_files(
        slot,
        hub::list_files(&client, &repo).await?,
    ))
}

/// The files among `files` a Model for `slot` can be.
fn slot_model_files(slot: ModelSlot, mut files: Vec<RepositoryFile>) -> Vec<RepositoryFile> {
    files.retain(|file| slot.is_model_file(&file.path));
    files
}

#[tauri::command]
#[specta::specta]
pub fn preset_models(slot: ModelSlot) -> Vec<PresetModel> {
    super::presets::slot_presets(slot)
}

/// A client of the Hugging Face Hub using the cache and the login Hugging Face's own tools use.
fn app_hub_client(app: &AppHandle) -> Result<HFClient, Failure> {
    let token = hub_token(|name| std::env::var(name).ok(), &app.path().home_dir()?);
    hub_client(load_settings(app)?.hub_cache(), token.as_deref(), None)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A Repository holding one Model for each slot and a file that is none.
    fn repository_files_of_every_kind() -> Vec<RepositoryFile> {
        [
            "ggml-large-v3.bin",
            "ggml-silero-v6.2.0.bin",
            "qwen3.gguf",
            "Nemotron-3-Diarization.q8_0.gguf",
            "README.md",
        ]
        .into_iter()
        .map(|path| RepositoryFile {
            path: path.to_string(),
            size: 1,
        })
        .collect()
    }

    fn model_paths(slot: ModelSlot) -> Vec<String> {
        slot_model_files(slot, repository_files_of_every_kind())
            .into_iter()
            .map(|file| file.path)
            .collect()
    }

    // @behavior MD-025
    #[test]
    fn lists_the_transcription_models_of_a_repository() {
        assert_eq!(model_paths(ModelSlot::Transcription), ["ggml-large-v3.bin"]);
    }

    // @behavior MD-026
    #[test]
    fn lists_the_vad_models_of_a_repository() {
        assert_eq!(model_paths(ModelSlot::Vad), ["ggml-silero-v6.2.0.bin"]);
    }

    // @behavior MD-027
    #[test]
    fn lists_the_translation_models_of_a_repository() {
        assert_eq!(model_paths(ModelSlot::Translation), ["qwen3.gguf"]);
    }

    // @behavior MD-051
    #[test]
    fn lists_the_diarization_models_of_a_repository() {
        assert_eq!(
            model_paths(ModelSlot::Diarization),
            ["Nemotron-3-Diarization.q8_0.gguf"]
        );
    }
}
