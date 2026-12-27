use anyhow::{Context, Result, anyhow};
use reqwest::header::{ACCEPT, USER_AGENT};
use serde_json::Value;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::process::Command;
use tokio::sync::Mutex;
use tokio::time::{sleep, timeout};
use url::Url;

const MAX_FILE_BYTES: u64 = 45 * 1024 * 1024; // Batas aman kirim media WA (~45 MB)
const MB_USER_AGENT: &str = "BijiBot/1.1 (local-whatsapp-bot)";

#[derive(Debug, Clone)]
pub struct AlbumInfo {
    pub title: String,
    pub artist: String,
    pub kind: String,
    pub first_release_date: String,
    pub track_count: Option<u64>,
    pub url: String,
}

#[derive(Debug, Clone)]
pub struct YouTubeResult {
    pub title: String,
    pub url: String,
    pub duration: String,
    pub channel: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DownloadedKind {
    Audio,
    Video,
}

#[derive(Debug, Clone)]
pub struct DownloadedFile {
    pub bytes: Vec<u8>,
    #[allow(dead_code)]
    pub file_name: String,
    pub kind: DownloadedKind,
    pub mimetype: String,
}

pub struct Providers {
    http: reqwest::Client,
    translate_endpoint: String,
    last_mb_request: Arc<Mutex<Option<Instant>>>,
}

impl Providers {
    pub fn new(translate_endpoint: String) -> Self {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(30))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());
        Self {
            http,
            translate_endpoint,
            last_mb_request: Arc::new(Mutex::new(None)),
        }
    }

    pub async fn translate_text(&self, target_lang: &str, text: &str) -> Result<String> {
        let mut url = Url::parse(&self.translate_endpoint)
            .context("TRANSLATE_ENDPOINT tidak valid")?;
        url.query_pairs_mut()
            .append_pair("client", "gtx")
            .append_pair("sl", "auto")
            .append_pair("tl", target_lang)
            .append_pair("dt", "t")
            .append_pair("q", text);

        let res = self.http.get(url).send().await?;
        let status = res.status();
        if !status.is_success() {
            return Err(anyhow!("Translate request failed ({})", status.as_u16()));
        }

        let data: Value = res.json().await?;
        if let Some(parts) = data.get(0).and_then(Value::as_array) {
            let out: String = parts
                .iter()
                .filter_map(|p| p.get(0).and_then(Value::as_str))
                .collect();
            return Ok(out.trim().to_string());
        }
        if let Some(translated) = data.get("translatedText").and_then(Value::as_str) {
            return Ok(translated.trim().to_string());
        }
        Err(anyhow!("Format respons translate tidak dikenali."))
    }

    pub async fn shorten_url(&self, raw_url: &str) -> Result<String> {
        let parsed = validate_http_url(raw_url)?;
        let mut api_url = Url::parse("https://tinyurl.com/api-create.php")?;
        api_url
            .query_pairs_mut()
            .append_pair("url", parsed.as_str());

        let res = self.http.get(api_url).send().await?;
        let status = res.status();
        if !status.is_success() {
            return Err(anyhow!("Shortener gagal ({})", status.as_u16()));
        }
        Ok(res.text().await?.trim().to_string())
    }

    async fn fetch_musicbrainz(&self, url: Url) -> Result<Value> {
        let res = {
            let mut last = self.last_mb_request.lock().await;
            if let Some(prev) = *last {
                let elapsed = prev.elapsed();
                if elapsed < Duration::from_secs(1) {
                    sleep(Duration::from_secs(1) - elapsed).await;
                }
            }
            *last = Some(Instant::now());
            self.http
                .get(url)
                .header(USER_AGENT, MB_USER_AGENT)
                .header(ACCEPT, "application/json")
                .send()
                .await?
        };
        let status = res.status();
        if !status.is_success() {
            return Err(anyhow!("MusicBrainz gagal ({})", status.as_u16()));
        }
        Ok(res.json().await?)
    }

    pub async fn search_album_musicbrainz(&self, query: &str) -> Result<Option<AlbumInfo>> {
        let normalized = query.trim();
        if normalized.is_empty() {
            return Err(anyhow!("Masukkan judul album yang ingin dicari."));
        }

        let mut url = Url::parse("https://musicbrainz.org/ws/2/release-group/")?;
        url.query_pairs_mut()
            .append_pair("query", normalized)
            .append_pair("fmt", "json")
            .append_pair("limit", "1");

        let data = self.fetch_musicbrainz(url).await?;
        let Some(rg) = data
            .get("release-groups")
            .and_then(Value::as_array)
            .and_then(|arr| arr.first())
        else {
            return Ok(None);
        };

        let title = rg
            .get("title")
            .and_then(Value::as_str)
            .unwrap_or("Unknown")
            .to_string();

        let artist: String = rg
            .get("artist-credit")
            .and_then(Value::as_array)
            .map(|credits| {
                credits
                    .iter()
                    .map(|c| {
                        let name = c
                            .get("name")
                            .and_then(Value::as_str)
                            .or_else(|| c.get("artist").and_then(|a| a.get("name")).and_then(Value::as_str))
                            .unwrap_or("");
                        let join = c.get("joinphrase").and_then(Value::as_str).unwrap_or("");
                        format!("{name}{join}")
                    })
                    .collect::<String>()
            })
            .unwrap_or_default();
        let artist = if artist.trim().is_empty() {
            "Unknown Artist".to_string()
        } else {
            artist.trim().to_string()
        };

        let mut track_count = None;
        if let Some(first_release_id) = rg
            .get("releases")
            .and_then(Value::as_array)
            .and_then(|arr| arr.first())
            .and_then(|r| r.get("id"))
            .and_then(Value::as_str)
        {
            let mut release_url = Url::parse(&format!(
                "https://musicbrainz.org/ws/2/release/{first_release_id}"
            ))?;
            release_url
                .query_pairs_mut()
                .append_pair("inc", "recordings")
                .append_pair("fmt", "json");
            let release = self.fetch_musicbrainz(release_url).await?;
            let count: u64 = release
                .get("media")
                .and_then(Value::as_array)
                .map(|media| {
                    media
                        .iter()
                        .filter_map(|m| m.get("track-count").and_then(Value::as_u64))
                        .sum()
                })
                .unwrap_or(0);
            if count > 0 {
                track_count = Some(count);
            }
        }

        let mbid = rg.get("id").and_then(Value::as_str).unwrap_or("");
        Ok(Some(AlbumInfo {
            title,
            artist,
            kind: rg
                .get("primary-type")
                .and_then(Value::as_str)
                .unwrap_or("Album")
                .to_string(),
            first_release_date: rg
                .get("first-release-date")
                .and_then(Value::as_str)
                .unwrap_or("-")
                .to_string(),
            track_count,
            url: format!("https://musicbrainz.org/release-group/{mbid}"),
        }))
    }

    pub async fn convert_with_markitdown(
        &self,
        url: Option<&str>,
        buffer: Option<&[u8]>,
        file_name: Option<&str>,
    ) -> Result<String> {
        if let Some(raw_url) = url {
            let parsed = validate_http_url(raw_url)?;
            let out = run_command_with_timeout(
                "markitdown",
                &[parsed.as_str()],
                Duration::from_secs(60),
            )
            .await
            .context("Gagal menjalankan markitdown. Pastikan terpasang di PATH.")?;
            return Ok(out.trim().to_string());
        }

        let Some(bytes) = buffer else {
            return Err(anyhow!("Tidak ada file atau URL untuk dikonversi."));
        };

        let dir = tempfile::Builder::new()
            .prefix("bijibot-md-")
            .tempdir()
            .context("Gagal membuat direktori sementara")?;
        let safe_name: String = file_name
            .unwrap_or("input.bin")
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-') {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        let in_path = dir.path().join(safe_name);
        tokio::fs::write(&in_path, bytes).await?;

        let path_str = in_path.to_string_lossy().into_owned();
        let out = run_command_with_timeout("markitdown", &[&path_str], Duration::from_secs(60))
            .await
            .context("Gagal menjalankan markitdown. Pastikan terpasang di PATH.")?;
        Ok(out.trim().to_string())
    }

    pub async fn search_youtube(&self, query: &str, limit: usize) -> Result<Vec<YouTubeResult>> {
        let target = format!("ytsearch{limit}:{query}");
        let out = run_command_with_timeout(
            "yt-dlp",
            &[&target, "--flat-playlist", "--dump-json", "--no-warnings", "--quiet"],
            Duration::from_secs(120),
        )
        .await
        .context("Gagal menjalankan yt-dlp. Pastikan yt-dlp terpasang di PATH.")?;

        let mut results = Vec::new();
        for line in out.lines().map(str::trim).filter(|l| !l.is_empty()) {
            let item: Value = serde_json::from_str(line)?;
            let url = match item.get("url").and_then(Value::as_str) {
                Some(u) if u.starts_with("http") => u.to_string(),
                _ => format!(
                    "https://www.youtube.com/watch?v={}",
                    item.get("id").and_then(Value::as_str).unwrap_or("")
                ),
            };
            let duration = item
                .get("duration_string")
                .and_then(Value::as_str)
                .map(ToString::to_string)
                .or_else(|| {
                    item.get("duration")
                        .and_then(Value::as_u64)
                        .map(|d| d.to_string())
                })
                .unwrap_or_else(|| "-".to_string());
            let channel = item
                .get("channel")
                .or_else(|| item.get("uploader"))
                .and_then(Value::as_str)
                .unwrap_or("-")
                .to_string();
            let title = item
                .get("title")
                .and_then(Value::as_str)
                .unwrap_or("Tanpa judul")
                .to_string();
            results.push(YouTubeResult {
                title,
                url,
                duration,
                channel,
            });
        }
        Ok(results)
    }

    pub async fn download_media(
        &self,
        platform: &str,
        url_or_query: &str,
        force_audio: bool,
    ) -> Result<DownloadedFile> {
        let dir = tempfile::Builder::new()
            .prefix("bijibot-dl-")
            .tempdir()
            .context("Gagal membuat direktori sementara")?;

        let target = if url_or_query.starts_with("http://") || url_or_query.starts_with("https://")
        {
            url_or_query.to_string()
        } else {
            format!("ytsearch1:{url_or_query}")
        };

        let want_audio = force_audio || matches!(platform, "ytmp3" | "play" | "soundcloud");
        let output_template = dir
            .path()
            .join("media.%(ext)s")
            .to_string_lossy()
            .into_owned();

        let mut args = vec![
            "--no-playlist".to_string(),
            "--no-warnings".to_string(),
            "--quiet".to_string(),
            "--max-filesize".to_string(),
            "45M".to_string(),
            "-o".to_string(),
            output_template,
        ];

        if want_audio {
            args.extend([
                "-f".to_string(),
                "bestaudio[ext=m4a]/bestaudio/best".to_string(),
                "-x".to_string(),
                "--audio-format".to_string(),
                "mp3".to_string(),
                "--audio-quality".to_string(),
                "128K".to_string(),
            ]);
        } else {
            // Prioritaskan mp4 ringan <=480p agar hemat CPU/RAM di perangkat kecil
            args.extend([
                "-f".to_string(),
                "best[ext=mp4][height<=480]/best[height<=480]/best[ext=mp4]/best".to_string(),
            ]);
        }

        let mut first_args = args.clone();
        first_args.push(target.clone());
        let first_refs: Vec<&str> = first_args.iter().map(String::as_str).collect();

        if let Err(err) =
            run_command_with_timeout("yt-dlp", &first_refs, Duration::from_secs(120)).await
        {
            let msg = err.to_string();
            let is_forbidden = msg.contains("403") || msg.to_ascii_lowercase().contains("forbidden");
            if !want_audio || !is_forbidden {
                return Err(err);
            }

            // Bersihkan file parsial sebelum mencoba fallback player_client
            clear_dir(dir.path()).await?;

            let mut retry_args = args;
            retry_args.extend([
                "--extractor-args".to_string(),
                "youtube:player_client=default,-android_sdkless".to_string(),
                target,
            ]);
            let retry_refs: Vec<&str> = retry_args.iter().map(String::as_str).collect();
            if let Err(retry_err) =
                run_command_with_timeout("yt-dlp", &retry_refs, Duration::from_secs(120)).await
            {
                let retry_msg = retry_err.to_string();
                if retry_msg.contains("403")
                    || retry_msg.to_ascii_lowercase().contains("forbidden")
                {
                    return Err(anyhow!(
                        "YouTube masih menolak unduhan audio (HTTP 403). Perbarui yt-dlp dengan: pip install -U \"yt-dlp[default]\", lalu restart bot."
                    ));
                }
                return Err(retry_err);
            }
        }

        let (bytes, file_name) = find_output_file(dir.path()).await?;
        Ok(DownloadedFile {
            bytes,
            file_name,
            kind: if want_audio {
                DownloadedKind::Audio
            } else {
                DownloadedKind::Video
            },
            mimetype: if want_audio {
                "audio/mpeg".to_string()
            } else {
                "video/mp4".to_string()
            },
        })
    }

    pub async fn search_web(&self, query: &str) -> Result<Value> {
        Err(anyhow!("Hubungkan provider Web search untuk: {query}"))
    }

    pub async fn search_images(&self, query: &str) -> Result<Value> {
        Err(anyhow!("Hubungkan provider Image search untuk: {query}"))
    }

    pub async fn search_ringtone(&self, query: &str) -> Result<Value> {
        Err(anyhow!(
            "Hubungkan provider Ringtone search untuk: {query}"
        ))
    }

    pub async fn search_sound_effect(&self, query: &str) -> Result<Value> {
        Err(anyhow!(
            "Hubungkan provider SFX/MyInstants untuk: {query}"
        ))
    }
}

fn validate_http_url(raw: &str) -> Result<Url> {
    let parsed = Url::parse(raw).map_err(|_| anyhow!("URL tidak valid. Sertakan http:// atau https://"))?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err(anyhow!("Hanya URL http/https yang didukung."));
    }
    Ok(parsed)
}

async fn run_command_with_timeout(program: &str, args: &[&str], limit: Duration) -> Result<String> {
    let output = timeout(limit, Command::new(program).args(args).output())
        .await
        .map_err(|_| anyhow!("{program} timeout setelah {} detik", limit.as_secs()))?
        .with_context(|| format!("Gagal menjalankan {program}"))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(anyhow!(
            "{program} gagal ({}): {}",
            output.status,
            stderr.trim()
        ));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

async fn clear_dir(dir: &Path) -> Result<()> {
    let mut entries = tokio::fs::read_dir(dir).await?;
    while let Some(entry) = entries.next_entry().await? {
        let path = entry.path();
        if path.is_dir() {
            tokio::fs::remove_dir_all(path).await?;
        } else {
            tokio::fs::remove_file(path).await?;
        }
    }
    Ok(())
}

async fn find_output_file(dir: &Path) -> Result<(Vec<u8>, String)> {
    let mut entries = tokio::fs::read_dir(dir).await?;
    let Some(entry) = entries.next_entry().await? else {
        return Err(anyhow!("File hasil unduhan tidak ditemukan."));
    };
    let meta = entry.metadata().await?;
    if meta.len() > MAX_FILE_BYTES {
        return Err(anyhow!(
            "Ukuran file terlalu besar (>45 MB). Coba durasi lebih pendek."
        ));
    }
    let file_name = entry.file_name().to_string_lossy().into_owned();
    let bytes = tokio::fs::read(entry.path()).await?;
    Ok((bytes, file_name))
}
