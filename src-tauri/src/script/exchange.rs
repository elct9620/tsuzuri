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
/// The line the app writes once its response is there.
pub const RESPONSE_LINE: &str = "response";

/// What a Macro stops for, going on once the app has responded.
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
    /// Run the Macro `id`, of the Script asking or of another, on the Resource as it is now.
    Run { id: String },
    /// Save the Resource as it is now in an Export Format where the user picks.
    Export(ExportParams),
    /// Fail the Macro with the refusal it was last given, which its Script did not rescue. It waits
    /// for no response.
    Fail,
}

/// Which Export Format a Macro saves in, of its own Script or of another, with the export options.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExportParams {
    pub id: String,
    pub has_speakers: bool,
    pub has_blank_lines: bool,
}

/// What the app responds with once it has carried out what a Macro asked for, or refused to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MacroResponse {
    /// The Resource as it is now, which the Macro goes on with.
    pub snapshot: Snapshot,
    /// Why nothing was written, which the call raises in the Script.
    pub refusal: Option<String>,
    /// What a diarization heard, none for anything else asked for.
    pub speaker_turns: Option<Vec<SpeakerTurn>>,
    /// Whether an export was saved rather than cancelled by the user, none for anything else asked
    /// for.
    pub is_saved: Option<bool>,
}

/// The files of one Macro's run, in its work directory.
pub struct MacroExchange {
    snapshot: PathBuf,
    request: PathBuf,
    response: PathBuf,
}

impl MacroExchange {
    pub fn new(directory: &Path) -> MacroExchange {
        MacroExchange {
            snapshot: directory.join("snapshot.json"),
            request: directory.join("request.json"),
            response: directory.join("response.json"),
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

    pub fn response(&self) -> io::Result<MacroResponse> {
        read_json(&self.response)
    }

    pub fn write_response(&self, response: &MacroResponse) -> io::Result<()> {
        write_json(&self.response, response)
    }
}

/// What the JSON file at `path` holds.
pub(super) fn read_json<T: for<'de> Deserialize<'de>>(path: &Path) -> io::Result<T> {
    Ok(serde_json::from_slice(&std::fs::read(path)?)?)
}

pub(super) fn write_json(path: &Path, value: &impl Serialize) -> io::Result<()> {
    std::fs::write(path, serde_json::to_vec(value)?)
}
