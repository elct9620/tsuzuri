use std::path::{Path, PathBuf};

use super::dedicated::{self, DedicatedModel};
use super::gguf::GgufMetadata;
use super::llama::{ServedModel, ServerOptions};
use super::{language_model, TranslationJob};
use crate::failure::Failure;
use crate::progress::Progress;
use crate::project::SegmentSpan;
use crate::timing::Phases;
use crate::transcript::Segment;

/// How the translation Model is asked for translations, which follows from the kind of Model it is.
pub enum TranslationMethod {
    /// A language model, told in a prompt what to translate and how.
    LanguageModel,
    /// A Model made only to translate, sent each Segment on its own.
    Dedicated(Box<dyn DedicatedModel>),
}

impl TranslationMethod {
    /// How the Model in the file at `path` is asked, by the metadata the file starts with. A file that
    /// cannot be read is taken for a language model's, and llama-server says what is wrong with it.
    pub fn from_model_file(path: &Path) -> TranslationMethod {
        let metadata = GgufMetadata::read(path).unwrap_or_else(|error| {
            log::warn!("took {} for a language model: {error}", path.display());
            GgufMetadata::default()
        });
        match dedicated::from_metadata(&metadata) {
            Some(model) => TranslationMethod::Dedicated(model),
            None => TranslationMethod::LanguageModel,
        }
    }

    /// The Model at `path`, with what llama-server loads it with.
    pub fn served_model(&self, path: PathBuf) -> ServedModel {
        ServedModel {
            path,
            options: self.server_options(),
        }
    }

    fn server_options(&self) -> ServerOptions {
        match self {
            TranslationMethod::LanguageModel => ServerOptions {
                // Subtitles need no reasoning, and a thinking Model spends most of each request on it.
                chat_template_kwargs: Some(r#"{"enable_thinking":false}"#),
            },
            TranslationMethod::Dedicated(model) => model.server_options(),
        }
    }

    /// Translates what `job` asks on the llama-server at `base_url`, handing `on_batch` the
    /// Segments translated so far and the Batch to translate next, before the first Batch and
    /// after each.
    pub async fn translate(
        &self,
        progress: &impl Progress,
        base_url: &str,
        job: &TranslationJob<'_>,
        phases: &mut Phases,
        on_batch: impl Fn(&[Segment], Option<SegmentSpan>),
    ) -> Result<Vec<Segment>, Failure> {
        match self {
            TranslationMethod::LanguageModel => {
                language_model::translate_in_batches(progress, base_url, job, phases, on_batch)
                    .await
            }
            TranslationMethod::Dedicated(model) => {
                dedicated::translate_line_by_line(
                    model.as_ref(),
                    progress,
                    base_url,
                    job,
                    phases,
                    on_batch,
                )
                .await
            }
        }
    }
}
