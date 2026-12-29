use crate::state::{Context, Error};
use poise::serenity_prelude::{CreateEmbed, CreateEmbedAuthor, CreateEmbedFooter};
use poise::CreateReply;

/// Shows the bot's command list and configuration status
#[poise::command(slash_command, prefix_command)]
pub async fn help(ctx: Context<'_>) -> Result<(), Error> {
    let state = ctx.data();
    let prefix = &state.config.discord.prefix;
    let bot_user = ctx.cache().current_user().clone();

    let description = format!(
        "> `/ask` / `{prefix}gpt <prompt>`\n> *Ask Google Gemini a question (choose Flash, Flash-Lite, or Pro)*\n\n\
         > `/imagine` / `{prefix}imagine <prompt>`\n> *Generate an image with Gemini native image generation*\n\n\
         > `/optimize` / `{prefix}optimize <prompt>`\n> *Optimize a prompt for AI image generation*\n\n\
         > `/translate` / `{prefix}translate <language> <text>`\n> *Translate and improve text into any language*\n\n\
         > `/clear` / `{prefix}clear`\n> *Reset your ChatBot conversation history*\n\n\
         > `/ping` / `{prefix}ping`\n> *Show bot latency and uptime*"
    );

    let mut embed = CreateEmbed::new()
        .colour(state.config.main_colour())
        .author(
            CreateEmbedAuthor::new(format!("{} Commands", bot_user.name))
                .icon_url(bot_user.face()),
        )
        .description(description);

    if state.config.chatbot.enabled && state.config.chatbot.channel_id != 0 {
        embed = embed.field(
            "ChatBot",
            format!("Channel: <#{}>", state.config.chatbot.channel_id),
            true,
        );
    }

    if state.config.moderation.enabled && state.config.moderation.log_channel_id != 0 {
        embed = embed.field(
            "AI Auto-Moderation",
            format!("Logs: <#{}>", state.config.moderation.log_channel_id),
            true,
        );
    }

    ctx.send(CreateReply::default().embed(embed)).await?;
    Ok(())
}

/// Shows the bot's latency and uptime
#[poise::command(slash_command, prefix_command)]
pub async fn ping(ctx: Context<'_>) -> Result<(), Error> {
    let state = ctx.data();
    let bot_user = ctx.cache().current_user().clone();
    let started_unix = state.started_at.timestamp();
    let gateway_ping = ctx
        .ping()
        .await
        .as_millis();

    let embed = CreateEmbed::new()
        .colour(state.config.main_colour())
        .author(CreateEmbedAuthor::new("Pong!").icon_url(bot_user.face()))
        .field("📡 Gateway Ping", format!("{gateway_ping}ms"), true)
        .field("🤖 Default Model", format!("`{}`", state.config.gemini.default_model), true)
        .field(
            "⏳ Uptime",
            format!("<t:{started_unix}:D> | <t:{started_unix}:R>"),
            false,
        )
        .footer(
            CreateEmbedFooter::new(format!("Commanded by {}", ctx.author().name))
                .icon_url(ctx.author().face()),
        );

    ctx.send(CreateReply::default().embed(embed)).await?;
    Ok(())
}
