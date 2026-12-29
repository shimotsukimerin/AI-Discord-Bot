use anyhow::{Context, Result};
use poise::serenity_prelude::Colour;
use serde::Deserialize;
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, Deserialize)]
pub struct AppConfig {
    pub discord: DiscordConfig,
    pub gemini: GeminiConfig,
    #[serde(default)]
    pub chatbot: ChatbotConfig,
    #[serde(default)]
    pub moderation: ModerationConfig,
}

#[derive(Debug, Clone, Deserialize)]
pub struct DiscordConfig {
    pub token: String,
    #[serde(default = "default_prefix")]
    pub prefix: String,
    #[serde(default = "default_main_color")]
    pub main_color: String,
    #[serde(default = "default_error_color")]
    pub error_color: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct GeminiConfig {
    pub api_key: String,
    #[serde(default = "default_model")]
    pub default_model: String,
    #[serde(default = "default_image_model")]
    pub image_model: String,
    #[serde(default = "default_moderation_model")]
    pub moderation_model: String,
    #[serde(default)]
    pub generation: GenerationSettings,
}

#[derive(Debug, Clone, Deserialize)]
pub struct GenerationSettings {
    #[serde(default = "default_temperature")]
    pub temperature: f32,
    #[serde(default = "default_top_p")]
    pub top_p: f32,
    #[serde(default = "default_max_output_tokens")]
    pub max_output_tokens: u32,
}

impl Default for GenerationSettings {
    fn default() -> Self {
        Self {
            temperature: default_temperature(),
            top_p: default_top_p(),
            max_output_tokens: default_max_output_tokens(),
        }
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct ChatbotConfig {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub channel_id: u64,
    #[serde(default)]
    pub ignored_users: Vec<u64>,
    #[serde(default = "default_max_history_turns")]
    pub max_history_turns: usize,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct ModerationConfig {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub log_channel_id: u64,
    #[serde(default = "default_error_color")]
    pub log_color: String,
    #[serde(default)]
    pub ignored_channels: Vec<u64>,
    #[serde(default)]
    pub ignored_users: Vec<u64>,
    #[serde(default)]
    pub admin_roles: Vec<u64>,
    #[serde(default)]
    pub admin_users: Vec<u64>,
    #[serde(default)]
    pub auto_delete: CategoryToggle,
    #[serde(default)]
    pub auto_punish: CategoryToggle,
    #[serde(default)]
    pub auto_punish_type: CategoryPunishType,
    #[serde(default)]
    pub auto_punish_duration: CategoryDuration,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct CategoryToggle {
    #[serde(default)]
    pub sexual: bool,
    #[serde(default)]
    pub hate: bool,
    #[serde(default)]
    pub violence: bool,
    #[serde(default)]
    pub self_harm: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CategoryPunishType {
    #[serde(default = "default_punish_type")]
    pub sexual: String,
    #[serde(default = "default_punish_type")]
    pub hate: String,
    #[serde(default = "default_punish_type")]
    pub violence: String,
    #[serde(default = "default_punish_type")]
    pub self_harm: String,
}

impl Default for CategoryPunishType {
    fn default() -> Self {
        Self {
            sexual: default_punish_type(),
            hate: default_punish_type(),
            violence: default_punish_type(),
            self_harm: default_punish_type(),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct CategoryDuration {
    #[serde(default = "default_duration")]
    pub sexual: String,
    #[serde(default = "default_duration")]
    pub hate: String,
    #[serde(default = "default_duration")]
    pub violence: String,
    #[serde(default = "default_duration")]
    pub self_harm: String,
}

impl Default for CategoryDuration {
    fn default() -> Self {
        Self {
            sexual: default_duration(),
            hate: default_duration(),
            violence: default_duration(),
            self_harm: default_duration(),
        }
    }
}

impl AppConfig {
    pub fn load<P: AsRef<Path>>(path: P) -> Result<Self> {
        let raw = fs::read_to_string(path.as_ref())
            .with_context(|| format!("Failed to read config file: {}", path.as_ref().display()))?;
        let mut cfg: AppConfig = toml::from_str(&raw).context("Failed to parse config.toml")?;

        // Allow environment variables to override secrets
        if let Ok(token) = std::env::var("DISCORD_TOKEN") {
            if !token.trim().is_empty() {
                cfg.discord.token = token;
            }
        }
        if let Ok(api_key) = std::env::var("GEMINI_API_KEY") {
            if !api_key.trim().is_empty() {
                cfg.gemini.api_key = api_key;
            }
        }

        Ok(cfg)
    }

    pub fn main_colour(&self) -> Colour {
        parse_colour(&self.discord.main_color, Colour::BLURPLE)
    }

    pub fn error_colour(&self) -> Colour {
        parse_colour(&self.discord.error_color, Colour::RED)
    }

    pub fn log_colour(&self) -> Colour {
        parse_colour(&self.moderation.log_color, Colour::RED)
    }
}

pub fn parse_colour(input: &str, fallback: Colour) -> Colour {
    let trimmed = input.trim().trim_start_matches('#');
    if let Ok(val) = u32::from_str_radix(trimmed, 16) {
        return Colour::new(val);
    }
    match input.trim().to_ascii_lowercase().as_str() {
        "red" => Colour::RED,
        "blue" => Colour::BLUE,
        "purple" => Colour::PURPLE,
        "green" => Colour::DARK_GREEN,
        "yellow" => Colour::GOLD,
        _ => fallback,
    }
}

fn default_prefix() -> String {
    "!".to_string()
}
fn default_main_color() -> String {
    "#5865F2".to_string()
}
fn default_error_color() -> String {
    "#ED4245".to_string()
}
fn default_model() -> String {
    "gemini-3.6-flash".to_string()
}
fn default_image_model() -> String {
    "gemini-3.1-flash-image".to_string()
}
fn default_moderation_model() -> String {
    "gemini-3.5-flash-lite".to_string()
}
fn default_temperature() -> f32 {
    0.7
}
fn default_top_p() -> f32 {
    0.95
}
fn default_max_output_tokens() -> u32 {
    2048
}
fn default_max_history_turns() -> usize {
    10
}
fn default_punish_type() -> String {
    "timeout".to_string()
}
fn default_duration() -> String {
    "1d".to_string()
}
