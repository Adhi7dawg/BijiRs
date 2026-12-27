use anyhow::Result;
use whatsapp_rust::prelude::*;

use crate::media::{
    MediaKind, build_certificate_svg, build_status_video_916, download_media_from_msg, send_audio,
    send_document, send_image, send_sticker, send_video, sticker_to_image, sticker_to_video,
    to_sticker_webp,
};
use crate::providers::{DownloadedKind, Providers};

fn is_download_platform(cmd: &str) -> bool {
    matches!(
        cmd,
        "tiktok"
            | "ytmp4"
            | "ytmp3"
            | "ig"
            | "instagram"
            | "fb"
            | "facebook"
            | "twitter"
            | "x"
            | "spotify"
            | "joox"
            | "soundcloud"
    )
}

pub async fn handle_media_command(
    ctx: &MessageContext,
    providers: &Providers,
    command: &str,
    args: &[&str],
    text: &str,
) -> Result<()> {
    match command {
        "sticker" | "s" => {
            let Some(media) = download_media_from_msg(ctx, None).await? else {
                ctx.reply_quoting("Kirim atau reply gambar/video dengan .sticker")
                    .await?;
                return Ok(());
            };
            if !matches!(media.kind, MediaKind::Image | MediaKind::Video) {
                ctx.reply_quoting("Kirim atau reply gambar/video dengan .sticker")
                    .await?;
                return Ok(());
            }
            let webp = to_sticker_webp(&media.bytes, media.kind).await?;
            send_sticker(ctx, webp, media.kind == MediaKind::Video).await?;
        }
        "toimg" => {
            let Some(media) = download_media_from_msg(ctx, Some(MediaKind::Sticker)).await? else {
                ctx.reply_quoting("Reply stiker dengan .toimg").await?;
                return Ok(());
            };
            let png = sticker_to_image(&media.bytes).await?;
            send_image(ctx, png, "image/png", Some("Sticker -> Image😂")).await?;
        }
        "tovideo" => {
            let Some(media) = download_media_from_msg(ctx, Some(MediaKind::Sticker)).await? else {
                ctx.reply_quoting("Reply stiker dengan .tovideo😛").await?;
                return Ok(());
            };
            let mp4 = sticker_to_video(&media.bytes).await?;
            send_video(ctx, mp4, "video/mp4", Some("Sticker -> Video😹")).await?;
        }
        "translate" | "tr" => {
            let Some((&target_lang, rest)) = args.split_first() else {
                ctx.reply_quoting("Format: .tr <kode_bahasa> <teks>").await?;
                return Ok(());
            };
            let phrase = rest.join(" ");
            if phrase.is_empty() {
                ctx.reply_quoting("Format: .tr <kode_bahasa> <teks>").await?;
                return Ok(());
            }
            let out = providers.translate_text(target_lang, &phrase).await?;
            ctx.reply_quoting(out).await?;
        }
        "album" => {
            if text.is_empty() {
                ctx.reply_quoting("Format: biji album <judul> [artis]")
                    .await?;
                return Ok(());
            }
            let Some(info) = providers.search_album_musicbrainz(text).await? else {
                ctx.reply_quoting("Album tidak ditemukan di MusicBrainz.")
                    .await?;
                return Ok(());
            };
            let mut lines = vec![
                format!("*{}* — {}", info.title, info.artist),
                format!("Tipe: {}", info.kind),
                format!("Rilis awal: {}", info.first_release_date),
            ];
            if let Some(count) = info.track_count {
                lines.push(format!("Jumlah track: {count}"));
            }
            lines.push(format!("Info: {}", info.url));
            ctx.reply_quoting(lines.join("\n")).await?;
        }
        "md" | "markitdown" => {
            let url_arg = args
                .first()
                .map(|s| s.trim())
                .filter(|s| s.starts_with("http://") || s.starts_with("https://"));

            let md_text = if let Some(url) = url_arg {
                ctx.reply_quoting("Mengonversi URL ke Markdown...").await?;
                providers.convert_with_markitdown(Some(url), None, None).await?
            } else {
                let Some(media) = download_media_from_msg(ctx, Some(MediaKind::Document)).await?
                else {
                    ctx.reply_quoting(
                        "Format: reply dokumen (PDF/DOCX/XLSX/PPTX/HTML/CSV) dengan *biji md* atau *biji md <url>",
                    )
                    .await?;
                    return Ok(());
                };
                ctx.reply_quoting("Mengonversi dokumen ke Markdown...")
                    .await?;
                providers
                    .convert_with_markitdown(None, Some(&media.bytes), media.file_name.as_deref())
                    .await?
            };

            if md_text.is_empty() {
                ctx.reply_quoting("Hasil konversi kosong.").await?;
                return Ok(());
            }

            send_document(ctx, md_text.into_bytes(), "text/markdown", "converted.md").await?;
        }
        "cert" | "certificate" => {
            if text.is_empty() {
                ctx.reply_quoting("Format: .cert <Nama> | <Judul/Event>")
                    .await?;
                return Ok(());
            }
            let mut parts = text.split('|').map(str::trim);
            let name = parts.next().filter(|s| !s.is_empty()).unwrap_or("Recipient");
            let course = parts
                .next()
                .filter(|s| !s.is_empty())
                .unwrap_or("BijiBot Community Award");
            let svg = build_certificate_svg(name, course);
            send_document(ctx, svg, "image/svg+xml", &format!("{name}.svg")).await?;
        }
        "short" | "shorten" => {
            let url = args.first().map(|s| s.trim()).unwrap_or("");
            if url.is_empty() {
                ctx.reply_quoting("Format: biji short <url>").await?;
                return Ok(());
            }
            let short_url = providers.shorten_url(url).await?;
            ctx.reply_quoting(format!("Short link:\n{short_url}")).await?;
        }
        "yts" => {
            if text.is_empty() {
                ctx.reply_quoting("Format: .yts <kata kunci>").await?;
                return Ok(());
            }
            let results = providers.search_youtube(text, 5).await?;
            if results.is_empty() {
                ctx.reply_quoting("Tidak ada hasil ditemukan.").await?;
                return Ok(());
            }
            let list = results
                .iter()
                .enumerate()
                .map(|(i, r)| {
                    format!(
                        "{}. *{}*\n   {} ({})\n   {}",
                        i + 1,
                        r.title,
                        r.channel,
                        r.duration,
                        r.url
                    )
                })
                .collect::<Vec<_>>()
                .join("\n\n");
            ctx.reply_quoting(list).await?;
        }
        "play" => {
            if text.is_empty() {
                ctx.reply_quoting("Format: .play <judul lagu>").await?;
                return Ok(());
            }
            ctx.reply_quoting("Mencari & mengunduh audio...").await?;
            let media = providers.download_media("play", text, true).await?;
            send_audio(ctx, media.bytes, &media.mimetype).await?;
        }
        "statusvid" => {
            let Some(media) = download_media_from_msg(ctx, None).await? else {
                ctx.reply_quoting("Reply gambar/video lalu ketik biji statusvid [judul audio]")
                    .await?;
                return Ok(());
            };
            if !matches!(media.kind, MediaKind::Image | MediaKind::Video) {
                ctx.reply_quoting("Reply gambar/video lalu ketik biji statusvid [judul audio]")
                    .await?;
                return Ok(());
            }
            let audio_buf = if !text.is_empty() {
                let dl = providers.download_media("play", text, true).await?;
                Some(dl.bytes)
            } else {
                None
            };
            let mp4 =
                build_status_video_916(&media.bytes, media.kind, audio_buf.as_deref(), 5).await?;
            send_video(ctx, mp4, "video/mp4", Some("Siap upload ke Status WA (9:16)")).await?;
        }
        "sfx" => {
            if text.is_empty() {
                ctx.reply_quoting("Format: biji sfx <nama sound effect>")
                    .await?;
                return Ok(());
            }
            let res = providers.search_sound_effect(text).await?;
            ctx.reply_quoting(serde_json::to_string_pretty(&res)?)
                .await?;
        }
        "google" | "web" => {
            if text.is_empty() {
                ctx.reply_quoting("Format: .web <query>").await?;
                return Ok(());
            }
            let res = providers.search_web(text).await?;
            ctx.reply_quoting(serde_json::to_string_pretty(&res)?)
                .await?;
        }
        "gimage" | "img" => {
            if text.is_empty() {
                ctx.reply_quoting("Format: .img <query>").await?;
                return Ok(());
            }
            let res = providers.search_images(text).await?;
            ctx.reply_quoting(serde_json::to_string_pretty(&res)?)
                .await?;
        }
        "ringtone" => {
            if text.is_empty() {
                ctx.reply_quoting("Format: .ringtone <query>").await?;
                return Ok(());
            }
            let res = providers.search_ringtone(text).await?;
            ctx.reply_quoting(serde_json::to_string_pretty(&res)?)
                .await?;
        }
        other if is_download_platform(other) => {
            if text.is_empty() {
                ctx.reply_quoting(format!("Format: .{other} <url>")).await?;
                return Ok(());
            }
            if matches!(other, "spotify" | "joox") {
                ctx.reply_quoting(format!(
                    "{other} dilindungi DRM/auth, tidak didukung langsung oleh yt-dlp. Coba .play <judul lagu>."
                ))
                .await?;
                return Ok(());
            }
            ctx.reply_quoting(format!("Mengunduh dari {other}..."))
                .await?;
            let media = providers.download_media(other, text, false).await?;
            match media.kind {
                DownloadedKind::Audio => {
                    send_audio(ctx, media.bytes, &media.mimetype).await?;
                }
                DownloadedKind::Video => {
                    send_video(
                        ctx,
                        media.bytes,
                        &media.mimetype,
                        Some(&format!("Selesai ({other})")),
                    )
                    .await?;
                }
            }
        }
        _ => {}
    }

    Ok(())
}
