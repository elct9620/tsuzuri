//! What a running Macro and the app tell each other. Each writes a file in the run's work
//! directory, then a line to the other saying it is there: what a Component writes to its output is
//! logged, and a subtitle's text is not to be.

use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::snapshot::{Snapshot, SnapshotSegment};
use crate::diarization::turns::SpeakerTurn;
use crate::language::Language;

/// The line a Macro writes once its request is there.
pub const REQUEST_LINE: &str = "request";
/// The line the app writes once its answer is there.
pub const ANSWER_LINE: &str = "answer";

/// What a Macro stops for, going on once the app has answered.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum MacroRequest {
    /// Check `segments`, which an edit returned, and write them over the Resource.
    Edit { segments: Vec<SnapshotSegment> },
    /// Translate into `to` as the Translate Mode does, every Segment, or only those at `segments`
    /// again into the translation there is.
    Translate {
        to: Language,
        segments: Option<Vec<usize>>,
    },
    /// Transcribe the whole media file as the Transcribe Mode does, over the subtitle there is.
    Transcribe,
    /// Diarize the whole media file as the Diarize Mode does, over the Speakers there are.
    Diarize,
    /// End the Macro with the refusal it was last answered, which its Script did not rescue. It
    /// waits for no answer.
    EndRefused,
}

/// What the app answers once it has carried out what a Macro asked for, or refused to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MacroAnswer {
    /// The Resource as it is now, which the Macro goes on with.
    pub snapshot: Snapshot,
    /// Why nothing was written, which the call raises in the Script.
    pub refusal: Option<String>,
    /// What a diarization heard, none for anything else asked for.
    pub speaker_turns: Option<Vec<SpeakerTurn>>,
}

/// The files of one Macro's run, in its work directory.
pub struct MacroExchange {
    snapshot: PathBuf,
    request: PathBuf,
    answer: PathBuf,
}

impl MacroExchange {
    pub fn new(directory: &Path) -> MacroExchange {
        MacroExchange {
            snapshot: directory.join("snapshot.json"),
            request: directory.join("request.json"),
            answer: directory.join("answer.json"),
        }
    }

    /// The Snapshot the Macro starts with.
    pub fn snapshot(&self) -> io::Result<Snapshot> {
        read_json(&self.snapshot)
    }

    pub fn write_snapshot(&self, snapshot: &Snapshot) -> io::Result<()> {
        write_json(&self.snapshot, snapshot)
    }

    pub fn request(&self) -> io::Result<MacroRequest> {
        read_json(&self.request)
    }

    pub fn write_request(&self, request: &MacroRequest) -> io::Result<()> {
        write_json(&self.request, request)
    }

    pub fn answer(&self) -> io::Result<MacroAnswer> {
        read_json(&self.answer)
    }

    pub fn write_answer(&self, answer: &MacroAnswer) -> io::Result<()> {
        write_json(&self.answer, answer)
    }
}

/// What the JSON file at `path` holds.
pub(super) fn read_json<T: for<'de> Deserialize<'de>>(path: &Path) -> io::Result<T> {
    Ok(serde_json::from_slice(&std::fs::read(path)?)?)
}

pub(super) fn write_json(path: &Path, value: &impl Serialize) -> io::Result<()> {
    std::fs::write(path, serde_json::to_vec(value)?)
}
