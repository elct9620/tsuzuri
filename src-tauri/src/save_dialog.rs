use std::path::{Path, PathBuf};

use tauri::{AppHandle, Manager, Runtime};
use tauri_plugin_dialog::DialogExt;
use tokio::sync::oneshot;

use crate::window::MAIN_WINDOW;

/// Where a use case asks the user to save a file, for one that only finds out while it runs.
pub trait SaveDialog: Sync {
    /// Opens the system's save dialog on `suggested_path`, for a file of the kind named `label`
    /// that ends in `extension`. Answers the path the user picks, or none once they cancel; what
    /// they do is left unread when the answer is no longer waited for.
    fn prompt_for_new_path(
        &self,
        suggested_path: &Path,
        label: &str,
        extension: &str,
    ) -> oneshot::Receiver<Option<PathBuf>>;
}

/// Opened over the main window, as those the webview opens are.
impl<R: Runtime> SaveDialog for AppHandle<R> {
    fn prompt_for_new_path(
        &self,
        suggested_path: &Path,
        label: &str,
        extension: &str,
    ) -> oneshot::Receiver<Option<PathBuf>> {
        let (answer, receiver) = oneshot::channel();
        let mut dialog = self.dialog().file().add_filter(label, &[extension]);
        if let Some(window) = self.get_webview_window(MAIN_WINDOW) {
            dialog = dialog.set_parent(&window);
        }
        if let Some(directory) = suggested_path.parent() {
            dialog = dialog.set_directory(directory);
        }
        if let Some(name) = suggested_path.file_name() {
            dialog = dialog.set_file_name(name.to_string_lossy());
        }
        dialog.save_file(move |path| {
            let _ = answer.send(path.and_then(|path| path.simplified().into_path().ok()));
        });
        receiver
    }
}
