# Scripts

What a Script reads of the Current Resource and which Scripts Tsuzuri loads, so a user's Export Formats and Macros see every Language and only run against the API they were written for.

## Includes

- `src-tauri/src/script.rs`
- `src-tauri/src/script/*.rs`
- `src-tauri/src/project/current/tests/script_behavior.rs`
- `src-tauri/tests/script_step.rs`
- `src/ui/failure.test.ts`
- `examples/scripts/*.rb`
- `src/components/MacroMenu.test.ts`
- `src/components/SegmentList.test.ts`
- `src/components/TaskProgress.test.ts`
- `src/components/ExportMenu.test.ts`
- `src/components/settings/general/Scripts.test.ts`
- `src/page.test.ts`

## `SR-001` Giving a Script each Segment's text in every Language

A Segment change applies to the original and every translation alike, so a Script sees and returns them together.

| Step | Statement |
| --- | --- |
| Given | a `zh-TW` Segment `你好` whose `en` translation is `Hello` |
| When | the Snapshot is made |
| Then | the Segment's texts are `你好` under `zh-TW` and `Hello` under `en` |

## `SR-002` Leaving a blank translation out of the Snapshot

A blank translation already counts as none when a subtitle is written, so the Snapshot keeps the same rule.

| Step | Statement |
| --- | --- |
| Given | a `zh-TW` Segment whose `en` translation is only spaces |
| When | the Snapshot is made |
| Then | the Segment's texts hold `zh-TW` alone |

## `SR-003` Loading a Script that declares no API version

| Step | Statement |
| --- | --- |
| Given | a Script whose opening comments carry no `tsuzuri-api` |
| When | its API version is read |
| Then | it is taken as written for the app's current API version |

## `SR-004` Loading a Script written for an older minor version

| Step | Statement |
| --- | --- |
| Given | the app's script API at `1.3` and a Script opening with `# tsuzuri-api: 1.0` |
| When | whether it loads is checked |
| Then | it loads |

## `SR-005` Refusing a Script written for a newer minor version

A newer minor version may call what this app does not offer yet.

| Step | Statement |
| --- | --- |
| Given | the app's script API at `1.3` and a Script opening with `# tsuzuri-api: 1.4` |
| When | whether it loads is checked |
| Then | it does not load |

## `SR-006` Refusing a Script written for another major version

| Step | Statement |
| --- | --- |
| Given | the app's script API at `1.3` and a Script opening with `# tsuzuri-api: 2.0` |
| When | whether it loads is checked |
| Then | it does not load |

## `SR-007` Reading the API version only from the opening comments

The declaration is read before the Script runs, so only the comments it opens with count, as Ruby's magic comments do.

| Step | Statement |
| --- | --- |
| Given | a Script whose first line is code and whose later comment reads `# tsuzuri-api: 2.0` |
| When | its API version is read |
| Then | it is taken as written for the app's current API version |

## `SR-008` Refusing a Script whose API version cannot be read

| Step | Statement |
| --- | --- |
| Given | a Script opening with `# tsuzuri-api: one` |
| When | its API version is read |
| Then | it fails naming the declaration it could not read |

## `SR-009` Offering what a Script registers

| Step | Statement |
| --- | --- |
| Given | a Script registering the Macro `merge_runs` labelled `合併連續發言` and the Export Format `tsv_numbered` saved as `tsv` |
| When | it is loaded |
| Then | it offers the Macro and the Export Format under their labels, in that order |

## `SR-010` Writing the text an Export Format makes

An Export Format takes over the whole output, so what it returns is what is saved, character for character.

| Step | Statement |
| --- | --- |
| Given | an Export Format writing each Segment's `zh-TW` text after its number counted as `%03d` and its length in characters |
| When | it writes a Snapshot holding `你好` |
| Then | the text is `001 你好 2` |

## `SR-011` Stopping a Macro at the Segments its edit returns

A Macro waits at each edit until Tsuzuri has written it, so what follows starts from what is there.

| Step | Statement |
| --- | --- |
| Given | a Macro whose edit merges two Segments of one Speaker into one, joining their texts with `，` |
| When | it runs on those two Segments |
| Then | it stops at an edit holding one Segment from the first start to the last end with the joined text, and ends once that is written |

## `SR-012` Refusing an edit that returns something other than Segments

| Step | Statement |
| --- | --- |
| Given | a Macro whose edit returns a String |
| When | it runs |
| Then | it fails saying an edit returns an Array of `Tsuzuri::Segment` or `nil` |

## `SR-013` Naming the error a Script raises and its line

An error reads as Ruby writes one, `<file>:<line>: <message>`, so its author goes straight to the line.

| Step | Statement |
| --- | --- |
| Given | `interview.rb`, raising `boom` in a method on line 2 that line 5 calls |
| When | it is loaded |
| Then | it fails with the message `interview.rb:2: boom` |

## `SR-014` Reaching no file from a Script

The interpreter holds no I/O, so a Script reading a file cannot run, whoever wrote it.

| Step | Statement |
| --- | --- |
| Given | a Script reading a file with `File.read` |
| When | it is loaded |
| Then | it fails, `File` being unknown |

## `SR-015` Running a Script apart from the app

A Script that hangs or crashes ends only its own process, and leaves its result in a file the app reads.

| Step | Statement |
| --- | --- |
| Given | a Script registering one Macro |
| When | the app starts itself as `script scan <script.rb> <registrations.json>` |
| Then | it exits with 0 and the file lists the Macro |

## `SR-016` Reporting a Script that fails as a child of the app

| Step | Statement |
| --- | --- |
| Given | `broken.rb`, raising `boom` at its top level |
| When | the app starts itself as `script scan` on it |
| Then | it exits with 1 and writes `broken.rb:1: boom` to its error output |

## `SR-017` Making the Snapshot of the Current Resource

| Step | Statement |
| --- | --- |
| Given | a Resource whose `zh-TW` Segments `你好` and `世界` have the `en` translations `Hello` and `world` |
| When | the Snapshot of the Current Resource is made |
| Then | it lists `zh-TW` then `en`, and each Segment holds its text in both |

## `SR-018` Writing back the Segments an edit returns

An edit returns the whole list, so it may merge, split or reorder Segments without tracking positions; each translation follows as it does for a Segment Change.

| Step | Statement |
| --- | --- |
| Given | a Resource with `zh-TW` Segments `你好` and `世界` translated `Hello` and `world` |
| When | an edit returns one Segment over both, with `你好，世界` in `zh-TW` and `Hello, world` in `en` |
| Then | the original and the translation each hold that one Segment |

## `SR-019` Undoing an edit in one step

| Step | Statement |
| --- | --- |
| Given | an edit written back over a Resource and its translation |
| When | the change is undone once |
| Then | the original and the translation are as they were before the edit |

## `SR-020` Dropping a translation of a Segment the edit leaves without one

| Step | Statement |
| --- | --- |
| Given | a Resource with a `zh-TW` Segment translated `Hello` |
| When | an edit returns that Segment with only its `zh-TW` text |
| Then | the translation file holds no cue for it |

## `SR-021` Refusing a Segment that ends before it starts

Nothing is written when any Segment breaks a rule, so no edit is left half done.

| Step | Statement |
| --- | --- |
| Given | an edit returning a Segment from 2 s to 1 s |
| When | it is written back |
| Then | it fails naming the first Segment, and the subtitles stay as they were |

## `SR-022` Refusing Segments out of the order they start in

| Step | Statement |
| --- | --- |
| Given | an edit returning a Segment starting at 2 s before one starting at 1 s |
| When | it is written back |
| Then | it fails naming the second Segment, and the subtitles stay as they were |

## `SR-023` Refusing a text in a Language the Resource has no subtitle in

A Script cannot start a translation; that stays the Translate Mode's.

| Step | Statement |
| --- | --- |
| Given | a Resource with only a `zh-TW` subtitle |
| When | an edit returns a Segment with a `ja` text |
| Then | it fails naming `ja`, and the subtitles stay as they were |

## `SR-024` Naming the Segment a Script returned that breaks a rule

A Script's author fixes the Script, so the message points at the Segment by its place in what the Script returned.

| Step | Statement |
| --- | --- |
| Given | an edit refused because its second Segment starts before the first |
| When | the failure is shown |
| Then | it names Segment 2 and says nothing was written |

## `SR-025` Listing what each Script on this machine registers

| Step | Statement |
| --- | --- |
| Given | `a.rb` registering the Macro `merge_runs` and `b.rb` raising `boom` in the Scripts folder |
| When | the Scripts are scanned |
| Then | `a.rb` offers `merge_runs`, and `b.rb` offers nothing and fails with `b.rb:1: boom` |

## `SR-026` Loading a Script again only once it changes

Menus scan as they open, so an unchanged Script is not run again each time.

| Step | Statement |
| --- | --- |
| Given | a Script already scanned |
| When | the Scripts are scanned again without a change to it |
| Then | no script Step starts |

## `SR-027` Leaving a Script written for a newer API unrun

| Step | Statement |
| --- | --- |
| Given | a Script opening with `# tsuzuri-api: 2.0` |
| When | the Scripts are scanned |
| Then | it fails naming `2.0`, and no script Step starts |

## `SR-028` Stopping a Script that takes over a second to load

Nobody waits on a scan to cancel it, so a Script that hangs is stopped and marked instead.

| Step | Statement |
| --- | --- |
| Given | a Script whose script Step does not end |
| When | the Scripts are scanned |
| Then | after a second its Step is stopped and the Script fails as timed out |

## `SR-029` Holding every subtitle while a Macro runs

| Step | Statement |
| --- | --- |
| Given | a Macro running on the Current Resource |
| When | a Segment Change is asked for |
| Then | it is refused as `mode-running` |

## `SR-030` Running a Macro on the Current Resource

| Step | Statement |
| --- | --- |
| Given | a Resource with Segments `你好` and `世界` of one Speaker, and a Macro merging a Speaker's run with `，` |
| When | the Macro runs |
| Then | the subtitle holds one Segment `你好，世界` |

## `SR-031` Writing the text of an Export Format

| Step | Statement |
| --- | --- |
| Given | an Export Format writing each Segment's text on its own line |
| When | it runs on a Resource with Segments `你好` and `世界` |
| Then | the text is `你好` and `世界` on two lines |

## `SR-032` Refusing a Script name that reaches outside the Scripts folder

| Step | Statement |
| --- | --- |
| Given | the Script names `../settings.json`, `a/b.rb` and `/bin/a.rb`, of the user's own or of the Project |
| When | a Macro of one is asked to run |
| Then | it is refused before anything runs |

## `SR-033` Listing each Macro beside the Script it is in

| Step | Statement |
| --- | --- |
| Given | `interview.rb` registering the Macro labelled `合併連續發言` |
| When | the Macros menu is drawn |
| Then | it lists `合併連續發言` beside `interview.rb` |

## `SR-034` Leaving the Macros menu out while no Script registers a Macro

| Step | Statement |
| --- | --- |
| Given | Scripts registering only Export Formats |
| When | the resource bar is drawn |
| Then | it has no Macros menu |

## `SR-035` Running a Macro with the Checked Segments

The Segments a Macro writes move, so the positions checked no longer point at them afterwards.

| Step | Statement |
| --- | --- |
| Given | the second Segment checked |
| When | a Macro is chosen from the Macros menu |
| Then | it runs with that Segment's position, and no Segment stays checked |

## `SR-036` Saving the text of an Export Format

| Step | Statement |
| --- | --- |
| Given | an Export Format labelled `TSV（編號）` saved as `tsv`, and blank lines between blocks turned off |
| When | it is chosen from the Export menu |
| Then | the save dialog opens at the Resource's name ending in `.tsv`, and the format runs without blank lines |

## `SR-037` Listing the Scripts in the settings

A Script that does not load says why, so its author can fix it.

| Step | Statement |
| --- | --- |
| Given | `interview.rb` registering one Macro and one Export Format, and `broken.rb` written for `tsuzuri-api 2.0` |
| When | the Scripts section opens |
| Then | `interview.rb` shows what it registers, and `broken.rb` shows in red that this version does not offer `2.0` |

## `SR-038` Scanning every Script again from the settings

| Step | Statement |
| --- | --- |
| Given | the Scripts section open |
| When | the scan is asked for again |
| Then | every Script is loaded again, changed or not |

## `SR-039` Merging a Speaker's runs with the example Macro

The examples answer the requests the script API was made for, so they are run as a user would run them.

| Step | Statement |
| --- | --- |
| Given | `examples/scripts/merge_runs.rb`, and Segments `內容A` and `內容B` of `Speaker 1` then `內容C` of `Speaker 2` |
| When | its Macro runs |
| Then | the subtitle holds `內容A，內容B` of `Speaker 1` then `內容C` of `Speaker 2` |

## `SR-040` Numbering each Speaker's Segments with the example Export Format

| Step | Statement |
| --- | --- |
| Given | `examples/scripts/tsv_numbered.rb`, and Segments of `Speaker 1`, `Speaker 2`, then `Speaker 1` |
| When | its Export Format writes them with Speakers |
| Then | the rows after the header start `Speaker 1-001`, `Speaker 2-001` and `Speaker 1-002`, each followed by a tab and its text |

## `SR-041` Showing a Macro added while the app is open

The Macros menu is not drawn while no Script registers a Macro, so it cannot be opened to read the Scripts again; coming back to the window from the file manager does.

| Step | Statement |
| --- | --- |
| Given | the app open with no Script registering a Macro |
| When | a Script registering one is added and the window comes back into focus |
| Then | the Macros menu appears |

## `SR-042` Telling every menu of what a scan found

The settings, the Macros menu and the Export menu each read the Scripts, so a scan asked from one shows in all of them.

| Step | Statement |
| --- | --- |
| Given | the Macros menu hidden, as no Script registered a Macro |
| When | the Scripts section scans again and finds a Script registering one |
| Then | the Macros menu appears |

## `SR-043` Announcing a scan only when it finds something else

A menu reads the Scripts again when told, so an announcement for an unchanged scan would only repeat the reading.

| Step | Statement |
| --- | --- |
| Given | a Script already scanned |
| When | the Scripts are scanned again, unchanged and then changed |
| Then | only the second scan announces `scripts-changed` |

## `SR-044` Writing each Speaker's turn with the example transcript

A transcript is read rather than played, so a run of one Speaker's Segments is one turn. A text ending without punctuation gets a comma before the next, and one ending with it is joined as it is.

| Step | Statement |
| --- | --- |
| Given | `examples/scripts/transcript.rb`, and Segments `內容A。`, `內容B` and `內容C` of `Speaker 1` then `內容D` of `Speaker 2` |
| When | its Export Format writes them with Speakers |
| Then | `Speaker 1` is written once above `內容A。內容B，內容C`, then `Speaker 2` above `內容D`, each beside the time its turn starts |

## `SR-045` Starting a paragraph after a silence in the example transcript

| Step | Statement |
| --- | --- |
| Given | two Segments of `Speaker 1` two seconds apart |
| When | the example transcript writes them |
| Then | each is a paragraph of its own under the one heading |

## `SR-046` Ending a long paragraph that has no punctuation in the example transcript

A paragraph past its length waits for a sentence end, which a transcription without punctuation never writes, so a second limit ends it anyway. Both limits follow the Language of the original, as English takes more characters than Chinese to say the same.

| Step | Statement |
| --- | --- |
| Given | thirty Segments of `Speaker 1` running on without punctuation, 270 characters in all |
| When | the example transcript writes them |
| Then | they are two paragraphs |

## `SR-047` Leaving a Segment without a Speaker out of the turn around it

Diarization leaves a Segment nobody is heard during without a Speaker, even one between two Segments of one Speaker. It may be someone else's short reply, and joined to the turn it would read as that Speaker's words, so it stands alone.

| Step | Statement |
| --- | --- |
| Given | a Segment without a Speaker between two of `Speaker 1` |
| When | the example transcript writes them |
| Then | it stands under its time alone, between two turns of `Speaker 1` |

## `SR-048` Joining a Segment without a Speaker to the turn around it when the example is changed to

| Step | Statement |
| --- | --- |
| Given | the example transcript with `JOIN_UNKNOWN` set to `true`, a Segment without a Speaker between two of `Speaker 1`, and another between `Speaker 1` and `Speaker 2` |
| When | it writes them |
| Then | the first is in `Speaker 1`'s turn, and the second stands under its time alone |

## `SR-049` Ending a run at a silence with the example Macro

The Segments a run becomes are proofread and played after it, so a run ends where the talk pauses rather than where the Speaker changes. Texts are joined as the example transcript joins them.

| Step | Statement |
| --- | --- |
| Given | `內容A。` and `內容B` of `Speaker 1` one after the other, then `內容C` of `Speaker 1` two seconds later |
| When | the example Macro merges them |
| Then | the subtitle holds `內容A。內容B`, then `內容C`, each at its own times |

## `SR-050` Ending a long run with the example Macro

| Step | Statement |
| --- | --- |
| Given | thirty Segments of `Speaker 1` running on without punctuation, 270 characters in all |
| When | the example Macro merges them |
| Then | the subtitle holds two Segments |

## `SR-051` Merging a Segment without a Speaker when the example Macro is changed to

| Step | Statement |
| --- | --- |
| Given | the example Macro with `JOIN_UNKNOWN` set to `true`, a Segment without a Speaker between two of `Speaker 1`, and another after them |
| When | it merges them |
| Then | the first is merged into `Speaker 1`'s Segment, and the last stays as it is |

## `SR-052` Handing the next edit what the one before left

| Step | Statement |
| --- | --- |
| Given | a Macro with two edits, stopped at the first |
| When | the first is written, leaving the Segments `A` and `B` |
| Then | the second edit reads `A` and `B` |

## `SR-053` Keeping the edits before a Macro fails

A later step can take minutes, so its failure does not throw away what the steps before it finished.

| Step | Statement |
| --- | --- |
| Given | a Resource with Segments `你好` and `世界`, and a Macro whose edit keeps the first and which then raises `boom` |
| When | the Macro runs |
| Then | it fails with the message `boom` and its line, and the subtitle holds `你好` alone |

## `SR-054` Undoing the edits of a Macro one at a time

| Step | Statement |
| --- | --- |
| Given | a Macro run on two Segments, whose first edit left one and whose second left none |
| When | the change is undone twice |
| Then | the first undo brings back one Segment, and the second both |

## `SR-055` Letting a Script go on from an edit that was refused

A refused edit raises `Tsuzuri::Error` where it was called, with the reason as its message.

| Step | Statement |
| --- | --- |
| Given | a Macro whose edit returns a Segment ending before it starts, and which rescues the error with an edit writing its message as a text |
| When | the Macro runs |
| Then | the subtitle holds `invalid-times (number: 1)` |

## `SR-056` Failing a Macro as the edit it did not rescue

| Step | Statement |
| --- | --- |
| Given | a Macro whose edit returns a Segment ending before it starts |
| When | the Macro runs |
| Then | it fails naming the first Segment, as an edit refused is shown to the user |

## `SR-057` Keeping the edits before a Macro is cancelled

| Step | Statement |
| --- | --- |
| Given | a Macro still running after its edit left one Segment of two |
| When | it is cancelled |
| Then | its Step is stopped, and the subtitle holds that one Segment |

## `SR-058` Keeping a subtitle's text out of what a Macro writes to its output

What a Component writes to its output is logged, so a Macro says there only that it asks for something.

| Step | Statement |
| --- | --- |
| Given | a Macro whose edit returns the Segment `你好` |
| When | the app starts itself as `script macro` on it |
| Then | its output is the line `request` alone, and the request file holds `你好` |

## `SR-059` Translating in a Macro what the edit before wrote

The translation starts with what the Translate dialog starts with, and is its own step of the Undo History.

| Step | Statement |
| --- | --- |
| Given | a Resource with Segments `你好` and `世界`, and a Macro merging them into `你好，世界` and then translating into `ja` |
| When | the Macro runs, and the change is undone once |
| Then | `你好，世界` was translated as one Segment, and the undo takes back the translation alone |

## `SR-060` Translating only the Segments a Macro names

| Step | Statement |
| --- | --- |
| Given | a Resource with two Segments translated into `ja`, and a Macro translating into `ja` the Segment at position 1 |
| When | the Macro runs |
| Then | the second Segment is translated again, and the first keeps its translation |

## `SR-061` Answering the positions a translation wrote

| Step | Statement |
| --- | --- |
| Given | a Macro translating the Segments at positions 1, 0 and 1 again |
| When | only the Segment at position 0 holds a translation afterwards |
| Then | the call answers position 0 alone |

## `SR-062` Refusing chosen Segments of a Language without a translation

The dialog translates chosen Segments again only into a translation there is; started from none, the file would hold those alone and look like a whole translation.

| Step | Statement |
| --- | --- |
| Given | a Resource with no `en` translation, and a Macro translating into `en` the Segment at position 0 |
| When | the Macro runs |
| Then | it fails saying there is no translation into `en` to write into |

## `SR-063` Raising in the Script why a translation failed

| Step | Statement |
| --- | --- |
| Given | a Macro merging two Segments and then translating, and a llama-server failing every request |
| When | the Macro runs |
| Then | the call raises `Tsuzuri::Error` starting `llama-request`, the merged Segment stays, and the Model is freed |

## `SR-064` Freeing the Model when a Macro is cancelled while it translates

| Step | Statement |
| --- | --- |
| Given | a Macro translating what its edit merged |
| When | it is cancelled |
| Then | the Model is freed, and the merged Segment stays |

## `SR-065` Translating the Resource a Macro started on once another is selected

A translation takes long enough for the user to look at another Resource meanwhile. It is written where it belongs, as the Translate Mode's is, while an edit is still refused, since it replaces what the editor shows.

| Step | Statement |
| --- | --- |
| Given | a Macro on `ep01` translating and then editing |
| When | `ep02` is selected while it translates |
| Then | the translation of `ep01` is written, the edit fails as `no-resource`, and `ep02` is untouched |

## `SR-066` Showing the translation a Macro asks for as it is made

| Step | Statement |
| --- | --- |
| Given | a Macro on a Resource showing no translation, translating into `ja` |
| When | its first Batch is translated, and the translation then fails |
| Then | the editor shows the Batch in `ja`, then what the files hold again |

## `SR-067` Keeping the Checked Segments through a translation

A translation moves no Segment, so a Macro's later steps can still work on the Segments the user checked.

| Step | Statement |
| --- | --- |
| Given | the second Segment checked, and a Macro translating the Checked Segments |
| When | the translation is written |
| Then | the Snapshot still has the second Segment checked |

## `SR-068` Keeping the Script's step running while a Macro runs a task

What a Macro asks for is up to its Script, so its Phases cannot be laid out ahead.

| Step | Statement |
| --- | --- |
| Given | a Macro running on the Current Resource |
| When | a transcribe progress event of 42% arrives, then a translate one of 63% with 132 done of 210 |
| Then | each time the editor lists preparing the Components as done and running the Script as the one running, and shows the Phase with its percentage, the latter with 132 / 210 |

## `SR-069` Joining a cut sentence before the example Macro translates

A piece of a sentence is often translated wrong on its own. The cut may be within a word, so no punctuation is added where the pieces meet.

| Step | Statement |
| --- | --- |
| Given | `examples/scripts/translate_sentences.rb`, the Segments `我們用 machine`, `learning 做這件` and `事。`, then `你好`, and the second one checked |
| When | its Macro runs |
| Then | the subtitle holds `我們用 machine learning 做這件事。` then `你好`, and its `en` translation one cue for each |

## `SR-070` Ending a sentence at a silence or another Speaker with the example Macro

| Step | Statement |
| --- | --- |
| Given | `內容A` of `Speaker 1`, `內容B` of `Speaker 1` a second later, then `內容C` of `Speaker 2` with no silence between, none with punctuation |
| When | the example Macro translating sentences runs |
| Then | the subtitle still holds the three Segments |

## `SR-071` Ending a long sentence without punctuation with the example Macro

A transcription may write no punctuation at all, and a sentence must not grow into a paragraph for it.

| Step | Statement |
| --- | --- |
| Given | ten Segments running on without punctuation, 90 characters in all |
| When | the example Macro translating sentences runs |
| Then | the subtitle holds two Segments, of 54 and 36 characters |

## `SR-072` Keeping what a Macro prints out of what it tells the app

A Macro tells Tsuzuri on its output that it asks for something, so a printed line there would be taken as a request, and logged. What it prints goes to a file in the Project it runs on, where the user finds it and no subtitle's text is mixed with the Scripts.

| Step | Statement |
| --- | --- |
| Given | the Macro `print` of `print.rb`, printing `你好` with `print`, editing, then printing the number of Segments with `p` |
| When | the app starts itself as `script macro` on it, naming a file in a directory not made yet |
| Then | its output is the line `request` alone, and the file holds `你好1` |

## `SR-073` Starting a Script's output over each time it runs

Output left by an earlier run would read as this one's.

| Step | Statement |
| --- | --- |
| Given | `interview.rb`, whose last run in a Project printed `1` |
| When | it is about to run there again |
| Then | it is to print to `.tsuzuri/logs/interview.rb.log` in the Project, which is gone until it prints |

## `SR-074` Writing what a Script prints at once

A Script that hangs is stopped, and what it printed until then shows where.

| Step | Statement |
| --- | --- |
| Given | a Script still running |
| When | it prints `你好` |
| Then | its output file, made only then, already holds `你好` |

## `SR-075` Printing as Ruby does

| Step | Statement |
| --- | --- |
| Given | an Export Format printing `1`, `nil` and `二` with `print`, then nothing, `你好` and `1, 2` with `p` |
| When | it runs |
| Then | `print` writes `1二` without a line ending, and `p` writes each object inspected on its own line and returns what it was given |

## `SR-076` Keeping what an Export Format prints out of its text

| Step | Statement |
| --- | --- |
| Given | an Export Format of `print.rb` printing the number of Segments with `p` and returning their text, and a Snapshot holding `你好` |
| When | the app starts itself as `script format` on it, naming a file to print to |
| Then | its output is empty, the text is `你好`, and the file holds `1` |

## `SR-077` Leaving out what a Script prints as it is scanned

A scan only reads what a Script registers, and no Project may be open to keep what its top level prints.

| Step | Statement |
| --- | --- |
| Given | `print.rb`, printing `你好` at its top level and registering a Macro whose block prints `1` |
| When | the app starts itself as `script scan` on it |
| Then | its output is empty, the registrations list the Macro, and no other file is written |

## `SR-078` Printing lines with `puts`

`puts` is what a Ruby author reaches for first, though mruby keeps it with the I/O a Script does without.

| Step | Statement |
| --- | --- |
| Given | a Script calling `puts` with `你好` and the nested Array `[1, [nil, "二\n"]]`, then with nothing |
| When | it is loaded |
| Then | its output holds `你好`, `1`, an empty line, `二` and another empty line |

## `SR-079` Naming the line a Script does not parse at

| Step | Statement |
| --- | --- |
| Given | `interview.rb`, whose `end` on line 3 comes before a `}` |
| When | it is loaded |
| Then | it fails with a syntax error starting `interview.rb:3:` |

## `SR-080` Naming the line a block fails at when it runs

| Step | Statement |
| --- | --- |
| Given | an Export Format of `interview.rb` calling a method whose line 2 calls `upcased`, which a String does not have |
| When | it runs |
| Then | it fails with `interview.rb:2:` and the undefined method |

## `SR-081` Naming the line that asked for what Tsuzuri cannot read

A value of the wrong kind is found only once Tsuzuri reads the request, after the call has left the Script, so the call raises it there.

| Step | Statement |
| --- | --- |
| Given | a Macro of `interview.rb` whose second edit, on line 3, returns a Segment starting at `-5` |
| When | it runs |
| Then | it fails with `interview.rb:3:` and the value `-5` |

## `SR-082` Offering to open what a Macro printed

Its file is in a directory the file managers of macOS and Linux hide, so the Notification leads there.

| Step | Statement |
| --- | --- |
| Given | the Macro 合併連續發言 of `interview.rb`, which prints while it runs |
| When | it ends and the user chooses 開啟輸出 |
| Then | the Notification reads `interview.rb 有輸出`, and what it printed opens in the system's text viewer |

## `SR-083` Offering what a Macro printed before it failed

What it printed shows how far it came, so it is offered where the reason is read, in the one Notification that stays until closed.

| Step | Statement |
| --- | --- |
| Given | a Macro of `interview.rb`, which prints and then raises `boom` on line 2 |
| When | it runs |
| Then | one Notification says it did not finish and why, and offers 開啟輸出 |

## `SR-084` Offering what a Macro printed before it was cancelled

| Step | Statement |
| --- | --- |
| Given | a running Macro that has printed |
| When | the user cancels it |
| Then | one Notification says it was cancelled, and offers 開啟輸出 |

## `SR-085` Saying nothing of a Macro that printed nothing

| Step | Statement |
| --- | --- |
| Given | a Macro that prints nothing |
| When | it runs and ends |
| Then | no Notification is shown |

## `SR-086` Keeping a Script's output among the Project's logs

Tsuzuri hands the file to the system to open, which picks the program by its extension, so whatever a Script is called, the file is a `.log` in `.tsuzuri/logs/`.

| Step | Statement |
| --- | --- |
| Given | a Project at `lecture`, and Scripts named `../../run.rb` and `/bin/run.sh` |
| When | where each prints is worked out |
| Then | it is `run.rb.log` and `run.sh.log` in the Project's `.tsuzuri/logs/` |

## `SR-087` Offering to open what an Export Format printed

| Step | Statement |
| --- | --- |
| Given | an Export Format of `interview.rb`, which prints while it runs |
| When | its text is saved |
| Then | the Notification reads `interview.rb 有輸出`, and offers 開啟輸出 |

## `SR-088` Starting a Macro on a Resource without a subtitle

A Macro may be what makes the subtitle, so a media file is enough to start from.

| Step | Statement |
| --- | --- |
| Given | a Resource with the media file `ep01.mp4` and no subtitle |
| When | a Macro runs on it |
| Then | the Snapshot it reads holds no Segment |

## `SR-089` Refusing to edit or translate without a subtitle

Both work on the Segments of a subtitle, and only a transcription starts one.

| Step | Statement |
| --- | --- |
| Given | a Resource with the media file `ep01.mp4` and no subtitle |
| When | a Macro returns a Segment from an edit, and another translates into `ja` |
| Then | each fails as `no-subtitle`, and no subtitle is written |

## `SR-090` Offering a Macro with a media file or a subtitle to start from

| Step | Statement |
| --- | --- |
| Given | a Resource with only a media file, one with only a subtitle and one with neither |
| When | the Macros menu is drawn for each |
| Then | a Macro can be chosen for the first two, and not for the last |

## `SR-091` Transcribing in a Macro

The transcription covers the whole media file, and starts with what the Transcribe dialog starts with. The steps after it work on what it wrote.

| Step | Statement |
| --- | --- |
| Given | a Resource with a media file and no subtitle, in which whisper-cli hears two Segments |
| When | a Macro transcribes it |
| Then | the subtitle holds the two Segments, the call answers the positions 0 and 1, and the Snapshot holds both |

## `SR-092` Transcribing in a Macro over the subtitle there is

A Macro asks nobody halfway, as a translation in one does not either, so a Script that means to keep the subtitle checks for Segments first. What was there is kept as before any transcription, and comes back by undoing it.

| Step | Statement |
| --- | --- |
| Given | a Resource holding `你好` and `世界`, and a Macro that transcribes and then keeps the first Segment |
| When | the change is undone twice |
| Then | the first undo brings back what was transcribed, and the second `你好` and `世界` |

## `SR-093` Freeing the translation Model before a Macro transcribes

| Step | Statement |
| --- | --- |
| Given | a translation Model kept for 60 seconds after a translation |
| When | a Macro translates and then transcribes |
| Then | the translation Model is freed before the transcription starts a Component |

## `SR-094` Transcribing the Resource a Macro started on once another is selected

| Step | Statement |
| --- | --- |
| Given | a Macro transcribing `ep01` |
| When | `ep02` is selected while it does |
| Then | the transcription is written to `ep01`, and `ep02` stays current and has no subtitle |

## `SR-095` Raising in the Script why a transcription failed

| Step | Statement |
| --- | --- |
| Given | a Macro merging two Segments and then transcribing, and a whisper-cli failing with `no speech` after its first Segment |
| When | the Macro runs |
| Then | the call raises `Tsuzuri::Error` reading `step-failed (step: transcribe, detail: no speech)`, and the merged Segment stays and is shown |

## `SR-096` Keeping the steps before a Macro is cancelled while it transcribes

| Step | Statement |
| --- | --- |
| Given | a Macro transcribing once its edit merged two Segments |
| When | it is cancelled |
| Then | the merged Segment stays and is shown |

## `SR-097` Asking the app to transcribe

| Step | Statement |
| --- | --- |
| Given | the Macro `print` of `print.rb`, printing with `p` what `transcribe` answers, and a Snapshot holding no Segment |
| When | the app starts itself as `script macro` on it, and gets a response with one Segment |
| Then | its output is the line `request` alone, the request file asks for `transcribe` and nothing more, and the file it prints to holds `[0]` |

## `SR-098` Showing Placeholders while a Macro transcribes

| Step | Statement |
| --- | --- |
| Given | a Macro running on a Resource with no Segments |
| When | it reaches transcribing |
| Then | the editor shows Placeholder rows |

## `SR-099` Answering the Speaker Turns a Macro's diarization hears

Which Segments are sure to be one Speaker's depends on the recording, so the Script gets what was heard rather than a verdict on it.

| Step | Statement |
| --- | --- |
| Given | a Resource with two Segments, in whose media one Speaker is heard from 0 to 1.2 s and another from 0.9 to 2 s |
| When | a Macro diarizes it |
| Then | the call answers both Speaker Turns as `Speaker 1` and `Speaker 2`, overlapping as heard, and the Snapshot gives the Segments the same names |

## `SR-100` Diarizing in a Macro over the Speakers there are

A diarization cannot tell which name belongs to whom, so it writes over the names the user gave, as it does from its dialog, and undoing it brings them back.

| Step | Statement |
| --- | --- |
| Given | a Resource whose two Segments are given to `阿福`, and a Macro that diarizes and then merges them |
| When | the change is undone twice |
| Then | the first undo leaves `Speaker 1` and `Speaker 2`, and the second brings back `阿福` on both |

## `SR-101` Keeping the Checked Segments through a diarization

A diarization moves no Segment, as a translation does not.

| Step | Statement |
| --- | --- |
| Given | the second Segment checked |
| When | a Macro diarizes |
| Then | the Snapshot still has the second Segment checked |

## `SR-102` Freeing the translation Model before a Macro diarizes

| Step | Statement |
| --- | --- |
| Given | a translation Model kept for 60 seconds after a translation |
| When | a Macro translates and then diarizes |
| Then | the translation Model is freed before the diarization starts a Component |

## `SR-103` Diarizing the Resource a Macro started on once another is selected

| Step | Statement |
| --- | --- |
| Given | a Macro diarizing `ep01` |
| When | `ep02` is selected while it does |
| Then | the Speakers are written to `ep01`, and `ep02` stays current |

## `SR-104` Raising in the Script why a diarization failed

| Step | Statement |
| --- | --- |
| Given | a diarize Step failing with `not a model`, and a Resource with a media file and no subtitle |
| When | a Macro diarizes each |
| Then | the calls raise `Tsuzuri::Error` reading `step-failed (step: diarize, detail: not a model)` and `no-subtitle`, and the Speakers there were stay |

## `SR-105` Asking the app to diarize

| Step | Statement |
| --- | --- |
| Given | the Macro `print` of `print.rb`, printing with `p` what `diarize` answers, and a Snapshot holding one Segment |
| When | the app starts itself as `script macro` on it, and gets a response with a Speaker Turn of the first Speaker from 0 to 0.9 s |
| Then | its output is the line `request` alone, the request file asks for `diarize` and nothing more, and the file it prints to holds that turn as `Speaker 1`'s |

## `SR-106` Taking a recording to a translated subtitle with the example Macro

It joins what one Speaker says in a row, and leaves a Segment apart when a fifth or more of the talk in it is someone else's, since nothing would show that once it is joined.

| Step | Statement |
| --- | --- |
| Given | `examples/scripts/transcribe_interview.rb`, and a media file with no subtitle holding `內容A`, `內容B。`, `內容C`, `內容D` and `內容E`, in which a second Speaker takes over halfway through `內容C` |
| When | its Macro runs |
| Then | the subtitle holds `內容A，內容B。`, `內容C` and `內容D，內容E`, and its `en` translation one cue for each |

## `SR-107` Keeping the subtitle there is with the example Macro

| Step | Statement |
| --- | --- |
| Given | `examples/scripts/transcribe_interview.rb`, and a media file whose subtitle holds `你好` and `世界` |
| When | its Macro runs |
| Then | nothing is transcribed, and the subtitle holds `你好，世界` |

## `SR-108` Adding no comma after a quoted sentence with the example Macro

| Step | Statement |
| --- | --- |
| Given | `examples/scripts/transcribe_interview.rb`, and a media file whose subtitle holds `「好。」` and `然後呢` |
| When | its Macro runs |
| Then | the subtitle holds `「好。」然後呢` |

## `SR-109` Ending a run at a sentence end with the example Macro

A sentence cut in two translates badly, so a run long enough ends where a sentence does rather than taking in part of the next one.

| Step | Statement |
| --- | --- |
| Given | `examples/scripts/transcribe_interview.rb`, and a media file whose subtitle holds a whole sentence of 39 characters, then one sentence cut into Segments of 18 and 11 |
| When | its Macro runs |
| Then | the subtitle holds the first sentence alone, and the second joined |

## `SR-110` Keeping each subtitle before a Macro first changes it

A Script may be someone else's and changes a whole subtitle at once, while the Undo History ends with the Project. So each subtitle is kept as the Macro found it, whatever the Project Options say and whether or not a Backup of it was kept since the Project was opened.

| Step | Statement |
| --- | --- |
| Given | a Current Resource `ep01` with an `en` translation, the first Segment's text then its translation edited since the Project was opened |
| When | a Macro edits `ep01` twice |
| Then | `.tsuzuri/history/` holds one more Overwrite of `ep01.srt` and one more of `ep01.en.srt`, each as it was before the Macro |

## `SR-111` Keeping nothing for a Macro that changes nothing

| Step | Statement |
| --- | --- |
| Given | a Macro that reads the Snapshot, and whose edit returns `nil` |
| When | it runs |
| Then | `.tsuzuri/history/` holds no Backup |

## `SR-112` Keeping one Backup of a subtitle a Macro transcribes over

| Step | Statement |
| --- | --- |
| Given | a Project with or without the Project Option of keeping a subtitle about to be overwritten, whose media file has a subtitle |
| When | a Macro transcribes it, then edits what was transcribed |
| Then | `.tsuzuri/history/` holds one Overwrite, the subtitle as it was before the Macro |

## `SR-113` Running a Macro of another Script

A Script reuses what another one does without copying it. Each runs in an interpreter of its own, so methods of the same name do not replace each other.

| Step | Statement |
| --- | --- |
| Given | `shorten.rb`, whose Macro `shorten` keeps the first Segment of two through its method `changed`, and `main.rb`, whose Macro runs `shorten` and then changes the text through a method `changed` of its own |
| When | the Macro of `main.rb` runs |
| Then | the call answers `nil`, and the subtitle holds the one Segment with the text changed |

## `SR-114` Running the Macro of the Script's own before one of another

A Script someone else adds later cannot change what a Script does with its own Macros.

| Step | Statement |
| --- | --- |
| Given | `main.rb` and `shorten.rb` both registering the Macro `shorten` |
| When | another Macro of `main.rb` runs `shorten` |
| Then | the one of `main.rb` runs |

## `SR-115` Refusing to run a Macro it cannot tell

| Step | Statement |
| --- | --- |
| Given | the user's `a.rb` and the Project's `a.rb` both registering the Macro `shorten`, and `lines.rb` registering `lines` as an Export Format |
| When | a Macro of `main.rb` runs `shorten`, then `lines` |
| Then | the calls raise `Tsuzuri::Error` reading `ambiguous-macro`, naming both by origin and file name, and `macro-not-found`, and the subtitle stays as it was |

## `SR-116` Refusing to run a Macro that waits for the one asking

Two Macros running each other would never end.

| Step | Statement |
| --- | --- |
| Given | the Macro `main` running `back`, which keeps the first Segment of two and then runs `main` |
| When | `main` runs |
| Then | it fails as `circular-macro-run` naming `main`, and the subtitle holds that one Segment |

## `SR-117` Handing the Macro it runs the Checked Segments

| Step | Statement |
| --- | --- |
| Given | the second Segment checked, and a Macro running one that prints the positions checked |
| When | the Macro runs |
| Then | `[1]` is printed, and the Snapshot still has the second Segment checked |

## `SR-118` Raising in the Script why the Macro it runs failed

The error names the line of the Script it was raised in, which is where its author looks.

| Step | Statement |
| --- | --- |
| Given | a Macro running one of `fail.rb`, which keeps the first Segment of two and then raises `boom` on line 1 |
| When | the Macro runs, rescuing the error or not |
| Then | the call raises `Tsuzuri::Error` reading `fail.rb:1: boom`, the Snapshot and the subtitle hold that one Segment, and the Macro that does not rescue it fails with the same message |

## `SR-119` Undoing what a Macro it runs wrote a step at a time

However many Macros it takes, it is one run to the user, so one Backup holds what was there before it.

| Step | Statement |
| --- | --- |
| Given | a Macro running one that keeps the first Segment of two, and then returning none |
| When | it runs, and the change is undone twice |
| Then | the first undo brings back one Segment and the second both, and `.tsuzuri/history/` holds one Overwrite of the original, with both Segments |

## `SR-120` Printing among what the Macro running it prints

The Notification opens one file, so all that a run prints is in it, in the order it was printed.

| Step | Statement |
| --- | --- |
| Given | `main.rb`, whose Macro prints `1`, runs a Macro of `print.rb` printing `2`, and prints `3` |
| When | it runs |
| Then | the output of `main.rb` holds `1`, `2` and `3` |

## `SR-121` Cancelling the Macro it runs with it

| Step | Statement |
| --- | --- |
| Given | a Macro running one that is still running after its edit left one Segment of two |
| When | it is cancelled |
| Then | neither goes on, the subtitle holds that one Segment, and no work file is left |

## `SR-122` Asking the app to run another Macro

| Step | Statement |
| --- | --- |
| Given | a Macro of `print.rb` running `merge_runs` |
| When | the app starts itself as `script macro` on it, and gets a response |
| Then | its output is the line `request` alone, and the request file asks for `run` with the id `merge_runs` |

## `SR-123` Naming the Scripts a Macro is registered in twice

| Step | Statement |
| --- | --- |
| Given | a Macro refused as `ambiguous-macro`, `shorten` being registered by the user's `lab.rb` and the Project's `lab.rb` |
| When | the failure is shown |
| Then | it names `shorten`, `lab.rb` and `lab.rb（專案）` |

## `SR-124` Saving in an Export Format from a Macro

Only the user says where a file goes, so the save dialog opens once the Macro reaches the export, as it opens from the Export menu. The export options are on unless the Script turns them off, as in the menu.

| Step | Statement |
| --- | --- |
| Given | `list.rb` registering the Export Format `list` labelled `List` and saved as `lst`, and a Macro of `main.rb` keeping the first Segment of two and then exporting `list` without Speakers |
| When | it runs on `ep01`, and the user picks a path |
| Then | the dialog opened at `ep01.lst` in the Project for `List`, the file picked holds the one Segment written without Speakers and with blank lines, the call answers `true`, and what the Export Format printed is in the output of `main.rb` |

## `SR-125` Going on once the user cancels the save dialog

The steps before the export are done and worth keeping, so what to do without the file is the Script's to say.

| Step | Statement |
| --- | --- |
| Given | a Macro exporting and then returning no Segment from an edit |
| When | the user cancels the save dialog |
| Then | the call answers `false`, and the edit is written |

## `SR-126` Raising in the Script why an export failed

| Step | Statement |
| --- | --- |
| Given | a Macro exporting in an Export Format that raises `boom`, then in one no Script registers, then, once it has removed every Segment, in one that works |
| When | it runs |
| Then | the calls raise `Tsuzuri::Error` reading `main.rb:6: boom`, `export-format-not-found (id: main)` and `no-subtitle`, the save dialog opened for the first alone, and nothing is saved |

## `SR-127` Exporting the Resource a Macro started on once another is selected

| Step | Statement |
| --- | --- |
| Given | a Macro on `ep01` translating and then exporting |
| When | `ep02` is selected while it translates |
| Then | the save dialog opens at the name of `ep01`, and the file holds its Segments |

## `SR-128` Cancelling a Macro while the save dialog is open

The dialog is the system's and may stay on screen, so what the user picks in it afterwards changes nothing.

| Step | Statement |
| --- | --- |
| Given | a Macro waiting for the user to pick where to save |
| When | it is cancelled, and a path is picked then |
| Then | the Macro ends at once, and nothing is saved |

## `SR-129` Asking the app to export

| Step | Statement |
| --- | --- |
| Given | a Macro of `print.rb` exporting in `tsv` without blank lines |
| When | the app starts itself as `script macro` on it, and gets a response |
| Then | its output is the line `request` alone, and the request file asks for `export` with the id `tsv`, with Speakers and without blank lines |

## `SR-130` Naming the Speakers of an export as the translation shown does

An Export Format may write a translation, whose Speakers the Translation Glossary names otherwise.

| Step | Statement |
| --- | --- |
| Given | a Macro on `ep01`, shown with its `en` translation, and a glossary calling `阿福` `Fu` in `en` |
| When | `ep02`, which has no translation, is selected, and the Macro exports |
| Then | the Export Format is told that `阿福` is called `Fu` |

## `SR-131` Taking a recording to a transcript with the example Macro

It holds no rule of its own: it runs one example and saves in another, so each stays the place to change how it works.

| Step | Statement |
| --- | --- |
| Given | `examples/scripts/export_interview_transcript.rb` beside `transcribe_interview.rb` and `transcript.rb`, and a media file with no subtitle in which two Speakers are heard |
| When | its Macro runs, and the user picks a path |
| Then | the file holds the translated subtitle under each Speaker's turn |

## `SR-132` Listing the user's own Scripts before the Project's

| Step | Statement |
| --- | --- |
| Given | `b.rb` in the user's Scripts folder, and `a.rb`, `b.rb`, `c.txt` and a folder `tools.rb` in the Project's |
| When | the Scripts are listed |
| Then | they are the user's `b.rb`, then the Project's `a.rb` and `b.rb` |

## `SR-133` Keeping what Scripts of one name print apart

The user's own Scripts and the Project's may share a file name, and a run starts over only its own output.

| Step | Statement |
| --- | --- |
| Given | the user's `lab.rb` and the Project's `lab.rb` |
| When | each prints as it runs |
| Then | the first prints to `.tsuzuri/logs/lab.rb.log` and the second to `.tsuzuri/logs/lab.rb.project.log` |

## `SR-134` Running a Macro of a Script of the same name

| Step | Statement |
| --- | --- |
| Given | the user's `main.rb`, whose Macro runs `shorten`, and the Project's `main.rb` registering `shorten`, which keeps the first Segment of two |
| When | the Macro of the user's `main.rb` runs |
| Then | the subtitle holds that one Segment |

## `SR-135` Telling a Project's Script from the user's own in a menu

| Step | Statement |
| --- | --- |
| Given | the user's `interview.rb` and the Project's `interview.rb`, both registering the Macro labelled `合併連續發言` |
| When | the second item of the Macros menu is chosen |
| Then | the items stand beside `interview.rb` and `interview.rb（專案）`, and the Project's runs |

## `SR-136` Loading a Script as it was read

Another program, such as a file sync, may write over a Script at any moment. What Tsuzuri checked is what runs, so the script Step loads a copy of it rather than the file.

| Step | Statement |
| --- | --- |
| Given | `a.rb` registering the Macro `a`, written over to register `b` just as its script Step starts |
| When | the Scripts are scanned, then scanned again |
| Then | the first scan offers `a` and the second offers `b` |

## `SR-137` Loading a Project's Script only once it is trusted

Loading a Script runs its top level, and whoever shared the Project may have written it.

| Step | Statement |
| --- | --- |
| Given | the Project's `lab.rb`, never trusted |
| When | the Scripts are scanned, `lab.rb` is trusted, and they are scanned again |
| Then | the first scan lists it as untrusted and starts no script Step, and the second offers what it registers |

## `SR-138` Trusting a Project's Script no longer once it changes

What was trusted is what the file held, as `direnv allow` does, so a change by someone else never runs unseen.

| Step | Statement |
| --- | --- |
| Given | the Project's `lab.rb`, trusted and scanned |
| When | it is changed and scanned, then changed back and scanned |
| Then | the first scan lists it as untrusted and starts no script Step, and the second offers what it registers |

## `SR-139` Offering only the Scripts of the open Project

| Step | Statement |
| --- | --- |
| Given | the trusted `lab.rb` of one Project, scanned |
| When | the Scripts are scanned with another Project open |
| Then | none of the first Project's is offered or found by a Macro |

## `SR-140` Refusing to run a Project's Script changed since the scan

A menu may still show what the last scan found.

| Step | Statement |
| --- | --- |
| Given | the Project's `lab.rb`, trusted and scanned, then changed |
| When | its Macro is run |
| Then | it fails as `untrusted-script` naming it, and the subtitle stays as it was |

## `SR-141` Refusing what a Macro asks of a Project's Script changed since the scan

| Step | Statement |
| --- | --- |
| Given | the user's `main.rb`, whose Macro runs the Macro of the Project's `lab.rb` and exports in the Export Format of its `list.rb`, both changed since they were trusted and scanned |
| When | that Macro runs |
| Then | each call raises `Tsuzuri::Error` reading `untrusted-script` and naming the Script, no save dialog opens, and the subtitle stays as it was |

## `SR-142` Running what was trusted though the file changes as it starts

| Step | Statement |
| --- | --- |
| Given | the Project's trusted `lab.rb`, whose Macro keeps the first Segment of two, written over to remove both just as its script Step starts |
| When | the Macro runs |
| Then | the subtitle holds that one Segment |

## `SR-143` Keeping which Scripts are trusted across launches

| Step | Statement |
| --- | --- |
| Given | two Scripts trusted one after the other |
| When | the Trusted Scripts are read as the app starts again |
| Then | both are trusted, and no other is |

## `SR-144` Reading the Scripts again once another Project opens

| Step | Statement |
| --- | --- |
| Given | the Macros menu listing a Project's Macro |
| When | another Project without one opens |
| Then | the menu lists it no more |

## `SR-145` Saying where to trust a Script that did not run

| Step | Statement |
| --- | --- |
| Given | a Macro refused as `untrusted-script`, naming the Project's `lab.rb` |
| When | the failure is shown |
| Then | it names `lab.rb（專案）` and points to the Scripts section of the settings |

## `SR-146` Reading what a Script holds

What the user reads and what they trust are told by one digest.

| Step | Statement |
| --- | --- |
| Given | the Project's `lab.rb`, holding `p 1` and never trusted |
| When | its content is asked for |
| Then | it is that text with its SHA-256, untrusted, and nothing of it runs |

## `SR-147` Trusting a Project's Script from the settings

| Step | Statement |
| --- | --- |
| Given | the untrusted `lab.rb` of the Project in the settings' list of Scripts |
| When | its Trust button is pressed |
| Then | the digest the list was made with is trusted, and the list shows `lab.rb` trusted with what it registers |

## `SR-148` Reading a Project's Script before trusting it

The file may change while the user reads it, so what is trusted is what the dialog shows.

| Step | Statement |
| --- | --- |
| Given | the untrusted `lab.rb` of the Project, changed since the list was made |
| When | its View button is pressed, then Trust in the dialog |
| Then | the dialog shows the text, which cannot be edited, and trusts the digest of that text |

## `SR-149` Telling in the Macros menu how many Scripts are to be trusted

A Script that is not trusted registers nothing yet, so without this the user would not learn that the Project carries any.

| Step | Statement |
| --- | --- |
| Given | a Project with two untrusted Scripts, and no Macro registered |
| When | the Macros menu is drawn, and its item `2 個專案腳本待信任` is chosen |
| Then | the menu is there, and the settings are asked to open |

## `SR-150` Opening the settings where Scripts are trusted

| Step | Statement |
| --- | --- |
| Given | a Project with an untrusted Script open in the editor |
| When | the item of the Macros menu telling so is chosen |
| Then | the settings cover the editor, showing the Scripts section |
