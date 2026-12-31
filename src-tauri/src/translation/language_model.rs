//! Translating with a language model: a Model that follows instructions, told what to do in a
//! prompt and answering in JSON. It translates in Batches that keep each Split Sentence whole,
//! repairs what it gets wrong, and may keep a Rolling Summary and review itself.

use super::llama::TranslationModel;
use super::repair::{self, BatchSurroundings};
use super::speaker_labels::LabelledText;
use super::{batching, TranslationJob};
use crate::failure::Failure;
use crate::language::LanguagePair;
use crate::progress::{enter, Progress};
use crate::project::SegmentSpan;
use crate::timing::{Phase, Phases};
use crate::transcript::Segment;

/// Lines on either side of chosen Segments shown for context: before them translated, after them
/// as source text.
const CONTEXT_LINES: usize = 3;

/// Looks for Split Sentences, then translates, on the llama-server at `base_url`.
pub async fn translate_in_batches(
    progress: &impl Progress,
    base_url: &str,
    job: &TranslationJob<'_>,
    phases: &mut Phases,
    on_batch: impl Fn(&[Segment], Option<SegmentSpan>),
) -> Result<Vec<Segment>, Failure> {
    let model = TranslationModel::new(base_url);
    enter(progress, phases, Phase::Detection);
    let split_sentences = find_split_sentences(&model, job, |done_count, total| {
        progress.report_count(Phase::Detection, done_count, total)
    })
    .await;
    enter(progress, phases, Phase::Translation);
    if !job.chosen_indexes.is_empty() {
        let total = job.chosen_indexes.len();
        return translate_chosen_segments(
            &model,
            job,
            &split_sentences,
            |segments, pending_batch| {
                let done_count = pending_batch.map_or(total, |span| {
                    job.chosen_indexes
                        .partition_point(|index| *index < span.first)
                });
                if done_count > 0 {
                    progress.report_count(Phase::Translation, done_count, total);
                }
                on_batch(segments, pending_batch);
            },
        )
        .await;
    }
    translate_segments(
        &model,
        job,
        &split_sentences,
        |translated_segments, pending_batch| {
            if !translated_segments.is_empty() {
                progress.report_count(
                    Phase::Translation,
                    translated_segments.len(),
                    job.segments.len(),
                );
            }
            on_batch(translated_segments, pending_batch);
        },
    )
    .await
}

/// Asks the Model for Split Sentences window by window, over every Segment or, with chosen
/// Segments, over them and a Batch size of Segments on each side; a window it cannot answer is
/// skipped.
async fn find_split_sentences(
    model: &TranslationModel,
    job: &TranslationJob<'_>,
    on_progress: impl Fn(usize, usize),
) -> Vec<Vec<usize>> {
    let search_range = batching::search_range(
        job.segments.len(),
        job.settings.batch_size,
        job.chosen_indexes,
    );
    let windows = batching::windows(search_range.len(), job.settings.batch_size);
    let mut split_sentences = Vec::new();
    for (position, window) in windows.iter().enumerate() {
        let lines: Vec<(usize, &str)> = window
            .clone()
            .map(|position| search_range.start + position)
            .map(|index| (index, job.segments[index].text.as_str()))
            .collect();
        match model
            .find_split_sentences(job.languages.source, &lines)
            .await
        {
            Ok(sentences) => {
                for sentence in sentences {
                    if !split_sentences.contains(&sentence) {
                        split_sentences.push(sentence);
                    }
                }
            }
            Err(failure) => log::warn!("skipped a window looking for split sentences: {failure:?}"),
        }
        on_progress(position + 1, windows.len());
    }
    split_sentences
}

/// The Rolling Summary rewritten with a Batch's lines, or the previous one when the Model cannot answer.
async fn rewrite_summary(
    model: &TranslationModel,
    languages: LanguagePair,
    previous_summary: Option<String>,
    batch_pairs: &[(String, String)],
    word_limit: usize,
) -> Option<String> {
    match model
        .rewrite_summary(
            languages,
            previous_summary.as_deref(),
            batch_pairs,
            word_limit,
        )
        .await
    {
        Ok(summary) => Some(summary),
        Err(failure) => {
            log::warn!("kept the previous rolling summary: {failure:?}");
            previous_summary
        }
    }
}

/// Translates the chosen Segments again in Batches that keep each Split Sentence among them
/// whole, carrying the translated lines before them as reference, the source text of a Split
/// Sentence begun before the first of them, and the source lines after them; every other Segment
/// keeps its translation. `on_batch` is handed the Segments as they stand and the Batch to
/// translate next, before the first Batch and after each.
async fn translate_chosen_segments(
    model: &TranslationModel,
    job: &TranslationJob<'_>,
    split_sentences: &[Vec<usize>],
    on_batch: impl Fn(&[Segment], Option<SegmentSpan>),
) -> Result<Vec<Segment>, Failure> {
    let indexes = job.chosen_indexes;
    let (first, last) = (indexes[0], indexes[indexes.len() - 1]);
    let labelled_texts: Vec<LabelledText> = indexes
        .iter()
        .map(|index| job.labelled_text(&job.segments[*index].text))
        .collect();
    let mut translated_pairs: Vec<(String, String)> = job.segments[..first]
        .iter()
        .filter_map(|segment| {
            segment
                .translation
                .as_ref()
                .map(|translation| (segment.text.clone(), translation.clone()))
        })
        .collect();
    translated_pairs.drain(..translated_pairs.len().saturating_sub(CONTEXT_LINES));
    let preceding_text = sentence_head_text(job.segments, split_sentences, first);
    let following_lines: Vec<&str> = job.segments[last + 1..]
        .iter()
        .take(CONTEXT_LINES)
        .map(|segment| segment.text.as_str())
        .collect();
    let following_text = (!following_lines.is_empty()).then(|| following_lines.join(" "));
    let chosen_sentences = batching::chosen_sentences(split_sentences, indexes);
    let ranges = batching::batches(indexes.len(), job.settings.batch_size, &chosen_sentences);
    let span_at = |at: usize| {
        ranges.get(at).map(|range| SegmentSpan {
            first: indexes[range.start],
            last: indexes[range.end - 1],
        })
    };
    let mut segments = job.segments.to_vec();
    on_batch(&segments, span_at(0));
    for (at, range) in ranges.iter().cloned().enumerate() {
        let lines: Vec<(usize, &str)> = range
            .clone()
            .map(|position| {
                (
                    indexes[position],
                    labelled_texts[position].dialogue.as_str(),
                )
            })
            .collect();
        let is_last_batch = at + 1 == ranges.len();
        let translations = translate_lines(
            model,
            job,
            &lines,
            &mut translated_pairs,
            BatchSurroundings {
                summary: None,
                preceding_text: (at == 0).then_some(preceding_text.as_deref()).flatten(),
                following_text: is_last_batch.then_some(following_text.as_deref()).flatten(),
            },
        )
        .await?;
        for ((position, (index, _)), translation) in range.zip(lines).zip(translations) {
            if let Some(translation) = translation {
                segments[index].translation = Some(labelled_texts[position].reattach(&translation));
            }
        }
        on_batch(&segments, span_at(at + 1));
    }
    Ok(segments)
}

/// Translates one Batch of `lines`, each a Segment's index and its dialogue, after the lines in
/// `translated_pairs`, and answers each line's translation in order, none for a line the Model
/// left out; each line translated joins `translated_pairs`.
async fn translate_lines(
    model: &TranslationModel,
    job: &TranslationJob<'_>,
    lines: &[(usize, &str)],
    translated_pairs: &mut Vec<(String, String)>,
    surroundings: BatchSurroundings<'_>,
) -> Result<Vec<Option<String>>, Failure> {
    let answer = repair::translate_batch(model, job, lines, translated_pairs, surroundings).await?;
    Ok(lines
        .iter()
        .map(|(index, dialogue)| {
            let translation = answer.get(index).cloned();
            if let Some(translation) = &translation {
                translated_pairs.push((dialogue.to_string(), translation.clone()));
            }
            translation
        })
        .collect())
}

/// The source text of the Split Sentence `first` goes on from, the part of it before `first`;
/// none when `first` starts its sentence.
fn sentence_head_text(
    segments: &[Segment],
    split_sentences: &[Vec<usize>],
    first: usize,
) -> Option<String> {
    let sentence = split_sentences
        .iter()
        .find(|sentence| sentence.contains(&first))?;
    let head: Vec<&str> = sentence
        .iter()
        .filter(|index| **index < first)
        .map(|index| segments[*index].text.as_str())
        .collect();
    (!head.is_empty()).then(|| head.join(" "))
}

/// Translates the Segments Batch by Batch, keeping each Split Sentence in one Batch,
/// each Batch carrying the last lines translated before it; `on_batch` is handed the Segments
/// translated so far and the Batch to translate next, before the first Batch and after each.
pub(super) async fn translate_segments(
    model: &TranslationModel,
    job: &TranslationJob<'_>,
    split_sentences: &[Vec<usize>],
    on_batch: impl Fn(&[Segment], Option<SegmentSpan>),
) -> Result<Vec<Segment>, Failure> {
    let labelled_texts: Vec<LabelledText> = job
        .segments
        .iter()
        .map(|segment| job.labelled_text(&segment.text))
        .collect();
    let mut translated_segments: Vec<Segment> = Vec::with_capacity(job.segments.len());
    let mut translated_pairs: Vec<(String, String)> = Vec::new();
    let mut summary: Option<String> = None;
    let ranges = batching::batches(job.segments.len(), job.settings.batch_size, split_sentences);
    let span_at = |at: usize| {
        ranges.get(at).map(|range| SegmentSpan {
            first: range.start,
            last: range.end - 1,
        })
    };
    on_batch(&translated_segments, span_at(0));
    for (at, range) in ranges.iter().cloned().enumerate() {
        let lines: Vec<(usize, &str)> = range
            .clone()
            .map(|index| (index, labelled_texts[index].dialogue.as_str()))
            .collect();
        let translations = translate_lines(
            model,
            job,
            &lines,
            &mut translated_pairs,
            BatchSurroundings {
                summary: summary.as_deref(),
                ..BatchSurroundings::default()
            },
        )
        .await?;
        for ((index, _), translation) in lines.into_iter().zip(translations) {
            let translation = translation.ok_or_else(|| Failure::LlamaRequest {
                detail: format!("answered without line {index}"),
            })?;
            translated_segments.push(Segment {
                translation: Some(labelled_texts[index].reattach(&translation)),
                ..job.segments[index].clone()
            });
        }
        if let Some(word_limit) = job.summary_word_limit {
            let batch_pairs = &translated_pairs[translated_pairs.len() - range.len()..];
            summary = rewrite_summary(model, job.languages, summary, batch_pairs, word_limit).await;
        }
        on_batch(&translated_segments, span_at(at + 1));
    }
    Ok(translated_segments)
}
