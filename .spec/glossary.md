# Glossary

The words this project keeps, and the ones it turns down in their place.

## Everywhere

### Includes

- `src/**/*.ts`
- `src-tauri/src/**/*.rs`
- `README.md`

### Segment

One piece of speech with a start time, an end time, its text and, when known, its Speaker, and its translation once translated. The unit every mode reads and writes. Segments keep the order they start in and may overlap, as when someone cuts in.

### Speaker

Who says a Segment, named by the user or numbered by Speaker Diarization. In an SRT it is the Speaker Label on the cue's first line when no other line carries one, and it is written back as `name: ` before the original, and before the translation as the Translation Glossary names that Speaker in the translation's Language, or as it is where the glossary names it no other way; reading a translation takes off only that label, so dialogue opening like one stays as written.

### Speaker Diarization

Finding who is heard when in a media file, by Tsuzuri's own diarize Step running the diarization Model, and giving each Segment the Speaker heard longest during it. Speakers are numbered `Speaker 1`, `Speaker 2` and on in the order they are first heard, up to eight; a Segment nobody is heard during keeps no Speaker.

### Speaker Turn

One span of a media file during which Speaker Diarization hears one Speaker, by its start, its end and the Speaker's number. Turns of different Speakers may overlap where people talk at once. A Script reads the Speaker by the name a Segment gets for that number, such as `Speaker 1`.

### Transcript

The ordered Segments of one media file. Transcribe produces it, Translate consumes it, and SRT is how it is stored on disk.

### Bilingual SRT

An SRT whose every cue carries the original text and its translation in the Bilingual Order, so any player shows both languages without support of its own. A Segment without a translation is written with its original text alone.

### Plain Text

A Resource's text without its times, for reading rather than playing: one block per Segment, each carrying the text an SRT of the same content would, its Speakers and the blank line between blocks written or left out as chosen.

### Bilingual Order

Which text a Bilingual SRT puts first in each cue and first in its file name: the original, unless the Project Options put the translation first.

### Project

A directory the user opens, holding the Resources of one series of work, a Project Config and, when present, a Translation Glossary. Rust holds the open Project as the single source of truth, and the directory's files are where its subtitles live: edits are written back to them, never kept as a copy of Tsuzuri's own.

### Resource

The files of a Project sharing one name: a media file, the Primary Language subtitle `[name].srt` or `[name].[code].srt`, and a translation `[name].[code].srt` for each other Language. A Resource may have any of them but needs one of the first two. The name is the whole name of its media file or of a subtitle without a Language code, even one ending like a code, as `talk.hd` does.

### Current Resource

The one Resource of the Project that the editor shows and a Mode works on. Opening a Project selects its first Resource; opening an SRT file selects that file's.

### Requested SRT

An SRT file the system asks Tsuzuri to open, as when the user opens one with Tsuzuri from the file manager: Rust keeps the latest until the webview takes it and opens it as an SRT file chosen in the toolbar, since only the webview knows the Interface Language. A second launch hands its request to the running Tsuzuri and quits.

### Primary Language

The Language a Project's Resources are spoken and transcribed in, and the one every translation starts from. The Project Config records it; without one it follows the Interface Language.

### Project Config

`tsuzuri.config.json` in the Project's directory: the Primary Language, the Language of the last translation and the Project Options. Written the first time any of them changes.

### Project Name

What a Project is called in the toolbar, the window title and the Recent Projects: the name its Project Options give, else its directory's name, so a directory named by date or episode can carry a name the user remembers. A blank name is kept as none.

### Project Options

What the user sets for one Project in the settings, beside its Primary Language: its Project Name, its Bilingual Order, whether a Bilingual SRT is saved beside each translation, whether a subtitle about to be overwritten is kept as an Overwrite Backup, whether a transcription is followed by Speaker Diarization, its Project Models, and the Transcription Settings it sets for itself. The Project Name can also be typed where the toolbar shows it. Each has a default the Project keeps until it is changed.

### Project Model

A Model Source one Project chooses for the transcription or the translation Model Slot in place of the one the general settings hold, kept in the Project's settings so another machine finds the same Model, as for Resources spoken in a Language the general Model does not suit. A slot without one uses the general settings' Model.

### Recent Project

A directory opened as a Project before, kept in the app's settings with when it was last opened so it can be opened again from the start screen or the Open menu, where it is listed by its Project Name. One is kept per directory, ten at most, the latest first; one whose directory is gone is dropped when opening it fails.

### Preview

The Current Resource's media above the editor: a player, its Waveform with a region for each Segment, and the controls to play it. A Resource without a media file plays silence under a Dummy Video, so its subtitles are still watched and retimed in the same Preview.

### Dummy Video

What the Preview shows in place of a picture its media does not have: a 16:9 frame, black unless white is chosen on this machine, with the Segment being played over it, so a Resource of sound alone shows its subtitles as they will look over a video. It is drawn by the webview and never written as a file; the Video Window shows it as it shows a picture. For a Resource without a media file it plays over silence the webview makes, a minute longer than the last Segment and made a minute longer again once a Segment reaches its end, so the player stays the one clock the Preview and the timeline follow.

#### Rejected

- `Fake Video` - nothing poses as the media; the frame stands where a picture would be and says so.
- `Blank Picture` - it is not empty: the Segment being played is shown over it.

### Video Window

A window of its own the Preview's video moves into, with the Segment being played over it, so it can sit on another screen and grow while the editor keeps its room. It is the same player, not a copy, so the picture, the sound and the caption never drift apart; the Preview's controls and timeline stay in the editor, and closing the window brings the video back.

#### Rejected

- `Popup` - a popup is a small window the page puts up for a moment; the Video Window is one the user places, sizes and keeps.
- `Detached Preview` - only the video leaves; the Preview's controls and timeline stay in the editor.

### Current Segment

The one Segment whose row last took a click or focus in the editor, or whose region was last clicked on the timeline, shown with its own background; Space plays on from it, or plays it alone when the user turns that on. Choosing another one moves the media as the Choice Landing of where it was chosen from says. It stays on its Segment through the Segment Changes around it, moves to the second half of a split and into a Segment just inserted, and is let go only when the Segments change in number by other means. It is the webview's to hold and changes nothing in the Project, unlike the Checked Segments.

### Choice Source

Where the user chose another Segment from, which tells how much of the listening they mean to leave: its text or translation, a time of it, its Speaker menu, anywhere else in its row, Enter moving on from the field before, its region, or a search. A click or a press of the pointer is taken where it lands; focus the keyboard moves into a row, or a right click, counts as the row, except on the Speaker menu.

### Choice Landing

What playing media does as another Segment is chosen from one Choice Source: whether it pauses, and whether it moves to the Segment's start or stays where it is, which for a region is where it was clicked. Each Choice Source has its own, set in the Preferences. A paused media only moves, and playing alone always plays the Segment chosen from its start.

### Cursor

Where editing stands in the Current Segment: a caret, or a range of text, in one of its fields. It is live while that field has focus and kept once focus leaves, so a menu chosen afterwards still acts where the user was, unless Esc gave up the typing, which keeps none; Tsuzuri draws it itself in both cases, so it looks the same. It belongs to the Current Segment alone, is the webview's to hold, and changes nothing in the Project.

### Checked Segment

A Segment checked in the editor, by its box or in a run Shift-clicked from the Current Segment, so one change reaches many at once: merging neighbours, shifting, deleting, naming a Speaker, translating again, or transcribing their span again. Checking changes nothing in the Project, and the checks are cleared once the Segments change.

#### Rejected

- `Selected Segment` - selecting is what a Cursor does to text; a Segment is checked.
- `selected rows` - a row stands for a Segment on screen, and it is checked, not selected.
- `selected Segments` - Segments are checked; selecting is what a Cursor does to text.
- `rows selected` - a row stands for a Segment on screen, and it is checked, not selected.

### Waveform

How loud the Current Resource's media is over time, as one Peak for every 10 ms. Rust takes it from the media with ffmpeg, so the webview never decodes the whole audio.

### Snap

Where an edge dragged on the timeline lands when it comes within 8 pixels of another Segment's edge or of where the media is: on that time instead. Shift held while dragging does the opposite of what the timeline is set to.

### Lane

One band of the timeline's height where regions lie. Segments that overlap lie in Lanes stacked upward in the order they start, sharing the height; a Segment that overlaps none fills it whole.

### Peak

The loudest sample within one 10 ms slice of a Waveform, from 0 for silence to 1 for full scale.

### Mode

What the user starts on the Current Resource from a task dialog: Transcribe (its media file to its Primary Language subtitle, whole or within an Audio Window), Translate (its Primary Language subtitle into another Language), Diarize (giving the Segments of its Primary Language subtitle and every translation their Speakers, by Speaker Diarization of its media file), or Transcribe followed by Diarize, Translate or both, in that order; a Macro started from the Macros menu is a Mode too. Its results appear in the editor as they arrive. While a Mode runs on a Resource, nothing else changes the subtitles it writes: a transcription, a diarization or a Macro holds every subtitle of the Resource, a translation only the one it writes. One Mode runs at a time; another started meanwhile waits for it to end.

#### Rejected

- `Tab` - Modes used to be tabs; the editor is now the one screen and a Mode is started over it.

### Audio Window

The stretch of a media file one transcription covers when it does not cover the whole: from the start of a chosen Segment to the media's end, or to the latest end among a span of them. Only its audio is converted, and it replaces the Segments starting within it while those starting outside it stay as the user left them.

### Mode Run

One run of a Mode, from taking its turn to its end: it owns the Components it starts, so cancelling it stops those and nothing else.

### Component

An upstream executable Tsuzuri runs as a child process: ffmpeg, whisper.cpp (`whisper-cli`) or llama.cpp (`llama-server`). Tsuzuri takes the first of: the path the user chose, one found by Detection, the Bundled Variant. Failing all three, the user is told how to install it.

#### Rejected

- `Sidecar` - Tauri's sidecar is one binary per target triple; a Variant is a directory that can carry its own libraries, so it is bundled as a resource and launched by absolute path.

### Svelte Component

A `.svelte` file under `src/components/` that writes one part of the page, named for what the screen shows there. It is always said in full, since a bare Component is the upstream executable above. The component column of `docs/ui.md` names daisyUI's components instead.

### Detection

Looking for a Component already on the computer: `vendor/` in debug builds, then the `PATH` and the directories package managers install into. The first executable that answers its version flag is taken. A macOS app does not inherit the shell's `PATH`, so those directories are listed explicitly.

### Vendored Component

A Component `scripts/vendor.sh` builds from the source the Build Manifest pins into `vendor/<component>/<variant>/`, for development and for CI. Only debug builds look there; a release build never refers to `vendor/` and finds Components among its Bundled Variants instead.

### Build Manifest

`components.json`: for each Component, the upstream source version and SHA256 Tsuzuri builds from, and the Variants built on each platform, in the order Auto-Selection tries them.

### Variant

One build of a Component for a kind of hardware: `cpu`, `openblas`, `vulkan` or `metal` for whisper.cpp and llama.cpp, and a single `audio` build for ffmpeg.

### Bundled Variant

A Variant the installer carries in its resources, under `components/<component>/<variant>/`. Until every Variant is bundled, each platform carries the first the Build Manifest lists: `vulkan` on Windows and Linux, `metal` on macOS, `audio` for ffmpeg.

### License Notice

The one page carrying the license texts of Tsuzuri and of everything it ships: the programs of each Bundled Variant with what they compile in and the libraries they load, the data compiled into Tsuzuri, the Rust crates, and the packages the webview bundles. Each build writes it for the Bundled Variants it carries, and the settings open it in full.

### App Build

The release number of the running Tsuzuri and the commit it was built from, which the settings show first, by its Release Name, so a report names exactly what ran. Its release number is not a Version, which is a subtitle's.

### Release Name

What the settings, Notifications and release pages call a release of Tsuzuri, the same in every Interface Language: `v` and the release number for a stable release, as `v0.2.0`; `Build`, the UTC date it was built and `+` its build count for a Preview build, as `Build 20260928+12`. A Preview build's release number only orders it, so it is never shown as a name.

### App Update

A release of Tsuzuri newer than the App Build, announced by the update manifest of the chosen Update Channel and signed with Tsuzuri's updater key for its own release number. Tsuzuri looks for one at each launch unless the settings turn that off, and whenever the settings ask for one; installing it downloads and verifies it, stops every Component, and restarts Tsuzuri as the new release. The one exception to "newer" is a Rollback.

### Update Channel

Where Tsuzuri looks for an App Update, chosen in the settings, each read as an update manifest from the update site `tsuzuri.aotoki.me`, which mirrors the releases: Stable, the latest release; or Preview, a build of each push to the trunk, which also carries each stable release once it is published. A Preview build's release number is the patch after the latest stable release, `-preview.` and its UTC build time, and `+` its build count, which the MSI installer reads as its fourth field, as `0.2.1-preview.202609281430+12`: it sorts after the stable release it follows and before any release after that, whichever part that release raises. Until a channel is chosen, a stable build uses Stable and a Preview build uses Preview, so a tester keeps receiving Preview builds; an rpm install offers only Stable, since rpm ranks a Preview build above the stable release that follows it.

### Rollback

Installing the latest stable release on a Preview build although its release number is lower, asked for explicitly after choosing the Stable channel. Only that one check accepts an older release; every other check takes only a newer one, and the release must still be signed for the number it announces.

### Debug Log

The lines Tsuzuri writes into the log beyond what it always writes: how each Component was started and how it ended, and what llama-server was asked and answered. The settings turn it on or off for the next launch, and it is off until turned on.

### Auto-Selection

Taking the first Bundled Variant, in the Build Manifest's order for the platform, whose executable answers its version flag. A Variant that does not run, as when the driver or library its backend loads is missing, is passed over for the next.

### Model

A weights file an engine loads, always passed by absolute path, found through the Model Source its Model Slot holds.

### Translation Method

How the translation Model is asked for translations, which follows from the kind of Model it is, never from a setting of its own. A language model is told in a prompt what to translate and how, so it can also look for Split Sentences, keep a Rolling Summary and review itself. A Translation-Dedicated Model is sent each Segment alone.

#### Rejected

- `Translation Mode` - a Mode is what the user starts on the Current Resource; Translate is one Mode whichever way its Model is asked.

### Translation-Dedicated Model

A translation Model made only to translate, such as PLaMo Translate: it answers any text with its translation and follows no instructions. Its family, recognised from the GGUF metadata of its file, says how it is asked and what it can do.

### Resident llama-server

The llama-server kept running between translations in router mode, started without a Model: a translation loads the translation Model into it, and it frees the Model again a chosen number of seconds after the translation ends, or at once when a transcription or a diarization starts, so only one Model is loaded at a time.

### Batch

The Segments one request asks the Model to translate, each sent with its position as an index so every translation in the answer is matched back by index rather than by order. For a Translation-Dedicated Model, which is asked for one Segment at a time, only the Segments shown as translated together.

### Split Sentence

Consecutive Segments the Model reports as one sentence cut apart by transcription. A Split Sentence is kept inside one Batch, which may grow past the Batch size for it, unless the merged run exceeds twice the Batch size.

### Speaker Label

The `name:` or `name：` before a line of dialogue, everything up to the line's first colon not followed by a digit, as a clock time's is, unless it is digits only, such as `co:`; a name of any length reads back as it was written. The label of a cue with one becomes its Segment's Speaker; the labels of a cue whose lines name several stay in its text, and a translation asked to keep them sends only the dialogue and puts each label back in front of its line; the translate dialog does not ask yet.

### Translation Glossary

The terms the user gives, such as names and titles, as a CSV with one column per Language headed by its code, like `zh-TW,en,ja`, and one row per term, then a last `type` column where `speaker` marks a term that names a Speaker; a file without the column holds no Speakers. Translating uses the Primary Language column as the source term and the target Language column as the term each translation of a line using the source must contain. A `source,target` header stands for the Primary Language and the Project's translation Language, and is refused while the Project has none. It is the Project's `glossary.csv`, read when the Project opens and again before each translation, and written with Language codes when edited; without the file there is none. Unrelated to this file.

### Glossary Mark

A stretch of a Segment's text, or of the translation shown, that the editor underlines: a term, where a term of the Translation Glossary is written as that field's Language writes it, ignoring case in a translation; or a candidate, where the original text holds a proper noun (a person, place, organisation or other name) of two characters or more that the Translation Glossary does not have. Where two terms overlap the longer is marked, and a candidate overlapping a term is not. Candidates are found only in the original, in a Language Tsuzuri can tag word by word, Chinese for now. A stretch is counted in UTF-16 units, as the webview counts text.

### Rolling Summary

A summary of the translation so far, within a word limit the user sets, that the Model rewrites after each Batch and every later Batch carries. It keeps names and tone consistent beyond the few reference lines, at the cost of one more request per Batch; it is off unless turned on.

### Self-Review

An optional second look in which the Model, two lines at a time, restates what each translation says and names the line it belongs to. A translation it places on a neighbouring line is repaired like any other flaw. It checks placement only, not completeness.

### Model Slot

Which job a Model is chosen for: transcription (whisper-cli), VAD (whisper-cli), translation (llama-server) or diarization (Tsuzuri's own diarize step). Each slot holds one Model Source.

### Model Source

Where a Model Slot's Model comes from: a file on disk, named by its path, or a file of a Hugging Face Repository, named by the repository, the file's path in it and the commit it was downloaded at, and found in the Hugging Face Cache. A slot saved before Model Sources were kept holds a bare path, read as a file on disk.

### Preset Model

A Model Tsuzuri was verified with, offered for its Model Slot by name and quantization so nobody has to know where to find it: a file of a Hugging Face Repository pinned at a commit, like the Components' sources, with its size. Choosing one downloads it unless the Hugging Face Cache holds it. Which of a slot's Preset Models a chosen Model is, if any, is answered by Rust as its place in the order the slot's Preset Models are offered, so the settings never compare Model Sources themselves.

### Hugging Face Cache

The directory Hugging Face tools share for downloaded files, so a Model another tool already downloaded is used without downloading it again: `HF_HUB_CACHE`, else `HUGGINGFACE_HUB_CACHE`, else `hub` under `HF_HOME`, else `huggingface/hub` under `XDG_CACHE_HOME`, else `.cache/huggingface/hub` in the home directory. A repository's file downloaded at a commit sits at `models--<owner>--<name>/snapshots/<commit>/<file>` in it.

### Transcription Settings

How a transcription runs beyond the Language and the Model: whether VAD runs first, whether non-speech tokens are suppressed, whether each window carries the text before it as context, and whether a Simplified Cleanup follows a transcription in `zh-TW`. The general settings hold their defaults, which leave whisper-cli as it behaves on its own and clean what it writes; a Project may set any of them for itself and follows the general settings in the rest.

### Preferences

How Tsuzuri behaves as it is worked in, the same in every Project: the Choice Landing of each Choice Source, and the Interface Language when one is chosen. They are saved across launches in the settings' own tab, and until changed they keep the landings Tsuzuri always had: a text, a time, the row or a search pauses at the Segment's start, and a Speaker, Enter or a region plays on.

### VAD

Voice activity detection: whisper-cli finds where speech is with the VAD Model and transcribes only there, so silence and music do not lead a Model to write text nobody said.

### Step

One run of a Component. A Mode runs its Steps one after another, so only one Model is loaded at a time.

### Phase

One timed part of a Mode's run, reported to the user and written to the log: preparing the Components, then each Step - split into loading its Model and doing its work when the Step's process loads one. A Phase that cannot tell how far along it is shows no percentage.

### Language

A language Tsuzuri transcribes from or translates into, named by its code: `zh-TW`, `en` or `ja`. The webview sends only the code; Rust keeps what each code means to a Component, such as the name a Model is told.

### Interface Language

The language the webview's text is written in: the one chosen in the Preferences, or else the system's language when Tsuzuri has a translation for it, otherwise English. Only the webview writes interface text.

### Failure

Why a command did not finish, sent to the webview as a `code` with the data it names, such as the cue of a malformed SRT. The webview words it in the interface language; text only a system or a Component wrote travels as its `detail` untranslated. A Failure is either a refusal, where what was asked cannot be done as it stands and asking again differently or later will do, such as a time that ends before it starts or a Mode still running, or a fault, where a file, a Component or Tsuzuri itself went wrong.

### Notification

A short message in a corner of the window about something that has just happened: a task finished or failed, something asked of the Project was refused or failed, an edit was not written, or an edit was saved with something offered to do about it. Its title says what happened, marked by the icon and colour of its kind; below the title it may say why in a sentence, or list items with their values, such as how long each Phase took. Each thing that happened has a Notification of its own. It goes away on its own after a moment, except one saying a fault happened, which stays until it is closed so it cannot be missed; any of them can be closed sooner.

### Save Mark

A small mark beside the Current Resource's name, fading in when an edit is written and away a moment later. Editing writes each time a field is left, so a saved edit is marked here rather than in a Notification; one offering something to do about the edit still comes as a Notification.

#### Rejected

- `saved Notification` - a Notification is for what the user should read; a routine save is only marked.

### Placeholder

A grey shape standing where content is still being made or read, such as a row before a transcription writes its first Segment, so the screen shows something is coming rather than nothing being there.

### Segment Change

A change to the Segments themselves rather than to a text: new times for one, the edge two neighbours share moved for both, one inserted before or after another or at times of its own, any of them deleted, one split in two at a point in its text, a run of them merged, or a run of them shifted in time. It is made to the original and every translation of the Current Resource together, since a translation is matched to its original by time.

### Simplified Cleanup

Turning the Simplified Chinese left in a Traditional Chinese (Taiwan) text into Taiwan's Traditional forms, by the phrase, character and Taiwan variant tables of OpenCC that Tsuzuri carries. A character OpenCC also lists as a Traditional form of its own, such as 台 or 后, changes only inside a phrase that settles its reading, 台 is kept where a phrase would write it 臺, and no word is swapped for the one Taiwan uses, so the writing changes and what was said does not. Only a text in `zh-TW` is cleaned.

#### Rejected

- `Simplified conversion` - conversion is what ffmpeg does to media; a text is cleaned of what does not belong in it.

### Backup

A copy of a subtitle kept in the Project's `.tsuzuri/history/`, of one of two kinds. An Output is what a transcription or translation has just written, always kept, so the edits after it can be compared with what the Mode made. An Overwrite is a subtitle just before Tsuzuri writes over it: kept before every transcription or translation that writes over it when the Project Options ask for it, always before a restore, and before any change the first time Tsuzuri changes the subtitle since the Project was opened or a Macro last started on its Resource, unless a Backup of it was kept since; later changes in that time are left to the Undo History. What Tsuzuri last held of a subtitle changed elsewhere is kept as an Overwrite too, before the change is read in. Each is named `[name].srt` or `[name].[lang].srt` with the UTC time it was taken before `.srt`, and an Output with `.output` after the time, such as `ep01.en.20260925T023000Z.output.srt`; the Resource list never shows one.

#### Rejected

- `Baseline` - an Output is what a comparison starts from; a second name would split one kept file into two ideas.

### Version

A subtitle of the Current Resource as it stands now, or as one of its Backups kept it. Two Versions of one subtitle are compared as Comparison Rows; a Backup can be restored over the subtitle, which is itself kept as an Overwrite first, or taken back one row at a time.

### Comparison Row

One place where two Versions of a subtitle are lined up: the cues of each that cover the same speech. Cues pair when they overlap by at least half of the shorter one, so cues that only touch at their edges stay apart; a cue that pairs with none takes the unpaired cue of the other Version with the same text, as a cue moved in time does. A row is a Pair of one cue each, an Addition only in the later Version, a Removal only in the earlier, a Split of one cue into several, or a Merge of several into one, and it says whether its text changed, its times changed, or both.

### Undo History

What can be undone and redone for one Resource since the Project was opened: its subtitles as they were before each change Tsuzuri made to them - an edit, a Segment Change, a restore, or what a transcription or translation wrote - at most 100 back. It is kept only while the Project stays open, and forgotten once a subtitle of the Resource is changed elsewhere; undoing and redoing write the subtitles back without a Backup.

### Script

A Ruby file that registers Export Formats and Macros, which Tsuzuri offers in its menus: the user's own, in the `scripts` folder of the app's settings, or the open Project's, in its `.tsuzuri/scripts/`, which runs only as a Trusted Script. Each run starts a new child process and interpreter that loads the file alone; it reads only a Snapshot and reaches no file, network or process, and Tsuzuri checks and writes what it returns. A comment `# tsuzuri-api: <major>.<minor>` at its top states the version of Tsuzuri's script API it was written for.

### Trusted Script

A Script of a Project that the user lets run on this machine, by what its file holds. Someone else may have written it, and loading a Script already runs it, so until then Tsuzuri only lists it. One whose file changes is no longer trusted, until the user trusts it again or it holds what it did before. Which are trusted is kept in the app's settings on this machine, never in the Project. The user's own Scripts need no trust.

#### Rejected

- `Allowed Script` - direnv allows a file, but the settings and what other editors ask call it trust.

### Script Output

What a run of a Script prints with `p`, `print` or `puts`, kept in the Project's `.tsuzuri/logs/` in a file named after the Script, such as `interview.rb.log`, or `interview.rb.project.log` for a Script of the Project. It may hold a subtitle's text, so it is kept apart from the log, which users attach to a report. What a Macro prints while another runs it goes among what that one prints. Each run starts it over, a run that prints nothing leaves none, and a scan keeps none.

### Export Format

A way of writing out the Current Resource that a Script registers with an id, a label and a file extension: it gets a Snapshot with the export options and returns the whole text, which is saved where the user chooses. Export Formats follow the built-in items in the Export menu.

#### Rejected

- `Hook` - a hook is something Tsuzuri calls on its own; an Export Format runs only when the user, or a Macro they run, picks it.

### Macro

A named sequence a Script registers, run from the Macros menu on the Current Resource. Its steps call Tsuzuri's actions; an edit step returns new Segments from a Snapshot, which are checked and written as one step of the Undo History, and a transcribe, diarize or translate step runs a transcription, a diarization or a translation as its Mode does, a run step runs another Macro, of the same Script or of another, as part of the same Mode Run, and an export step saves the Resource in an Export Format where the user picks. The Macro waits at each step until Tsuzuri has carried it out, then goes on with a new Snapshot. A Macro runs as a Mode, and failing or cancelling it ends its process while the steps already done stay.

#### Rejected

- `Composite Action` - a composite command is a keyboard command the webview runs with the playback position and Cursor; a Macro has neither.

### Snapshot

A copy of the Current Resource a Script reads: its Primary Language and translation Languages, each Segment's times, Speaker and its text in every Language, and the positions of the Checked Segments. A Resource without a subtitle has no Segments in it. A translation cue matching no Segment by start and end is not in it, and is dropped when an edit is written back.

### Stray Process

A Component process left alive after the app that launched it has exited or crashed. Tsuzuri records the PID of every process it launches so the next start can kill what the last one left.
