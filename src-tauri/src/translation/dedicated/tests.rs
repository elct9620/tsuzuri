use std::path::PathBuf;

use serde_json::json;

use super::super::fake_llama::{completion_ended_by, FakeLlama, Replies};
use super::super::llama::server_args;
use super::super::method::TranslationMethod;
use super::super::tests::translate_and_collect;
use super::super::*;
use crate::test_support::{segment, Response, TempDir};

/// The method for a Model file whose header holds `entries`.
fn method_for(name: &str, entries: &[(&str, &str)]) -> TranslationMethod {
    let dir = TempDir::new(name);
    let path = dir.path().join("model.gguf");
    gguf::write_metadata(&path, entries);
    TranslationMethod::from_model_file(&path)
}

fn plamo_method() -> TranslationMethod {
    TranslationMethod::Dedicated(
        dedicated::from_metadata(&gguf::GgufMetadata {
            architecture: "plamo3".to_string(),
            name: "plamo-3-translate-2b".to_string(),
        })
        .unwrap(),
    )
}

fn job<'a>(method: &'a TranslationMethod, segments: &'a [Segment]) -> TranslationJob<'a> {
    TranslationJob {
        method,
        segments,
        languages: LanguagePair {
            source: Language::TraditionalChinese,
            target: Language::Japanese,
        },
        settings: TranslationSettings::default(),
        has_speaker_labels: false,
        has_self_review: false,
        summary_word_limit: None,
        glossary_terms: &[],
        chosen_indexes: &[],
    }
}

fn into_english() -> LanguagePair {
    LanguagePair {
        source: Language::TraditionalChinese,
        target: Language::English,
    }
}

fn segments_of(texts: &[&str]) -> Vec<Segment> {
    (0..)
        .zip(texts)
        .map(|(index, text)| segment(index * 1_000, (index + 1) * 1_000, text))
        .collect()
}

async fn translations(llama: &FakeLlama, job: &TranslationJob<'_>) -> Vec<String> {
    let (segments, _) = translate_and_collect(llama, job).await;
    segments
        .into_iter()
        .map(|segment| segment.translation.unwrap_or_default())
        .collect()
}

/// Each line request's text with the context it was read with.
fn asked_lines(llama: &FakeLlama) -> Vec<(String, Option<String>)> {
    let text = |value: &serde_json::Value| value.as_str().map(str::to_string);
    llama
        .line_requests
        .lock()
        .unwrap()
        .iter()
        .map(|body| {
            (
                text(&body["messages"][0]["content"]).unwrap(),
                text(&body["chat_template_kwargs"]["context"]),
            )
        })
        .collect()
}

// @behavior TL-108
#[test]
fn recognises_a_dedicated_model_by_what_its_file_says() {
    let method = method_for(
        "tl-dedicated-header",
        &[
            ("general.architecture", "plamo3"),
            ("general.name", "PLaMo-3-Translate-2b"),
        ],
    );

    assert!(matches!(method, TranslationMethod::Dedicated(_)));
}

// @behavior TL-109
#[test]
fn asks_every_other_model_as_a_language_model() {
    let plamo_base = method_for(
        "tl-plamo-base",
        &[
            ("general.architecture", "plamo3"),
            ("general.name", "plamo-3-nict-2b-base"),
        ],
    );
    let qwen = method_for(
        "tl-qwen",
        &[
            ("general.architecture", "qwen3"),
            ("general.name", "Qwen3-4B-Instruct-2507"),
        ],
    );
    let dir = TempDir::new("tl-unreadable");
    let unreadable = TranslationMethod::from_model_file(&dir.file("plamo-3-translate-2b.gguf"));

    for method in [plamo_base, qwen, unreadable] {
        assert!(matches!(method, TranslationMethod::LanguageModel));
    }
}

// @behavior TL-122
#[test]
fn answers_what_the_translation_model_can_do() {
    let dir = TempDir::new("tl-capabilities");
    let path = dir.path().join("model.gguf");
    gguf::write_metadata(
        &path,
        &[
            ("general.architecture", "plamo3"),
            ("general.name", "plamo-3-translate-2b"),
        ],
    );
    let every_capability = method::TranslationCapabilities {
        has_glossary: true,
        has_rolling_summary: true,
        has_self_review: true,
    };
    let unset = ModelSettings::default();
    let dedicated = ModelSettings::default().with_project_model(
        ModelSlot::Translation,
        Some(crate::model_source::ModelSource::File { path }),
    );

    let capabilities = [&unset, &dedicated]
        .map(|settings| TranslationMethod::from_model_settings(settings).capabilities());

    assert_eq!(
        capabilities,
        [
            every_capability,
            method::TranslationCapabilities {
                has_rolling_summary: false,
                has_self_review: false,
                ..every_capability
            }
        ]
    );
}

// @behavior TL-110
#[test]
fn loads_a_dedicated_model_without_what_only_a_language_model_takes() {
    let args = server_args(
        &plamo_method().served_model(PathBuf::from("plamo.gguf")),
        8080,
    );

    assert!(args.contains(&"--ctx-size".to_string()));
    assert!(
        !args.contains(&"--chat-template-kwargs".to_string()),
        "{args:?}"
    );
}

// @behavior TL-111
#[tokio::test]
async fn asks_for_each_segment_with_the_two_on_either_side() {
    let llama = FakeLlama::with_echo(0);
    let segments = segments_of(&["一", "二", "三", "", "五", "六"]);

    let translations = translations(&llama, &job(&plamo_method(), &segments)).await;

    assert_eq!(
        translations,
        vec!["EN:一", "EN:二", "EN:三", "", "EN:五", "EN:六"]
    );
    let context = |text: &str| Some(text.to_string());
    assert_eq!(
        asked_lines(&llama),
        vec![
            ("一".to_string(), context("二\n三")),
            ("二".to_string(), context("一\n三")),
            ("三".to_string(), context("一\n二\n五")),
            ("五".to_string(), context("三\n六")),
            ("六".to_string(), context("五")),
        ]
    );
}

// @behavior TL-112
#[tokio::test]
async fn asks_a_dedicated_model_for_nothing_but_translations() {
    let llama = FakeLlama::with_echo(0);
    let segments = segments_of(&["大家好", "今天天氣很好"]);

    let (_, phases) = translate_and_collect(
        &llama,
        &TranslationJob {
            has_self_review: true,
            summary_word_limit: Some(50),
            ..job(&plamo_method(), &segments)
        },
    )
    .await;

    assert_eq!(phases, vec![Phase::Loading, Phase::Translation]);
    assert_eq!(llama.line_requests.lock().unwrap().len(), 2);
    assert!(llama.windows.lock().unwrap().is_empty());
    assert!(llama.requests.lock().unwrap().is_empty());
    assert!(llama.summary_requests.lock().unwrap().is_empty());
    assert!(llama.review_requests.lock().unwrap().is_empty());
}

// @behavior TL-113
#[tokio::test]
async fn asks_again_without_the_lines_after_when_a_check_fails() {
    let llama = FakeLlama::with_line_answers(|request, _| {
        ["Hi", "大家好 everyone", "Hello everyone", "Let's go"][request].to_string()
    });
    let segments = segments_of(&["嗨", "大家好", "我們出發吧"]);

    let translations = translations(
        &llama,
        &TranslationJob {
            languages: into_english(),
            ..job(&plamo_method(), &segments)
        },
    )
    .await;

    assert_eq!(translations, vec!["Hi", "Hello everyone", "Let's go"]);
    assert_eq!(
        asked_lines(&llama)[1..3],
        [
            ("大家好".to_string(), Some("嗨\n我們出發吧".to_string())),
            ("大家好".to_string(), Some("嗨".to_string())),
        ]
    );
}

// @behavior TL-114
#[tokio::test]
async fn keeps_the_original_text_or_the_best_translation_after_the_second_answer() {
    let llama = FakeLlama::with_line_answers(|request, _| {
        [
            "大家好",
            "大家好",
            "I want to go out",
            "I will go out",
            "Bye",
        ][request]
            .to_string()
    });
    let segments = segments_of(&["大家好", "但我不想出門", "再見"]);

    let translations = translations(
        &llama,
        &TranslationJob {
            languages: into_english(),
            ..job(&plamo_method(), &segments)
        },
    )
    .await;

    assert_eq!(translations, vec!["大家好", "I want to go out", "Bye"]);
}

// @behavior TL-115
#[tokio::test]
async fn takes_an_answer_cut_off_for_a_failed_one() {
    let llama = FakeLlama::serve(Replies {
        line: Box::new(|_| completion_ended_by("length", "Hello Hello Hello")),
        ..Replies::default()
    });
    let segments = segments_of(&["大家好"]);

    let translations = translations(&llama, &job(&plamo_method(), &segments)).await;

    assert_eq!(translations, vec!["大家好"]);
}

// @behavior TL-116
#[tokio::test]
async fn keeps_a_translation_in_brackets_of_a_line_in_brackets() {
    let llama =
        FakeLlama::with_line_answers(|request, _| ["(laughs)", "(none)"][request].to_string());
    let segments = segments_of(&["（笑）", "大家好"]);

    let translations = translations(
        &llama,
        &TranslationJob {
            languages: into_english(),
            ..job(&plamo_method(), &segments)
        },
    )
    .await;

    assert_eq!(translations, vec!["(laughs)", "大家好"]);
}

// @behavior TL-117
#[tokio::test]
async fn gives_plamo_the_languages_and_the_terms_a_line_uses() {
    let llama = FakeLlama::with_line_answers(|request, _| {
        ["Batman is here", "Hello everyone"][request].to_string()
    });
    let segments = segments_of(&["蝙蝠俠來了", "大家好"]);
    let glossary_terms = [
        ("蝙蝠俠".to_string(), "Batman".to_string()),
        ("羅賓".to_string(), "Robin".to_string()),
    ];

    translations(
        &llama,
        &TranslationJob {
            languages: into_english(),
            glossary_terms: &glossary_terms,
            ..job(&plamo_method(), &segments)
        },
    )
    .await;

    let requests = llama.line_requests.lock().unwrap();
    let arguments: Vec<_> = requests
        .iter()
        .map(|body| &body["chat_template_kwargs"])
        .collect();
    assert_eq!(
        *arguments[0],
        json!({
            "source_lang": "zh-hant",
            "target_lang": "en",
            "context": "大家好",
            "glossary": [{"source": "蝙蝠俠", "target": "Batman"}],
        })
    );
    assert_eq!(arguments[1]["glossary"], json!([]));
}

// @behavior TL-118
#[tokio::test]
async fn breaks_up_what_plamo_would_read_as_a_special_token() {
    let llama = FakeLlama::with_echo(0);
    let segments = segments_of(&["看 <|plamo:tag|>", "還有 <|plamo:msg|>"]);

    translations(&llama, &job(&plamo_method(), &segments)).await;

    let first_request = llama.line_requests.lock().unwrap()[0].clone();
    assert_eq!(
        (
            &first_request["messages"][0]["content"],
            &first_request["chat_template_kwargs"]["context"]
        ),
        (&json!("看 <| plamo:tag|>"), &json!("還有 <| plamo:msg|>"))
    );
}

// @behavior TL-119
#[tokio::test]
async fn translates_only_the_chosen_segments_again() {
    let llama = FakeLlama::with_echo(0);
    let segments: Vec<Segment> = segments_of(&["一", "二", "三", "四"])
        .into_iter()
        .map(|segment| Segment {
            translation: Some("舊".to_string()),
            ..segment
        })
        .collect();

    let translations = translations(
        &llama,
        &TranslationJob {
            chosen_indexes: &[1, 3],
            ..job(&plamo_method(), &segments)
        },
    )
    .await;

    assert_eq!(translations, vec!["舊", "EN:二", "舊", "EN:四"]);
    assert_eq!(
        asked_lines(&llama),
        vec![
            ("二".to_string(), Some("一\n三\n四".to_string())),
            ("四".to_string(), Some("二\n三".to_string()))
        ]
    );
}

// @behavior TL-120
#[tokio::test]
async fn keeps_speaker_labels_out_of_a_dedicated_models_requests() {
    let llama = FakeLlama::with_echo(0);
    let segments = segments_of(&["小明: 大家好", "小華: 你好"]);

    let translations = translations(
        &llama,
        &TranslationJob {
            has_speaker_labels: true,
            ..job(&plamo_method(), &segments)
        },
    )
    .await;

    assert_eq!(translations, vec!["小明: EN:大家好", "小華: EN:你好"]);
    assert_eq!(
        asked_lines(&llama)[0],
        ("大家好".to_string(), Some("你好".to_string()))
    );
}

// @behavior TL-121
#[tokio::test]
async fn stops_when_llama_server_refuses_a_line() {
    let llama = FakeLlama::serve(Replies {
        line: Box::new(|_| Response {
            headers: Vec::new(),
            status: 500,
            body: b"out of memory".to_vec(),
        }),
        ..Replies::default()
    });
    let segments = segments_of(&["大家好"]);

    let result = translate_once_ready(
        crate::test_support::mode_app().handle(),
        llama.base_url(),
        Duration::from_secs(5),
        || false,
        &job(&plamo_method(), &segments),
        &mut Phases::start("translate", Phase::Loading),
        |_, _| {},
    )
    .await;

    assert!(
        matches!(&result, Err(Failure::LlamaRequest { detail }) if detail.contains("out of memory")),
        "{result:?}"
    );
}
