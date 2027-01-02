use std::path::{Path, PathBuf};
use std::time::Instant;

use serde::Serialize;

use crate::cleanup::clean_texts;
use crate::conversion;
use crate::failure::Failure;
use crate::language::Language;
use crate::progress::{enter, Progress};
use crate::project::{
    CurrentProject, MacroTarget, ResourceHold, SegmentSpan, TranscriptionRequest,
    TranscriptionScope, TranscriptionTarget,
};
use crate::steps::{convert_speech, run_step, Mode, ModeRun, Steps, WorkDir, TRANSCRIPTION_STEP};
use crate::timing::Phase;
use crate::timing::{PhaseTiming, Phases};
use crate::toolchain::{self, ModelSettings, ModelSlot, Resolver};
use crate::transcript::{Transcript, WrittenText};
use crate::translation::ResidentLlama;

pub mod commands;
pub mod settings;
mod whisper;

use settings::TranscriptionSettings;
use whisper::TranscriptionPlan;

#[derive(Debug, Clone, Serialize, specta::Type)]
pub struct Transcription {
    #[specta(type = specta_typescript::Number)]
    audio_seconds: f64,
    #[specta(type = specta_typescript::Number)]
    transcribe_seconds: f64,
    phases: Vec<PhaseTiming>,
    /// The positions of the Segments written within an Audio Window, none for the whole media file.
    written_span: Option<SegmentSpan>,
}

pub struct Executables {
    pub ffmpeg: PathBuf,
    pub whisper: PathBuf,
}

/// What this machine transcribes with, as its settings say. Finding the executables runs them, so
/// they are looked for only once something is transcribed.
pub struct TranscriptionTools<'a> {
    pub resolver: Resolver,
    pub model_settings: ModelSettings,
    pub settings: TranscriptionSettings,
    pub resident: &'a ResidentLlama,
}

impl TranscriptionTools<'_> {
    /// Finds the executables a transcription runs, once the translation Model has made way for
    /// whisper's, as only one Model is loaded at a time.
    async fn prepare(&self, steps: &impl Steps) -> Result<Executables, Failure> {
        self.resident.make_room(steps).await;
        let [ffmpeg, whisper] = toolchain::find_ready_executables(
            self.resolver.clone(),
            [toolchain::FFMPEG, toolchain::WHISPER],
        )
        .await?;
        Ok(Executables { ffmpeg, whisper })
    }

    /// Transcribes the whole media file of the Resource the Macro of `run` started on, over a
    /// subtitle it may have, under the hold the Macro already has. Its intermediate files are kept
    /// in `work` until the Macro ends.
    pub async fn transcribe<'a, P: Progress + Steps + Sync>(
        &self,
        run: &ModeRun<'a, P>,
        project: &'a CurrentProject,
        target: &MacroTarget,
        work: &Path,
    ) -> Result<Transcription, Failure> {
        let phases = Phases::start(TranscribeMode::NAME, Phase::Preparation);
        let request = TranscriptionRequest {
            is_overwrite_allowed: true,
            scope: TranscriptionScope::Whole,
        };
        let job = project.macro_transcription_target(target, request)?;
        TranscribeMode {
            executables: &self.prepare(run.ports()).await?,
            models: &self.model_settings,
            settings: self.settings,
            request,
            work,
        }
        .run(run, project, job, phases)
        .await
    }
}

/// The Transcribe Mode on the Current Resource: converts its media file, or the Audio Window
/// asked for, runs whisper-cli and writes what it heard as the Primary Language subtitle.
pub struct TranscribeMode<'a> {
    pub executables: &'a Executables,
    pub models: &'a ModelSettings,
    pub settings: TranscriptionSettings,
    pub request: TranscriptionRequest,
    pub work: &'a Path,
}

impl Mode for TranscribeMode<'_> {
    const NAME: &'static str = "transcribe";
    type Target = TranscriptionTarget;
    type Outcome = Transcription;

    fn hold<'p>(
        &self,
        project: &'p CurrentProject,
    ) -> Result<(TranscriptionTarget, ResourceHold<'p>), Failure> {
        project.hold_for_transcription(self.request)
    }

    async fn run<'a, P: Progress + Steps + Sync>(
        &self,
        run: &ModeRun<'a, P>,
        project: &'a CurrentProject,
        job: TranscriptionTarget,
        mut phases: Phases,
    ) -> Result<Transcription, Failure> {
        let TranscribeMode {
            executables,
            models,
            settings,
            work,
            ..
        } = *self;
        let ports = run.ports();
        let input = job.media.as_path();
        let models = models
            .clone()
            .with_project_model(ModelSlot::Transcription, job.model.clone());
        let settings = settings.with_overrides(job.overrides);
        let is_cleaned =
            settings.is_simplified_cleaned && job.language == Language::TraditionalChinese;
        let model = models.ready_path(ModelSlot::Transcription)?;
        let vad = settings
            .has_vad
            .then(|| models.ready_path(ModelSlot::Vad))
            .transpose()?;
        let plan = TranscriptionPlan {
            model: &model,
            vad: vad.as_deref(),
            language: job.language,
            settings,
        };
        run.keep(WorkDir::try_new(work)?);
        let wav = work.join("audio.wav");
        let srt_prefix = work.join("transcript");

        let audio_bytes = convert_speech(
            ports,
            &mut phases,
            &executables.ffmpeg,
            input,
            job.window,
            &wav,
        )
        .await?;

        enter(ports, &mut phases, Phase::Loading);
        let start = Instant::now();
        project.show_transcript(project.kept_segments(&job)?);
        ports.announce_project();
        run_step(
            ports,
            TRANSCRIPTION_STEP,
            &executables.whisper,
            &whisper::transcription_args(&plan, &wav, &srt_prefix),
            |line| {
                if line.starts_with(whisper::START_MARK) {
                    enter(ports, &mut phases, Phase::Transcription);
                } else if let Some(percent) = whisper::progress(line) {
                    ports.report(Phase::Transcription, Some(percent));
                }
            },
            |line| {
                if let Some(mut segment) = whisper::segment(line) {
                    if is_cleaned {
                        clean_texts(std::slice::from_mut(&mut segment));
                    }
                    project.push_segment(match job.window {
                        Some(window) => window.segment_in_media(segment),
                        None => segment,
                    });
                    ports.announce_project();
                }
            },
        )
        .await?;
        let transcribe_seconds = start.elapsed().as_secs_f64();

        let mut srt = std::fs::read_to_string(srt_prefix.with_extension("srt"))?;
        // What whisper-cli wrote must read as a Transcript before it replaces the subtitle.
        let mut transcript = Transcript::from_srt(&srt)?;
        if is_cleaned {
            clean_texts(&mut transcript.segments);
            srt = transcript.to_srt(WrittenText::Original);
        }
        let written_span = project.write_transcription(&job, srt)?;
        ports.announce_project();
        Ok(Transcription {
            audio_seconds: conversion::audio_seconds(audio_bytes),
            transcribe_seconds,
            phases: phases.finish(),
            written_span,
        })
    }
}

#[cfg(all(test, unix))]
mod tests;
