use std::path::PathBuf;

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
}

impl TranslationMethod {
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
        }
    }
}
