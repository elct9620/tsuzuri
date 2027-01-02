# Scripts

What fixes the script API a user's Script is written against: the version it declares and the Snapshot it reads.

## Includes

- `src-tauri/src/script.rs`
- `src-tauri/src/script/*.rs`

## `ApiVersion::declared_in`

The script API version a Script's source declares with `# tsuzuri-api: <major>.<minor>` among the comments and blank lines it opens with, the app's current version when it declares none, or a failure naming a declaration that is not two numbers.

| Attribute | Value |
| --- | --- |
| internal | yes |

```rust
impl ApiVersion {
    pub fn declared_in(source: &str) -> Result<ApiVersion, ScriptFailure> {}
}
```

## `ApiVersion::is_loadable`

Whether a Script declaring this version runs in this app: the same major version and a minor version no newer than the app's.

| Attribute | Value |
| --- | --- |
| internal | yes |

```rust
impl ApiVersion {
    pub fn is_loadable(self) -> bool {}
}
```

## `Snapshot::new`

The Snapshot of a Resource from its Primary Language Segments and, for each translation Language, the text lined up with each Segment, none where no cue does. A blank text counts as none. Serialized, it is what a Script's `Tsuzuri::Snapshot` is made from: `primary`, `languages` with the Primary Language first, `segments` each with `start_ms`, `end_ms`, `speaker` and `texts` keyed by language code, and `checked_segments` as positions in `segments`, which a Script reads as `checked`.

| Attribute | Value |
| --- | --- |
| internal | yes |

```rust
impl Snapshot {
    pub fn new(primary: Language, original: &[Segment], translations: Vec<(Language, Vec<Option<String>>)>, checked_segments: Vec<usize>) -> Snapshot {}
}
```

## `run_script_subcommand`

Run a Script as a child process of the app when the first argument is `script`: `script scan <script.rb> <registrations.json>` writes what the Script registers, `script format <script.rb> <id> <input.json> <text> <output.log>` writes the text the Export Format `id` makes of the Snapshot and export options `input.json` holds, and `script macro <script.rb> <id> <directory> <output.log>` runs the Macro `id` on the Snapshot in the directory's `snapshot.json`. Each time the Macro asks for something, an `edit` with its Segments, a `transcribe`, a `diarize`, a `translate` with its Language and the positions of the Segments it names, a `run` with the id of another Macro, or an `export` with the id of an Export Format and its export options, it writes what to `request.json` and the line `request` to `stdout`, then waits for a line on `stdin`, which the app writes once `response.json` holds the Snapshot as it then is, with the reason when it refused, the Speaker Turns when it diarized, and whether the user saved rather than cancelled when it exported. A Macro that does not rescue a refusal asks for `fail` and ends without waiting. What the Script prints goes to neither stream, but to `<output.log>`, made with its directory once there is something to write and written after what it holds, as a Macro and the one it runs share it; a scan leaves it out. It answers exit code 0, or 1 with the reason on `stderr`, which for an error in the Script is `<script.rb>:<line>: <message>`. Any other arguments answer none, and the app starts as usual.

| Attribute | Value |
| --- | --- |
| internal | yes |

```rust
pub fn run_script_subcommand(args: &[String], stdin: &mut impl BufRead, stdout: &mut impl Write, stderr: &mut impl Write) -> Option<i32> {}
```
