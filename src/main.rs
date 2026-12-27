mod bot_state;
mod commands;
mod config;
mod media;
mod providers;

use anyhow::{Context, Result};
use qrcode::QrCode;
use qrcode::render::unicode;
use std::sync::Arc;
use whatsapp_rust::pair_code::PairCodeOptions;
use whatsapp_rust::prelude::*;

use crate::bot_state::{BotState, digits_only, handle_bot_command, is_owner_message};
use crate::commands::admin::{GroupSettingsStore, enforce_anti_link, handle_admin_command, is_admin_command};
use crate::commands::media::handle_media_command;
use crate::commands::menu::handle_menu_command;
use crate::config::Config;
use crate::media::get_text_from_message;
use crate::providers::Providers;

#[derive(Clone)]
struct AppContext {
    config: Arc<Config>,
    bot_state: Arc<BotState>,
    group_settings: Arc<GroupSettingsStore>,
    providers: Arc<Providers>,
}

fn is_personal_bot_command(cmd: &str) -> bool {
    matches!(cmd, "jomok" | "suki" | "rongawi" | "pesnuk")
}

fn print_qr_to_terminal(code: &str) {
    match QrCode::new(code.as_bytes()) {
        Ok(qr) => {
            let rendered = qr
                .render::<unicode::Dense1x2>()
                .dark_color(unicode::Dense1x2::Light)
                .light_color(unicode::Dense1x2::Dark)
                .quiet_zone(true)
                .build();
            println!("{rendered}");
        }
        Err(_) => {
            println!("{code}");
        }
    }
}

async fn handle_incoming_message(ctx: MessageContext, app: AppContext) {
    let body = get_text_from_message(&ctx.message).trim().to_string();
    if body.is_empty() {
        return;
    }

    let from = ctx.info.source.chat.to_string();
    let is_group = ctx.info.source.is_group || from.ends_with("@g.us");
    let owner = is_owner_message(&ctx, &app.config.owner_number).await;

    let normalized_body = body.split_whitespace().collect::<Vec<_>>().join(" ");
    let prefix_lower = app.config.prefix.to_ascii_lowercase();
    let is_prefixed = normalized_body
        .to_ascii_lowercase()
        .starts_with(&prefix_lower);
    let without_prefix = if is_prefixed {
        normalized_body[app.config.prefix.len()..].trim()
    } else {
        ""
    };

    let mut parts = without_prefix.split_whitespace();
    let command = parts.next().unwrap_or("").to_ascii_lowercase();
    let args: Vec<&str> = parts.collect();

    if ctx.info.source.is_from_me
        && !(owner
            && is_prefixed
            && (command == "bot" || command == "grup" || is_personal_bot_command(&command)))
    {
        return;
    }

    if !owner && !app.bot_state.is_bot_enabled_in(&from) {
        return;
    }

    if owner
        && is_prefixed
        && command == "grup"
        && args.len() == 1
        && matches!(args[0].to_ascii_lowercase().as_str(), "jomok" | "suki" | "news")
    {
        let action = args[0].to_ascii_lowercase();
        if !is_group {
            let _ = ctx.reply_quoting("Perintah ini hanya untuk grup.").await;
            return;
        }
        if action != "news" {
            app.bot_state.set_group_enabled(&from, action == "jomok");
        }
        let enabled = app.bot_state.is_bot_enabled_in(&from);
        let _ = ctx
            .reply_quoting(format!(
                "Grup ini dikasai oleh {}",
                if enabled { "jomok" } else { "suki" }
            ))
            .await;
        return;
    }

    if owner && is_prefixed && is_personal_bot_command(&command) && args.is_empty() {
        let enabled = if command == "jomok" || command == "suki" {
            let next = command == "jomok";
            app.bot_state.set_global_enabled(next);
            next
        } else {
            app.bot_state.is_bot_enabled_in(&from)
        };
        let _ = ctx
            .reply_quoting(format!(
                "Rongawi kini dikuasai oleh {}",
                if enabled { "jomok" } else { "suki" }
            ))
            .await;
        return;
    }

    if owner && is_prefixed && command == "bot" {
        if let Err(err) = handle_bot_command(&ctx, &app.bot_state, &from, is_group, &args).await {
            eprintln!("[{}] Error (.bot): {err}", app.config.bot_name);
            let _ = ctx.reply_quoting(format!("Error: {err}")).await;
        }
        return;
    }

    if is_group {
        match enforce_anti_link(
            &ctx,
            &app.group_settings,
            &from,
            &body,
            app.config.default_anti_link,
        )
        .await
        {
            Ok(true) => return,
            Ok(false) => {}
            Err(err) => {
                eprintln!("[{}] Error (anti-link): {err}", app.config.bot_name);
            }
        }
    }

    if !is_prefixed {
        return;
    }

    let text = args.join(" ");
    let result = if command == "menu" || command == "help" {
        handle_menu_command(&ctx, &app.config).await
    } else if is_admin_command(&command) {
        handle_admin_command(
            &ctx,
            &app.group_settings,
            &from,
            is_group,
            &command,
            &args,
            &text,
            app.config.default_anti_link,
        )
        .await
    } else {
        handle_media_command(&ctx, &app.providers, &command, &args, &text).await
    };

    if let Err(err) = result {
        eprintln!("[{}] Error (.{command}): {err}", app.config.bot_name);
        let _ = ctx.reply_quoting(format!("Error: {err}")).await;
    }
}

#[tokio::main]
async fn main() -> Result<()> {
    let config = Arc::new(Config::from_env());
    if let Some(parent) = config.session_db.parent()
        && !parent.as_os_str().is_empty()
    {
        tokio::fs::create_dir_all(parent)
            .await
            .context("Gagal membuat folder session DB")?;
    }

    let db_path = config.session_db.to_string_lossy().into_owned();
    let store = SqliteStore::open(&db_path)
        .await
        .with_context(|| format!("Gagal membuka SQLite session store: {db_path}"))?;

    let app = AppContext {
        providers: Arc::new(Providers::new(config.translate_endpoint.clone())),
        config: Arc::clone(&config),
        bot_state: Arc::new(BotState::load_default()),
        group_settings: Arc::new(GroupSettingsStore::default()),
    };

    let pairing_phone = digits_only(&config.pairing_phone);
    let use_pairing = !pairing_phone.is_empty();

    let bot_name_qr = config.bot_name.clone();
    let bot_name_pair = config.bot_name.clone();
    let bot_name_err = config.bot_name.clone();
    let bot_name_open = config.bot_name.clone();
    let bot_name_logout = config.bot_name.clone();
    let session_db_display = config.session_db.display().to_string();
    let pairing_phone_for_refresh = pairing_phone.clone();

    let mut builder = Bot::builder()
        .with_backend(store)
        .on_qr_code(move |code, _timeout| {
            let bot_name = bot_name_qr.clone();
            async move {
                if !use_pairing {
                    println!("[{bot_name}] Scan QR di Linked Devices:");
                    print_qr_to_terminal(&code);
                }
            }
        })
        .on_pair_code(move |code, _timeout| {
            let bot_name = bot_name_pair.clone();
            async move {
                println!("[{bot_name}] Pairing code: {code}");
            }
        })
        .on_pair_code_error(move |err, _client| {
            let bot_name = bot_name_err.clone();
            async move {
                eprintln!("[{bot_name}] Pairing code error: {err:?}");
            }
        })
        .on_pair_code_refresh(move |_force_manual, client| {
            let phone = pairing_phone_for_refresh.clone();
            async move {
                if !phone.is_empty() {
                    let _ = client
                        .pair_with_code(PairCodeOptions {
                            phone_number: phone,
                            ..Default::default()
                        })
                        .await;
                }
            }
        })
        .on_connected(move |_client| {
            let bot_name = bot_name_open.clone();
            async move {
                println!("[{bot_name}] Aktif lurr😹😹");
            }
        })
        .on_logged_out(move |_info| {
            let bot_name = bot_name_logout.clone();
            let db = session_db_display.clone();
            async move {
                println!("[{bot_name}] Session logged out. Hapus {db} lalu link ulang.");
            }
        })
        .on_message(move |ctx| {
            let app = app.clone();
            handle_incoming_message(ctx, app)
        });

    if use_pairing {
        builder = builder.with_pair_code(PairCodeOptions {
            phone_number: pairing_phone,
            ..Default::default()
        });
    }

    let bot = builder.build().await.context("Gagal membangun bot")?;
    let outcome = bot.run().await;
    println!("[{}] Berhenti ({outcome:?})", config.bot_name);

    Ok(())
}
