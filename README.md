# BijiBot — Rust Edition (`bijibot-rsedition`)

Rewrite penuh dari [`biji-bot`](https://github.com/Adhi7dawg/biji-bot) ke Rust menggunakan [`whatsapp-rust`](https://github.com/oxidezap/whatsapp-rust) (`v0.9`).

Bahasa: [Indonesia](README-ID.md) | **English**

## Fitur

- Auth multi-device via **QR terminal** atau **pairing code** (`BOT_PHONE`).
- Session persisten berbasis **SQLite** (`SqliteStore`, otomatis dibuat).
- State bot global/grup (`data/bot-state.json`) & pengecekan owner (mendukung PN & LID).
- Perintah owner: `biji bot on|off|status`, `biji bot group on|off`, `biji jomok`, `biji suki`, `biji rongawi`, `biji pesnuk`, `biji grup jomok|suki|news`.
- Admin grup & anti-link: `open`, `close`, `setname`, `setdesc`, `tagall`/`hidetag`, `add`, `kick`/`remove`, `promote`, `demote`, `antilink on|off`.
- Stiker & media (via `ffmpeg`): `sticker`/`s`, `toimg`, `tovideo`, `statusvid`.
- Utilitas: `menu`/`help` (`immo.jpeg` langsung ter-embed di binary!), `tr`/`translate`, `album` (MusicBrainz dengan rate limit 1 req/dtk), `cert` (SVG), `short` (TinyURL), `md`/`markitdown`.
- YouTube & downloader (via `yt-dlp`): `yts`, `play` (dengan retry fallback HTTP 403), `ytmp3`, `ytmp4`, `tiktok`, `ig`, `fb`, `twitter`/`x`, `soundcloud`, info `spotify`/`joox`.
- Placeholder pencarian (sama seperti versi JS): `web`, `img`, `ringtone`, `sfx`.

## Prasyarat

- Rust toolchain (edisi 2024).
- External CLI di `PATH`:
  - `ffmpeg` (stiker/toimg/tovideo/statusvid)
  - `yt-dlp` (pencarian & download audio/video)
  - `markitdown` (konversi URL/dokumen ke Markdown)

## Konfigurasi

Salin `.env.example` menjadi `.env` lalu sesuaikan:

```sh
cp .env.example .env
```

Variabel environment:
- `OWNER_NUMBER` — nomor owner (tanpa `+`).
- `SESSION_DB` — path file SQLite sesi (default: `./sessions/bijibot.db`). Jika tidak diisi, `SESSION_DIR` juga didukung sebagai fallback (`<SESSION_DIR>/bijibot.db`).
- `BOT_PHONE` — isi jika ingin pairing code (kosongkan untuk scan QR).
- `STICKER_PACK` / `STICKER_AUTHOR` — opsional (belum disematkan ke metadata EXIF stiker, sama seperti versi JS).
- `TRANSLATE_ENDPOINT` — opsional (default: Google Translate `gtx`).

## Build & Run

```sh
cargo run --release
```

Atau build binary standalone:

```sh
cargo build --release
./target/release/bijibot-rsedition
```

> Catatan: format sesi SQLite berbeda dari folder JSON Baileys di versi Node.js, sehingga perlu scan QR / pairing ulang sekali.
