use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::cleanup::clean_translations;
use crate::failure::Failure;
use crate::language::{Language, LanguagePair};
use crate::progress::{enter, Progress};
use crate::project::{CurrentProject, ResourceHold, Restoration, SegmentSpan, TranslationSource};
use crate::steps::{Mode, ModeRun, Steps};
use crate::timing::Phase;
use crate::timing::{PhaseTiming, Phases};
use crate::toolchain::{self, ModelSettings, ModelSlot, Resolver};
use crate::transcript::Segment;

mod batching;
pub mod commands;
mod dedicated;
#[cfg(test)]
pub mod fake_llama;
mod gguf;
mod language_model;
mod llama;
mod method;
mod plamo;
mod prompt;
mod repair;
mod resident;
mod settings;
mod speaker_labels;

use llama::{ServedModel, ServerProcess};
use method::TranslationMethod;
pub use resident::ResidentLlama;
pub use settings::TranslationSettings;
use speaker_labels::LabelledText;

/// The choices the Translate panel offers for one translation.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, specta::Type)]
#[serde(default)]
pub struct TranslationOptions {
    has_speaker_labels: bool,
    has_self_review: bool,
    /// The Rolling Summary's word limit, or none to keep no summary.
    summary_word_limit: Option<usize>,
    /// Whether a Simplified Cleanup follows a translation into `zh-TW`.
    is_simplified_cleaned: bool,
}

impl TranslationOptions {
    /// What the Translate dialog starts with, given the translation settings.
    pub fn starting_with(settings: &TranslationSettings) -> TranslationOptions {
        TranslationOptions {
            is_simplified_cleaned: settings.is_simplified_cleaned,
            ..TranslationOptions::default()
        }
    }
}

/// Everything a translation is asked to do besides the Project it reads.
pub struct TranslationPlan {
    /// The Language to translate into; the Project's Primary Language is where it starts from.
    pub target: Language,
    pub options: TranslationOptions,
    pub settings: TranslationSettings,
    pub scope: TranslationScope,
}

impl TranslationPlan {
    /// Whether a Simplified Cleanup follows this translation: asked for, into `zh-TW`.
    fn is_simplified_cleaned(&self) -> bool {
        self.options.is_simplified_cleaned && self.target == Language::TraditionalChinese
    }
}

/// Which Segments a translation writes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TranslationScope {
    /// Every Segment, written as a new translation file.
    Whole,
    /// Those at these positions, in order and each once, translated again into the translation
    /// there is and written as one change, each other keeping its translation.
    Segments(Vec<usize>),
}

impl TranslationScope {
    /// Only the Segments at `indexes`, however often and in whatever order they are named.
    pub fn of_segments(mut indexes: Vec<usize>) -> TranslationScope {
        indexes.sort_unstable();
        indexes.dedup();
        TranslationScope::Segments(indexes)
    }

    /// The positions of the Segments translated again, or none for every Segment.
    pub fn indexes(&self) -> Option<&[usize]> {
        match self {
            TranslationScope::Whole => None,
            TranslationScope::Segments(indexes) => Some(indexes),
        }
    }
}

/// What to translate: the Segments, the Languages they go between, and how.
struct TranslationJob<'a> {
    method: &'a TranslationMethod,
    segments: &'a [Segment],
    languages: LanguagePair,
    settings: TranslationSettings,
    /// The Translation Glossary's terms, empty when none is loaded.
    glossary_terms: &'a [(String, String)],
    /// The Rolling Summary's word limit, or none when it is off.
    summary_word_limit: Option<usize>,
    /// Whether the Model reviews where each translation belongs.
    has_self_review: bool,
    /// Whether Speaker Labels are kept out of what the Model is sent.
    has_speaker_labels: bool,
    /// The positions of the Segments translated again, or none for every Segment.
    chosen_indexes: &'a [usize],
}

impl TranslationJob<'_> {
    /// `text` as the Model is sent it: its Speaker Labels kept apart when they are to be.
    fn labelled_text(&self, text: &str) -> LabelledText {
        match self.has_speaker_labels {
            true => LabelledText::split_labels(text),
            false => LabelledText::new(text),
        }
    }
}

#[derive(Debug, Clone, Serialize, specta::Type)]
pub struct Translation {
    phases: Vec<PhaseTiming>,
    /// How many Segments of the original, retimed while it was translated, find no cue at their
    /// times in what was written.
    unmatched_count: usize,
}

/// Which llama-server a translation runs on.
pub enum LlamaServer<'a> {
    /// One started for this translation alone, stopped when it ends.
    Job,
    /// The Resident llama-server, freeing its Model `keep` after the translation ends.
    Router {
        resident: &'a ResidentLlama,
        preset_dir: &'a Path,
        keep: Duration,
    },
}

/// The llama-server a translation with `settings` runs on: the Resident llama-server, keeping
/// its Model for the chosen seconds, unless it is turned off.
pub fn llama_server<'a>(
    settings: &TranslationSettings,
    resident: &'a ResidentLlama,
    preset_dir: &'a Path,
) -> LlamaServer<'a> {
    if settings.has_resident_llama {
        LlamaServer::Router {
            resident,
            preset_dir,
            keep: Duration::from_secs(settings.model_keep_seconds),
        }
    } else {
        LlamaServer::Job
    }
}

impl LlamaServer<'_> {
    /// A cancelled translation leaves the Resident llama-server running, so its Model is freed as
    /// after any other translation.
    pub async fn release_cancelled(&self) {
        if let LlamaServer::Router { resident, keep, .. } = self {
            resident.release_after(*keep).await;
        }
    }
}

/// What this machine translates with, as its settings say. Finding llama-server runs it, so it is
/// looked for only once something is translated.
pub struct TranslationTools<'a> {
    pub resolver: Resolver,
    pub model_settings: ModelSettings,
    pub settings: TranslationSettings,
    /// Where the Resident llama-server's preset is written.
    pub preset_dir: PathBuf,
    pub resident: &'a ResidentLlama,
    pub ready_timeout: Duration,
}

impl TranslationTools<'_> {
    pub fn server(&self) -> LlamaServer<'_> {
        llama_server(&self.settings, self.resident, &self.preset_dir)
    }

    /// Translates `source` as `plan` asks within `run`, a Mode Run already holding what it writes.
    pub async fn translate<'a, P: Progress + Steps + Sync>(
        &self,
        run: &ModeRun<'a, P>,
        project: &'a CurrentProject,
        source: TranslationSource,
        plan: &TranslationPlan,
    ) -> Result<Translation, Failure> {
        let phases = Phases::start(TranslateMode::NAME, Phase::Preparation);
        let [llama] =
            toolchain::find_ready_executables(self.resolver.clone(), [toolchain::LLAMA]).await?;
        TranslateMode {
            llama: &llama,
            model_settings: &self.model_settings,
            plan,
            server: &self.server(),
            ready_timeout: self.ready_timeout,
        }
        .run(run, project, source, phases)
        .await
    }
}

/// The Translate Mode on the Current Resource: translates its Primary Language subtitle, whole or
/// its chosen Segments, as `plan` asks, on `server`.
pub struct TranslateMode<'a> {
    pub llama: &'a Path,
    pub model_settings: &'a ModelSettings,
    pub plan: &'a TranslationPlan,
    pub server: &'a LlamaServer<'a>,
    pub ready_timeout: Duration,
}

impl Mode for TranslateMode<'_> {
    const NAME: &'static str = "translate";
    type Target = TranslationSource;
    type Outcome = Translation;

    fn hold<'p>(
        &self,
        project: &'p CurrentProject,
    ) -> Result<(TranslationSource, ResourceHold<'p>), Failure> {
        project.hold_for_translation(
            self.plan.target,
            self.plan.scope.indexes().map(<[usize]>::to_vec),
        )
    }

    async fn run<'a, P: Progress + Steps + Sync>(
        &self,
        run: &ModeRun<'a, P>,
        project: &'a CurrentProject,
        source: TranslationSource,
        mut phases: Phases,
    ) -> Result<Translation, Failure> {
        let TranslateMode {
            llama,
            model_settings,
            plan,
            server,
            ready_timeout,
        } = *self;
        let model_settings = model_settings
            .clone()
            .with_project_model(ModelSlot::Translation, source.model.clone());
        let model_path = model_settings.ready_path(ModelSlot::Translation)?;
        let method = TranslationMethod::from_model_file(&model_path);
        let model = method.served_model(model_path);
        let ports = run.ports();
        let languages = LanguagePair {
            source: source.language,
            target: plan.target,
        };
        let glossary_terms = project
            .reload_translation_glossary()?
            .map_or_else(Vec::new, |glossary| glossary.terms_for(languages));
        let job = TranslationJob {
            method: &method,
            segments: &source.transcript.segments,
            languages,
            settings: plan.settings,
            has_speaker_labels: plan.options.has_speaker_labels,
            has_self_review: plan.options.has_self_review,
            summary_word_limit: plan.options.summary_word_limit,
            glossary_terms: &glossary_terms,
            chosen_indexes: plan.scope.indexes().unwrap_or_default(),
        };
        enter(ports, &mut phases, Phase::Loading);
        let on_batch = batch_display(ports, project, &source, plan);
        let result = match server {
            LlamaServer::Job => {
                translate_on_job_server(
                    ports,
                    llama,
                    &model,
                    ready_timeout,
                    &job,
                    &mut phases,
                    on_batch,
                )
                .await
            }
            LlamaServer::Router {
                resident,
                preset_dir,
                keep,
            } => {
                let result = async {
                    let base_url = resident
                        .load_model(ports, llama, &model, preset_dir, ready_timeout)
                        .await?;
                    translate_once_ready(
                        ports,
                        &base_url,
                        ready_timeout,
                        || false,
                        &job,
                        &mut phases,
                        on_batch,
                    )
                    .await
                }
                .await;
                resident.release_after(*keep).await;
                result
            }
        };
        let unmatched_count =
            write_translated_segments(project, &source, plan, result?)?.unmatched_count;
        ports.announce_project();
        Ok(Translation {
            phases: phases.finish(),
            unmatched_count,
        })
    }

    async fn release_cancelled(&self) {
        self.server.release_cancelled().await;
    }
}

/// Writes the Segments translated into `plan.target`, cleaned of Simplified Chinese when `plan`
/// asks for it: every translation, or those of the chosen Segments when translating them again.
fn write_translated_segments(
    project: &CurrentProject,
    source: &TranslationSource,
    plan: &TranslationPlan,
    mut translated_segments: Vec<Segment>,
) -> Result<Restoration, Failure> {
    if plan.is_simplified_cleaned() {
        clean_translations(&mut translated_segments);
    }
    match plan.scope.indexes() {
        None => project.write_translations(source, plan.target, translated_segments),
        Some(indexes) => {
            project.write_retranslations(source, plan.target, indexes, translated_segments)
        }
    }
}

/// Starts llama-server with `model` for this translation alone, translates once it is ready, and stops it.
async fn translate_on_job_server(
    ports: &(impl Progress + Steps),
    llama: &Path,
    model: &ServedModel,
    ready_timeout: Duration,
    job: &TranslationJob<'_>,
    phases: &mut Phases,
    on_batch: impl Fn(&[Segment], Option<SegmentSpan>),
) -> Result<Vec<Segment>, Failure> {
    let port = llama::free_port()?;
    let server = ServerProcess::start(ports, llama, &llama::server_args(model, port))?;
    let result = translate_once_ready(
        ports,
        &llama::base_url(port),
        ready_timeout,
        || server.has_exited(),
        job,
        phases,
        on_batch,
    )
    .await;
    server.stop(ports);
    result
}

/// Shows the Segments translated so far as `plan` asks on the Resource `source` was taken from,
/// cleaned of Simplified Chinese when it asks for that, and tells the webview, so each Batch
/// appears as it finishes.
fn batch_display<'a>(
    progress: &'a impl Progress,
    project: &'a CurrentProject,
    source: &'a TranslationSource,
    plan: &'a TranslationPlan,
) -> impl Fn(&[Segment], Option<SegmentSpan>) + 'a {
    let show = |segments: &[Segment]| {
        project.show_translations(source, plan.target, plan.scope.indexes(), segments)
    };
    move |translated_segments, pending_batch| {
        if plan.is_simplified_cleaned() {
            let mut cleaned_segments = translated_segments.to_vec();
            clean_translations(&mut cleaned_segments);
            show(&cleaned_segments);
        } else {
            show(translated_segments);
        }
        project.mark_pending_batch(pending_batch);
        progress.announce_project();
    }
}

/// Waits for llama-server to load its Model, then translates by the job's Translation Method,
/// handing `on_batch` what it hands on.
async fn translate_once_ready(
    progress: &impl Progress,
    base_url: &str,
    ready_timeout: Duration,
    has_exited: impl Fn() -> bool,
    job: &TranslationJob<'_>,
    phases: &mut Phases,
    on_batch: impl Fn(&[Segment], Option<SegmentSpan>),
) -> Result<Vec<Segment>, Failure> {
    llama::wait_until_ready(base_url, ready_timeout, has_exited).await?;
    job.method
        .translate(progress, base_url, job, phases, on_batch)
        .await
}

#[cfg(test)]
mod tests;
