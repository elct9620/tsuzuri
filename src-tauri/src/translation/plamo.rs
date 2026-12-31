//! PLaMo Translate, Preferred Networks' Models made only to translate.

use serde_json::json;

use super::dedicated::{DedicatedModel, LineRequest};
use super::gguf::GgufMetadata;
use super::llama::ServerOptions;
use crate::language::Language;

const ARCHITECTURE: &str = "plamo3";
/// What tells a Model made to translate from the language models of the same architecture.
const NAME_MARK: &str = "translate";
/// Starts every special token of the prompt format; the Model's template refuses text holding it.
const SPECIAL_TOKEN_PREFIX: &str = "<|plamo:";
/// Far more than one subtitle line needs, and small enough to stop a Model that repeats itself.
const MAX_TOKENS: u32 = 1024;

struct Plamo;

pub fn from_metadata(metadata: &GgufMetadata) -> Option<Box<dyn DedicatedModel>> {
    (metadata.architecture == ARCHITECTURE && metadata.name.to_lowercase().contains(NAME_MARK))
        .then(|| Box::new(Plamo) as Box<dyn DedicatedModel>)
}

impl DedicatedModel for Plamo {
    fn server_options(&self) -> ServerOptions {
        ServerOptions {
            chat_template_kwargs: None,
        }
    }

    fn has_glossary(&self) -> bool {
        true
    }

    /// The template takes the line as the only message and everything else as its arguments.
    fn request(&self, line: &LineRequest<'_>) -> serde_json::Value {
        let glossary: Vec<_> = line
            .glossary_terms
            .iter()
            .map(|(source, target)| {
                json!({"source": sanitize_special_tokens(source), "target": sanitize_special_tokens(target)})
            })
            .collect();
        json!({
            "messages": [{"role": "user", "content": sanitize_special_tokens(line.text)}],
            "chat_template_kwargs": {
                "source_lang": language_code(line.languages.source),
                "target_lang": language_code(line.languages.target),
                "context": line.context.map(sanitize_special_tokens),
                "glossary": glossary,
            },
            "temperature": 0,
            "max_tokens": MAX_TOKENS,
            "stop": ["<|plamo:tag|>", "<|plamo:bos|>"],
        })
    }
}

/// `text` with the start of every special token broken up, so the Model reads it as plain text.
fn sanitize_special_tokens(text: &str) -> String {
    text.replace(SPECIAL_TOKEN_PREFIX, "<| plamo:")
}

/// The code the template takes, which names a script rather than a region.
fn language_code(language: Language) -> &'static str {
    match language {
        Language::TraditionalChinese => "zh-hant",
        Language::English => "en",
        Language::Japanese => "ja",
    }
}
