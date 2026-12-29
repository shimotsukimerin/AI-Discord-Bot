#![allow(unreachable_code)] // poise::command macro emits unreachable_code with #[rest]

use crate::gemini::GeminiContent;
use crate::state::{truncate, Context, Error};
use poise::serenity_prelude::{
    self as serenity, CreateAttachment, CreateEmbed, CreateEmbedAuthor, CreateEmbedFooter,
};
use poise::CreateReply;

#[derive(Debug, Clone, Copy, poise::ChoiceParameter)]
pub enum GeminiModel {
    #[name = "Gemini 3.6 Flash (Default / Balanced)"]
    Flash,
    #[name = "Gemini 3.5 Flash-Lite (Fastest)"]
    FlashLite,
    #[name = "Gemini 3.1 Pro (Most capable)"]
    Pro,
}

impl GeminiModel {
    fn as_api_name(self) -> &'static str {
        match self {
            GeminiModel::Flash => "gemini-3.6-flash",
            GeminiModel::FlashLite => "gemini-3.5-flash-lite",
            GeminiModel::Pro => "gemini-3.1-pro",
        }
    }
}

/// Ask Gemini a question (slash command with model & ephemeral options)
#[poise::command(slash_command)]
pub async fn ask(
    ctx: Context<'_>,
    #[description = "What is your question?"] prompt: String,
    #[description = "Which Gemini model to use? (Default: Gemini 3.6 Flash)"]
    model: Option<GeminiModel>,
    #[description = "Hide the bot's reply from others? (Default: false)"]
    ephemeral: Option<bool>,
) -> Result<(), Error> {
    let ephemeral = ephemeral.unwrap_or(false);
    if ephemeral {
        ctx.defer_ephemeral().await?;
    } else {
        ctx.defer().await?;
    }

    let model_name = model
        .map(|m| m.as_api_name().to_string())
        .unwrap_or_else(|| ctx.data().config.gemini.default_model.clone());

    run_ask(ctx, &prompt, &model_name, ephemeral).await
}

/// Ask Gemini a question via prefix command (e.g. !gpt <prompt> or !gemini <prompt>)
#[poise::command(prefix_command, aliases("gemini", "chat"))]
pub async fn gpt(
    ctx: Context<'_>,
    #[description = "What is your question?"]
    #[rest]
    prompt: String,
) -> Result<(), Error> {
    let model_name = ctx.data().config.gemini.default_model.clone();
    run_ask(ctx, &prompt, &model_name, false).await
}

async fn run_ask(
    ctx: Context<'_>,
    prompt: &str,
    model_name: &str,
    ephemeral: bool,
) -> Result<(), Error> {
    let state = ctx.data();
    let bot_name = ctx.cache().current_user().name.clone();
    let system_prompt = state
        .prompts
        .chat_completion
        .replace("{botUsername}", &bot_name)
        .replace("{userUsername}", &ctx.author().name);

    let gen = &state.config.gemini.generation;
    let res = state
        .gemini
        .generate_text(
            model_name,
            Some(&system_prompt),
            vec![GeminiContent::user(prompt)],
            gen.temperature,
            gen.top_p,
            gen.max_output_tokens,
        )
        .await;

    match res {
        Ok(output) => {
            if output.text.chars().count() <= 4096 {
                let mut embed = CreateEmbed::new()
                    .colour(state.config.main_colour())
                    .author(
                        CreateEmbedAuthor::new(truncate(prompt, 256))
                            .icon_url(ctx.author().face()),
                    )
                    .description(output.text)
                    .footer(CreateEmbedFooter::new(format!(
                        "Model: {model_name} | Tokens: {} (in: {}, out: {})",
                        output.total_tokens, output.prompt_tokens, output.output_tokens
                    )));
                embed = embed.timestamp(serenity::Timestamp::now());

                ctx.send(CreateReply::default().embed(embed).ephemeral(ephemeral))
                    .await?;
            } else {
                let content = format!("Prompt: {prompt}\n\n{}", output.text);
                let attachment = CreateAttachment::bytes(content.into_bytes(), "response.txt");
                ctx.send(
                    CreateReply::default()
                        .content(format!(
                            "Response exceeded Discord embed limit (`{model_name}`, {} tokens). Attached as file:",
                            output.total_tokens
                        ))
                        .attachment(attachment)
                        .ephemeral(ephemeral),
                )
                .await?;
            }
        }
        Err(err) => {
            send_error_embed(ctx, prompt, &err.to_string(), ephemeral).await?;
        }
    }

    Ok(())
}

/// Generate an image with Gemini native image generation
#[poise::command(slash_command, prefix_command, aliases("img", "draw"))]
pub async fn imagine(
    ctx: Context<'_>,
    #[description = "Describe the image you want to generate"]
    #[rest]
    prompt: String,
) -> Result<(), Error> {
    ctx.defer().await?;

    let state = ctx.data();
    match state.gemini.generate_image(&prompt).await {
        Ok(img) => {
            let filename = format!("generated.{}", img.extension);
            let attachment = CreateAttachment::bytes(img.bytes, filename.clone());

            let mut embed = CreateEmbed::new()
                .colour(state.config.main_colour())
                .author(
                    CreateEmbedAuthor::new(truncate(&prompt, 256)).icon_url(ctx.author().face()),
                )
                .image(format!("attachment://{filename}"))
                .footer(CreateEmbedFooter::new(format!(
                    "Model: {}",
                    state.gemini.image_model
                )));

            if let Some(caption) = img.caption {
                embed = embed.description(truncate(&caption, 4096));
            }

            ctx.send(CreateReply::default().embed(embed).attachment(attachment))
                .await?;
        }
        Err(err) => {
            send_error_embed(ctx, &prompt, &err.to_string(), false).await?;
        }
    }

    Ok(())
}

/// Optimize a prompt for AI image generation
#[poise::command(slash_command, prefix_command, aliases("opt"))]
pub async fn optimize(
    ctx: Context<'_>,
    #[description = "The rough image prompt to optimize"]
    #[rest]
    prompt: String,
) -> Result<(), Error> {
    ctx.defer().await?;

    let state = ctx.data();
    let model = &state.config.gemini.default_model;
    let res = state
        .gemini
        .generate_text(
            model,
            Some(&state.prompts.optimizer),
            vec![GeminiContent::user(&prompt)],
            0.9,
            1.0,
            512,
        )
        .await;

    match res {
        Ok(output) => {
            let cleaned = output
                .text
                .replace("Optimized Prompt:", "")
                .replace("Optimized prompt:", "")
                .replace("Output:", "")
                .trim()
                .to_string();

            let embed = CreateEmbed::new()
                .colour(state.config.main_colour())
                .author(
                    CreateEmbedAuthor::new(truncate(&prompt, 256)).icon_url(ctx.author().face()),
                )
                .description(truncate(&cleaned, 4096))
                .footer(CreateEmbedFooter::new(format!(
                    "Model: {model} | Tokens: {}",
                    output.total_tokens
                )));

            ctx.send(CreateReply::default().embed(embed)).await?;
        }
        Err(err) => {
            send_error_embed(ctx, &prompt, &err.to_string(), false).await?;
        }
    }

    Ok(())
}

/// Translate and improve text into a target language
#[poise::command(slash_command, prefix_command, aliases("tr"))]
pub async fn translate(
    ctx: Context<'_>,
    #[description = "Target language (e.g. English, Vietnamese, Japanese)"] language: String,
    #[description = "Text to translate"]
    #[rest]
    text: String,
) -> Result<(), Error> {
    ctx.defer().await?;

    let state = ctx.data();
    let model = &state.config.gemini.default_model;
    let system_prompt = state.prompts.translator.replace("{language}", &language);

    let res = state
        .gemini
        .generate_text(
            model,
            Some(&system_prompt),
            vec![GeminiContent::user(&text)],
            0.7,
            0.9,
            2048,
        )
        .await;

    match res {
        Ok(output) => {
            if output.text.chars().count() <= 4096 {
                let embed = CreateEmbed::new()
                    .colour(state.config.main_colour())
                    .author(
                        CreateEmbedAuthor::new(truncate(&text, 256)).icon_url(ctx.author().face()),
                    )
                    .description(output.text)
                    .footer(CreateEmbedFooter::new(format!(
                        "Translated to {language} | Model: {model}"
                    )));

                ctx.send(CreateReply::default().embed(embed)).await?;
            } else {
                let content = format!("Original:\n{text}\n\nTranslation ({language}):\n{}", output.text);
                let attachment = CreateAttachment::bytes(content.into_bytes(), "translation.txt");
                ctx.send(CreateReply::default().attachment(attachment))
                    .await?;
            }
        }
        Err(err) => {
            send_error_embed(ctx, &text, &err.to_string(), false).await?;
        }
    }

    Ok(())
}

/// Clear your personal ChatBot conversation memory
#[poise::command(slash_command, prefix_command, aliases("reset"))]
pub async fn clear(ctx: Context<'_>) -> Result<(), Error> {
    let removed = ctx.data().conversations.remove(&ctx.author().id).is_some();
    let msg = if removed {
        "Cleared your ChatBot conversation history."
    } else {
        "You don't have any saved ChatBot conversation history."
    };
    ctx.send(CreateReply::default().content(msg).ephemeral(true))
        .await?;
    Ok(())
}

async fn send_error_embed(
    ctx: Context<'_>,
    prompt: &str,
    message: &str,
    ephemeral: bool,
) -> Result<(), Error> {
    let embed = CreateEmbed::new()
        .colour(ctx.data().config.error_colour())
        .author(CreateEmbedAuthor::new(truncate(prompt, 256)).icon_url(ctx.author().face()))
        .description(truncate(message, 4096));

    ctx.send(CreateReply::default().embed(embed).ephemeral(ephemeral))
        .await?;
    Ok(())
}
