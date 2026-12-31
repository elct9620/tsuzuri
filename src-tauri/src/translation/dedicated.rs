//! Translating with a Model made only to translate. It follows no instructions, so each Segment
//! goes out on its own as the Model's family asks for it, and what comes back is its translation.

use std::ops::Range;

use super::batching;
use super::gguf::GgufMetadata;
use super::llama::{AnswerError, ChatCompletionClient, ServerOptions};
use super::plamo;
use super::repair::{self, Verdict};
use super::speaker_labels::LabelledText;
use super::TranslationJob;
use crate::failure::Failure;
use crate::language::LanguagePair;
use crate::progress::{enter, Progress};
use crate::project::SegmentSpan;
use crate::timing::{Phase, Phases};
use crate::transcript::Segment;

/// Lines on either side of the one translated shown for context, so a sentence cut across them
/// reads whole.
const CONTEXT_LINES: usize = 2;

/// What one family of Models made only to translate is loaded with, can do, and is asked.
pub trait DedicatedModel: Send + Sync {
    /// What llama-server loads the Model with besides what every Model is.
    fn server_options(&self) -> ServerOptions;

    /// Whether a request can carry the Translation Glossary's terms.
    fn has_glossary(&self) -> bool;

    /// The chat completion that asks for one line's translation, as the Model's own template
    /// takes it.
    fn request(&self, line: &LineRequest<'_>) -> serde_json::Value;
}

/// One line to translate and what it is read with.
#[derive(Debug, Clone, Copy)]
pub struct LineRequest<'a> {
    pub languages: LanguagePair,
    pub text: &'a str,
    /// The source text of the lines around it, in order, which is not to be translated; none for
    /// a line that stands alone.
    pub context: Option<&'a str>,
    /// The Translation Glossary's terms the line uses; none for a Model that takes none.
    pub glossary_terms: &'a [(String, String)],
}

/// Makes the Model a file of one family holds, or none for a file of another.
type FromMetadata = fn(&GgufMetadata) -> Option<Box<dyn DedicatedModel>>;

/// Every family known.
const FAMILIES: [FromMetadata; 1] = [plamo::from_metadata];

/// The Model a file with `metadata` holds, or none when no family made only to translate is.
pub fn from_metadata(metadata: &GgufMetadata) -> Option<Box<dyn DedicatedModel>> {
    FAMILIES
        .iter()
        .find_map(|from_metadata| from_metadata(metadata))
}

/// Translates every Segment, or the chosen ones, one request each, on the llama-server at
/// `base_url`. `on_batch` is handed what it is for a language model, a Batch being only how many
/// are shown at once.
pub async fn translate_line_by_line(
    model: &dyn DedicatedModel,
    progress: &impl Progress,
    base_url: &str,
    job: &TranslationJob<'_>,
    phases: &mut Phases,
    on_batch: impl Fn(&[Segment], Option<SegmentSpan>),
) -> Result<Vec<Segment>, Failure> {
    enter(progress, phases, Phase::Translation);
    let lines = LineTranslator {
        model,
        client: ChatCompletionClient::new(base_url),
        job,
        labelled_texts: job
            .segments
            .iter()
            .map(|segment| job.labelled_text(&segment.text))
            .collect(),
    };
    let is_whole = job.chosen_indexes.is_empty();
    let indexes: Vec<usize> = match is_whole {
        true => (0..job.segments.len()).collect(),
        false => job.chosen_indexes.to_vec(),
    };
    let mut segments = job.segments.to_vec();
    let mut done_count = 0;
    for range in batching::batches(indexes.len(), job.settings.batch_size, &[]) {
        let batch = &indexes[range];
        let (first, last) = (batch[0], batch[batch.len() - 1]);
        let shown_count = if is_whole { first } else { segments.len() };
        on_batch(&segments[..shown_count], Some(SegmentSpan { first, last }));
        for index in batch {
            segments[*index].translation = Some(lines.translation(*index).await?);
            done_count += 1;
            progress.report_count(Phase::Translation, done_count, indexes.len());
        }
    }
    on_batch(&segments, None);
    Ok(segments)
}

struct LineTranslator<'a> {
    model: &'a dyn DedicatedModel,
    client: ChatCompletionClient,
    job: &'a TranslationJob<'a>,
    /// Every Segment's text as the Model is sent it.
    labelled_texts: Vec<LabelledText>,
}

impl LineTranslator<'_> {
    /// The translation of the Segment at `index`, its Speaker Labels put back. The same request
    /// only gets the same answer, so a line that fails its checks is asked for again with less
    /// context.
    async fn translation(&self, index: usize) -> Result<String, Failure> {
        let labelled_text = &self.labelled_texts[index];
        let dialogue = labelled_text.dialogue.as_str();
        if dialogue.trim().is_empty() {
            return Ok(labelled_text.reattach(dialogue));
        }
        let glossary_terms = match self.model.has_glossary() {
            true => repair::used_terms(self.job.glossary_terms, &[(index, dialogue)]),
            false => Vec::new(),
        };
        let mut imperfect_translation = None;
        let mut reason = String::new();
        for context in self.contexts(index).iter().take(self.job.settings.retries) {
            let line = LineRequest {
                languages: self.job.languages,
                text: dialogue,
                context: context.as_deref(),
                glossary_terms: &glossary_terms,
            };
            match self.client.answer(self.model.request(&line)).await {
                Ok(translation) => match judge(&line, &translation) {
                    Verdict::Pass => return Ok(labelled_text.reattach(&translation)),
                    Verdict::Fault(fault) => reason = fault,
                    Verdict::Flaw(flaw) => {
                        reason = flaw;
                        imperfect_translation.get_or_insert(translation);
                    }
                },
                Err(AnswerError::MalformedAnswer(detail)) => reason = detail,
                Err(AnswerError::FailedRequest(failure)) => return Err(failure),
            }
        }
        let translation =
            repair::fallback_translation(index, dialogue, imperfect_translation, &reason);
        Ok(labelled_text.reattach(&translation))
    }

    /// What to read the Segment at `index` with, each a request of its own: the source text on
    /// both sides, then only the text before it. A first Segment has none before it, so it is
    /// then asked for alone.
    fn contexts(&self, index: usize) -> Vec<Option<String>> {
        let end = (index + 1 + CONTEXT_LINES).min(self.labelled_texts.len());
        let preceding_lines = self.dialogue_lines(index.saturating_sub(CONTEXT_LINES)..index);
        let following_lines = self.dialogue_lines(index + 1..end);
        let mut contexts = vec![
            [preceding_lines.clone(), following_lines].concat(),
            preceding_lines,
        ];
        contexts.dedup();
        contexts
            .into_iter()
            .map(|lines| (!lines.is_empty()).then(|| lines.join("\n")))
            .collect()
    }

    /// The dialogue of each Segment in `range` that has any.
    fn dialogue_lines(&self, range: Range<usize>) -> Vec<&str> {
        self.labelled_texts[range]
            .iter()
            .map(|labelled_text| labelled_text.dialogue.trim())
            .filter(|dialogue| !dialogue.is_empty())
            .collect()
    }
}

/// Judges a line's translation as a language model's is, but for a line all in brackets, such as
/// a sound, whose translation rightly is too.
fn judge(line: &LineRequest<'_>, translation: &str) -> Verdict {
    if translation.is_empty() {
        return Verdict::Fault("answered nothing".to_string());
    }
    if repair::is_placeholder(translation) && !is_bracketed(line.text) {
        return repair::placeholder_fault();
    }
    repair::judge_line(line.text, translation, line.languages, line.glossary_terms)
}

fn is_bracketed(text: &str) -> bool {
    const BRACKETS: [(char, char); 8] = [
        ('(', ')'),
        ('[', ']'),
        ('*', '*'),
        ('（', '）'),
        ('［', '］'),
        ('【', '】'),
        ('〔', '〕'),
        ('〈', '〉'),
    ];
    let text = text.trim();
    BRACKETS
        .iter()
        .any(|(open, close)| text.starts_with(*open) && text.ends_with(*close))
}

#[cfg(test)]
mod tests;
