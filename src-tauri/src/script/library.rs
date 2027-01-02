//! Where the Scripts a run may use are kept, and what each holds.

use std::borrow::Cow;
use std::io;
use std::path::{Path, PathBuf};

use serde::Serialize;
use sha2::{Digest, Sha256};

use super::registry::{ScriptFailure, ScriptFile, ScriptOrigin};
use super::trust::TrustedScripts;
use crate::failure::Failure;

/// The directory of the user's own Scripts, under the app's settings.
pub const SCRIPTS_DIR: &str = "scripts";
/// The directory of a Project's Scripts, under the Project's own.
const PROJECT_SCRIPTS_DIR: [&str; 2] = [".tsuzuri", SCRIPTS_DIR];
/// The extension a Script file has.
const SCRIPT_EXTENSION: &str = "rb";

/// The folders Scripts are kept in and which of them may run, as it is when a scan or a run starts.
#[derive(Debug, Clone, Default)]
pub struct ScriptLibrary {
    /// The user's own, offered with every Project.
    pub user_dir: PathBuf,
    /// The open Project's, none when it offers none.
    pub project_dir: Option<PathBuf>,
    pub trusted_scripts: TrustedScripts,
}

impl ScriptLibrary {
    /// The Scripts of the app's settings in `settings_dir`, and those of the Project at
    /// `project_directory` when one is open.
    pub fn load(
        settings_dir: &Path,
        project_directory: Option<&Path>,
    ) -> io::Result<ScriptLibrary> {
        Ok(ScriptLibrary {
            user_dir: settings_dir.join(SCRIPTS_DIR),
            project_dir: project_directory.map(|directory| {
                let mut dir = directory.to_path_buf();
                dir.extend(PROJECT_SCRIPTS_DIR);
                dir
            }),
            trusted_scripts: TrustedScripts::load(settings_dir)?,
        })
    }

    /// Every Script there is, the user's own before the Project's, each by file name. A folder that
    /// is not there holds none.
    pub fn files(&self) -> io::Result<Vec<ScriptFile>> {
        let mut files = Vec::new();
        for origin in [ScriptOrigin::User, ScriptOrigin::Project] {
            let Some(dir) = self.dir(origin) else {
                continue;
            };
            let entries = match std::fs::read_dir(dir) {
                Ok(entries) => entries,
                Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
                Err(error) => return Err(error),
            };
            files.extend(
                entries
                    .filter_map(|entry| Some(entry.ok()?.path()))
                    .filter(|path| has_script_extension(path) && path.is_file())
                    .filter_map(|path| path.file_name()?.to_str().map(str::to_string))
                    .map(|name| ScriptFile { origin, name }),
            );
        }
        files.sort();
        Ok(files)
    }

    /// What `script` holds now.
    pub fn content(&self, script: &ScriptFile) -> Result<ScriptContent, Failure> {
        let bytes = std::fs::read(self.path(script)?)?;
        let digest: String = Sha256::digest(&bytes)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        Ok(ScriptContent {
            name: script.name.clone(),
            is_trusted: script.origin == ScriptOrigin::User
                || self.trusted_scripts.contains(&digest),
            digest,
            bytes,
        })
    }

    /// What `script` holds now, refused unless it may run.
    pub fn trusted_content(&self, script: &ScriptFile) -> Result<ScriptContent, Failure> {
        let content = self.content(script)?;
        if content.is_trusted {
            return Ok(content);
        }
        let script = script.clone();
        Err(ScriptFailure::UntrustedScript { script }.into())
    }

    /// Where `script` is, refused when its name reaches outside its folder.
    fn path(&self, script: &ScriptFile) -> Result<PathBuf, Failure> {
        self.dir(script.origin)
            .map(|dir| (dir, dir.join(&script.name)))
            .filter(|(dir, path)| path.parent() == Some(dir) && has_script_extension(path))
            .map(|(_, path)| path)
            .ok_or_else(|| Failure::Internal {
                detail: format!("{script:?} is not in a Scripts folder"),
            })
    }

    fn dir(&self, origin: ScriptOrigin) -> Option<&Path> {
        match origin {
            ScriptOrigin::User => Some(&self.user_dir),
            ScriptOrigin::Project => self.project_dir.as_deref(),
        }
    }
}

/// What a Script's file held when it was read. A script Step loads this rather than the file, which
/// another program may write over between what is checked here and the Step starting.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScriptContent {
    name: String,
    /// The SHA-256 of what the file held, in hexadecimal.
    pub digest: String,
    /// Whether it may run: the user's own always may, a Project's once the user trusts what it holds.
    pub is_trusted: bool,
    bytes: Vec<u8>,
}

/// What a Script holds, as the user reads it before trusting it by its digest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct ScriptContentView {
    pub text: String,
    pub digest: String,
    pub is_trusted: bool,
}

impl ScriptContent {
    pub fn view(&self) -> ScriptContentView {
        ScriptContentView {
            text: self.text().into_owned(),
            digest: self.digest.clone(),
            is_trusted: self.is_trusted,
        }
    }

    /// The Ruby source, where a byte that is not text reads as `\u{fffd}`; the script Step refuses
    /// such a file itself.
    pub fn text(&self) -> Cow<'_, str> {
        String::from_utf8_lossy(&self.bytes)
    }

    /// Writes it to a file in `directory` named as the Script is, as its errors name it by that.
    pub fn write_to(&self, directory: &Path) -> io::Result<PathBuf> {
        let path = directory.join(&self.name);
        std::fs::write(&path, &self.bytes)?;
        Ok(path)
    }
}

fn has_script_extension(path: &Path) -> bool {
    path.extension()
        .is_some_and(|extension| extension == SCRIPT_EXTENSION)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TempDir;

    // @behavior SR-032
    #[test]
    fn refuses_a_script_name_reaching_outside_the_folder() {
        let library = ScriptLibrary {
            user_dir: PathBuf::from("/settings/scripts"),
            project_dir: Some(PathBuf::from("/lecture/.tsuzuri/scripts")),
            ..ScriptLibrary::default()
        };
        for origin in [ScriptOrigin::User, ScriptOrigin::Project] {
            let is_found = |name: &str| {
                let name = name.to_string();
                library.path(&ScriptFile { origin, name }).is_ok()
            };
            assert_eq!(
                ["../settings.json", "a/b.rb", "/bin/a.rb", "interview.rb"].map(is_found),
                [false, false, false, true]
            );
        }
    }

    // @behavior SR-146
    #[test]
    fn shows_the_content_it_is_trusted_by() {
        let dir = TempDir::new("script-content");
        let library = ScriptLibrary::load(dir.path(), Some(dir.path())).unwrap();
        let scripts_dir = library.project_dir.clone().unwrap();
        std::fs::create_dir_all(&scripts_dir).unwrap();
        std::fs::write(scripts_dir.join("lab.rb"), "p 1\n").unwrap();

        let view = library
            .content(&ScriptFile::of_project("lab.rb"))
            .unwrap()
            .view();

        assert_eq!(
            view,
            ScriptContentView {
                text: "p 1\n".to_string(),
                digest: DIGEST.to_string(),
                is_trusted: false,
            }
        );
    }

    /// The SHA-256 of `p 1` on a line, as `sha256sum` writes it.
    const DIGEST: &str = "41af5aa03b322d71de49ac7b46257d27ad38dfd3562031739024a0e7125c60f7";

    // @behavior SR-132
    #[test]
    fn lists_the_users_scripts_before_the_projects() {
        let dir = TempDir::new("script-library");
        let library = ScriptLibrary {
            user_dir: dir.path().join("user"),
            project_dir: Some(dir.path().join("project")),
            ..ScriptLibrary::default()
        };
        for file in ["user/b.rb", "project/a.rb", "project/b.rb", "project/c.txt"] {
            let path = dir.path().join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, "").unwrap();
        }
        std::fs::create_dir(dir.path().join("project/tools.rb")).unwrap();

        assert_eq!(
            library.files().unwrap(),
            [
                ScriptFile::of_user("b.rb"),
                ScriptFile::of_project("a.rb"),
                ScriptFile::of_project("b.rb"),
            ]
        );
    }
}
