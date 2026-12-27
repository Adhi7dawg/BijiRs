use anyhow::Result;
use whatsapp_rust::prelude::*;

use crate::config::Config;
use crate::media::send_image;

const IMMO_IMAGE: &[u8] = include_bytes!("../../assets/immo.jpeg");

pub fn build_menu_text(config: &Config) -> String {
    let p = &config.prefix;
    [
        "*BIJI BOT😹* (Rust Edition 🦀)".to_string(),
        format!("*{} MENU ya gaes ya😹*", config.bot_name),
        format!("Prefix: `{p}`"),
        "bot rada ga beres itu mas, buang aja😂".to_string(),
        String::new(),
        "*Admin Grup* (Khusus Admin & Bot Admin loh ya😹😹)".to_string(),
        format!("• {p}open / {p}groupopen"),
        format!("• {p}close / {p}groupclose"),
        format!("• {p}setname <nama> / {p}subject <nama>"),
        format!("• {p}setdesc <teks> / {p}desc <teks>"),
        format!("• {p}tagall <pesan> / {p}hidetag <pesan>"),
        format!("• {p}add <nomor>"),
        format!("• {p}kick <@user/nomor> / {p}remove"),
        format!("• {p}promote <@user>"),
        format!("• {p}demote <@user>"),
        format!("• {p}antilink on|off"),
        String::new(),
        "*Stiker & Konversi Media* kalo bikin stiker yang beres ya mas😂".to_string(),
        format!("• {p}sticker / {p}s (reply/kirim gambar/video)"),
        format!("• {p}toimg (reply stiker)"),
        format!("• {p}tovideo (reply stiker)"),
        format!("• {p}statusvid [judul audio] (reply gambar/video; video Status 9:16)"),
        format!("• {p}sfx <nama efek> (provider perlu dipasang)"),
        String::new(),
        "*Utilitas*".to_string(),
        format!("• {p}tr <kode_bahasa> <teks>"),
        format!("• {p}album <judul> [artis]"),
        format!("• {p}cert <Nama> | <Judul/Event>"),
        format!("• {p}short <url>"),
        format!("• {p}md <url> / reply dokumen (MarkItDown)"),
        String::new(),
        "*YouTube & Downloader*".to_string(),
        format!("• {p}yts <kata kunci>"),
        format!("• {p}play <judul lagu>"),
        format!("• {p}ytmp3 <url> | {p}ytmp4 <url>"),
        format!("• {p}tiktok <url> | {p}ig <url> | {p}fb <url>"),
        format!("• {p}twitter <url> / {p}x <url> | {p}soundcloud <url>"),
        format!("• {p}spotify / {p}joox (info saja, pakai {p}play)"),
        String::new(),
        "*Search Lainnya* (Perlu API)".to_string(),
        format!("• {p}web <query> | {p}img <query> | {p}ringtone <query>"),
    ]
    .join("\n")
}

pub async fn handle_menu_command(ctx: &MessageContext, config: &Config) -> Result<()> {
    send_image(
        ctx,
        IMMO_IMAGE.to_vec(),
        "image/jpeg",
        Some("Minimal Immortal bossg"),
    )
    .await?;
    ctx.reply_quoting(build_menu_text(config)).await?;
    Ok(())
}
