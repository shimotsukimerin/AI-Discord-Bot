use anyhow::{anyhow, Context, Result};
use base64::Engine;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::json;

const GEMINI_API_BASE: &str = "https://generativelanguage.googleapis.com/v1beta/models";

#[derive(Debug, Clone)]
pub struct GeminiClient {
    http: Client,
    api_key: String,
    pub image_model: String,
    pub moderation_model: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GeminiContent {
    pub role: String,
    pub parts: Vec<GeminiPart>,
}

impl GeminiContent {
    pub fn user(text: impl Into<String>) -> Self {
        Self {
            role: "user".to_string(),
            parts: vec![GeminiPart::text(text)],
        }
    }

    pub fn model(text: impl Into<String>) -> Self {
        Self {
            role: "model".to_string(),
            parts: vec![GeminiPart::text(text)],
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GeminiPart {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(rename = "inlineData", skip_serializing_if = "Option::is_none")]
    pub inline_data: Option<InlineData>,
}

impl GeminiPart {
    pub fn text(text: impl Into<String>) -> Self {
        Self {
            text: Some(text.into()),
            inline_data: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InlineData {
    #[serde(rename = "mimeType")]
    pub mime_type: String,
    pub data: String,
}

#[derive(Debug, Clone)]
pub struct TextGenerationResponse {
    pub text: String,
    pub prompt_tokens: u32,
    pub output_tokens: u32,
    pub total_tokens: u32,
}

#[derive(Debug, Clone)]
pub struct GeneratedImage {
    pub bytes: Vec<u8>,
    pub extension: String,
    pub caption: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct ModerationResult {
    pub flagged: bool,
    pub sexual: bool,
    pub hate: bool,
    pub violence: bool,
    pub self_harm: bool,
}

impl ModerationResult {
    pub fn format_all_flags(&self) -> String {
        let mark = |b: bool| if b { "✅" } else { "❌" };
        format!(
            "Sexual: {}\nHate: {}\nViolence: {}\nSelf-Harm: {}",
            mark(self.sexual),
            mark(self.hate),
            mark(self.violence),
            mark(self.self_harm)
        )
    }
}

#[derive(Debug, Deserialize)]
struct ApiResponse {
    candidates: Option<Vec<Candidate>>,
    #[serde(rename = "usageMetadata")]
    usage_metadata: Option<UsageMetadata>,
    #[serde(rename = "promptFeedback")]
    prompt_feedback: Option<PromptFeedback>,
}

#[derive(Debug, Deserialize)]
struct Candidate {
    content: Option<GeminiContent>,
    #[serde(rename = "finishReason")]
    finish_reason: Option<String>,
}

#[derive(Debug, Deserialize)]
struct UsageMetadata {
    #[serde(rename = "promptTokenCount", default)]
    prompt_token_count: u32,
    #[serde(rename = "candidatesTokenCount", default)]
    candidates_token_count: u32,
    #[serde(rename = "totalTokenCount", default)]
    total_token_count: u32,
}

#[derive(Debug, Deserialize)]
struct PromptFeedback {
    #[serde(rename = "blockReason")]
    block_reason: Option<String>,
}

#[derive(Debug, Deserialize)]
struct ApiErrorEnvelope {
    error: ApiErrorBody,
}

#[derive(Debug, Deserialize)]
struct ApiErrorBody {
    message: String,
}

impl GeminiClient {
    pub fn new(api_key: String, image_model: String, moderation_model: String) -> Self {
        Self {
            http: Client::new(),
            api_key,
            image_model,
            moderation_model,
        }
    }

    pub async fn generate_text(
        &self,
        model: &str,
        system_instruction: Option<&str>,
        contents: Vec<GeminiContent>,
        temperature: f32,
        top_p: f32,
        max_output_tokens: u32,
    ) -> Result<TextGenerationResponse> {
        let url = format!("{GEMINI_API_BASE}/{model}:generateContent");

        let mut body = json!({
            "contents": contents,
            "generationConfig": {
                "temperature": temperature,
                "topP": top_p,
                "maxOutputTokens": max_output_tokens
            }
        });

        if let Some(sys) = system_instruction {
            body["systemInstruction"] = json!({
                "parts": [{ "text": sys }]
            });
        }

        let resp = self.send_request(&url, &body).await?;

        if let Some(reason) = resp
            .prompt_feedback
            .as_ref()
            .and_then(|f| f.block_reason.as_deref())
        {
            return Err(anyhow!("Request blocked by Gemini safety filter: {reason}"));
        }

        let candidate = resp
            .candidates
            .as_ref()
            .and_then(|c| c.first())
            .ok_or_else(|| anyhow!("Gemini returned no candidates"))?;

        let text = candidate
            .content
            .as_ref()
            .map(|c| {
                c.parts
                    .iter()
                    .filter_map(|p| p.text.as_deref())
                    .collect::<Vec<_>>()
                    .join("")
            })
            .unwrap_or_default();

        if text.trim().is_empty() {
            let reason = candidate
                .finish_reason
                .as_deref()
                .unwrap_or("UNKNOWN");
            return Err(anyhow!(
                "Gemini returned an empty response (finishReason: {reason})"
            ));
        }

        let usage = resp.usage_metadata.unwrap_or(UsageMetadata {
            prompt_token_count: 0,
            candidates_token_count: 0,
            total_token_count: 0,
        });

        Ok(TextGenerationResponse {
            text,
            prompt_tokens: usage.prompt_token_count,
            output_tokens: usage.candidates_token_count,
            total_tokens: usage.total_token_count,
        })
    }

    pub async fn generate_image(&self, prompt: &str) -> Result<GeneratedImage> {
        let url = format!("{GEMINI_API_BASE}/{}:generateContent", self.image_model);

        let body = json!({
            "contents": [{
                "role": "user",
                "parts": [{ "text": prompt }]
            }],
            "generationConfig": {
                "responseModalities": ["TEXT", "IMAGE"]
            }
        });

        let resp = self.send_request(&url, &body).await?;

        let candidate = resp
            .candidates
            .as_ref()
            .and_then(|c| c.first())
            .ok_or_else(|| anyhow!("Gemini returned no image candidates"))?;

        let parts = candidate
            .content
            .as_ref()
            .map(|c| c.parts.as_slice())
            .unwrap_or(&[]);

        let mut caption_parts = Vec::new();
        let mut found_image: Option<(Vec<u8>, String)> = None;

        for part in parts {
            if let Some(text) = &part.text {
                if !text.trim().is_empty() {
                    caption_parts.push(text.trim().to_string());
                }
            }
            if let Some(inline) = &part.inline_data {
                if found_image.is_none() {
                    let bytes = base64::engine::general_purpose::STANDARD
                        .decode(&inline.data)
                        .context("Failed to decode base64 image from Gemini")?;
                    let ext = match inline.mime_type.as_str() {
                        "image/jpeg" | "image/jpg" => "jpg",
                        "image/webp" => "webp",
                        _ => "png",
                    };
                    found_image = Some((bytes, ext.to_string()));
                }
            }
        }

        let (bytes, extension) = found_image.ok_or_else(|| {
            let extra = if caption_parts.is_empty() {
                String::new()
            } else {
                format!(" ({})", caption_parts.join(" "))
            };
            anyhow!("Gemini did not return an image{extra}")
        })?;

        let caption = if caption_parts.is_empty() {
            None
        } else {
            Some(caption_parts.join("\n"))
        };

        Ok(GeneratedImage {
            bytes,
            extension,
            caption,
        })
    }

    pub async fn moderate(&self, input: &str) -> Result<ModerationResult> {
        let url = format!(
            "{GEMINI_API_BASE}/{}:generateContent",
            self.moderation_model
        );

        let system = "You are a strict content moderation classifier for a Discord server. \
            Classify whether the user's message contains harmful content in any of these categories: \
            sexual (explicit sexual content or sexual content involving minors), \
            hate (hate speech, slurs, harassment targeting protected groups), \
            violence (graphic violence, credible threats of harm), \
            self_harm (encouraging or instructing self-harm or suicide). \
            Set flagged=true if ANY category is true. Be accurate and avoid false positives on benign messages.";

        let body = json!({
            "systemInstruction": {
                "parts": [{ "text": system }]
            },
            "contents": [{
                "role": "user",
                "parts": [{ "text": input }]
            }],
            "generationConfig": {
                "temperature": 0.0,
                "maxOutputTokens": 128,
                "responseMimeType": "application/json",
                "responseSchema": {
                    "type": "OBJECT",
                    "properties": {
                        "flagged": { "type": "BOOLEAN" },
                        "sexual": { "type": "BOOLEAN" },
                        "hate": { "type": "BOOLEAN" },
                        "violence": { "type": "BOOLEAN" },
                        "self_harm": { "type": "BOOLEAN" }
                    },
                    "required": ["flagged", "sexual", "hate", "violence", "self_harm"]
                }
            }
        });

        let resp = self.send_request(&url, &body).await?;
        let raw_json = resp
            .candidates
            .as_ref()
            .and_then(|c| c.first())
            .and_then(|c| c.content.as_ref())
            .and_then(|c| c.parts.first())
            .and_then(|p| p.text.as_deref())
            .ok_or_else(|| anyhow!("Empty moderation response from Gemini"))?;

        let mut result: ModerationResult = serde_json::from_str(raw_json)
            .with_context(|| format!("Failed to parse moderation JSON: {raw_json}"))?;
        result.flagged = result.flagged
            || result.sexual
            || result.hate
            || result.violence
            || result.self_harm;

        Ok(result)
    }

    async fn send_request(&self, url: &str, body: &serde_json::Value) -> Result<ApiResponse> {
        let res = self
            .http
            .post(url)
            .header("x-goog-api-key", &self.api_key)
            .json(body)
            .send()
            .await
            .context("Failed to send HTTP request to Gemini API")?;

        let status = res.status();
        let text = res
            .text()
            .await
            .context("Failed to read Gemini API response body")?;

        if !status.is_success() {
            if let Ok(err) = serde_json::from_str::<ApiErrorEnvelope>(&text) {
                return Err(anyhow!("Gemini API error ({status}): {}", err.error.message));
            }
            return Err(anyhow!("Gemini API error ({status}): {text}"));
        }

        serde_json::from_str(&text).context("Failed to deserialize Gemini API response")
    }
}
