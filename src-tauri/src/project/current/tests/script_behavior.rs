use std::collections::BTreeMap;

use super::*;
use crate::script::registry::ScriptFailure;
use crate::script::snapshot::SnapshotSegment;

fn returned_segment(start_ms: u64, end_ms: u64, texts: &[(Language, &str)]) -> SnapshotSegment {
    SnapshotSegment {
        start_ms,
        end_ms,
        speaker: None,
        texts: texts
            .iter()
            .map(|(language, text)| (*language, text.to_string()))
            .collect(),
    }
}

/// Writes `segments` as one edit of a Macro run on the Current Resource of `current`.
fn write_edit(current: &CurrentProject, segments: &[SnapshotSegment]) -> Result<(), Failure> {
    let (target, _hold) = current.hold_for_macro(vec![]).unwrap();
    current.write_macro_edit(&target, segments).map(|_| ())
}

fn greeting_project_in(dir: &TempDir) -> CurrentProject {
    changing_project_in(
        dir,
        &[(0, 1_000, "你好"), (1_000, 2_000, "世界")],
        &[(0, 1_000, "Hello"), (1_000, 2_000, "world")],
    )
}

const MERGED: [(Language, &str); 2] = [
    (Language::TraditionalChinese, "你好，世界"),
    (Language::English, "Hello, world"),
];

// @behavior SR-017
#[test]
fn makes_the_snapshot_of_the_current_resource() {
    let dir = TempDir::new("sr-snapshot");
    let current = greeting_project_in(&dir);

    let snapshot = current.script_snapshot(vec![1]).unwrap();

    assert_eq!(
        (
            snapshot.languages,
            snapshot.segments,
            snapshot.checked_segments
        ),
        (
            vec![Language::TraditionalChinese, Language::English],
            vec![
                returned_segment(
                    0,
                    1_000,
                    &[
                        (Language::TraditionalChinese, "你好"),
                        (Language::English, "Hello")
                    ]
                ),
                returned_segment(
                    1_000,
                    2_000,
                    &[
                        (Language::TraditionalChinese, "世界"),
                        (Language::English, "world")
                    ]
                ),
            ],
            vec![1]
        )
    );
}

// @behavior SR-018
#[test]
fn writes_back_the_segments_an_edit_returns() {
    let dir = TempDir::new("sr-replace");
    let current = greeting_project_in(&dir);

    write_edit(&current, &[returned_segment(0, 2_000, &MERGED)]).unwrap();

    assert_eq!(
        [read(&dir, "ep01.srt"), read(&dir, "ep01.en.srt")],
        [
            srt_of(&[(0, 2_000, "你好，世界")]),
            srt_of(&[(0, 2_000, "Hello, world")])
        ]
    );
}

// @behavior SR-019
#[test]
fn undoes_an_edit_in_one_step() {
    let dir = TempDir::new("sr-replace-undo");
    let current = greeting_project_in(&dir);
    write_edit(&current, &[returned_segment(0, 2_000, &MERGED)]).unwrap();

    current.undo().unwrap();

    assert_eq!(
        [read(&dir, "ep01.srt"), read(&dir, "ep01.en.srt")],
        [
            srt_of(&[(0, 1_000, "你好"), (1_000, 2_000, "世界")]),
            srt_of(&[(0, 1_000, "Hello"), (1_000, 2_000, "world")])
        ]
    );
}

// @behavior SR-020
#[test]
fn drops_the_translation_of_a_segment_returned_without_one() {
    let dir = TempDir::new("sr-replace-drop");
    let current = changing_project_in(&dir, &[(0, 1_000, "你好")], &[(0, 1_000, "Hello")]);

    write_edit(
        &current,
        &[returned_segment(
            0,
            1_000,
            &[(Language::TraditionalChinese, "你好")],
        )],
    )
    .unwrap();

    assert_eq!(read(&dir, "ep01.en.srt"), srt_of(&[]));
}

fn refusal_of(name: &str, segments: &[SnapshotSegment]) -> (Failure, [String; 2]) {
    let dir = TempDir::new(name);
    let current = greeting_project_in(&dir);
    let failure = write_edit(&current, segments).unwrap_err();
    (failure, [read(&dir, "ep01.srt"), read(&dir, "ep01.en.srt")])
}

fn untouched_subtitles() -> [String; 2] {
    [
        srt_of(&[(0, 1_000, "你好"), (1_000, 2_000, "世界")]),
        srt_of(&[(0, 1_000, "Hello"), (1_000, 2_000, "world")]),
    ]
}

// @behavior SR-021
#[test]
fn refuses_a_segment_ending_before_it_starts() {
    assert_eq!(
        refusal_of(
            "sr-refuse-times",
            &[returned_segment(2_000, 1_000, &MERGED)]
        ),
        (
            Failure::Script {
                failure: ScriptFailure::InvalidTimes { number: 1 }
            },
            untouched_subtitles()
        )
    );
}

// @behavior SR-022
#[test]
fn refuses_segments_out_of_their_start_order() {
    assert_eq!(
        refusal_of(
            "sr-refuse-order",
            &[
                returned_segment(2_000, 3_000, &MERGED),
                returned_segment(1_000, 1_500, &MERGED)
            ]
        ),
        (
            Failure::Script {
                failure: ScriptFailure::UnorderedTimes { number: 2 }
            },
            untouched_subtitles()
        )
    );
}

// @behavior SR-023
#[test]
fn refuses_a_text_in_a_language_the_resource_has_no_subtitle_in() {
    let texts = [
        (Language::TraditionalChinese, "你好"),
        (Language::Japanese, "こんにちは"),
    ];
    assert_eq!(
        refusal_of("sr-refuse-language", &[returned_segment(0, 1_000, &texts)]),
        (
            Failure::Script {
                failure: ScriptFailure::UnheldLanguage {
                    language: Language::Japanese
                }
            },
            untouched_subtitles()
        )
    );
}

#[test]
fn reads_a_blank_original_as_an_empty_text() {
    let snapshot = SnapshotSegment {
        texts: BTreeMap::new(),
        ..returned_segment(0, 1_000, &[])
    };
    let dir = TempDir::new("sr-replace-blank");
    let current = greeting_project_in(&dir);

    write_edit(&current, &[snapshot]).unwrap();

    assert_eq!(times_and_texts(&current), owned(&[(0, 1_000, "")]));
}

// @behavior SR-066
#[test]
fn shows_the_translation_a_macro_asks_for_as_it_is_made() {
    let dir = TempDir::new("sr-translate-shown");
    let current = greeting_project_in(&dir);
    let (target, _hold) = current.hold_for_macro(vec![]).unwrap();
    let source = current
        .macro_translation_source(&target, Language::Japanese, None)
        .unwrap();
    let shown = || {
        let view = current.view().unwrap();
        let translations: Vec<_> = view
            .segments()
            .iter()
            .map(|segment| segment.translation.clone())
            .collect();
        (view.shown_translation, translations)
    };
    let before = shown();

    let translated_segment = Segment {
        translation: Some("こんにちは".to_string()),
        ..source.transcript.segments[0].clone()
    };
    current.show_translations(&source, Language::Japanese, None, &[translated_segment]);
    let during = shown();
    current.end_progress();

    assert_eq!(
        (during, shown()),
        (
            (
                Some(Language::Japanese),
                vec![Some("こんにちは".to_string()), None]
            ),
            before
        )
    );
}

// @behavior SR-110
#[test]
fn keeps_each_subtitle_once_before_a_macro_first_changes_it() {
    let dir = TempDir::new("sr-macro-backup");
    let current = greeting_project_in(&dir);
    current
        .edit(0, SegmentField::Text, "您好".to_string())
        .unwrap();
    current
        .edit(0, SegmentField::Translation, "Hi".to_string())
        .unwrap();
    let kept_before = overwrite_backups(dir.path());
    let subtitle = |file: &str| std::fs::read_to_string(dir.path().join(file)).unwrap();
    let edited_subtitles = [subtitle("ep01.srt"), subtitle("ep01.en.srt")];

    let (target, hold) = current.hold_for_macro(vec![]).unwrap();
    for end_ms in [2_000, 3_000] {
        current
            .write_macro_edit(&target, &[returned_segment(0, end_ms, &MERGED)])
            .unwrap();
    }
    drop(hold);

    let kept_by_macro: Vec<String> = overwrite_backups(dir.path())
        .into_iter()
        .filter(|backup| !kept_before.contains(backup))
        .map(|(_, content)| content)
        .collect();
    assert_eq!(
        (kept_before.len(), kept_by_macro),
        (2, edited_subtitles.to_vec())
    );
}

// @behavior SR-130
#[test]
fn names_the_speakers_of_an_export_as_the_translation_shown_does() {
    let dir = directory_of(
        "sr-export-speakers",
        &[
            ("ep01.srt", &srt_of(&[(0, 1_000, "阿福: 你好")])),
            ("ep01.en.srt", &srt_of(&[(0, 1_000, "Fu: Hello")])),
            ("ep02.srt", &srt_of(&[(0, 1_000, "世界")])),
            ("glossary.csv", "zh-TW,en,type\n阿福,Fu,speaker\n"),
        ],
    );
    let current = project_in(&dir);
    let (target, _hold) = current.hold_for_macro(vec![]).unwrap();

    current.select("ep02").unwrap();
    let (input, _path) = current
        .macro_export_source(&target, true, true, "txt")
        .unwrap();

    assert_eq!(
        input.options.speaker_names,
        BTreeMap::from([("阿福".to_string(), "Fu".to_string())])
    );
}
