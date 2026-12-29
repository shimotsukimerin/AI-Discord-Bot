use crate::config::ModerationConfig;
use crate::gemini::ModerationResult;
use crate::state::{truncate, AppState, Error};
use chrono::Utc;
use poise::serenity_prelude::{
    self as serenity, ButtonStyle, ChannelId, ComponentInteraction, ComponentInteractionCollector,
    CreateActionRow, CreateButton, CreateEmbed, CreateEmbedAuthor, CreateInteractionResponse,
    CreateInteractionResponseMessage, CreateMessage, EditInteractionResponse, EditMessage, GuildId,
    Message, MessageId, Permissions, Timestamp, UserId,
};
use std::time::Duration;
use tracing::warn;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum PunishKind {
    Timeout = 1,
    Kick = 2,
    Ban = 3,
}

impl PunishKind {
    fn from_str(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "ban" => PunishKind::Ban,
            "kick" => PunishKind::Kick,
            _ => PunishKind::Timeout,
        }
    }
}

pub async fn handle_message(
    ctx: &serenity::Context,
    msg: &Message,
    state: &AppState,
) -> Result<(), Error> {
    let cfg = &state.config.moderation;
    if !cfg.enabled || cfg.log_channel_id == 0 {
        return Ok(());
    }
    let Some(guild_id) = msg.guild_id else {
        return Ok(());
    };
    if cfg.ignored_channels.contains(&msg.channel_id.get())
        || cfg.ignored_users.contains(&msg.author.id.get())
    {
        return Ok(());
    }

    let result = state.gemini.moderate(&msg.content).await?;
    if !result.flagged {
        return Ok(());
    }

    let mut message_deleted = false;
    if should_auto_delete(cfg, &result) {
        if msg.delete(&ctx.http).await.is_ok() {
            message_deleted = true;
        }
    }

    let punish_summary = apply_auto_punish(ctx, guild_id, msg, cfg, &result).await;

    let mut embed = CreateEmbed::new()
        .colour(state.config.log_colour())
        .author(CreateEmbedAuthor::new(&msg.author.name).icon_url(msg.author.face()))
        .description(format!("||{}||", truncate(&msg.content, 4000)))
        .field(
            "User",
            format!("<@{}> | {} | `{}`", msg.author.id, msg.author.name, msg.author.id),
            false,
        )
        .field(
            "Channel",
            format!("<#{}> | `{}`", msg.channel_id, msg.channel_id),
            false,
        )
        .field("Flags", result.format_all_flags(), false);

    if message_deleted {
        embed = embed.field("Message Action", "Message deleted automatically.", false);
    }
    if let Some(summary) = &punish_summary {
        embed = embed.field("Punish Action", summary, false);
    }

    let mut rows = Vec::new();
    if punish_summary.is_none() {
        rows.push(CreateActionRow::Buttons(vec![
            CreateButton::new(format!("timeout-{}", msg.author.id))
                .label("Timeout")
                .style(ButtonStyle::Danger),
            CreateButton::new(format!("kick-{}", msg.author.id))
                .label("Kick")
                .style(ButtonStyle::Danger),
            CreateButton::new(format!("ban-{}", msg.author.id))
                .label("Ban")
                .style(ButtonStyle::Danger),
        ]));
    }
    if !message_deleted {
        rows.push(CreateActionRow::Buttons(vec![
            CreateButton::new(format!("deleteMessage-{}-{}", msg.channel_id, msg.id))
                .label("Delete Flagged Message")
                .style(ButtonStyle::Danger),
            CreateButton::new_link(msg.link()).label("Jump to Flagged Message"),
        ]));
    }

    let log_channel = ChannelId::new(cfg.log_channel_id);
    log_channel
        .send_message(&ctx.http, CreateMessage::new().embed(embed).components(rows))
        .await?;

    Ok(())
}

fn should_auto_delete(cfg: &ModerationConfig, res: &ModerationResult) -> bool {
    (res.sexual && cfg.auto_delete.sexual)
        || (res.hate && cfg.auto_delete.hate)
        || (res.violence && cfg.auto_delete.violence)
        || (res.self_harm && cfg.auto_delete.self_harm)
}

async fn apply_auto_punish(
    ctx: &serenity::Context,
    guild_id: GuildId,
    msg: &Message,
    cfg: &ModerationConfig,
    res: &ModerationResult,
) -> Option<String> {
    let mut actions: Vec<(PunishKind, Duration)> = Vec::new();

    let candidates = [
        (
            res.sexual && cfg.auto_punish.sexual,
            &cfg.auto_punish_type.sexual,
            &cfg.auto_punish_duration.sexual,
        ),
        (
            res.hate && cfg.auto_punish.hate,
            &cfg.auto_punish_type.hate,
            &cfg.auto_punish_duration.hate,
        ),
        (
            res.violence && cfg.auto_punish.violence,
            &cfg.auto_punish_type.violence,
            &cfg.auto_punish_duration.violence,
        ),
        (
            res.self_harm && cfg.auto_punish.self_harm,
            &cfg.auto_punish_type.self_harm,
            &cfg.auto_punish_duration.self_harm,
        ),
    ];

    for (triggered, kind_str, dur_str) in candidates {
        if triggered {
            let kind = PunishKind::from_str(kind_str);
            let dur = humantime::parse_duration(dur_str).unwrap_or(Duration::from_secs(86_400));
            actions.push((kind, dur));
        }
    }

    let highest_kind = actions.iter().map(|(k, _)| *k).max()?;
    let longest_dur = actions
        .iter()
        .filter(|(k, _)| *k == highest_kind)
        .map(|(_, d)| *d)
        .max()
        .unwrap_or(Duration::from_secs(86_400));

    let Ok(mut member) = guild_id.member(&ctx.http, msg.author.id).await else {
        return None;
    };

    match highest_kind {
        PunishKind::Timeout => {
            let secs = longest_dur.as_secs().min(28 * 86_400) as i64;
            let until_ts = Utc::now().timestamp() + secs;
            if let Ok(ts) = Timestamp::from_unix_timestamp(until_ts) {
                if member
                    .disable_communication_until_datetime(&ctx.http, ts)
                    .await
                    .is_ok()
                {
                    return Some(format!(
                        "{} timed out automatically for {}.",
                        msg.author.name,
                        humantime::format_duration(Duration::from_secs(secs as u64))
                    ));
                }
            }
        }
        PunishKind::Kick => {
            if member.kick_with_reason(&ctx.http, "Auto Mod").await.is_ok() {
                return Some(format!("{} kicked automatically.", msg.author.name));
            }
        }
        PunishKind::Ban => {
            let days = (longest_dur.as_secs() / 86_400).min(7) as u8;
            if member
                .ban_with_reason(&ctx.http, days, "Auto Mod")
                .await
                .is_ok()
            {
                return Some(format!(
                    "{} banned automatically (purged {days} day(s) of messages).",
                    msg.author.name
                ));
            }
        }
    }

    warn!("Auto-punish failed for user {}", msg.author.id);
    None
}

pub async fn handle_button(
    ctx: &serenity::Context,
    component: &ComponentInteraction,
    state: &AppState,
) -> Result<(), Error> {
    let parts: Vec<&str> = component.data.custom_id.split('-').collect();
    let Some(action) = parts.first().copied() else {
        return Ok(());
    };
    if !matches!(action, "deleteMessage" | "timeout" | "kick" | "ban") {
        return Ok(());
    }

    component
        .create_response(
            &ctx.http,
            CreateInteractionResponse::Defer(
                CreateInteractionResponseMessage::new().ephemeral(true),
            ),
        )
        .await?;

    let Some(guild_id) = component.guild_id else {
        return Ok(());
    };
    let Some(invoker_member) = &component.member else {
        return Ok(());
    };

    let cfg = &state.config.moderation;
    let is_config_admin = cfg.admin_users.contains(&component.user.id.get())
        || invoker_member
            .roles
            .iter()
            .any(|r| cfg.admin_roles.contains(&r.get()));
    let perms = invoker_member.permissions.unwrap_or(Permissions::empty());

    match action {
        "deleteMessage" if parts.len() == 3 => {
            if !is_config_admin && !perms.contains(Permissions::MANAGE_MESSAGES) {
                component
                    .edit_response(
                        &ctx.http,
                        EditInteractionResponse::new()
                            .content("You don't have permission to delete this message."),
                    )
                    .await?;
                return Ok(());
            }

            let channel_id = ChannelId::new(parts[1].parse::<u64>()?);
            let message_id = MessageId::new(parts[2].parse::<u64>()?);

            match channel_id.delete_message(&ctx.http, message_id).await {
                Ok(()) => {
                    append_log_field(
                        ctx,
                        component,
                        "Message Action",
                        format!("Message deleted by <@{}> (`{}`)", component.user.id, component.user.id),
                    )
                    .await;
                    component
                        .edit_response(
                            &ctx.http,
                            EditInteractionResponse::new()
                                .content("The flagged message has been deleted."),
                        )
                        .await?;
                }
                Err(err) => {
                    component
                        .edit_response(
                            &ctx.http,
                            EditInteractionResponse::new()
                                .content(format!("Could not delete message: {err}")),
                        )
                        .await?;
                }
            }
        }
        "timeout" if parts.len() == 2 => {
            if !is_config_admin && !perms.contains(Permissions::MODERATE_MEMBERS) {
                component
                    .edit_response(
                        &ctx.http,
                        EditInteractionResponse::new()
                            .content("You don't have permission to timeout members."),
                    )
                    .await?;
                return Ok(());
            }

            let target_id = UserId::new(parts[1].parse::<u64>()?);
            let Ok(mut target) = guild_id.member(&ctx.http, target_id).await else {
                component
                    .edit_response(
                        &ctx.http,
                        EditInteractionResponse::new().content("This user is no longer in the server."),
                    )
                    .await?;
                return Ok(());
            };

            let row1 = CreateActionRow::Buttons(vec![
                CreateButton::new("60s").label("60 Seconds").style(ButtonStyle::Danger),
                CreateButton::new("5m").label("5 Mins").style(ButtonStyle::Danger),
                CreateButton::new("10m").label("10 Mins").style(ButtonStyle::Danger),
                CreateButton::new("1h").label("1 Hour").style(ButtonStyle::Danger),
            ]);
            let row2 = CreateActionRow::Buttons(vec![
                CreateButton::new("1d").label("1 Day").style(ButtonStyle::Danger),
                CreateButton::new("3d").label("3 Days").style(ButtonStyle::Danger),
                CreateButton::new("7d").label("1 Week").style(ButtonStyle::Danger),
                CreateButton::new("cancel").label("Cancel").style(ButtonStyle::Secondary),
            ]);

            component
                .edit_response(
                    &ctx.http,
                    EditInteractionResponse::new()
                        .content(format!(
                            "Select timeout duration for <@{}> ({}):",
                            target_id, target.user.name
                        ))
                        .components(vec![row1, row2]),
                )
                .await?;

            let reply = component.get_response(&ctx.http).await?;
            let choice = ComponentInteractionCollector::new(ctx)
                .message_id(reply.id)
                .author_id(component.user.id)
                .timeout(Duration::from_secs(60))
                .await;

            match choice {
                Some(press) => {
                    let _ = press
                        .create_response(&ctx.http, CreateInteractionResponse::Acknowledge)
                        .await;
                    if press.data.custom_id == "cancel" {
                        let _ = component.delete_response(&ctx.http).await;
                    } else if let Ok(dur) = humantime::parse_duration(&press.data.custom_id) {
                        let until_ts = Utc::now().timestamp() + dur.as_secs() as i64;
                        let ts = Timestamp::from_unix_timestamp(until_ts)?;
                        match target
                            .disable_communication_until_datetime(&ctx.http, ts)
                            .await
                        {
                            Ok(()) => {
                                let label = humantime::format_duration(dur);
                                append_log_field(
                                    ctx,
                                    component,
                                    "Punish Action",
                                    format!(
                                        "{} timed out by <@{}> (`{}`) for {label}.",
                                        target.user.name, component.user.id, component.user.id
                                    ),
                                )
                                .await;
                                component
                                    .edit_response(
                                        &ctx.http,
                                        EditInteractionResponse::new()
                                            .content(format!(
                                                "{} has been timed out for {label}.",
                                                target.user.name
                                            ))
                                            .components(vec![]),
                                    )
                                    .await?;
                            }
                            Err(err) => {
                                component
                                    .edit_response(
                                        &ctx.http,
                                        EditInteractionResponse::new()
                                            .content(format!("Failed to timeout user: {err}"))
                                            .components(vec![]),
                                    )
                                    .await?;
                            }
                        }
                    }
                }
                None => {
                    let _ = component
                        .edit_response(
                            &ctx.http,
                            EditInteractionResponse::new()
                                .content("Selection timed out.")
                                .components(vec![]),
                        )
                        .await;
                }
            }
        }
        "kick" if parts.len() == 2 => {
            if !is_config_admin && !perms.contains(Permissions::KICK_MEMBERS) {
                component
                    .edit_response(
                        &ctx.http,
                        EditInteractionResponse::new()
                            .content("You don't have permission to kick members."),
                    )
                    .await?;
                return Ok(());
            }

            let target_id = UserId::new(parts[1].parse::<u64>()?);
            let Ok(target) = guild_id.member(&ctx.http, target_id).await else {
                component
                    .edit_response(
                        &ctx.http,
                        EditInteractionResponse::new().content("This user is no longer in the server."),
                    )
                    .await?;
                return Ok(());
            };

            let row = CreateActionRow::Buttons(vec![
                CreateButton::new("confirm")
                    .label(format!("Kick {}", target.user.name))
                    .style(ButtonStyle::Danger),
                CreateButton::new("cancel")
                    .label("Cancel")
                    .style(ButtonStyle::Secondary),
            ]);

            component
                .edit_response(
                    &ctx.http,
                    EditInteractionResponse::new()
                        .content(format!("Confirm kicking <@{}> ({})?", target_id, target.user.name))
                        .components(vec![row]),
                )
                .await?;

            let reply = component.get_response(&ctx.http).await?;
            if let Some(press) = ComponentInteractionCollector::new(ctx)
                .message_id(reply.id)
                .author_id(component.user.id)
                .timeout(Duration::from_secs(60))
                .await
            {
                let _ = press
                    .create_response(&ctx.http, CreateInteractionResponse::Acknowledge)
                    .await;
                if press.data.custom_id == "confirm" {
                    let reason = format!("Kicked by {}", component.user.name);
                    match target.kick_with_reason(&ctx.http, &reason).await {
                        Ok(()) => {
                            append_log_field(
                                ctx,
                                component,
                                "Punish Action",
                                format!(
                                    "{} kicked by <@{}> (`{}`).",
                                    target.user.name, component.user.id, component.user.id
                                ),
                            )
                            .await;
                            component
                                .edit_response(
                                    &ctx.http,
                                    EditInteractionResponse::new()
                                        .content(format!("{} has been kicked.", target.user.name))
                                        .components(vec![]),
                                )
                                .await?;
                        }
                        Err(err) => {
                            component
                                .edit_response(
                                    &ctx.http,
                                    EditInteractionResponse::new()
                                        .content(format!("Failed to kick user: {err}"))
                                        .components(vec![]),
                                )
                                .await?;
                        }
                    }
                } else {
                    let _ = component.delete_response(&ctx.http).await;
                }
            } else {
                let _ = component
                    .edit_response(
                        &ctx.http,
                        EditInteractionResponse::new()
                            .content("Confirmation timed out.")
                            .components(vec![]),
                    )
                    .await;
            }
        }
        "ban" if parts.len() == 2 => {
            if !is_config_admin && !perms.contains(Permissions::BAN_MEMBERS) {
                component
                    .edit_response(
                        &ctx.http,
                        EditInteractionResponse::new()
                            .content("You don't have permission to ban members."),
                    )
                    .await?;
                return Ok(());
            }

            let target_id = UserId::new(parts[1].parse::<u64>()?);
            let Ok(target) = guild_id.member(&ctx.http, target_id).await else {
                component
                    .edit_response(
                        &ctx.http,
                        EditInteractionResponse::new().content("This user is no longer in the server."),
                    )
                    .await?;
                return Ok(());
            };

            let row = CreateActionRow::Buttons(vec![
                CreateButton::new("0").label("Ban (Keep Msgs)").style(ButtonStyle::Danger),
                CreateButton::new("1").label("Ban (Purge 1d)").style(ButtonStyle::Danger),
                CreateButton::new("7").label("Ban (Purge 7d)").style(ButtonStyle::Danger),
                CreateButton::new("cancel").label("Cancel").style(ButtonStyle::Secondary),
            ]);

            component
                .edit_response(
                    &ctx.http,
                    EditInteractionResponse::new()
                        .content(format!("Confirm banning <@{}> ({})?", target_id, target.user.name))
                        .components(vec![row]),
                )
                .await?;

            let reply = component.get_response(&ctx.http).await?;
            if let Some(press) = ComponentInteractionCollector::new(ctx)
                .message_id(reply.id)
                .author_id(component.user.id)
                .timeout(Duration::from_secs(60))
                .await
            {
                let _ = press
                    .create_response(&ctx.http, CreateInteractionResponse::Acknowledge)
                    .await;
                if press.data.custom_id == "cancel" {
                    let _ = component.delete_response(&ctx.http).await;
                } else if let Ok(days) = press.data.custom_id.parse::<u8>() {
                    let reason = format!("Banned by {}", component.user.name);
                    match target.ban_with_reason(&ctx.http, days, &reason).await {
                        Ok(()) => {
                            append_log_field(
                                ctx,
                                component,
                                "Punish Action",
                                format!(
                                    "{} banned by <@{}> (`{}`) (purged {days}d).",
                                    target.user.name, component.user.id, component.user.id
                                ),
                            )
                            .await;
                            component
                                .edit_response(
                                    &ctx.http,
                                    EditInteractionResponse::new()
                                        .content(format!("{} has been banned.", target.user.name))
                                        .components(vec![]),
                                )
                                .await?;
                        }
                        Err(err) => {
                            component
                                .edit_response(
                                    &ctx.http,
                                    EditInteractionResponse::new()
                                        .content(format!("Failed to ban user: {err}"))
                                        .components(vec![]),
                                )
                                .await?;
                        }
                    }
                }
            } else {
                let _ = component
                    .edit_response(
                        &ctx.http,
                        EditInteractionResponse::new()
                            .content("Confirmation timed out.")
                            .components(vec![]),
                    )
                    .await;
            }
        }
        _ => {}
    }

    Ok(())
}

async fn append_log_field(
    ctx: &serenity::Context,
    component: &ComponentInteraction,
    name: &str,
    value: String,
) {
    if let Some(existing) = component.message.embeds.first() {
        let updated = CreateEmbed::from(existing.clone()).field(name, value, false);
        let mut msg = component.message.clone();
        let _ = msg.edit(&ctx.http, EditMessage::new().embed(updated)).await;
    }
}
