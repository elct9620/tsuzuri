use std::cell::RefCell;
use std::collections::BTreeMap;
use std::ffi::CString;
use std::fmt::Write as _;
use std::io::Write;

use beni::{Ccontext, Mrb, Object};

use super::exchange::{MacroRequest, MacroResponse};
use super::registry::{Registration, ScriptFailure};
use super::snapshot::{ExportOptions, Snapshot};
use crate::diarization::turns::{speaker_name, SpeakerTurn};

const PRELUDE: &str = include_str!("prelude.rb");

/// Where a Script prints, held as the interpreter's user data.
type OutputWriter = RefCell<Box<dyn Write + Send>>;

/// One Script loaded into an mruby interpreter of its own, after the script API's prelude.
pub struct ScriptInterpreter {
    mrb: Mrb,
    /// What an error names the Script by, before the line.
    filename: String,
}

impl ScriptInterpreter {
    /// Loads `source`, the content of `filename`, running its top level, which registers what it
    /// offers. What the Script prints, now and whenever it runs, is written to `output`.
    pub fn load(
        source: &str,
        filename: &str,
        output: impl Write + Send + 'static,
    ) -> Result<ScriptInterpreter, ScriptFailure> {
        let mut mrb = Mrb::open().map_err(|error| ScriptFailure::Raised {
            message: error.to_string(),
        })?;
        let output: OutputWriter = RefCell::new(Box::new(output));
        let _ = mrb.set_user_data(output);
        let interpreter = ScriptInterpreter {
            mrb,
            filename: filename.to_string(),
        };
        interpreter.eval::<beni::Value>(PRELUDE)?;
        interpreter
            .define_print()
            .map_err(|error| interpreter.failure(error))?;
        interpreter.load_script(source)?;
        Ok(interpreter)
    }

    /// Runs the top level of `source` under its filename, so an error raised in it, then or later,
    /// tells the line.
    fn load_script(&self, source: &str) -> Result<(), ScriptFailure> {
        let filename = CString::new(self.filename.as_str()).expect("a filename holds no NUL");
        let context = Ccontext::new(&self.mrb, &filename).ok_or_else(|| ScriptFailure::Raised {
            message: "mruby has no memory left to load the Script".to_string(),
        })?;
        context
            .load_nstring(source.as_bytes())
            .map(|_| ())
            .map_err(|error| self.failure(error))
    }

    /// What the Script registered, in the order it registered them.
    pub fn registrations(&self) -> Result<Vec<Registration>, ScriptFailure> {
        let json: String = self.eval("Tsuzuri.__registrations_json")?;
        Ok(serde_json::from_str(&json).expect("the prelude writes registrations as JSON"))
    }

    /// The text the Export Format registered as `id` writes of `snapshot`.
    pub fn format_text(
        &self,
        id: &str,
        snapshot: &Snapshot,
        options: &ExportOptions,
    ) -> Result<String, ScriptFailure> {
        self.eval(&format!(
            "Tsuzuri.__format_text({}, {}, {})",
            ruby_string(id),
            ruby_snapshot(snapshot),
            ruby_options(options)
        ))
    }

    /// Runs the Macro registered as `id` on `snapshot` until it asks for something, answering what,
    /// or none once it has ended.
    pub fn start_macro(
        &self,
        id: &str,
        snapshot: &Snapshot,
    ) -> Result<Option<MacroRequest>, ScriptFailure> {
        self.macro_request(&format!(
            "Tsuzuri.__start_macro({}, {})",
            ruby_string(id),
            ruby_snapshot(snapshot)
        ))
    }

    /// Goes on with the Macro started, given the `response` to what it asked for, as `start_macro`
    /// does.
    pub fn resume_macro(
        &self,
        response: &MacroResponse,
    ) -> Result<Option<MacroRequest>, ScriptFailure> {
        self.macro_request(&format!(
            "Tsuzuri.__resume_macro({}, {}, {})",
            ruby_snapshot(&response.snapshot),
            response
                .refusal
                .as_deref()
                .map_or("nil".to_string(), ruby_string),
            ruby_result(response)
        ))
    }

    /// What the Macro asks for once `source` has run it on, none when it ended. Asking for what
    /// Tsuzuri cannot read, such as a time before 0, raises where the Script asked.
    fn macro_request(&self, source: &str) -> Result<Option<MacroRequest>, ScriptFailure> {
        let mut asked_json = self.eval::<Option<String>>(source)?;
        while let Some(json) = asked_json {
            match serde_json::from_str(&json) {
                Ok(request) => return Ok(Some(request)),
                Err(error) if error.is_data() => {
                    asked_json = self.eval(&format!(
                        "Tsuzuri.__resume_macro(nil, {})",
                        ruby_string(&format!("Tsuzuri cannot read this: {error}"))
                    ))?;
                }
                Err(_) => {
                    return Err(ScriptFailure::Raised {
                        message: "a Macro left its block without calling context".to_string(),
                    })
                }
            }
        }
        Ok(None)
    }

    /// Defines `Tsuzuri.__print`, which the prelude's `p`, `print` and `puts` write through.
    fn define_print(&self) -> Result<(), beni::Error> {
        self.mrb.module_get(c"Tsuzuri")?.define_singleton_method(
            &self.mrb,
            c"__print",
            beni::method!(print, 1),
        )
    }

    fn eval<T: beni::TryConvert>(&self, source: &str) -> Result<T, ScriptFailure> {
        self.mrb.eval(source).map_err(|error| self.failure(error))
    }

    /// `error` as Ruby reports one, `<filename>:<line>: <message>`, or its message alone when no
    /// line of the Script led to it.
    fn failure(&self, error: beni::Error) -> ScriptFailure {
        let message = error.message(&self.mrb);
        ScriptFailure::Raised {
            message: match self.line(&error) {
                Some(line) => format!("{}:{line}: {message}", self.filename),
                None => message,
            },
        }
    }

    /// The line of the Script `error` is at: where it does not parse, or the innermost one running
    /// when it was raised, past the prelude's, which the author cannot change.
    fn line(&self, error: &beni::Error) -> Option<u32> {
        if let beni::Error::Syntax(message) = error {
            return Some(message.line().into()).filter(|line| *line > 0);
        }
        error.backtrace(&self.mrb).iter().find_map(|frame| {
            let location = frame.strip_prefix(&self.filename)?.strip_prefix(':')?;
            location.split(':').next()?.parse().ok()
        })
    }
}

/// Writes `text` to the output of the Script running in `mrb`, raising in it when that fails.
fn print(mrb: &Mrb, _tsuzuri: beni::Value, text: String) -> Result<(), beni::Error> {
    let output = mrb
        .user_data::<OutputWriter>()
        .expect("loading a Script sets where it prints");
    output
        .borrow_mut()
        .write_all(text.as_bytes())
        .map_err(|error| {
            let message = format!("cannot write what the Script prints: {error}");
            beni::Error::new(mrb, mrb.exception_standard_error(), &message)
        })
}

/// `text` as a single-quoted Ruby literal, where only `\` and `'` are escaped.
fn ruby_string(text: &str) -> String {
    format!("'{}'", text.replace('\\', "\\\\").replace('\'', "\\'"))
}

fn ruby_texts(texts: &BTreeMap<impl ToString, String>) -> String {
    let pairs: Vec<String> = texts
        .iter()
        .map(|(key, text)| format!("{} => {}", ruby_string(&key.to_string()), ruby_string(text)))
        .collect();
    format!("{{{}}}", pairs.join(", "))
}

fn ruby_snapshot(snapshot: &Snapshot) -> String {
    let mut segments = String::new();
    for segment in &snapshot.segments {
        let speaker = segment
            .speaker
            .as_deref()
            .map_or("nil".to_string(), ruby_string);
        let _ = write!(
            segments,
            "Tsuzuri::Segment.new(start_ms: {}, end_ms: {}, speaker: {speaker}, texts: {}),",
            segment.start_ms,
            segment.end_ms,
            ruby_texts(&segment.texts)
        );
    }
    let languages: Vec<String> = snapshot
        .languages
        .iter()
        .map(|language| ruby_string(&language.to_string()))
        .collect();
    format!(
        "Tsuzuri::Snapshot.new(primary: {}, languages: [{}], segments: [{segments}], checked: {:?})",
        ruby_string(&snapshot.primary.to_string()),
        languages.join(", "),
        snapshot.checked_segments
    )
}

/// What the call `response` responds to gives the Script, `nil` when that is the Snapshot alone.
fn ruby_result(response: &MacroResponse) -> String {
    match (&response.speaker_turns, response.is_saved) {
        (Some(turns), _) => ruby_speaker_turns(turns),
        (None, Some(is_saved)) => is_saved.to_string(),
        (None, None) => "nil".to_string(),
    }
}

/// Each of `turns` with the name its Speaker is given in a subtitle, so a Script tells by it which
/// Segments are that Speaker's.
fn ruby_speaker_turns(turns: &[SpeakerTurn]) -> String {
    let turns: Vec<String> = turns
        .iter()
        .map(|turn| {
            format!(
                "Tsuzuri::SpeakerTurn.new(start_ms: {}, end_ms: {}, speaker: {})",
                turn.start_ms,
                turn.end_ms,
                ruby_string(&speaker_name(turn.speaker))
            )
        })
        .collect();
    format!("[{}]", turns.join(", "))
}

fn ruby_options(options: &ExportOptions) -> String {
    format!(
        "{{ speakers: {}, blank_lines: {}, speaker_names: {} }}",
        options.has_speakers,
        options.has_blank_lines,
        ruby_texts(&options.speaker_names)
    )
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use super::*;
    use crate::language::Language;
    use crate::script::snapshot::SnapshotSegment;

    fn segment(start_ms: u64, end_ms: u64, speaker: &str, text: &str) -> SnapshotSegment {
        SnapshotSegment {
            start_ms,
            end_ms,
            speaker: Some(speaker.to_string()),
            texts: BTreeMap::from([(Language::TraditionalChinese, text.to_string())]),
        }
    }

    fn snapshot(segments: Vec<SnapshotSegment>) -> Snapshot {
        Snapshot {
            primary: Language::TraditionalChinese,
            languages: vec![Language::TraditionalChinese],
            segments,
            checked_segments: vec![],
        }
    }

    /// The Script of `source`, whose output goes nowhere.
    fn load(source: &str) -> Result<ScriptInterpreter, ScriptFailure> {
        ScriptInterpreter::load(source, "interview.rb", std::io::sink())
    }

    fn failure_message(source: &str) -> String {
        match load(source) {
            Err(ScriptFailure::Raised { message }) => message,
            other => panic!("loaded: {:?}", other.map(|_| ())),
        }
    }

    // @behavior SR-009
    #[test]
    fn offers_what_a_script_registers() {
        let interpreter = load(
            r##"
            Tsuzuri.macro :merge_runs, label: "合併連續發言" do |context| end
            Tsuzuri.format :tsv_numbered, label: "TSV", extension: "tsv" do |snapshot, options| "" end
            "##,
        )
        .unwrap();

        assert_eq!(
            interpreter.registrations().unwrap(),
            [
                Registration::Macro {
                    id: "merge_runs".to_string(),
                    label: "合併連續發言".to_string()
                },
                Registration::ExportFormat {
                    id: "tsv_numbered".to_string(),
                    label: "TSV".to_string(),
                    extension: "tsv".to_string()
                },
            ]
        );
    }

    // @behavior SR-010
    #[test]
    fn writes_the_text_an_export_format_makes() {
        let interpreter = load(
            r##"
            Tsuzuri.format :numbered do |snapshot, options|
              snapshot.segments.each_with_index.map do |segment, index|
                text = segment.texts[snapshot.primary]
                "#{'%03d' % (index + 1)} #{text} #{text.size}"
              end.join("\n")
            end
            "##,
        )
        .unwrap();

        let text = interpreter.format_text(
            "numbered",
            &snapshot(vec![segment(0, 1000, "Speaker 1", "你好")]),
            &ExportOptions::default(),
        );

        assert_eq!(text, Ok("001 你好 2".to_string()));
    }

    #[test]
    fn hands_an_export_format_the_export_options() {
        let interpreter = load(
            r##"
            Tsuzuri.format :options do |snapshot, options|
              "#{options[:speakers]} #{options[:blank_lines]} #{options[:speaker_names]['Speaker 1']}"
            end
            "##,
        )
        .unwrap();
        let options = ExportOptions {
            has_speakers: true,
            has_blank_lines: false,
            speaker_names: BTreeMap::from([("Speaker 1".to_string(), "阿福's".to_string())]),
        };

        let text = interpreter.format_text("options", &snapshot(vec![]), &options);

        assert_eq!(text, Ok("true false 阿福's".to_string()));
    }

    /// The response to a request carried out, leaving `segments`.
    fn response_with(segments: Vec<SnapshotSegment>) -> MacroResponse {
        MacroResponse {
            snapshot: snapshot(segments),
            refusal: None,
            speaker_turns: None,
            is_saved: None,
        }
    }

    // @behavior SR-011
    #[test]
    fn stops_a_macro_at_the_segments_its_edit_returns() {
        let interpreter = load(
            r##"
            Tsuzuri.macro :merge_runs do |context|
              context.edit do |snapshot|
                snapshot.segments.chunk_while { |a, b| a.speaker == b.speaker }.map do |run|
                  run.first.with(
                    end_ms: run.map(&:end_ms).max,
                    texts: snapshot.languages.to_h { |lang| [lang, run.filter_map { |s| s.texts[lang] }.join("，")] }
                  )
                end
              end
            end
            "##,
        )
        .unwrap();

        let request = interpreter.start_macro(
            "merge_runs",
            &snapshot(vec![
                segment(0, 1000, "Speaker 1", "內容A"),
                segment(1000, 2500, "Speaker 1", "內容B\"\\"),
            ]),
        );

        let merged_segments = vec![segment(0, 2500, "Speaker 1", "內容A，內容B\"\\")];
        assert_eq!(
            request,
            Ok(Some(MacroRequest::Edit {
                segments: merged_segments.clone()
            }))
        );
        assert_eq!(
            interpreter.resume_macro(&response_with(merged_segments)),
            Ok(None)
        );
    }

    // @behavior SR-052
    #[test]
    fn hands_the_next_edit_what_the_one_before_left() {
        let interpreter = load(
            r##"
            Tsuzuri.macro :twice do |context|
              context.edit(&:segments)
              context.edit { |snapshot| [snapshot.segments.last] }
            end
            "##,
        )
        .unwrap();
        interpreter
            .start_macro("twice", &snapshot(vec![segment(0, 1000, "Speaker 1", "A")]))
            .unwrap();

        let request = interpreter.resume_macro(&response_with(vec![
            segment(0, 1000, "Speaker 1", "A"),
            segment(1000, 2000, "Speaker 1", "B"),
        ]));

        assert_eq!(
            request,
            Ok(Some(MacroRequest::Edit {
                segments: vec![segment(1000, 2000, "Speaker 1", "B")]
            }))
        );
    }

    /// What the Macro of `block` asks for, or how it ends, once its first request is refused.
    fn after_refusal(block: &str) -> Result<Option<MacroRequest>, ScriptFailure> {
        let interpreter =
            load(&format!("Tsuzuri.macro(:refused) {{ |context| {block} }}")).unwrap();
        interpreter
            .start_macro("refused", &snapshot(vec![]))
            .unwrap();
        interpreter.resume_macro(&MacroResponse {
            snapshot: snapshot(vec![]),
            refusal: Some("unordered-times (number: 2)".to_string()),
            speaker_turns: None,
            is_saved: None,
        })
    }

    #[test]
    fn raises_a_refusal_with_its_reason() {
        assert_eq!(
            after_refusal(
                "begin; context.edit(&:segments); rescue Tsuzuri::Error => e; raise \"no: #{e.message}\"; end"
            ),
            Err(ScriptFailure::Raised {
                message: "interview.rb:1: no: unordered-times (number: 2)".to_string()
            })
        );
    }

    #[test]
    fn ends_a_macro_that_does_not_rescue_a_refusal_with_it() {
        assert_eq!(
            after_refusal("context.edit(&:segments)"),
            Ok(Some(MacroRequest::Fail))
        );
    }

    #[test]
    fn stops_a_macro_within_a_loop() {
        let interpreter = load(
            "Tsuzuri.macro(:each) { |context| 2.times { [1].each { context.edit(&:segments) } } }",
        )
        .unwrap();
        let response = response_with(vec![]);

        let requests = [
            interpreter.start_macro("each", &snapshot(vec![])),
            interpreter.resume_macro(&response),
            interpreter.resume_macro(&response),
        ];

        let edit = Ok(Some(MacroRequest::Edit { segments: vec![] }));
        assert_eq!(requests, [edit.clone(), edit, Ok(None)]);
    }

    #[test]
    fn refuses_a_call_from_a_fiber_of_the_scripts_own() {
        let interpreter =
            load("Tsuzuri.macro(:own) { |context| Fiber.new { context.edit(&:segments) }.resume }")
                .unwrap();

        assert_eq!(
            interpreter.start_macro("own", &snapshot(vec![])),
            Err(ScriptFailure::Raised {
                message:
                    "interview.rb:1: call context from the Macro's own block, not from a Fiber"
                        .to_string()
            })
        );
    }

    #[test]
    fn refuses_a_macro_that_yields_for_itself() {
        let interpreter = load("Tsuzuri.macro(:yields) { |context| Fiber.yield('mine') }").unwrap();

        assert!(interpreter
            .start_macro("yields", &snapshot(vec![]))
            .is_err());
    }

    // @behavior SR-012
    #[test]
    fn refuses_an_edit_returning_something_other_than_segments() {
        let interpreter =
            load("Tsuzuri.macro :wrong do |context| context.edit { |snapshot| 'text' } end")
                .unwrap();

        assert_eq!(
            interpreter.start_macro("wrong", &snapshot(vec![])),
            Err(ScriptFailure::Raised {
                message: "interview.rb:1: edit must return an Array of Tsuzuri::Segment or nil"
                    .to_string()
            })
        );
    }

    /// A Macro of `body`, taking `c`, started on two Segments, `你好` and `世界`, translated into
    /// Japanese alone.
    fn macro_on_a_translation(
        body: &str,
    ) -> (
        ScriptInterpreter,
        Result<Option<MacroRequest>, ScriptFailure>,
    ) {
        let interpreter = load(&format!("Tsuzuri.macro(:translate) {{ |c| {body} }}")).unwrap();
        let request = interpreter.start_macro("translate", &translated_snapshot(&["J1", "J2"]));
        (interpreter, request)
    }

    /// Two Segments, `你好` and `世界`, the first of them holding each of `translations`.
    fn translated_snapshot(translations: &[&str]) -> Snapshot {
        let mut segments = vec![
            segment(0, 1000, "Speaker 1", "你好"),
            segment(1000, 2000, "Speaker 1", "世界"),
        ];
        for (segment, translation) in segments.iter_mut().zip(translations) {
            segment
                .texts
                .insert(Language::Japanese, translation.to_string());
        }
        Snapshot {
            languages: vec![Language::TraditionalChinese, Language::Japanese],
            ..snapshot(segments)
        }
    }

    // @behavior SR-061
    #[test]
    fn answers_the_positions_a_translation_wrote() {
        let (interpreter, request) =
            macro_on_a_translation("raise c.translate(to: 'ja', segments: [1, 0, 1]).inspect");

        let ending = interpreter.resume_macro(&MacroResponse {
            snapshot: translated_snapshot(&["J1"]),
            refusal: None,
            speaker_turns: None,
            is_saved: None,
        });

        assert_eq!(
            (request, ending),
            (
                Ok(Some(MacroRequest::Translate {
                    to: Language::Japanese,
                    segments: Some(vec![1, 0, 1])
                })),
                Err(ScriptFailure::Raised {
                    message: "interview.rb:1: [0]".to_string()
                })
            )
        );
    }

    fn raised_by(body: &str) -> String {
        match macro_on_a_translation(body).1 {
            Err(ScriptFailure::Raised { message }) => message,
            other => panic!("raised nothing: {other:?}"),
        }
    }

    // @behavior SR-062
    #[test]
    fn refuses_chosen_segments_of_a_language_without_a_translation() {
        assert_eq!(
            raised_by("c.translate(to: 'en', segments: [0])"),
            "interview.rb:1: translate with segments needs a translation into en to write into"
        );
    }

    #[test]
    fn refuses_a_translation_that_cannot_be_asked_for() {
        assert_eq!(
            [
                raised_by("c.translate(to: 'zh-TW')"),
                raised_by("c.translate(to: 'ja', segments: [2])"),
                raised_by("c.translate(to: 'ja', segments: 0)"),
            ],
            [
                "interview.rb:1: translate needs a Language other than the original's",
                "interview.rb:1: translate takes segments as positions in the Snapshot",
                "interview.rb:1: translate takes segments as positions in the Snapshot"
            ]
        );
    }

    #[test]
    fn asks_for_no_translation_of_no_segments() {
        assert_eq!(
            raised_by("raise c.translate(to: 'ja', segments: []).inspect"),
            "interview.rb:1: []"
        );
    }

    #[test]
    fn names_a_language_tsuzuri_does_not_translate_into() {
        let message = raised_by("c.translate(to: 'fr')");
        assert!(message.contains("`fr`"), "{message}");
    }

    /// Keeps what is written to it, for a test to read while a Script still holds it.
    #[derive(Clone, Default)]
    struct SharedOutput(Arc<Mutex<Vec<u8>>>);

    impl Write for SharedOutput {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().write(bytes)
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    // @behavior SR-075
    #[test]
    fn prints_as_ruby_does_from_an_export_format() {
        let output = SharedOutput::default();
        let interpreter = ScriptInterpreter::load(
            "Tsuzuri.format :print do |snapshot, options|
               print 1, nil, '二'
               [p, p('你好'), p(1, 2)].inspect
             end",
            "interview.rb",
            output.clone(),
        )
        .unwrap();

        let text = interpreter.format_text("print", &snapshot(vec![]), &ExportOptions::default());

        let printed = String::from_utf8(output.0.lock().unwrap().clone()).unwrap();
        assert_eq!(
            (text, printed.as_str()),
            (
                Ok(r#"[nil, "你好", [1, 2]]"#.to_string()),
                "1二\"你好\"\n1\n2\n"
            )
        );
    }

    // @behavior SR-078
    #[test]
    fn puts_each_object_on_a_line_of_its_own() {
        let output = SharedOutput::default();

        ScriptInterpreter::load(
            "puts '你好', [1, [nil, \"二\\n\"]]; puts",
            "interview.rb",
            output.clone(),
        )
        .unwrap();

        let printed = String::from_utf8(output.0.lock().unwrap().clone()).unwrap();
        assert_eq!(printed, "你好\n1\n\n二\n\n");
    }

    #[test]
    fn raises_when_it_cannot_print() {
        struct FullDisk;
        impl Write for FullDisk {
            fn write(&mut self, _bytes: &[u8]) -> std::io::Result<usize> {
                Err(std::io::ErrorKind::StorageFull.into())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }

        let Err(ScriptFailure::Raised { message }) =
            ScriptInterpreter::load("p 1", "interview.rb", FullDisk)
        else {
            panic!("printed");
        };

        assert!(
            message.starts_with("interview.rb:1: cannot write what the Script prints"),
            "{message}"
        );
    }

    // @behavior SR-013
    #[test]
    fn names_the_error_a_script_raises() {
        assert_eq!(
            failure_message("def check\n  raise 'boom'\nend\n\ncheck"),
            "interview.rb:2: boom"
        );
    }

    // @behavior SR-079
    #[test]
    fn names_the_line_a_script_does_not_parse_at() {
        let message = failure_message("Tsuzuri.macro :a do |context|\n  context.edit {\nend\n");

        assert!(
            message.starts_with("interview.rb:3: syntax error"),
            "{message}"
        );
    }

    // @behavior SR-080
    #[test]
    fn names_the_line_a_block_fails_at_when_it_runs() {
        let interpreter = load(
            "def shout(text)
               text.upcased
             end

             Tsuzuri.format :shout do |snapshot, options|
               snapshot.segments
                 .map { |segment| shout(segment.texts[snapshot.primary]) }
                 .join
             end",
        )
        .unwrap();

        let text = interpreter.format_text(
            "shout",
            &snapshot(vec![segment(0, 1000, "Speaker 1", "hi")]),
            &ExportOptions::default(),
        );

        assert_eq!(
            text,
            Err(ScriptFailure::Raised {
                message: "interview.rb:2: undefined method 'upcased' for String".to_string()
            })
        );
    }

    // @behavior SR-081
    #[test]
    fn names_the_line_that_asked_for_what_tsuzuri_cannot_read() {
        let interpreter = load(
            "Tsuzuri.macro :early do |context|
               context.edit(&:segments)
               context.edit do |snapshot|
                 snapshot.segments.map { |segment| segment.with(start_ms: -5) }
               end
             end",
        )
        .unwrap();
        let segments = vec![segment(0, 1000, "Speaker 1", "hi")];
        interpreter
            .start_macro("early", &snapshot(segments.clone()))
            .unwrap();

        let Err(ScriptFailure::Raised { message }) =
            interpreter.resume_macro(&response_with(segments))
        else {
            panic!("asked for an edit");
        };

        assert!(
            message.starts_with("interview.rb:3: Tsuzuri cannot read this: invalid value")
                && message.contains("-5"),
            "{message}"
        );
    }

    // @behavior SR-014
    #[test]
    fn reaches_no_file() {
        assert!(failure_message("File.read('/etc/hosts')").contains("File"));
    }

    #[test]
    fn reaches_no_io() {
        assert!(failure_message("IO.read('/etc/hosts')").contains("IO"));
    }

    #[test]
    fn asks_for_nothing_when_an_edit_leaves_the_segments() {
        let interpreter =
            load("Tsuzuri.macro :none do |context| context.edit { nil } end").unwrap();

        assert_eq!(interpreter.start_macro("none", &snapshot(vec![])), Ok(None));
    }

    #[test]
    fn refuses_an_id_registered_twice() {
        assert_eq!(
            failure_message("Tsuzuri.macro(:a) {}\nTsuzuri.format(:a) {}"),
            "interview.rb:2: :a is registered twice"
        );
    }
}
