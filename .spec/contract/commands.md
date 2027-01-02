# Commands

The Tauri commands the webview invokes. The frontend depends on these names and arguments, so each is kept to one implementation, and the webview calls them through `src/ipc/bindings.ts`, generated from these signatures. A command that fails answers a Failure, never text. A command that changes the Project emits `project-changed`, and the webview asks `current_project` for what it now holds.

## Includes

- `src-tauri/src/**/*.rs`

## `model_settings`

The Model Source chosen for each Model Slot, the path its Model is found at, whether that file exists, the file extensions a Model for the slot has, and which of the slot's Preset Models it is, as its place among them, or none.

```rust
pub fn model_settings(app: AppHandle) -> Result<ModelSettingsView, Failure> {}
```

## `choose_model`

Remember a Model Source for one slot, as `{"kind":"file","path":…}` or `{"kind":"repository","repo":…,"file":…,"commit":…}`, and answer the slots' new state.

```rust
pub fn choose_model(app: AppHandle, slot: ModelSlot, source: ModelSource) -> Result<ModelSettingsView, Failure> {}
```

## `preset_models`

The Preset Models of `slot`, each with its Model Slot, name, quantization, Model Source and size in bytes, in the order the settings offer them.

```rust
pub fn preset_models(slot: ModelSlot) -> Vec<PresetModel> {}
```

## `pending_model_license`

The licence the user has yet to accept on this computer before a Model of the Hugging Face Repository `repo` is downloaded - its id naming the revision, its name, the attribution it asks for and its text in English and Japanese - or none when its Models need none or it was accepted.

```rust
pub fn pending_model_license(app: AppHandle, repo: String) -> Result<Option<ModelLicense>, Failure> {}
```

## `accept_model_license`

Remember that the user accepted the licence `id`, for every Model under it.

```rust
pub fn accept_model_license(app: AppHandle, id: String) -> Result<(), Failure> {}
```

## `open_license_registration`

Open the page where commercial use under the licence `id` is registered in the system's browser. The page is kept with the licence on the Rust side, like the sponsorship page, so the webview cannot have any other address opened.

```rust
pub fn open_license_registration(id: String) -> Result<(), Failure> {}
```

## `download_model`

Download `file` of the Hugging Face Repository `repo` (`owner/name`) at `revision`, the main branch when none, into the Hugging Face Cache, emitting `model-download-progress` as it arrives, and answer it as a Model Source at the commit it was downloaded at. A file the cache already holds at a commit `revision` names is answered without a request. No Mode waits for it and it waits for none; the same file already downloading is refused as `model-downloading`, and one cancelled answers `model-download-cancelled`.

```rust
pub async fn download_model(app: AppHandle, downloads: State<'_, ModelDownloads>, repo: String, file: String, revision: Option<String>) -> Result<ModelSource, Failure> {}
```

## `repository_files`

The files of the Hugging Face Repository `repo` (`owner/name`) at its main branch a Model for `slot` can be, each with its path in the Repository and its size in bytes, in the Repository's order.

```rust
pub async fn repository_files(app: AppHandle, repo: String, slot: ModelSlot) -> Result<Vec<RepositoryFile>, Failure> {}
```

## `cancel_model_download`

Stop downloading `file` of `repo`; nothing happens when it is not downloading.

```rust
pub fn cancel_model_download(downloads: State<'_, ModelDownloads>, repo: String, file: String) {}
```

## `component_statuses`

Whether each Component is ready to run, and where it was found. Finding them runs executables, so it runs off the main thread and the window keeps drawing meanwhile.

```rust
pub async fn component_statuses(app: AppHandle) -> Result<Vec<ComponentStatus>, Failure> {}
```

## `choose_component`

Remember an executable for one Component and answer the statuses afterwards, found off the main thread like `component_statuses`.

```rust
pub async fn choose_component(app: AppHandle, name: String, path: PathBuf) -> Result<Vec<ComponentStatus>, Failure> {}
```

## `forget_component`

Forget the executable chosen for one Component, so it is found again by Detection or as a Bundled Variant, and answer the statuses afterwards like `choose_component`.

```rust
pub async fn forget_component(app: AppHandle, name: String) -> Result<Vec<ComponentStatus>, Failure> {}
```

## `transcribe`

Run the Transcribe Mode on the Current Resource's media file in the Primary Language, with the Project's Transcription Settings and Project Model where it sets them and the general ones elsewhere, emitting a `pipeline-progress` event as each Phase starts and as its percentage changes and `project-changed` as each Segment arrives. The Resource's original subtitle is written from what whisper-cli wrote, refused when it exists unless `overwrite`, and each cue of its translations that has the times of a cue written takes that cue's Speaker; the answer is how long the audio is and the seconds each Phase took. The `scope` is `{"kind":"whole"}`, `{"kind":"rest","first":i}` or `{"kind":"span","first":i,"last":j}` by the positions the Current Resource shows: a scope other than whole transcribes only its Audio Window, keeps every Segment starting outside it, and answers as `written_span` the positions of the Segments it wrote, none when it wrote none. A position the Segments do not have is refused before any Step runs.

```rust
pub async fn transcribe(app: AppHandle, current: State<'_, CurrentProject>, mode_lock: State<'_, ModeLock>, processes: State<'_, Processes>, resident: State<'_, ResidentLlama>, overwrite: bool, scope: TranscriptionScope) -> Result<Transcription, Failure> {}
```

## `diarize`

Run the Diarize Mode on the Current Resource: convert its whole media file, run the diarize Step with the diarization Model, and give each Segment of its Primary Language subtitle the Speaker heard longest during it, writing that subtitle once after keeping it as a Backup, and each cue of its translations with the times of a Segment that Speaker. It emits `pipeline-progress` as each Phase starts and as the diarize Step's percentage changes, and answers how long the audio is and the seconds each Phase took. A Resource without a media file or a Primary Language subtitle is refused before any Step runs.

```rust
pub async fn diarize(app: AppHandle, current: State<'_, CurrentProject>, mode_lock: State<'_, ModeLock>, processes: State<'_, Processes>, resident: State<'_, ResidentLlama>) -> Result<Diarization, Failure> {}
```

## `scan_scripts`

What each Script registers, by its origin and file name, those in the `scripts` folder of the app's settings before those in the open Project's `.tsuzuri/scripts/`, or why it does not load: a declaration it cannot read, a script API it was not written for, a load longer than a second, or what it raised. A Script is loaded again only once its source changes, or every one when `is_forced`; each loads in its own script Step. Each is listed with the SHA-256 `digest` of what its file held; a Project's Script the user has not trusted by that digest is listed as not `is_trusted`, and nothing of it is loaded.

```rust
pub async fn scan_scripts(app: AppHandle, current: State<'_, CurrentProject>, processes: State<'_, Processes>, registry: State<'_, ScriptRegistry>, is_forced: bool) -> Result<Vec<ScannedScript>, Failure> {}
```

## `script_content`

What the file of `script`, as `run_macro` takes one, holds now: its `text`, where a byte that is not text reads as U+FFFD, its `digest` as `scan_scripts` tells one, and whether it `is_trusted`. Nothing of it runs.

```rust
pub fn script_content(app: AppHandle, current: State<'_, CurrentProject>, script: ScriptFile) -> Result<ScriptContentView, Failure> {}
```

## `trust_script`

Trust on this machine every Project's Script whose file holds what `digest`, as `scan_scripts` or `script_content` tells it, was made of. A Script changed since has another digest, so it stays untrusted. It loads nothing; the next scan does.

```rust
pub fn trust_script(app: AppHandle, digest: String) -> Result<(), Failure> {}
```

## `run_macro`

Run the Macro `id` of `script`, named by its origin, `user` or `project`, and its file name, as a Mode on the Current Resource, holding every subtitle of it and handing the Script its Snapshot with the Checked Segments at `checked_segments`. Each edit is written as the Script calls it, as one step of the Undo History, and the Script goes on with the Snapshot of what was written; what was written stays when the Macro then fails or is cancelled. It emits `pipeline-progress` as the script Phase starts and `project-changed` after each edit. A translation runs as `translate` or, for named Segments, `retranslate` does, with the options the Translate panel starts with, under the hold the Macro has; its Phases are emitted in turn, and the Model is freed when it ends or is cancelled. Another Macro it runs is found by its id in the same Script, else in the one other Script that registers it as the last scan found them, and runs in a script Step of its own within the same Mode Run. An Export Format it saves in is found the same way, and the system's save dialog opens over the main window for the user to pick where. A Project's Script that is not trusted as it is when it is to run fails as `script`, as does one a Macro asks for. A Script that fails, or an edit breaking the rules of a Segment Change that the Script does not rescue, fails as `script`; a translation that fails and is not rescued fails as `translate` does.

```rust
pub async fn run_macro(app: AppHandle, current: State<'_, CurrentProject>, mode_lock: State<'_, ModeLock>, processes: State<'_, Processes>, script: ScriptFile, id: String, checked_segments: Vec<usize>) -> Result<(), Failure> {}
```

## `run_export_format`

Write to `path` the text the Export Format `request` names, by its `script`, as `run_macro` takes one, and its `id`, makes of the Current Resource, handed the export options `has_speakers` and `has_blank_lines` and what each Speaker is called in the translation shown. It takes its turn among the Modes, so it can be cancelled, and holds no subtitle. A Project's Script is refused as `run_macro` does.

```rust
pub async fn run_export_format(app: AppHandle, current: State<'_, CurrentProject>, mode_lock: State<'_, ModeLock>, processes: State<'_, Processes>, request: ExportFormatRequest, path: PathBuf) -> Result<(), Failure> {}
```

## `export_format_path`

Where an Export Format saves the Current Resource unless the user picks elsewhere: in the Project directory, named after the Resource and ending in `extension`.

```rust
pub fn export_format_path(current: State<'_, CurrentProject>, extension: String) -> Result<PathBuf, Failure> {}
```

## `has_script_output`

Whether the last run of `script`, as `run_macro` takes one, in the Project at `directory` printed anything, which the webview asks once a Macro or an Export Format has ended, failed or been cancelled.

```rust
pub fn has_script_output(directory: PathBuf, script: ScriptFile) -> bool {}
```

## `open_script_output`

Open what the last run of `script` in the Project at `directory` printed in the system's text viewer, refused when it is not there. Only a `.log` file in the Project's `.tsuzuri/logs/` is ever opened.

```rust
pub fn open_script_output(directory: PathBuf, script: ScriptFile) -> Result<(), Failure> {}
```

## `open_scripts_directory`

Open the `scripts` folder of the app's settings in the system's file manager, making it first when it is not there.

```rust
pub fn open_scripts_directory(app: AppHandle) -> Result<(), Failure> {}
```

## `transcription_settings`

The general Transcription Settings: whether VAD runs, whether non-speech tokens are suppressed, whether each window carries the text before it as context, and whether a Simplified Cleanup follows a transcription in `zh-TW`.

```rust
pub fn transcription_settings(app: AppHandle) -> Result<TranscriptionSettings, Failure> {}
```

## `save_transcription_settings`

Save the general Transcription Settings and answer them as saved.

```rust
pub fn save_transcription_settings(app: AppHandle, settings: TranscriptionSettings) -> Result<TranscriptionSettings, Failure> {}
```

## `preferences`

The Preferences: the Choice Landing of each Choice Source and the Interface Language chosen, the defaults where none was saved.

```rust
pub fn preferences(app: AppHandle) -> Result<Preferences, Failure> {}
```

## `save_preferences`

Save the Preferences and answer them as saved.

```rust
pub fn save_preferences(app: AppHandle, preferences: Preferences) -> Result<Preferences, Failure> {}
```

## `DEFAULT_PREFERENCES`

The Preferences until any are saved: `preferences` answers them then, and the webview follows them until it has read the saved ones.

```rust
pub const DEFAULT_PREFERENCES: Preferences = Preferences {};
```

## `extract_waveform`

The Waveform of the Current Resource's media, with the media file it was taken from so an answer that arrives after another Resource was selected can be told apart. ffmpeg runs as a Step outside any Mode, so a running Mode does not delay it.

```rust
pub async fn extract_waveform(app: AppHandle, current: State<'_, CurrentProject>, processes: State<'_, Processes>) -> Result<Waveform, Failure> {}
```

## `open_project`

Open a directory as a new Project in the Language given for when the directory records none, select its first Resource, and keep the directory as the latest Recent Project. The webview may read the files of that directory from then on, so the Preview can load its media. A directory that does not exist is refused as `directory-not-found` and dropped from the Recent Projects. While a Mode runs it is refused as `opening-during-mode` before anything is read, and the Mode's turn is held while opening, so a Mode asked for meanwhile waits.

```rust
pub fn open_project(app: AppHandle, mode_lock: State<'_, ModeLock>, path: PathBuf, language: Language) -> Result<(), Failure> {}
```

## `open_srt`

Open the directory an SRT file is in as a new Project, as `open_project` does, and select the file's Resource.

```rust
pub fn open_srt(app: AppHandle, mode_lock: State<'_, ModeLock>, path: PathBuf, language: Language) -> Result<(), Failure> {}
```

## `recent_projects`

The Recent Projects, the latest opened first, each as its `directory`, its Project Name as `name` and `opened_at_ms`, the milliseconds since the Unix epoch it was last opened at; the open Project is left out. Each Project Config is read at once, and one not read in time, as on a disk that does not answer, leaves its Project named after its directory rather than holding the list up. The reads wait off the main thread, so the window keeps drawing meanwhile.

```rust
pub async fn recent_projects(app: AppHandle, current: State<'_, CurrentProject>) -> Result<Vec<RecentProjectView>, Failure> {}
```

## `take_requested_srt`

The Requested SRT, taken so it is answered once, or none when the system asked for none since.

```rust
pub fn take_requested_srt(requested: State<'_, RequestedSrt>) -> Option<PathBuf> {}
```

## `select_resource`

Make the Resource of this name the Current Resource, reading its subtitles from the directory.

```rust
pub fn select_resource(app: AppHandle, current: State<'_, CurrentProject>, name: String) -> Result<(), Failure> {}
```

## `show_translation`

Show the Current Resource's translation in this Language, or none. While a Mode runs on the Current Resource it is refused as `mode-running`, since what is shown is then the Mode's.

```rust
pub fn show_translation(app: AppHandle, current: State<'_, CurrentProject>, language: Option<Language>) -> Result<(), Failure> {}
```

## `reload_project`

Pair the Project's files again and read the Current Resource again from them, showing the same translation while its file is there, or the first Resource once the Current Resource is gone. The Undo History is kept unless a subtitle of the Current Resource was changed elsewhere. While a Mode runs on the Current Resource only the Resource list is read again. Emits `project-changed`.

```rust
pub fn reload_project(app: AppHandle, current: State<'_, CurrentProject>) -> Result<(), Failure> {}
```

## `set_primary_language`

Make this the Project's Primary Language, record it in the Project Config, and pair the directory's subtitles again as in it.

```rust
pub fn set_primary_language(app: AppHandle, current: State<'_, CurrentProject>, language: Language) -> Result<(), Failure> {}
```

## `set_project_options`

Replace the Project Options and record them in the Project Config; a Project Name of only spaces is kept as none, and one with spaces around it without them.

```rust
pub fn set_project_options(app: AppHandle, current: State<'_, CurrentProject>, options: ProjectOptions) -> Result<(), Failure> {}
```

## `current_project`

The Project's directory, Project Name, Languages, Project Options with which Preset Model each Project Model is, Resources and Translation Glossary with the Speakers it names in the Primary Language, with the Current Resource's Segments, the Glossary Marks of each one's text and translation shown, and what the Translation Glossary calls each of their Speakers in the translation shown, whether it has a change to undo and to redo, the Mode running on it and the Batch it is translating, or none before one is opened.

```rust
pub fn current_project(current: State<'_, CurrentProject>) -> Option<ProjectView> {}
```

## `edit_segment`

Replace the `text`, the `translation` or the `speaker` of one Segment of the Current Resource, by its position, where an empty `speaker` leaves it with none, and write the subtitle it belongs to back to the directory; a Speaker is written to the original and to each cue of every translation that has the Segment's times. When a subtitle of the Current Resource was changed elsewhere since Tsuzuri last read or wrote it, the edit is not made: the Current Resource is read again, `project-changed` is emitted, and the answer is the `changed-elsewhere` Failure. An edit of a subtitle a running Mode writes is refused as `mode-running`. The first change Tsuzuri makes to a subtitle since the Project was opened keeps it as an Overwrite Backup first, unless a Backup of it was kept since; `set_speakers`, `change_segments`, `revert_row` and `retranslate` keep one the same way.

```rust
pub fn edit_segment(app: AppHandle, current: State<'_, CurrentProject>, index: usize, field: SegmentField, value: String) -> Result<(), Failure> {}
```

## `set_speakers`

Give each Segment of the Current Resource at `indexes` the Speaker `speaker`, where an empty one leaves them with none, as one change in the Undo History; the Speakers are written as `edit_segment` writes one, to the original and to each cue of every translation that has a Segment's times. A subtitle changed elsewhere and a running Mode are refused as `edit_segment` refuses them, and a position the Segments do not have is refused before anything is written.

```rust
pub fn set_speakers(app: AppHandle, current: State<'_, CurrentProject>, indexes: Vec<usize>, speaker: String) -> Result<(), Failure> {}
```

## `replace_text`

Replace every match of a Replacement in the `text` or the `translation` of each Segment of the Current Resource, where a Segment with no translation is passed over, as one change in the Undo History written back as `edit_segment` writes the field, and answer how many matches were replaced. The Replacement's `pattern` is taken as written unless `is_regex` marks it a regular expression of the `regex` crate, whose groups `substitute` names as `$1` or `${name}`; an empty pattern, or one that cannot be read, is refused as `invalid-pattern`. With no match nothing is written and the answer is 0. A `translation` with none shown is refused as `no-translation-shown`, a `speaker` as `internal`, and a subtitle changed elsewhere or written by a running Mode as `edit_segment` refuses it.

```rust
pub fn replace_text(app: AppHandle, current: State<'_, CurrentProject>, field: SegmentField, replacement: Replacement) -> Result<usize, Failure> {}
```

## `find_text`

Find every match of a Search in the `text` or the `translation` of each Segment of the Current Resource, where a Segment with no translation is passed over, and answer each as the position of its Segment and its characters `start` to `end`, in the order they stand; a match of no characters is left out. The Search's `pattern` is read as a Replacement's is, taken as written unless `is_regex` marks it a regular expression; an empty pattern, or one that cannot be read, is refused as `invalid-pattern`, a `translation` with none shown as `no-translation-shown`, and a `speaker` as `internal`. It changes nothing.

```rust
pub fn find_text(current: State<'_, CurrentProject>, field: SegmentField, search: Search) -> Result<Vec<TextMatch>, Failure> {}
```

## `clean_simplified`

Clean Simplified Chinese out of the `zh-TW` text of the Current Resource within a CleanupScope, as one change in the Undo History written back as `edit_segment` writes the field, and answer how many characters were cleaned. The `zh-TW` text is the original when the Primary Language is `zh-TW`, otherwise the translation shown when it is in `zh-TW`; with neither the cleanup is refused as `no-traditional-chinese`. A scope is `{ "kind": "segments", "indexes": [...] }`, the Segments at those positions, or `{ "kind": "range", "index", "field", "start", "end" }`, characters `start` to `end` of one field of one Segment, refused as `no-traditional-chinese` when that field is not the `zh-TW` text. A position the Segments or the text do not have is refused as `internal`, and a subtitle changed elsewhere or written by a running Mode as `edit_segment` refuses it. With nothing cleaned nothing is written and the answer is 0.

```rust
pub fn clean_simplified(app: AppHandle, current: State<'_, CurrentProject>, scope: CleanupScope) -> Result<usize, Failure> {}
```

## `cancel_task`

Ask the running transcription or translation to stop. It stops at once, ending the Components it started, and answers the `mode-cancelled` Failure; nothing more is written, and what it showed gives way to what the files hold, emitting `project-changed`. With no task running it changes nothing.

```rust
pub fn cancel_task(mode_lock: State<'_, ModeLock>) {}
```

## `retranslate`

Translate the Current Resource's Segments at `indexes` again, into the translation shown, with the Speaker Labels and Self-Review `options` asks for; no Rolling Summary is kept. Split Sentences are looked for among them and a Batch size of Segments on each side, and they are translated in Batches keeping each Split Sentence among them whole, carrying the translated lines before them, the source text of a Split Sentence begun before the first of them, and the source lines after them. It holds only those Segments of that translation, and their translations are written into its file as it then is, so an edit of another Segment made meanwhile is kept, as one change in the Undo History, kept as a Backup first as `edit_segment` keeps one; no other Segment's translation is written. The answer is how long each Phase took. A position the Segments do not have is refused before any Model is loaded. With no translation shown it is refused as `no-translation-shown`; it runs, waits and can be cancelled as `translate` does.

```rust
pub async fn retranslate(app: AppHandle, current: State<'_, CurrentProject>, indexes: Vec<usize>, options: TranslationOptions) -> Result<Translation, Failure> {}
```

## `translate`

Run the Translate Mode on the Current Resource from the Primary Language into the target Language, given by its code, with the options the Translate panel offers, among them whether a Simplified Cleanup follows a translation into `zh-TW`, the saved translation settings and the Project Model where the Project has one, emitting a `pipeline-progress` event as each Phase starts and as its percentage changes. Each Batch's translations are shown as it finishes, emitting `project-changed`; once all are done they are written to the Resource's translation file and the target is recorded as the Project's translation Language; the answer is the seconds each Phase took, and how many Segments of the original, retimed while it was translated, find no cue at their times in what was written.

```rust
pub async fn translate(app: AppHandle, target: Language, options: TranslationOptions) -> Result<Translation, Failure> {}
```

## `save_srt`

Write the Current Resource to a file as SRT carrying the `original` text, the `translation`, or both as a `bilingual` SRT.

```rust
pub fn save_srt(current: State<'_, CurrentProject>, path: PathBuf, content: WrittenText) -> Result<(), Failure> {}
```

## `save_text`

Write the Current Resource to a file as Plain Text carrying the `original` text, the `translation`, or both in the Bilingual Order, naming each Speaker as its SRT would when `has_speakers` asks for them and leaving a blank line between blocks when `has_blank_lines` asks for one.

```rust
pub fn save_text(current: State<'_, CurrentProject>, path: PathBuf, content: WrittenText, has_speakers: bool, has_blank_lines: bool) -> Result<(), Failure> {}
```

## `change_segments`

Make a Segment Change to the Current Resource, by position, and write its original and every translation back to the directory, together with the Bilingual SRTs the Project Options keep. A Segment that would end before it starts is refused as `invalid-times`, and one that would start before the Segment before it or after the one after it as `unordered-times`; a subtitle changed elsewhere is handled as `edit_segment` handles it, and one a running Mode writes is refused as `mode-running`.

```rust
pub fn change_segments(app: AppHandle, current: State<'_, CurrentProject>, change: SegmentChange) -> Result<(), Failure> {}
```

## `subtitle_versions`

The Backups of each subtitle of the Current Resource, its original first and then each translation, newest Backup first, each saying whether it is an Output or an Overwrite.

```rust
pub fn subtitle_versions(current: State<'_, CurrentProject>) -> Result<Vec<SubtitleVersions>, Failure> {}
```

## `compare_versions`

Two Versions of the Current Resource's original, or of its translation into `language`, as Comparison Rows in time order, a Version being a Backup by file name or, as none, the subtitle now; `left` is the earlier of the two as given.

```rust
pub fn compare_versions(current: State<'_, CurrentProject>, language: Option<Language>, left: Option<String>, right: Option<String>) -> Result<Vec<ComparedRow>, Failure> {}
```

## `translation_cues`

The cues of the Current Resource's translation into `language` as its file is written, for reading beside the cues being edited; none when there is no such translation.

```rust
pub fn translation_cues(current: State<'_, CurrentProject>, language: Language) -> Result<Vec<ComparedCue>, Failure> {}
```

## `restore_version`

Keep the subtitle as an Overwrite Backup, then put the named Backup in its place and read the Current Resource again, emitting `project-changed`. A name the subtitle's Backups do not hold is refused as `no-backup`. A subtitle a running Mode writes is refused as `mode-running`, and one changed elsewhere as `edit_segment` refuses it. It answers how many Segments of the original, restored with times they did not have, find no cue at those times in one of the translations.

```rust
pub fn restore_version(app: AppHandle, current: State<'_, CurrentProject>, language: Option<Language>, backup: String) -> Result<Restoration, Failure> {}
```

## `undo`

Put the Current Resource's subtitles back as they were before its latest change in the Undo History, write them to the directory with the Bilingual SRTs they feed, and read the Current Resource again, emitting `project-changed`. With nothing to undo it changes nothing; while a Mode runs on the Current Resource it is refused as `mode-running`, and a subtitle changed elsewhere is refused as `edit_segment` refuses it, since putting back what Tsuzuri kept would drop that change.

```rust
pub fn undo(app: AppHandle, current: State<'_, CurrentProject>) -> Result<(), Failure> {}
```

## `redo`

Make the Current Resource's latest undone change again, as `undo` puts one back. With nothing to redo it changes nothing.

```rust
pub fn redo(app: AppHandle, current: State<'_, CurrentProject>) -> Result<(), Failure> {}
```

## `revert_row`

Take back one Comparison Row of the named Backup against the Current Resource's original, or its translation into `language`, as they compare now: for a Pair its `text`, its `times`, or the `whole` cue; for any other row the whole of it, putting back the Backup's cues in place of the subtitle's. Only that subtitle is written, with the Bilingual SRTs it feeds, as one change in the Undo History, emitting `project-changed`. A row the comparison does not have is refused as `no-row`, a Backup the subtitle does not have as `no-backup`, a subtitle a running Mode writes as `mode-running`, and one changed elsewhere as `edit_segment` refuses it. It answers as `restore_version` does.

```rust
pub fn revert_row(app: AppHandle, current: State<'_, CurrentProject>, language: Option<Language>, backup: String, row: usize, part: RevertPart) -> Result<Restoration, Failure> {}
```

## `export_path`

Where an export of the Current Resource is saved by default: in the Project's directory, named after the Resource with the Language codes of the text it carries beyond the Primary Language alone, a bilingual one's in its Bilingual Order, and ending `.srt` for the `srt` format or `.txt` for `plain_text`.

```rust
pub fn export_path(current: State<'_, CurrentProject>, content: WrittenText, format: ExportKind) -> Result<PathBuf, Failure> {}
```

## `translation_settings`

The saved translation settings: Batch size, retries before a failing group is split, reference lines, whether translations run on the Resident llama-server and how many seconds it keeps the Model after one, and whether the Translate panel offers a Simplified Cleanup checked for a translation into `zh-TW`.

```rust
pub fn translation_settings(app: AppHandle) -> Result<TranslationSettings, Failure> {}
```

## `translation_capabilities`

What a translation of the Project can be asked for besides the translation itself - the Translation Glossary, a Rolling Summary, a Self-Review - by what the file of its translation Model says the Model is, the Project Model when there is one. With no Model ready it answers as for a language model.

```rust
pub fn translation_capabilities(app: AppHandle, current: State<'_, CurrentProject>) -> Result<TranslationCapabilities, Failure> {}
```

## `save_translation_settings`

Save the translation settings, with the Batch size, retries and reference lines each raised to at least one, and answer them as saved.

```rust
pub async fn save_translation_settings(app: AppHandle, mode_lock: State<'_, ModeLock>, processes: State<'_, Processes>, resident: State<'_, ResidentLlama>, settings: TranslationSettings) -> Result<TranslationSettings, Failure> {}
```

## `translation_glossary_table`

The Project's Translation Glossary as a table: a column for every Language, a row for every term holding its words and whether it names a Speaker, and whether its file has a `source,target` header; an empty table when the Project has no `glossary.csv`.

```rust
pub fn translation_glossary_table(current: State<'_, CurrentProject>) -> Result<GlossaryTable, Failure> {}
```

## `save_translation_glossary`

Write `rows`, each holding a word for every Language in the order the table gave them and whether it names a Speaker, to the Project's `glossary.csv` with a header of Language codes and `type`, leaving out empty rows and creating the file when there is none; the Project then holds the Translation Glossary as saved and `project-changed` is emitted.

```rust
pub fn save_translation_glossary(app: AppHandle, current: State<'_, CurrentProject>, rows: Vec<GlossaryRow>) -> Result<(), Failure> {}
```

## `log_directory`

The directory the log is written to in this launch, and the one chosen for the next.

```rust
pub fn log_directory(app: AppHandle, log_dir: State<'_, LogDirInUse>) -> Result<LogDirectory, Failure> {}
```

## `choose_log_directory`

Record `path` as the directory to write the log to from the next launch, and answer both directories as `log_directory` does.

```rust
pub fn choose_log_directory(app: AppHandle, log_dir: State<'_, LogDirInUse>, path: PathBuf) -> Result<LogDirectory, Failure> {}
```

## `debug_log`

Whether the Debug Log is written in this launch, and whether it is chosen for the next.

```rust
pub fn debug_log(app: AppHandle, debug_log: State<'_, DebugLogInUse>) -> Result<DebugLog, Failure> {}
```

## `choose_debug_log`

Record whether the Debug Log is written from the next launch, keeping the chosen log directory, and answer as `debug_log` does.

```rust
pub fn choose_debug_log(app: AppHandle, debug_log: State<'_, DebugLogInUse>, has_debug_log: bool) -> Result<DebugLog, Failure> {}
```

## `open_log_directory`

Open the directory the log is written to in this launch with the system's file manager.

```rust
pub fn open_log_directory(log_dir: State<'_, LogDirInUse>) -> Result<(), Failure> {}
```

## `app_build`

The App Build: the release number Cargo.toml carries, its Release Name, whether it is a Preview build, whether its install offers the Preview channel, and the commit the binary was built from, or `unknown` for a build made outside a git checkout.

```rust
pub fn app_build() -> AppBuild {}
```

## `open_releases`

Open the page listing Tsuzuri's releases, where each release carries the source of the ffmpeg it bundles, in the system's browser. The page is fixed on the Rust side, so the webview cannot have any other address opened.

```rust
pub fn open_releases() -> Result<(), Failure> {}
```


## `open_sponsorship`

Open the page where Tsuzuri can be sponsored in the system's browser. The page is fixed on the Rust side, like the releases page, so the webview cannot have any other address opened.

```rust
pub fn open_sponsorship() -> Result<(), Failure> {}
```

## `check_for_update`

Look for an App Update in the update manifest of the chosen Update Channel, and keep what it finds for `install_update`. It answers the App Update's release number, its Release Name and whether it is a Preview build, or none when the App Build is the latest; a manifest that cannot be reached or read fails as `update-failed`.

```rust
pub async fn check_for_update(app: AppHandle, found_update: State<'_, FoundUpdate>) -> Result<Option<AppUpdate>, Failure> {}
```

## `check_for_update_at_launch`

Look for an App Update as `check_for_update` does, unless the update settings turn looking at launch off. A launch the user did not ask to check is not interrupted, so a manifest that cannot be reached or read is only logged and answers none; only reading the update settings can fail.

```rust
pub async fn check_for_update_at_launch(app: AppHandle, found_update: State<'_, FoundUpdate>) -> Result<Option<AppUpdate>, Failure> {}
```

## `install_update`

Install the App Update the last check found: download it, emitting `update-progress` as it arrives, verify its signature for its release number, stop every Component, install it and restart Tsuzuri. Nothing found is refused as `no-update`, and a Mode running is refused as `update-during-mode` before anything is downloaded; the Mode's turn is held meanwhile, so a Mode asked for waits. A download or install that fails answers `update-failed` and Tsuzuri keeps running as it was.

```rust
pub async fn install_update(app: AppHandle, found_update: State<'_, FoundUpdate>, mode_lock: State<'_, ModeLock>, processes: State<'_, Processes>) -> Result<(), Failure> {}
```

## `update_settings`

Whether Tsuzuri looks for an App Update at launch, which it does until turned off, and the Update Channel it looks in: the one chosen, or until one is, the running build's own.

```rust
pub fn update_settings(app: AppHandle) -> Result<UpdateSettings, Failure> {}
```

## `choose_launch_check`

Record whether Tsuzuri looks for an App Update at launch, and answer the update settings as `update_settings` does.

```rust
pub fn choose_launch_check(app: AppHandle, has_launch_check: bool) -> Result<UpdateSettings, Failure> {}
```

## `choose_update_channel`

Record the Update Channel Tsuzuri looks for an App Update in, keeping whether it looks at launch, and answer the update settings as `update_settings` does.

```rust
pub fn choose_update_channel(app: AppHandle, channel: UpdateChannel) -> Result<UpdateSettings, Failure> {}
```

## `check_for_rollback`

Look for a Rollback: the latest stable release, offered even when its release number is lower than the App Build's, and kept for `install_update` like a found App Update. It answers none when the stable release is the App Build's own; only this check accepts an older release.

```rust
pub async fn check_for_rollback(app: AppHandle, found_update: State<'_, FoundUpdate>) -> Result<Option<AppUpdate>, Failure> {}
```
