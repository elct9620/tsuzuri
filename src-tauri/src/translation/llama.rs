use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use async_openai::config::OpenAIConfig;
use async_openai::types::chat::{
    ChatCompletionRequestSystemMessage, ChatCompletionRequestUserMessage,
    CreateChatCompletionRequestArgs, ResponseFormat, ResponseFormatJsonSchema,
};
use async_openai::Client;
use serde::Deserialize;

use super::prompt::{
    instruction, review_instruction, review_message, review_schema, split_sentence_instruction,
    split_sentence_message, split_sentence_schema, summary_instruction, summary_message,
    summary_schema, translation_schema, user_message, BatchAnswer, BatchRequest, ReviewAnswer,
    ReviewItem, SplitSentencesAnswer, SummaryAnswer, Task, REVIEW_TASK, SPLIT_SENTENCE_TASK,
    SUMMARY_TASK, TRANSLATION_TASK,
};
use crate::failure::Failure;
use crate::language::{Language, LanguagePair};
use crate::steps::{Steps, TRANSLATION_STEP};

/// How long llama-server may take to load its Model before translation gives up.
pub const READY_TIMEOUT: Duration = Duration::from_secs(180);
const HEALTH_POLL: Duration = Duration::from_millis(500);
/// What a translation Model is loaded with besides its path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerOptions {
    /// What the Model's chat template is given with every request, as JSON.
    pub chat_template_kwargs: Option<&'static str>,
}

impl ServerOptions {
    /// Each option by its long name: the argument llama-server takes with `--` before it, and the
    /// key the Resident llama-server's preset takes.
    fn entries(&self) -> Vec<(&'static str, &'static str)> {
        let mut options = vec![
            // A request fits in a small context, which keeps the KV cache inside 4 GB of VRAM.
            ("ctx-size", "4096"),
            // Requests go out one at a time, so the whole context serves one.
            ("parallel", "1"),
            // No prompt is asked again, and keeping those dropped from the context takes up to 8 GB of memory.
            ("cache-ram", "0"),
        ];
        options.extend(
            self.chat_template_kwargs
                .map(|kwargs| ("chat-template-kwargs", kwargs)),
        );
        options
    }
}

/// The Model llama-server serves for translation, and what it is loaded with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServedModel {
    pub path: PathBuf,
    pub options: ServerOptions,
}

/// The name every request asks for, which the Resident llama-server's preset gives the translation Model.
pub(super) const MODEL_NAME: &str = "tsuzuri";

/// Where every llama-server listens: this machine only, so no one else can send it requests.
pub(super) const HOST: &str = "127.0.0.1";

/// The address requests reach the llama-server on `port` at.
pub(super) fn base_url(port: u16) -> String {
    format!("http://{HOST}:{port}")
}

/// How llama-server is started for one translation: the Model, on a local `port`, answering no one else.
pub fn server_args(model: &ServedModel, port: u16) -> Vec<String> {
    let mut args = vec![
        "-m".to_string(),
        model.path.to_string_lossy().into_owned(),
        "--host".to_string(),
        HOST.to_string(),
        "--port".to_string(),
        port.to_string(),
        "--no-webui".to_string(),
    ];
    for (name, value) in model.options.entries() {
        args.extend([format!("--{name}"), value.to_string()]);
    }
    args
}

/// The preset of a Resident llama-server naming the translation Model, loaded as `server_args` loads it.
pub(super) fn preset_text(model: &ServedModel) -> String {
    let options: String = model
        .options
        .entries()
        .iter()
        .map(|(name, value)| format!("{name} = {value}\n"))
        .collect();
    format!(
        "version = 1\n\n[{MODEL_NAME}]\nmodel = {}\n{options}",
        model.path.display()
    )
}

/// A port the OS just handed out and released; llama-server binds it moments later.
pub fn free_port() -> Result<u16, Failure> {
    let listener = std::net::TcpListener::bind((HOST, 0))?;
    Ok(listener.local_addr()?.port())
}

pub async fn wait_until_ready(
    base_url: &str,
    timeout: Duration,
    has_exited: impl Fn() -> bool,
) -> Result<(), Failure> {
    let client = reqwest::Client::new();
    let deadline = Instant::now() + timeout;
    loop {
        let healthy = client
            .get(format!("{base_url}/health"))
            .send()
            .await
            .is_ok_and(|response| response.status().is_success());
        if healthy {
            return Ok(());
        }
        if has_exited() {
            return Err(Failure::LlamaExited);
        }
        if Instant::now() >= deadline {
            return Err(Failure::LlamaTimedOut);
        }
        tokio::time::sleep(HEALTH_POLL).await;
    }
}

/// A llama-server process started for translation, watched until it ends.
pub struct ServerProcess {
    pid: u32,
    has_exited: Arc<AtomicBool>,
}

impl ServerProcess {
    /// Starts llama-server with `args`; its events ending is taken as its end, whether or not
    /// they carried its exit.
    pub fn start(
        steps: &impl Steps,
        llama: &Path,
        args: &[String],
    ) -> Result<ServerProcess, Failure> {
        let (mut events, pid) = steps
            .start(llama, args)
            .map_err(|detail| Failure::StepFailed {
                step: TRANSLATION_STEP.to_string(),
                detail,
            })?;
        let has_exited = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&has_exited);
        tokio::spawn(async move {
            while events.recv().await.is_some() {}
            flag.store(true, Ordering::SeqCst);
        });
        Ok(ServerProcess { pid, has_exited })
    }

    pub fn has_exited(&self) -> bool {
        self.has_exited.load(Ordering::SeqCst)
    }

    pub fn stop(&self, steps: &impl Steps) {
        steps.stop(self.pid);
    }
}

/// The translation Model behind llama-server's OpenAI-compatible API.
pub struct TranslationModel {
    client: Client<OpenAIConfig>,
}

/// Why the Model gave no usable answer: the request failed, or the answer could not be read.
#[derive(Debug)]
pub enum AnswerError {
    FailedRequest(Failure),
    MalformedAnswer(String),
}

impl From<AnswerError> for Failure {
    fn from(error: AnswerError) -> Failure {
        match error {
            AnswerError::FailedRequest(failure) => failure,
            AnswerError::MalformedAnswer(detail) => Failure::LlamaRequest { detail },
        }
    }
}

impl TranslationModel {
    pub fn new(base_url: &str) -> TranslationModel {
        TranslationModel {
            client: Client::with_config(
                OpenAIConfig::new().with_api_base(format!("{base_url}/v1")),
            ),
        }
    }

    /// The translation the Model answered for each index it answered.
    pub async fn translate_batch(
        &self,
        batch: &BatchRequest<'_>,
    ) -> Result<HashMap<usize, String>, AnswerError> {
        let answer: BatchAnswer = self
            .answer(
                instruction(batch.languages),
                user_message(batch),
                TRANSLATION_TASK,
                translation_schema(),
            )
            .await?;
        Ok(answer
            .translations
            .into_iter()
            .map(|line| (line.index, line.text.trim().to_string()))
            .collect())
    }

    /// Runs of consecutive indices the Model reads as one sentence cut apart, two lines or more each.
    pub async fn find_split_sentences(
        &self,
        source: Language,
        lines: &[(usize, &str)],
    ) -> Result<Vec<Vec<usize>>, AnswerError> {
        let answer: SplitSentencesAnswer = self
            .answer(
                split_sentence_instruction(source),
                split_sentence_message(lines),
                SPLIT_SENTENCE_TASK,
                split_sentence_schema(),
            )
            .await?;
        Ok(answer
            .clusters
            .into_iter()
            .map(|mut sentence| {
                sentence.sort_unstable();
                sentence.dedup();
                sentence
            })
            .filter(|sentence| sentence.len() >= 2)
            .collect())
    }

    /// The Rolling Summary rewritten from the previous one and the lines just translated,
    /// kept under `word_limit` words.
    pub async fn rewrite_summary(
        &self,
        languages: LanguagePair,
        previous_summary: Option<&str>,
        batch_pairs: &[(String, String)],
        word_limit: usize,
    ) -> Result<String, AnswerError> {
        let answer: SummaryAnswer = self
            .answer(
                summary_instruction(languages, word_limit),
                summary_message(previous_summary, batch_pairs),
                SUMMARY_TASK,
                summary_schema(),
            )
            .await?;
        Ok(answer.summary.trim().to_string())
    }

    /// The line each item's translation belongs to, by the Model's reading, for each item it reviewed.
    pub async fn review_translations(
        &self,
        languages: LanguagePair,
        items: &[ReviewItem<'_>],
    ) -> Result<HashMap<usize, usize>, AnswerError> {
        let answer: ReviewAnswer = self
            .answer(
                review_instruction(languages),
                review_message(items),
                REVIEW_TASK,
                review_schema(),
            )
            .await?;
        Ok(answer
            .reviews
            .into_iter()
            .map(|review| (review.index, review.best_matching_index))
            .collect())
    }

    async fn answer<T: for<'de> Deserialize<'de>>(
        &self,
        system: String,
        user: String,
        task: Task,
        schema: serde_json::Value,
    ) -> Result<T, AnswerError> {
        log::debug!("{}: asking llama-server: {user}", task.name);
        let request = CreateChatCompletionRequestArgs::default()
            .model(MODEL_NAME)
            .messages([
                ChatCompletionRequestSystemMessage::from(system).into(),
                ChatCompletionRequestUserMessage::from(user).into(),
            ])
            .temperature(task.temperature)
            .response_format(ResponseFormat::JsonSchema {
                json_schema: ResponseFormatJsonSchema {
                    name: task.name.to_string(),
                    schema,
                    strict: Some(true),
                    description: None,
                },
            })
            .build()
            .map_err(|error| AnswerError::FailedRequest(request_failure(error)))?;
        let response = self
            .client
            .chat()
            .create(request)
            .await
            .map_err(|error| AnswerError::FailedRequest(request_failure(error)))?;
        let content = response
            .choices
            .into_iter()
            .next()
            .and_then(|choice| choice.message.content)
            .ok_or_else(|| AnswerError::MalformedAnswer("answered without content".to_string()))?;
        log::debug!("{}: llama-server answered: {content}", task.name);
        serde_json::from_str(&content)
            .map_err(|error| AnswerError::MalformedAnswer(error.to_string()))
    }
}

/// llama-server's chat completions, asked with a body of the Model's own making: arguments of its
/// chat template, which the OpenAI API has no place for.
pub struct ChatCompletionClient {
    client: reqwest::Client,
    url: String,
}

#[derive(Deserialize)]
struct ChatCompletion {
    choices: Vec<ChatCompletionChoice>,
}

#[derive(Deserialize)]
struct ChatCompletionChoice {
    message: ChatCompletionMessage,
    finish_reason: Option<String>,
}

#[derive(Deserialize)]
struct ChatCompletionMessage {
    content: Option<String>,
}

impl ChatCompletionClient {
    pub fn new(base_url: &str) -> ChatCompletionClient {
        ChatCompletionClient {
            client: reqwest::Client::new(),
            url: format!("{base_url}/v1/chat/completions"),
        }
    }

    /// The text the Model answered `request` with; one it was cut off in the middle of is malformed.
    pub async fn answer(&self, mut request: serde_json::Value) -> Result<String, AnswerError> {
        request["model"] = MODEL_NAME.into();
        log::debug!("line_translation: asking llama-server: {request}");
        let failed = |error: reqwest::Error| AnswerError::FailedRequest(error.into());
        let response = self
            .client
            .post(&self.url)
            .json(&request)
            .send()
            .await
            .map_err(failed)?;
        let status = response.status();
        let body = response.text().await.map_err(failed)?;
        if !status.is_success() {
            return Err(AnswerError::FailedRequest(Failure::LlamaRequest {
                detail: format!("{status}: {body}"),
            }));
        }
        let completion: ChatCompletion = serde_json::from_str(&body)
            .map_err(|error| AnswerError::MalformedAnswer(error.to_string()))?;
        let choice =
            completion.choices.into_iter().next().ok_or_else(|| {
                AnswerError::MalformedAnswer("answered without a choice".to_string())
            })?;
        if choice.finish_reason.as_deref() == Some("length") {
            return Err(AnswerError::MalformedAnswer(
                "answered without coming to an end".to_string(),
            ));
        }
        let text = choice.message.content.unwrap_or_default();
        log::debug!("line_translation: llama-server answered: {text}");
        Ok(text.trim().to_string())
    }
}

fn request_failure(error: async_openai::error::OpenAIError) -> Failure {
    Failure::LlamaRequest {
        detail: error.to_string(),
    }
}

impl From<reqwest::Error> for Failure {
    fn from(error: reqwest::Error) -> Self {
        Failure::LlamaRequest {
            detail: error.to_string(),
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::super::fake_llama::{numbered_summary, FakeLlama};
    use super::*;
    use crate::test_support::captured_logs;

    fn language(code: &str) -> Language {
        serde_json::from_value(json!(code)).unwrap()
    }

    // @behavior OB-023
    #[test]
    fn logs_what_llama_server_was_asked_and_answered() {
        let llama = FakeLlama::with_summaries(numbered_summary);
        let languages = LanguagePair {
            source: language("ja"),
            target: language("zh-TW"),
        };
        let pairs = [("おはよう".to_string(), "早安".to_string())];

        let logs = captured_logs(|| {
            let runtime = tokio::runtime::Runtime::new().unwrap();
            runtime
                .block_on(llama.model().rewrite_summary(languages, None, &pairs, 50))
                .unwrap();
        });

        let summary_lines: Vec<_> = logs
            .iter()
            .filter(|line| line.starts_with("rolling_summary:"))
            .collect();
        assert_eq!(summary_lines.len(), 2);
        assert!(
            summary_lines[0].starts_with("rolling_summary: asking llama-server: ")
                && summary_lines[0].contains("おはよう")
        );
        assert_eq!(
            summary_lines[1],
            r#"rolling_summary: llama-server answered: {"summary":"summary 0"}"#
        );
    }
}
