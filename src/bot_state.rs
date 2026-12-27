use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;
use std::sync::RwLock;
use whatsapp_rust::prelude::*;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PersistedBotState {
    #[serde(default = "default_true")]
    enabled: bool,
    #[serde(default)]
    disabled_groups: BTreeSet<String>,
}

fn default_true() -> bool {
    true
}

impl Default for PersistedBotState {
    fn default() -> Self {
        Self {
            enabled: true,
            disabled_groups: BTreeSet::new(),
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct BotStatus {
    pub global: bool,
    pub group: Option<bool>,
}

pub struct BotState {
    state_path: PathBuf,
    inner: RwLock<PersistedBotState>,
}

impl BotState {
    pub fn load_default() -> Self {
        let state_path = std::env::current_dir()
            .unwrap_or_else(|_| PathBuf::from("."))
            .join("data")
            .join("bot-state.json");

        let parsed = match fs::read_to_string(&state_path) {
            Ok(raw) => serde_json::from_str::<PersistedBotState>(&raw).unwrap_or_else(|err| {
                eprintln!("[BijiBot] Could not parse bot state: {err}");
                PersistedBotState::default()
            }),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => PersistedBotState::default(),
            Err(err) => {
                eprintln!("[BijiBot] Could not read bot state: {err}");
                PersistedBotState::default()
            }
        };

        Self {
            state_path,
            inner: RwLock::new(parsed),
        }
    }

    fn persist(&self, state: &PersistedBotState) {
        if let Some(parent) = self.state_path.parent()
            && let Err(err) = fs::create_dir_all(parent)
        {
            eprintln!("[BijiBot] Could not create state dir: {err}");
            return;
        }
        match serde_json::to_string_pretty(state) {
            Ok(json) => {
                if let Err(err) = fs::write(&self.state_path, format!("{json}\n")) {
                    eprintln!("[BijiBot] Could not persist bot state: {err}");
                }
            }
            Err(err) => eprintln!("[BijiBot] Could not serialize bot state: {err}"),
        }
    }

    pub fn is_bot_enabled_in(&self, from: &str) -> bool {
        let state = self.inner.read().unwrap_or_else(|e| e.into_inner());
        state.enabled && (!from.ends_with("@g.us") || !state.disabled_groups.contains(from))
    }

    pub fn set_global_enabled(&self, enabled: bool) {
        let mut state = self.inner.write().unwrap_or_else(|e| e.into_inner());
        state.enabled = enabled;
        self.persist(&state);
    }

    pub fn set_group_enabled(&self, from: &str, enabled: bool) {
        let mut state = self.inner.write().unwrap_or_else(|e| e.into_inner());
        if enabled {
            state.disabled_groups.remove(from);
        } else {
            state.disabled_groups.insert(from.to_string());
        }
        self.persist(&state);
    }

    pub fn get_state(&self, from: &str) -> BotStatus {
        let state = self.inner.read().unwrap_or_else(|e| e.into_inner());
        let group = from
            .ends_with("@g.us")
            .then(|| !state.disabled_groups.contains(from));
        BotStatus {
            global: state.enabled,
            group,
        }
    }
}

pub fn digits_only(input: &str) -> String {
    input.chars().filter(|c| c.is_ascii_digit()).collect()
}

fn phone_number_from_jid(value: &str) -> String {
    if !value.contains("@s.whatsapp.net") {
        return String::new();
    }
    value
        .split('@')
        .next()
        .unwrap_or_default()
        .split(':')
        .next()
        .map(digits_only)
        .unwrap_or_default()
}

pub async fn is_owner_message(ctx: &MessageContext, owner_number: &str) -> bool {
    if ctx.info.source.is_from_me {
        return true;
    }

    let configured = digits_only(owner_number);
    if configured.is_empty() {
        return false;
    }

    let mut candidate_jids: Vec<Jid> = vec![
        ctx.info.source.sender.clone(),
        ctx.info.source.chat.clone(),
    ];
    if let Some(alt) = &ctx.info.source.sender_alt {
        candidate_jids.push(alt.clone());
    }
    if let Some(rec) = &ctx.info.source.recipient {
        candidate_jids.push(rec.clone());
    }
    if let Some(rec_alt) = &ctx.info.source.recipient_alt {
        candidate_jids.push(rec_alt.clone());
    }

    let mut candidate_strings: Vec<String> = candidate_jids.iter().map(ToString::to_string).collect();

    if let Some(info) = ctx.message.context_info() {
        if let Some(participant) = &info.participant {
            candidate_strings.push(participant.clone());
            if let Ok(parsed) = participant.parse::<Jid>() {
                candidate_jids.push(parsed);
            }
        }
        for mentioned in &info.mentioned_jid {
            candidate_strings.push(mentioned.clone());
            if let Ok(parsed) = mentioned.parse::<Jid>() {
                candidate_jids.push(parsed);
            }
        }
    }

    for jid in &candidate_jids {
        if jid.server.is_lid_family()
            && let Ok(Some(entry)) = ctx.client.get_lid_pn_entry(jid).await
        {
            candidate_strings.push(format!("{}@s.whatsapp.net", entry.phone_number));
        }
    }

    candidate_strings
        .iter()
        .any(|s| phone_number_from_jid(s) == configured)
}

pub async fn handle_bot_command(
    ctx: &MessageContext,
    bot_state: &BotState,
    from: &str,
    is_group: bool,
    args: &[&str],
) -> anyhow::Result<()> {
    let scope = args.first().map(|s| s.to_ascii_lowercase());
    let action = args.get(1).map(|s| s.to_ascii_lowercase());

    match (scope.as_deref(), action.as_deref()) {
        (Some("status"), None) => {
            let current = bot_state.get_state(from);
            let group_status = if is_group {
                format!(
                    "\nGrup ini: *{}* lurr😹",
                    if current.group.unwrap_or(true) {
                        "ON"
                    } else {
                        "OFF"
                    }
                )
            } else {
                String::new()
            };
            ctx.reply_quoting(format!(
                "Bot global: *{}*{group_status}",
                if current.global { "ON" } else { "OFF" }
            ))
            .await?;
        }
        (Some("group"), Some(act @ ("on" | "off"))) => {
            if !is_group {
                ctx.reply_quoting("Perintah ini hanya untuk grup.").await?;
                return Ok(());
            }
            bot_state.set_group_enabled(from, act == "on");
            ctx.reply_quoting(format!("Bot grup: *{}*.", act.to_ascii_uppercase()))
                .await?;
        }
        (Some(sc @ ("on" | "off")), None) => {
            bot_state.set_global_enabled(sc == "on");
            ctx.reply_quoting(format!("Bot global: *{}*.", sc.to_ascii_uppercase()))
                .await?;
        }
        _ => {
            ctx.reply_quoting("Format: biji bot on|off|status atau biji bot group on|off.")
                .await?;
        }
    }

    Ok(())
}
