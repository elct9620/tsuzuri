//! Which Scripts of Projects the user trusts on this machine.

use std::collections::BTreeSet;
use std::io;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::json_settings;

const SETTINGS_FILE: &str = "trusted_scripts.json";

/// The Scripts of Projects the user trusts, by the digest of what each held when they did, so one
/// that changes is trusted no longer, and one that moves along with its Project still is. They are
/// saved in the app's settings and never in a Project, which would trust itself.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct TrustedScripts {
    digests: BTreeSet<String>,
}

impl TrustedScripts {
    /// Those saved in `dir`, none when none ever were.
    pub fn load(dir: &Path) -> io::Result<TrustedScripts> {
        json_settings::settings_at(&dir.join(SETTINGS_FILE))
    }

    /// Saves in `dir` that what `digest` tells is trusted, beside what was before.
    pub fn trust(dir: &Path, digest: String) -> io::Result<()> {
        let mut trusted_scripts = TrustedScripts::load(dir)?;
        trusted_scripts.digests.insert(digest);
        json_settings::save(dir, SETTINGS_FILE, &trusted_scripts)
    }

    pub fn contains(&self, digest: &str) -> bool {
        self.digests.contains(digest)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TempDir;

    // @behavior SR-143
    #[test]
    fn keeps_every_script_trusted_across_launches() {
        let dir = TempDir::new("trusted-scripts");
        for digest in ["aa", "bb"] {
            TrustedScripts::trust(dir.path(), digest.to_string()).unwrap();
        }

        let trusted_scripts = TrustedScripts::load(dir.path()).unwrap();

        assert_eq!(
            ["aa", "bb", "cc"].map(|digest| trusted_scripts.contains(digest)),
            [true, true, false]
        );
    }
}
