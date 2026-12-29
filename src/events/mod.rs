pub mod chatbot;
pub mod moderation;

use crate::state::{AppState, Error};
use poise::serenity_prelude::{self as serenity, ActivityData, FullEvent, Interaction, OnlineStatus};
use tracing::{error, info};

pub async fn handle_event(
    ctx: &serenity::Context,
    event: &FullEvent,
    _framework: poise::FrameworkContext<'_, AppState, Error>,
    state: &AppState,
) -> Result<(), Error> {
    match event {
        FullEvent::Ready { data_about_bot } => {
            ctx.set_presence(Some(ActivityData::watching("you.")), OnlineStatus::Online);
            info!("Logged in as {}", data_about_bot.user.name);
        }
        FullEvent::Message { new_message } => {
            if new_message.author.bot || new_message.guild_id.is_none() {
                return Ok(());
            }
            if new_message.content.trim().is_empty() {
                return Ok(());
            }

            if let Err(err) = moderation::handle_message(ctx, new_message, state).await {
                error!("Auto-moderation error: {err:#}");
            }

            if let Err(err) = chatbot::handle_message(ctx, new_message, state).await {
                error!("ChatBot error: {err:#}");
            }
        }
        FullEvent::InteractionCreate {
            interaction: Interaction::Component(component),
        } => {
            if let Err(err) = moderation::handle_button(ctx, component, state).await {
                error!("Moderation button error: {err:#}");
            }
        }
        _ => {}
    }

    Ok(())
}
