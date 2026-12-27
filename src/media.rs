use anyhow::{Context, Result, anyhow};
use std::path::Path;
use tokio::process::Command;
use whatsapp_rust::download::{DownloadLimits, MediaType};
use whatsapp_rust::prelude::*;
use whatsapp_rust::upload::UploadOptions;
use whatsapp_rust::waproto::whatsapp as wa;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaKind {
    Image,
    Video,
    Sticker,
    Audio,
    Document,
}

#[derive(Debug, Clone)]
pub struct DownloadedMedia {
    pub bytes: Vec<u8>,
    pub kind: MediaKind,
    pub file_name: Option<String>,
    #[allow(dead_code)]
    pub is_animated: bool,
}

/// Unwrap ephemeral/view-once message envelopes using wacore's helper.
pub fn unwrap_message(msg: &wa::Message) -> &wa::Message {
    msg.get_base_message()
}

/// Extract text or media caption from a WhatsApp message.
pub fn get_text_from_message(msg: &wa::Message) -> String {
    let m = unwrap_message(msg);
    if let Some(text) = &m.conversation {
        return text.clone();
    }
    if let Some(ext) = m.extended_text_message.as_option()
        && let Some(text) = &ext.text
    {
        return text.clone();
    }
    if let Some(img) = m.image_message.as_option()
        && let Some(caption) = &img.caption
    {
        return caption.clone();
    }
    if let Some(vid) = m.video_message.as_option()
        && let Some(caption) = &vid.caption
    {
        return caption.clone();
    }
    String::new()
}

/// Download media from the message itself or from its quoted message.
pub async fn download_media_from_msg(
    ctx: &MessageContext,
    preferred: Option<MediaKind>,
) -> Result<Option<DownloadedMedia>> {
    let base = unwrap_message(&ctx.message);
    let target = base
        .context_info()
        .and_then(|c| c.quoted_message.as_option())
        .map(unwrap_message)
        .unwrap_or(base);

    let limits = DownloadLimits::default();

    let matches = |kind: MediaKind| preferred.is_none() || preferred == Some(kind);

    if matches(MediaKind::Image)
        && let Some(img) = target.image_message.as_option()
    {
        let bytes = ctx
            .client
            .download(img, limits)
            .await
            .map_err(|e| anyhow!("Gagal mengunduh gambar: {e}"))?;
        return Ok(Some(DownloadedMedia {
            bytes,
            kind: MediaKind::Image,
            file_name: None,
            is_animated: false,
        }));
    }

    if matches(MediaKind::Video)
        && let Some(vid) = target.video_message.as_option()
    {
        let bytes = ctx
            .client
            .download(vid, limits)
            .await
            .map_err(|e| anyhow!("Gagal mengunduh video: {e}"))?;
        return Ok(Some(DownloadedMedia {
            bytes,
            kind: MediaKind::Video,
            file_name: None,
            is_animated: false,
        }));
    }

    if matches(MediaKind::Sticker)
        && let Some(stk) = target.sticker_message.as_option()
    {
        let bytes = ctx
            .client
            .download(stk, limits)
            .await
            .map_err(|e| anyhow!("Gagal mengunduh stiker: {e}"))?;
        return Ok(Some(DownloadedMedia {
            bytes,
            kind: MediaKind::Sticker,
            file_name: None,
            is_animated: stk.is_animated.unwrap_or(false),
        }));
    }

    if matches(MediaKind::Audio)
        && let Some(aud) = target.audio_message.as_option()
    {
        let bytes = ctx
            .client
            .download(aud, limits)
            .await
            .map_err(|e| anyhow!("Gagal mengunduh audio: {e}"))?;
        return Ok(Some(DownloadedMedia {
            bytes,
            kind: MediaKind::Audio,
            file_name: None,
            is_animated: false,
        }));
    }

    if matches(MediaKind::Document)
        && let Some(doc) = target.document_message.as_option()
    {
        let bytes = ctx
            .client
            .download(doc, limits)
            .await
            .map_err(|e| anyhow!("Gagal mengunduh dokumen: {e}"))?;
        return Ok(Some(DownloadedMedia {
            bytes,
            kind: MediaKind::Document,
            file_name: doc.file_name.clone(),
            is_animated: false,
        }));
    }

    Ok(None)
}

async fn run_ffmpeg(args: &[&str]) -> Result<()> {
    let output = Command::new("ffmpeg")
        .args(args)
        .output()
        .await
        .context("Gagal menjalankan ffmpeg. Pastikan ffmpeg terpasang di PATH.")?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(anyhow!("ffmpeg gagal ({}): {}", output.status, stderr.trim()));
    }
    Ok(())
}

async fn with_temp_conversion(
    input_ext: &str,
    output_ext: &str,
    input: &[u8],
    build_args: impl FnOnce(&Path, &Path) -> Vec<String>,
) -> Result<Vec<u8>> {
    let dir = tempfile::Builder::new()
        .prefix("bijibot-")
        .tempdir()
        .context("Gagal membuat direktori sementara")?;
    let in_path = dir.path().join(format!("in.{input_ext}"));
    let out_path = dir.path().join(format!("out.{output_ext}"));

    tokio::fs::write(&in_path, input).await?;
    let args = build_args(&in_path, &out_path);
    let arg_refs: Vec<&str> = args.iter().map(String::as_str).collect();
    run_ffmpeg(&arg_refs).await?;
    let out = tokio::fs::read(&out_path).await?;
    Ok(out)
}

pub async fn to_sticker_webp(buffer: &[u8], kind: MediaKind) -> Result<Vec<u8>> {
    let is_video = kind == MediaKind::Video;
    let in_ext = if is_video { "mp4" } else { "jpg" };

    with_temp_conversion(in_ext, "webp", buffer, |in_path, out_path| {
        let mut args = vec![
            "-y".to_string(),
            "-i".to_string(),
            in_path.to_string_lossy().into_owned(),
        ];
        if is_video {
            args.push("-t".to_string());
            args.push("8".to_string());
        }
        args.extend([
            "-vf".to_string(),
            "fps=12,scale=512:512:force_original_aspect_ratio=decrease,pad=512:512:-1:-1:color=0x00000000".to_string(),
            "-vcodec".to_string(),
            "libwebp".to_string(),
        ]);
        if is_video {
            args.extend([
                "-loop".to_string(),
                "0".to_string(),
                "-preset".to_string(),
                "default".to_string(),
                "-an".to_string(),
                "-vsync".to_string(),
                "0".to_string(),
            ]);
        }
        args.push(out_path.to_string_lossy().into_owned());
        args
    })
    .await
}

pub async fn sticker_to_image(webp_buffer: &[u8]) -> Result<Vec<u8>> {
    with_temp_conversion("webp", "png", webp_buffer, |in_path, out_path| {
        vec![
            "-y".to_string(),
            "-i".to_string(),
            in_path.to_string_lossy().into_owned(),
            out_path.to_string_lossy().into_owned(),
        ]
    })
    .await
}

pub async fn sticker_to_video(webp_buffer: &[u8]) -> Result<Vec<u8>> {
    with_temp_conversion("webp", "mp4", webp_buffer, |in_path, out_path| {
        vec![
            "-y".to_string(),
            "-i".to_string(),
            in_path.to_string_lossy().into_owned(),
            "-movflags".to_string(),
            "faststart".to_string(),
            "-pix_fmt".to_string(),
            "yuv420p".to_string(),
            "-vf".to_string(),
            "scale=trunc(iw/2)*2:trunc(ih/2)*2".to_string(),
            out_path.to_string_lossy().into_owned(),
        ]
    })
    .await
}

pub fn build_certificate_svg(recipient: &str, course: &str) -> Vec<u8> {
    let sanitize = |s: &str| {
        s.chars()
            .filter(|c| !matches!(c, '<' | '>' | '&' | '"'))
            .collect::<String>()
    };
    let safe_recipient = sanitize(recipient);
    let safe_course = sanitize(course);
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="1200" height="800" viewBox="0 0 1200 800">
  <rect width="1200" height="800" fill="#faf7f0"/><rect x="40" y="40" width="1120" height="720" fill="none" stroke="#1f3a52" stroke-width="8"/>
  <text x="600" y="180" text-anchor="middle" font-size="54" font-family="Georgia, serif" fill="#1f3a52">CERTIFICATE OF ACHIEVEMENT</text>
  <text x="600" y="300" text-anchor="middle" font-size="28" font-family="Arial, sans-serif" fill="#555">Presented to</text>
  <text x="600" y="410" text-anchor="middle" font-size="64" font-family="Georgia, serif" fill="#111">{safe_recipient}</text>
  <text x="600" y="520" text-anchor="middle" font-size="28" font-family="Arial, sans-serif" fill="#333">{safe_course}</text>
  <text x="600" y="670" text-anchor="middle" font-size="22" font-family="Arial, sans-serif" fill="#777">Issued by BijiBot</text>
</svg>"##
    )
    .into_bytes()
}

pub async fn build_status_video_916(
    media_buffer: &[u8],
    kind: MediaKind,
    audio_buffer: Option<&[u8]>,
    duration_sec: u32,
) -> Result<Vec<u8>> {
    let dir = tempfile::Builder::new()
        .prefix("bijibot-st-")
        .tempdir()
        .context("Gagal membuat direktori sementara")?;
    let v_in = dir
        .path()
        .join(if kind == MediaKind::Video {
            "in.mp4"
        } else {
            "in.jpg"
        });
    let a_in = dir.path().join("audio.mp3");
    let out = dir.path().join("status.mp4");

    tokio::fs::write(&v_in, media_buffer).await?;
    if let Some(audio) = audio_buffer {
        tokio::fs::write(&a_in, audio).await?;
    }

    let mut args = vec!["-y".to_string()];
    if kind == MediaKind::Image {
        args.push("-loop".to_string());
        args.push("1".to_string());
    }
    args.push("-i".to_string());
    args.push(v_in.to_string_lossy().into_owned());
    if audio_buffer.is_some() {
        args.push("-i".to_string());
        args.push(a_in.to_string_lossy().into_owned());
    }
    args.extend([
        "-t".to_string(),
        duration_sec.to_string(),
        "-vf".to_string(),
        "scale=720:1280:force_original_aspect_ratio=decrease,pad=720:1280:-1:-1:color=black"
            .to_string(),
        "-c:v".to_string(),
        "libx264".to_string(),
        "-preset".to_string(),
        "ultrafast".to_string(),
        "-pix_fmt".to_string(),
        "yuv420p".to_string(),
    ]);
    if audio_buffer.is_some() {
        args.extend([
            "-c:a".to_string(),
            "aac".to_string(),
            "-map".to_string(),
            "0:v:0".to_string(),
            "-map".to_string(),
            "1:a:0".to_string(),
        ]);
    } else {
        args.push("-an".to_string());
    }
    args.extend([
        "-movflags".to_string(),
        "+faststart".to_string(),
        out.to_string_lossy().into_owned(),
    ]);

    let arg_refs: Vec<&str> = args.iter().map(String::as_str).collect();
    run_ffmpeg(&arg_refs).await?;
    Ok(tokio::fs::read(&out).await?)
}

pub async fn send_image(
    ctx: &MessageContext,
    bytes: Vec<u8>,
    mimetype: &str,
    caption: Option<&str>,
) -> Result<()> {
    let upload = ctx
        .client
        .upload(bytes, MediaType::Image, UploadOptions::default())
        .await
        .map_err(|e| anyhow!("Upload gambar gagal: {e}"))?;
    let mut inner = wa::message::ImageMessage::default();
    inner.url = Some(upload.url);
    inner.direct_path = Some(upload.direct_path);
    inner.media_key = Some(upload.media_key.to_vec());
    inner.file_enc_sha256 = Some(upload.file_enc_sha256.to_vec());
    inner.file_sha256 = Some(upload.file_sha256.to_vec());
    inner.file_length = Some(upload.file_length);
    inner.media_key_timestamp = Some(upload.media_key_timestamp);
    inner.mimetype = Some(mimetype.to_string());
    inner.caption = caption.map(ToString::to_string);
    inner.context_info = whatsapp_rust::waproto::protobuf::MessageField::some(ctx.build_quote_context());

    let mut msg = wa::Message::default();
    msg.image_message = whatsapp_rust::waproto::protobuf::MessageField::some(inner);
    ctx.send_message(msg).await?;
    Ok(())
}

pub async fn send_video(
    ctx: &MessageContext,
    bytes: Vec<u8>,
    mimetype: &str,
    caption: Option<&str>,
) -> Result<()> {
    let upload = ctx
        .client
        .upload(bytes, MediaType::Video, UploadOptions::default())
        .await
        .map_err(|e| anyhow!("Upload video gagal: {e}"))?;
    let mut inner = wa::message::VideoMessage::default();
    inner.url = Some(upload.url);
    inner.direct_path = Some(upload.direct_path);
    inner.media_key = Some(upload.media_key.to_vec());
    inner.file_enc_sha256 = Some(upload.file_enc_sha256.to_vec());
    inner.file_sha256 = Some(upload.file_sha256.to_vec());
    inner.file_length = Some(upload.file_length);
    inner.media_key_timestamp = Some(upload.media_key_timestamp);
    inner.mimetype = Some(mimetype.to_string());
    inner.caption = caption.map(ToString::to_string);
    inner.context_info = whatsapp_rust::waproto::protobuf::MessageField::some(ctx.build_quote_context());

    let mut msg = wa::Message::default();
    msg.video_message = whatsapp_rust::waproto::protobuf::MessageField::some(inner);
    ctx.send_message(msg).await?;
    Ok(())
}

pub async fn send_sticker(ctx: &MessageContext, bytes: Vec<u8>, is_animated: bool) -> Result<()> {
    let upload = ctx
        .client
        .upload(bytes, MediaType::Sticker, UploadOptions::default())
        .await
        .map_err(|e| anyhow!("Upload stiker gagal: {e}"))?;
    let mut inner = wa::message::StickerMessage::default();
    inner.url = Some(upload.url);
    inner.direct_path = Some(upload.direct_path);
    inner.media_key = Some(upload.media_key.to_vec());
    inner.file_enc_sha256 = Some(upload.file_enc_sha256.to_vec());
    inner.file_sha256 = Some(upload.file_sha256.to_vec());
    inner.file_length = Some(upload.file_length);
    inner.media_key_timestamp = Some(upload.media_key_timestamp);
    inner.mimetype = Some("image/webp".to_string());
    inner.is_animated = Some(is_animated);
    inner.context_info = whatsapp_rust::waproto::protobuf::MessageField::some(ctx.build_quote_context());

    let mut msg = wa::Message::default();
    msg.sticker_message = whatsapp_rust::waproto::protobuf::MessageField::some(inner);
    ctx.send_message(msg).await?;
    Ok(())
}

pub async fn send_audio(
    ctx: &MessageContext,
    bytes: Vec<u8>,
    mimetype: &str,
) -> Result<()> {
    let upload = ctx
        .client
        .upload(bytes, MediaType::Audio, UploadOptions::default())
        .await
        .map_err(|e| anyhow!("Upload audio gagal: {e}"))?;
    let mut inner = wa::message::AudioMessage::default();
    inner.url = Some(upload.url);
    inner.direct_path = Some(upload.direct_path);
    inner.media_key = Some(upload.media_key.to_vec());
    inner.file_enc_sha256 = Some(upload.file_enc_sha256.to_vec());
    inner.file_sha256 = Some(upload.file_sha256.to_vec());
    inner.file_length = Some(upload.file_length);
    inner.media_key_timestamp = Some(upload.media_key_timestamp);
    inner.mimetype = Some(mimetype.to_string());
    inner.ptt = Some(false);
    inner.context_info = whatsapp_rust::waproto::protobuf::MessageField::some(ctx.build_quote_context());

    let mut msg = wa::Message::default();
    msg.audio_message = whatsapp_rust::waproto::protobuf::MessageField::some(inner);
    ctx.send_message(msg).await?;
    Ok(())
}

pub async fn send_document(
    ctx: &MessageContext,
    bytes: Vec<u8>,
    mimetype: &str,
    file_name: &str,
) -> Result<()> {
    let upload = ctx
        .client
        .upload(bytes, MediaType::Document, UploadOptions::default())
        .await
        .map_err(|e| anyhow!("Upload dokumen gagal: {e}"))?;
    let mut inner = wa::message::DocumentMessage::default();
    inner.url = Some(upload.url);
    inner.direct_path = Some(upload.direct_path);
    inner.media_key = Some(upload.media_key.to_vec());
    inner.file_enc_sha256 = Some(upload.file_enc_sha256.to_vec());
    inner.file_sha256 = Some(upload.file_sha256.to_vec());
    inner.file_length = Some(upload.file_length);
    inner.media_key_timestamp = Some(upload.media_key_timestamp);
    inner.mimetype = Some(mimetype.to_string());
    inner.file_name = Some(file_name.to_string());
    inner.title = Some(file_name.to_string());
    inner.context_info = whatsapp_rust::waproto::protobuf::MessageField::some(ctx.build_quote_context());

    let mut msg = wa::Message::default();
    msg.document_message = whatsapp_rust::waproto::protobuf::MessageField::some(inner);
    ctx.send_message(msg).await?;
    Ok(())
}
