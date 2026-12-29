use crate::gemini::GeminiContent;
use crate::state::{AppState, Error};
use poise::serenity_prelude::{self as serenity, CreateAttachment, CreateMessage, Message};

pub async fn handle_message(
    ctx: &serenity::Context,
    msg: &Message,
    state: &AppState,
) -> Result<(), Error> {
    let cfg = &state.config.chatbot;
    if !cfg.enabled || cfg.channel_id == 0 {
        return Ok(());
    }
    if msg.channel_id.get() != cfg.channel_id {
        return Ok(());
    }
    if cfg.ignored_users.contains(&msg.author.id.get()) {
        return Ok(());
    }
    if msg.content.starts_with(&state.config.discord.prefix) {
        return Ok(());
    }

    let _ = msg.channel_id.broadcast_typing(&ctx.http).await;

    let bot_name = ctx.cache.current_user().name.clone();
    let system_prompt = state
        .prompts
        .chat_completion
        .replace("{botUsername}", &bot_name)
        .replace("{userUsername}", &msg.author.name);

    let mut history = state
        .conversations
        .get(&msg.author.id)
        .map(|entry| entry.value().clone())
        .unwrap_or_default();

    let max_messages = cfg.max_history_turns.saturating_mul(2);
    if max_messages > 0 && history.len() > max_messages {
        let start = history.len() - max_messages;
        history = history[start..].to_vec();
    }

    let mut request_contents = history.clone();
    request_contents.push(GeminiContent::user(&msg.content));

    let gen = &state.config.gemini.generation;
    let res = state
        .gemini
        .generate_text(
            &state.config.gemini.default_model,
            Some(&system_prompt),
            request_contents,
            gen.temperature,
            gen.top_p,
            gen.max_output_tokens,
        )
        .await;

    match res {
        Ok(output) => {
            history.push(GeminiContent::user(&msg.content));
            history.push(GeminiContent::model(&output.text));
            if max_messages > 0 && history.len() > max_messages {
                let start = history.len() - max_messages;
                history = history[start..].to_vec();
            }
            state.conversations.insert(msg.author.id, history);

            if output.text.chars().count() <= 2000 {
                msg.reply(&ctx.http, &output.text).await?;
            } else {
                let content = format!("Question: {}\n\n{}", msg.content, output.text);
                let attachment = CreateAttachment::bytes(content.into_bytes(), "response.txt");
                let builder = CreateMessage::new()
                    .reference_message(msg)
                    .add_file(attachment);
                msg.channel_id.send_message(&ctx.http, builder).await?;
            }
        }
        Err(err) => {
            msg.reply(&ctx.http, format!("Error: {err}")).await?;
        }
    }

    Ok(())
}
