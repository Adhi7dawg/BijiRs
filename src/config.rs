use std::env;
use std::path::PathBuf;

#[derive(Debug, Clone)]
pub struct StickerConfig {
    #[allow(dead_code)]
    pub packname: String,
    #[allow(dead_code)]
    pub author: String,
}

#[derive(Debug, Clone)]
pub struct Config {
    pub bot_name: String,
    pub prefix: String,
    pub owner_number: String,
    pub session_db: PathBuf,
    pub pairing_phone: String,
    pub default_anti_link: bool,
    #[allow(dead_code)]
    pub sticker: StickerConfig,
    pub translate_endpoint: String,
}

impl Config {
    pub fn from_env() -> Self {
        let _ = dotenvy::dotenv();

        let session_db = env::var("SESSION_DB")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .map(PathBuf::from)
            .or_else(|| {
                env::var("SESSION_DIR")
                    .ok()
                    .filter(|s| !s.trim().is_empty())
                    .map(|dir| PathBuf::from(dir).join("bijibot.db"))
            })
            .unwrap_or_else(|| PathBuf::from("./sessions/bijibot.db"));

        Self {
            bot_name: "BijiBot".to_string(),
            prefix: "biji".to_string(),
            owner_number: env::var("OWNER_NUMBER").unwrap_or_default(),
            session_db,
            pairing_phone: env::var("BOT_PHONE").unwrap_or_default(),
            default_anti_link: true,
            sticker: StickerConfig {
                packname: env::var("STICKER_PACK").unwrap_or_else(|_| "BijiBot".to_string()),
                author: env::var("STICKER_AUTHOR").unwrap_or_else(|_| "Multi-Device".to_string()),
            },
            translate_endpoint: env::var("TRANSLATE_ENDPOINT")
                .ok()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| {
                    "https://translate.googleapis.com/translate_a/single".to_string()
                }),
        }
    }
}
