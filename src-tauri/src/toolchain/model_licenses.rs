//! The licences a Model is downloaded under only once the user has accepted them.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

/// A licence whose terms reach whoever runs the Model, so handing them the Model takes handing
/// them its text and having them accept it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct ModelLicense {
    /// Names the licence and its revision, so a revised one is asked about again.
    pub id: &'static str,
    pub name: &'static str,
    /// What the licence has a product offering the Model say.
    pub attribution: &'static str,
    /// Where the licence has commercial use registered, opened from this side alone.
    #[serde(skip)]
    pub registration_page: &'static str,
    pub english_text: &'static str,
    pub japanese_text: &'static str,
}

/// As it stands at the commits the PLaMo Preset Models are pinned at.
const PLAMO_COMMUNITY: ModelLicense = ModelLicense {
    id: "plamo-community-2026-11-17",
    name: "PLaMo Community License",
    attribution: "Built with PLaMo",
    registration_page: "https://forms.gle/mTL8tBLrMYXKNZD56",
    english_text: include_str!("licenses/plamo-community.en.txt"),
    japanese_text: include_str!("licenses/plamo-community.ja.txt"),
};

const LICENSES: [ModelLicense; 1] = [PLAMO_COMMUNITY];

/// What the name of every Repository of these Models holds, the ones others converted included:
/// the licence has a Model made from PLaMo carry its name.
const PLAMO_REPO_MARK: &str = "plamo-3-translate";

/// The licence the Models in the Repository `repo` come under, or none when nothing is to be accepted.
pub fn license_of(repo: &str) -> Option<ModelLicense> {
    repo.to_lowercase()
        .contains(PLAMO_REPO_MARK)
        .then_some(PLAMO_COMMUNITY)
}

/// Where commercial use under the licence `id` is registered, or none when no licence goes by it.
pub fn registration_page(id: &str) -> Option<&'static str> {
    LICENSES
        .into_iter()
        .find(|license| license.id == id)
        .map(|license| license.registration_page)
}

/// The licences the user has accepted on this computer.
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct AcceptedLicenses {
    ids: BTreeSet<String>,
}

impl AcceptedLicenses {
    pub fn add(&mut self, license_id: String) {
        self.ids.insert(license_id);
    }

    /// The licence still to be accepted before a Model of `repo` is downloaded, or none.
    pub fn pending_license(&self, repo: &str) -> Option<ModelLicense> {
        license_of(repo).filter(|license| !self.ids.contains(license.id))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model_source::ModelSource;
    use crate::test_support::TempDir;
    use crate::toolchain::presets::catalog;

    const PLAMO_REPO: &str = "pfnet/plamo-3-translate-2b-GGUF";

    // @behavior MD-055
    #[test]
    fn asks_to_accept_the_licence_of_a_plamo_model_whoever_converted_it() {
        let licenses = AcceptedLicenses::default();
        let is_asked = |repo: &str| licenses.pending_license(repo).is_some();

        let preset_repos: Vec<String> = catalog()
            .into_iter()
            .filter(|preset| preset.name.contains("PLaMo"))
            .filter_map(|preset| match preset.source {
                ModelSource::Repository { repo, .. } => Some(repo),
                ModelSource::File { .. } => None,
            })
            .collect();

        assert_eq!(preset_repos.len(), 2);
        assert!(preset_repos.iter().all(|repo| is_asked(repo)));
        assert!(is_asked("someone/PLaMo-3-Translate-2b-i1-GGUF"));
        assert!(!is_asked("unsloth/Qwen3-4B-Instruct-2507-GGUF"));
    }

    #[test]
    fn registers_commercial_use_where_both_texts_of_the_licence_say() {
        for license in LICENSES {
            let page = registration_page(license.id).unwrap();

            assert!(license.english_text.contains(page));
            assert!(license.japanese_text.contains(page));
        }
    }

    // @behavior MD-056
    #[test]
    fn asks_once_for_each_revision_of_a_licence() {
        let dir = TempDir::new("model-licenses");
        let license = license_of(PLAMO_REPO).unwrap();
        let mut licenses = AcceptedLicenses::load(dir.path()).unwrap();
        licenses.add("plamo-community-2025-02-25".to_string());
        let license_after_an_earlier_revision = licenses.pending_license(PLAMO_REPO);

        licenses.add(license.id.to_string());
        licenses.save(dir.path()).unwrap();
        let loaded_licenses = AcceptedLicenses::load(dir.path()).unwrap();

        assert_eq!(
            (
                license_after_an_earlier_revision,
                loaded_licenses.pending_license("pfnet/plamo-3-translate-0.8b-GGUF")
            ),
            (Some(license), None)
        );
    }
}
