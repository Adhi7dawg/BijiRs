use anyhow::{Result, anyhow};
use regex::Regex;
use std::collections::HashMap;
use std::sync::{LazyLock, RwLock};
use whatsapp_rust::prelude::*;
use whatsapp_rust::send::RevokeType;
use whatsapp_rust::waproto::whatsapp as wa;
use whatsapp_rust::{GroupDescription, GroupParticipant, GroupSubject, PreviousDescription};

use crate::bot_state::digits_only;

static LINK_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)(https?://|chat\.whatsapp\.com/|t\.me/)").unwrap());

#[derive(Default)]
pub struct GroupSettingsStore {
    map: RwLock<HashMap<String, bool>>, // jid -> anti_link
}

impl GroupSettingsStore {
    pub fn get_anti_link(&self, jid: &str, default_anti_link: bool) -> bool {
        let map = self.map.read().unwrap_or_else(|e| e.into_inner());
        *map.get(jid).unwrap_or(&default_anti_link)
    }

    pub fn set_anti_link(&self, jid: &str, enabled: bool) {
        let mut map = self.map.write().unwrap_or_else(|e| e.into_inner());
        map.insert(jid.to_string(), enabled);
    }

    pub fn toggle_anti_link(&self, jid: &str, default_anti_link: bool) -> bool {
        let mut map = self.map.write().unwrap_or_else(|e| e.into_inner());
        let entry = map.entry(jid.to_string()).or_insert(default_anti_link);
        *entry = !*entry;
        *entry
    }
}

pub fn is_admin_command(cmd: &str) -> bool {
    matches!(
        cmd,
        "open"
            | "groupopen"
            | "close"
            | "groupclose"
            | "setname"
            | "subject"
            | "setdesc"
            | "desc"
            | "tagall"
            | "hidetag"
            | "add"
            | "kick"
            | "remove"
            | "promote"
            | "demote"
            | "antilink"
    )
}

fn jid_matches_participant(p: &GroupParticipant, candidate: &Jid) -> bool {
    let matches_user = |j: &Jid| j.user == candidate.user;
    matches_user(&p.jid)
        || p.phone_number.as_ref().is_some_and(matches_user)
        || p.lid.as_ref().is_some_and(matches_user)
}

fn extract_targets(ctx: &MessageContext, args: &[&str]) -> Vec<Jid> {
    if let Some(info) = ctx.message.context_info() {
        let mentioned: Vec<Jid> = info
            .mentioned_jid
            .iter()
            .filter_map(|s| s.parse::<Jid>().ok())
            .collect();
        if !mentioned.is_empty() {
            return mentioned;
        }
        if let Some(participant) = &info.participant
            && let Ok(jid) = participant.parse::<Jid>()
        {
            return vec![jid];
        }
    }

    args.iter()
        .map(|arg| digits_only(arg))
        .filter(|d| !d.is_empty())
        .map(Jid::pn)
        .collect()
}

async fn send_text_with_mentions(
    ctx: &MessageContext,
    text: impl Into<String>,
    mentions: Vec<String>,
) -> Result<()> {
    let mut context = wa::ContextInfo::default();
    context.mentioned_jid = mentions;
    ctx.send_message(wa::Message::text_with_context(text, context))
        .await?;
    Ok(())
}

pub async fn handle_admin_command(
    ctx: &MessageContext,
    settings: &GroupSettingsStore,
    from: &str,
    is_group: bool,
    command: &str,
    args: &[&str],
    text: &str,
    default_anti_link: bool,
) -> Result<()> {
    if !is_group {
        ctx.reply_quoting("Perintah ini hanya untuk grup.").await?;
        return Ok(());
    }

    let chat_jid = &ctx.info.source.chat;
    let meta = ctx
        .client
        .groups()
        .fetch_metadata(chat_jid)
        .await
        .map_err(|e| anyhow!("Gagal mengambil metadata grup: {e}"))?;

    let bot_pn = ctx.client.pn();
    let bot_lid = ctx.client.lid();
    let sender_jid = &ctx.info.source.sender;
    let sender_alt = ctx.info.source.sender_alt.as_ref();

    let is_bot_admin = meta.participants.iter().any(|p| {
        p.is_admin()
            && (bot_pn.as_ref().is_some_and(|j| jid_matches_participant(p, j))
                || bot_lid.as_ref().is_some_and(|j| jid_matches_participant(p, j)))
    });
    let is_sender_admin = meta.participants.iter().any(|p| {
        p.is_admin()
            && (jid_matches_participant(p, sender_jid)
                || sender_alt.is_some_and(|j| jid_matches_participant(p, j)))
    });

    if !is_sender_admin {
        ctx.reply_quoting("Hanya admin grup yang bisa memakai perintah ini.")
            .await?;
        return Ok(());
    }
    if !is_bot_admin {
        ctx.reply_quoting("Jadikan BijiBot sebagai admin dulu.")
            .await?;
        return Ok(());
    }

    let targets = extract_targets(ctx, args);
    let mention_strings: Vec<String> = targets.iter().map(ToString::to_string).collect();

    match command {
        "open" | "groupopen" => {
            ctx.client
                .groups()
                .set_announce(chat_jid.clone(), false)
                .await
                .map_err(|e| anyhow!("Gagal membuka grup: {e}"))?;
            ctx.reply("Grup dibuka.").await?;
        }
        "close" | "groupclose" => {
            ctx.client
                .groups()
                .set_announce(chat_jid.clone(), true)
                .await
                .map_err(|e| anyhow!("Gagal menutup grup: {e}"))?;
            ctx.reply("Grup ditutup (khusus admin).").await?;
        }
        "setname" | "subject" => {
            if text.is_empty() {
                ctx.reply("Format: .setname <nama baru>").await?;
                return Ok(());
            }
            let subject = GroupSubject::new(text)
                .map_err(|e| anyhow!("Nama grup tidak valid: {e}"))?;
            ctx.client
                .groups()
                .set_subject(chat_jid.clone(), subject)
                .await
                .map_err(|e| anyhow!("Gagal mengubah nama grup: {e}"))?;
            ctx.reply(format!("Nama grup diubah jadi: {text}")).await?;
        }
        "setdesc" | "desc" => {
            let desc = if text.is_empty() {
                None
            } else {
                Some(
                    GroupDescription::new(text)
                        .map_err(|e| anyhow!("Deskripsi grup tidak valid: {e}"))?,
                )
            };
            ctx.client
                .groups()
                .set_description(chat_jid.clone(), desc, PreviousDescription::Resolve)
                .await
                .map_err(|e| anyhow!("Gagal mengubah deskripsi grup: {e}"))?;
            ctx.reply("Deskripsi grup diperbarui.").await?;
        }
        "tagall" | "hidetag" => {
            let mentions: Vec<String> = meta
                .participants
                .iter()
                .map(|p| p.jid.to_string())
                .collect();
            let body = if text.is_empty() {
                "Perhatian semuanya!"
            } else {
                text
            };
            send_text_with_mentions(ctx, body, mentions).await?;
        }
        "add" => {
            if targets.is_empty() {
                ctx.reply("Sertakan nomor / reply / mention.").await?;
                return Ok(());
            }
            ctx.client
                .groups()
                .add_participants(chat_jid.clone(), &targets)
                .await
                .map_err(|e| anyhow!("Gagal menambah member: {e}"))?;
            send_text_with_mentions(ctx, "Permintaan tambah diproses.", mention_strings).await?;
        }
        "kick" | "remove" => {
            if targets.is_empty() {
                ctx.reply("Mention / reply / nomor untuk kick.").await?;
                return Ok(());
            }
            ctx.client
                .groups()
                .remove_participants(chat_jid.clone(), &targets)
                .await
                .map_err(|e| anyhow!("Gagal mengeluarkan member: {e}"))?;
            send_text_with_mentions(ctx, "Member dikeluarkan.", mention_strings).await?;
        }
        "promote" => {
            if targets.is_empty() {
                ctx.reply("Mention / reply untuk promote.").await?;
                return Ok(());
            }
            ctx.client
                .groups()
                .promote_participants(chat_jid.clone(), &targets)
                .await
                .map_err(|e| anyhow!("Gagal promote member: {e}"))?;
            send_text_with_mentions(ctx, "Dipromosikan jadi admin.", mention_strings).await?;
        }
        "demote" => {
            if targets.is_empty() {
                ctx.reply("Mention / reply untuk demote.").await?;
                return Ok(());
            }
            ctx.client
                .groups()
                .demote_participants(chat_jid.clone(), &targets)
                .await
                .map_err(|e| anyhow!("Gagal demote member: {e}"))?;
            send_text_with_mentions(ctx, "Diturunkan dari admin.", mention_strings).await?;
        }
        "antilink" => {
            let enabled = match args.first().copied() {
                Some("on") => {
                    settings.set_anti_link(from, true);
                    true
                }
                Some("off") => {
                    settings.set_anti_link(from, false);
                    false
                }
                _ => settings.toggle_anti_link(from, default_anti_link),
            };
            ctx.reply(format!("Anti-link: *{}*.", if enabled { "ON" } else { "OFF" }))
                .await?;
        }
        _ => {}
    }

    Ok(())
}

pub async fn enforce_anti_link(
    ctx: &MessageContext,
    settings: &GroupSettingsStore,
    from: &str,
    body: &str,
    default_anti_link: bool,
) -> Result<bool> {
    if !settings.get_anti_link(from, default_anti_link) {
        return Ok(false);
    }
    if !LINK_RE.is_match(body) {
        return Ok(false);
    }

    let chat_jid = &ctx.info.source.chat;
    let meta = ctx
        .client
        .groups()
        .fetch_metadata(chat_jid)
        .await
        .map_err(|e| anyhow!("Gagal mengambil metadata grup untuk anti-link: {e}"))?;

    let sender_jid = &ctx.info.source.sender;
    let sender_alt = ctx.info.source.sender_alt.as_ref();
    let is_sender_admin = meta.participants.iter().any(|p| {
        p.is_admin()
            && (jid_matches_participant(p, sender_jid)
                || sender_alt.is_some_and(|j| jid_matches_participant(p, j)))
    });
    if is_sender_admin {
        return Ok(false);
    }

    let revoke_type = if ctx.info.source.is_from_me {
        RevokeType::Sender
    } else {
        RevokeType::Admin {
            original_sender: sender_jid.clone(),
        }
    };
    ctx.revoke_message_raw(ctx.info.id.as_str(), revoke_type)
        .await?;

    let sender_user = sender_jid.user.as_str();
    send_text_with_mentions(
        ctx,
        format!("Link dilarang di grup ini, @{sender_user}."),
        vec![sender_jid.to_string()],
    )
    .await?;

    Ok(true)
}
