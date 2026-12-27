# BijiBot — Rust Edition

Versi rewrite lengkap [`biji-bot`](https://github.com/Adhi7dawg/biji-bot) menggunakan bahasa Rust dan library [`whatsapp-rust`](https://github.com/oxidezap/whatsapp-rust) versi `0.9`.

Bahasa: **Indonesia** | [English](README.md)

## Gambaran Umum

BijiBot adalah bot WhatsApp multi-device yang berjalan dari terminal, mendukung autentikasi QR atau pairing code, penyimpanan sesi SQLite, perintah khusus owner, pengelolaan grup, konversi media, serta pencarian dan unduhan dari berbagai layanan.

## Fitur Utama

- Autentikasi WhatsApp multi-device dengan QR atau pairing code.
- Penyimpanan sesi SQLite persisten melalui `SqliteStore`.
- State bot global dan per-grup yang disimpan di `data/bot-state.json`.
- Pengecekan owner yang mendukung nomor telepon (PN) maupun LID.
- Perintah owner untuk mengaktifkan atau mematikan bot secara global atau per-grup.
- Pengelolaan grup dan anti-link.
- Pembuatan stiker serta konversi gambar, video, dan stiker.
- Pencarian YouTube, pencarian/unduhan media, serta integrasi utilitas.
- Menu bawaan dengan gambar `assets/immo.jpeg` yang langsung ditanam ke binary.

## Prasyarat

Pastikan tools berikut tersedia pada sistem:

- [Rust toolchain](https://www.rust-lang.org/tools/install) dengan edisi Rust 2024.
- `ffmpeg` untuk stiker, konversi gambar/video, dan pembuatan video status.
- `yt-dlp` untuk pencarian dan unduhan YouTube serta beberapa layanan lain.
- `markitdown` untuk konversi URL atau dokumen menjadi Markdown.

`ffmpeg`, `yt-dlp`, dan `markitdown` harus dapat dijalankan lewat `PATH`.

## Instalasi

```sh
cd bijibot-rsedition
```

## Konfigurasi

Buat file `.env` dari contoh konfigurasi bila tersedia:

```sh
cp .env.example .env
```

Konfigurasi yang didukung:

| Variabel | Wajib | Default | Keterangan |
|---|---:|---|---|
| `OWNER_NUMBER` | Tidak | Kosong | Nomor owner tanpa tanda `+`, misalnya `6281234567890`. |
| `SESSION_DB` | Tidak | `./sessions/bijibot.db` | Lokasi file SQLite untuk sesi WhatsApp. |
| `SESSION_DIR` | Tidak | — | Fallback direktori sesi yang akan menghasilkan `<SESSION_DIR>/bijibot.db`. |
| `BOT_PHONE` | Tidak | Kosong | Nomor untuk pairing code, tanpa spasi atau tanda `+`. Kosongkan untuk autentikasi QR. |
| `STICKER_PACK` | Tidak | `BijiBot` | Nama pack stiker. |
| `STICKER_AUTHOR` | Tidak | `Multi-Device` | Nama author stiker. |
| `TRANSLATE_ENDPOINT` | Tidak | Google Translate `gtx` | Endpoint API untuk perintah terjemahan. |

Contoh:

```env
OWNER_NUMBER=6281234567890
SESSION_DB=./sessions/bijibot.db
BOT_PHONE=
STICKER_PACK=BijiBot
STICKER_AUTHOR=Multi-Device
TRANSLATE_ENDPOINT=https://translate.googleapis.com/translate_a/single
```

Jika `SESSION_DB` tidak diisi, bot akan memakai `SESSION_DIR/bijibot.db` ketika `SESSION_DIR` tersedia. Bila keduanya kosong, lokasi default adalah `./sessions/bijibot.db`.

## Menjalankan Bot

### QR code

Kosongkan `BOT_PHONE`, lalu jalankan:

```sh
cargo run --release
```

Pindai QR yang ditampilkan di terminal menggunakan **WhatsApp > Perangkat Tertaut > Tautkan Perangkat**.

### Pairing code

Isi `BOT_PHONE` dengan nomor bot, lalu jalankan:

```sh
cargo run --release
```

Pairing code akan ditampilkan di terminal.

### Menjalankan binary hasil build

```sh
cargo build --release
./target/release/bijibot-rsedition
```

## Daftar Perintah

Prefix bawaan adalah `biji`. Contoh: `biji menu`.

### Menu

| Perintah | Fungsi |
|---|---|
| `biji menu` atau `biji help` | Menampilkan menu dan gambar bawaan. |

### Owner dan Bot

| Perintah | Fungsi |
|---|---|
| `biji bot on` | Mengaktifkan bot secara global. |
| `biji bot off` | Menonaktifkan bot secara global. |
| `biji bot status` | Melihat status global dan status grup saat ini. |
| `biji bot group on` | Mengaktifkan bot untuk grup saat ini. |
| `biji bot group off` | Menonaktifkan bot untuk grup saat ini. |
| `biji jomok` | Mengaktifkan mode global Jomok. |
| `biji suki` | Mengaktifkan mode global Suki. |
| `biji rongawi` | Melihat mode bot yang aktif di chat saat ini. |
| `biji pesnuk` | Perintah mode personal. |
| `biji grup jomok` | Mengaktifkan bot untuk grup saat ini. |
| `biji grup suki` | Menonaktifkan bot untuk grup saat ini. |
| `biji grup news` | Melihat status bot grup tanpa mengubah setting. |

### Admin Grup

Perintah berikut hanya dapat dipakai oleh admin grup, dan BijiBot harus menjadi admin grup.

| Perintah | Fungsi |
|---|---|
| `biji open` / `biji groupopen` | Membuka grup untuk semua peserta. |
| `biji close` / `biji groupclose` | Menutup grup sehingga hanya admin yang dapat mengirim pesan. |
| `biji setname <nama>` / `biji subject <nama>` | Mengubah nama grup. |
| `biji setdesc <teks>` / `biji desc <teks>` | Mengubah atau menghapus deskripsi grup. |
| `biji tagall <pesan>` / `biji hidetag <pesan>` | Menyebut atau menandai semua anggota. |
| `biji add <nomor>` | Menambah anggota ke grup. |
| `biji kick <@user/nomor>` / `biji remove` | Mengeluarkan anggota. |
| `biji promote <@user>` | Menjadikan anggota sebagai admin. |
| `biji demote <@user>` | Menurunkan status admin anggota. |
| `biji antilink on|off` | Mengaktifkan atau menonaktifkan anti-link. |

Untuk `kick`, `remove`, `promote`, dan `demote`, dapat memakai mention, reply, atau nomor peserta.

### Stiker dan Media

| Perintah | Fungsi |
|---|---|
| `biji sticker` / `biji s` | Membuat stiker dari gambar atau video. |
| `biji toimg` | Mengubah stiker menjadi gambar. |
| `biji tovideo` | Mengubah stiker menjadi video. |
| `biji statusvid [judul]` | Membuat video status vertikal 9:16 dari gambar/video atau audio yang direply. |
| `biji sfx <nama>` | Memutar atau mencari efek suara. |

### Utilitas

| Perintah | Fungsi |
|---|---|
| `biji tr <kode_bahasa> <teks>` | Menerjemahkan teks. |
| `biji album <judul> [artis]` | Mencari album melalui MusicBrainz. |
| `biji cert <Nama> \| <Judul/Event>` | Membuat sertifikat dalam format SVG. |
| `biji short <url>` | Memperpendek URL dengan TinyURL. |
| `biji md <url>` / reply dokumen | Mengonversi URL atau dokumen menjadi Markdown menggunakan MarkItDown. |

### YouTube dan Downloader

| Perintah | Fungsi |
|---|---|
| `biji yts <kata kunci>` | Mencari video YouTube. |
| `biji play <judul lagu>` | Mencari dan memutar lagu. |
| `biji ytmp3 <url>` | Mengunduh audio YouTube. |
| `biji ytmp4 <url>` | Mengunduh video YouTube. |
| `biji tiktok <url>` | Mengunduh media TikTok. |
| `biji ig <url>` | Mengunduh media Instagram. |
| `biji fb <url>` | Mengunduh media Facebook. |
| `biji twitter <url>` / `biji x <url>` | Mengunduh media Twitter/X. |
| `biji soundcloud <url>` | Mengunduh audio SoundCloud. |
| `biji spotify` / `biji joox` | Menampilkan informasi layanan. Gunakan `biji play` untuk memutar. |

### Pencarian

Beberapa pencarian memerlukan provider/API tambahan:

| Perintah | Fungsi |
|---|---|
| `biji web <query>` | Pencarian web. |
| `biji img <query>` | Pencarian gambar. |
| `biji ringtone <query>` | Pencarian ringtone. |

## Penyimpanan dan Session

- Sesi WhatsApp disimpan sebagai SQLite pada lokasi `SESSION_DB` atau fallback `SESSION_DIR/bijibot.db`.
- State bot disimpan di `data/bot-state.json`.
- State anti-link saat ini disimpan di memori proses dan kembali memakai nilai default setelah bot dijalankan ulang.
- Format SQLite tidak kompatibel dengan folder sesi JSON Baileys dari versi Node.js. Setelah berpindah dari versi lama, lakukan autentikasi QR atau pairing sekali lagi.

## Build untuk Pengembangan

```sh
cargo fmt
cargo check
cargo run
```

Build release:

```sh
cargo build --release
```

## Lisensi

Lihat repository asli atau tambahkan file lisensi proyek sebelum mendistribusikan versi ini secara publik.
