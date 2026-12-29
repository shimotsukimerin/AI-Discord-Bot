use crate::config::AppConfig;
use crate::gemini::{GeminiClient, GeminiContent};
use anyhow::{Context as AnyhowContext, Result};
use chrono::{DateTime, Utc};
use dashmap::DashMap;
use poise::serenity_prelude::UserId;
use std::fs;
use std::path::Path;

pub type Error = anyhow::Error;
pub type Context<'a> = poise::Context<'a, AppState, Error>;

#[derive(Debug, Clone)]
pub struct Prompts {
    pub chat_completion: String,
    pub translator: String,
    pub optimizer: String,
}

impl Prompts {
    pub fn load_from_dir<P: AsRef<Path>>(dir: P) -> Result<Self> {
        let dir = dir.as_ref();
        Ok(Self {
            chat_completion: fs::read_to_string(dir.join("chat_completion.txt"))
                .context("Failed to read prompts/chat_completion.txt")?,
            translator: fs::read_to_string(dir.join("translator.txt"))
                .context("Failed to read prompts/translator.txt")?,
            optimizer: fs::read_to_string(dir.join("optimizer.txt"))
                .context("Failed to read prompts/optimizer.txt")?,
        })
    }
}

#[derive(Debug)]
pub struct AppState {
    pub config: AppConfig,
    pub gemini: GeminiClient,
    pub prompts: Prompts,
    pub conversations: DashMap<UserId, Vec<GeminiContent>>,
    pub started_at: DateTime<Utc>,
}

impl AppState {
    pub fn new(config: AppConfig, prompts: Prompts) -> Self {
        let gemini = GeminiClient::new(
            config.gemini.api_key.clone(),
            config.gemini.image_model.clone(),
            config.gemini.moderation_model.clone(),
        );
        Self {
            config,
            gemini,
            prompts,
            conversations: DashMap::new(),
            started_at: Utc::now(),
        }
    }
}

pub fn truncate(s: &str, max_chars: usize) -> String {
    let mut chars = s.chars();
    let collected: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        let shortened: String = collected
            .chars()
            .take(max_chars.saturating_sub(3))
            .collect();
        format!("{shortened}...")
    } else {
        collected
    }
}
