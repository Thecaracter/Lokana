<div align="center">

<img src="assets/brand/lokana-lockup.png" alt="Lokana" width="520" />

# Lokana

### Semua dunia chat, satu ruang.
### Every chat world, one space.

[![Build Lokana](https://github.com/Thecaracter/Lokana/actions/workflows/build.yml/badge.svg)](https://github.com/Thecaracter/Lokana/actions/workflows/build.yml)
[![Test agent (Rust)](https://github.com/Thecaracter/Lokana/actions/workflows/test.yml/badge.svg)](https://github.com/Thecaracter/Lokana/actions/workflows/test.yml)
![Tauri](https://img.shields.io/badge/Tauri-2-38BDF8)
![Rust](https://img.shields.io/badge/Rust-agent-16324F)
![License](https://img.shields.io/badge/license-see%20LICENSE-2DD4BF)

**Bahasa Indonesia** · [English](#english)

</div>

---

## Bahasa Indonesia

Lokana adalah aplikasi desktop ringan untuk membuka banyak layanan sosial dan pesan dalam satu tempat. WhatsApp, Telegram, Instagram, dan layanan lain bisa hidup berdampingan tanpa membuka banyak jendela browser, lengkap dengan panel notifikasi terpusat yang bisa dipin dan AI Agent untuk membantu membaca serta membalas pesan dengan konfirmasi.

> Nama **Lokana** berasal dari akar Sanskerta *loka*: dunia atau ruang. Idenya sederhana: semua dunia chat Anda, bertemu dalam satu ruang.

### Kenapa Lokana?

- **Ringan** — hanya layanan yang sedang dibuka yang berjalan aktif, layanan lain bisa diparkir agar RAM tetap hemat.
- **Panel notifikasi pin** — semua notifikasi layanan terkumpul di satu panel, bisa dipin di samping, tetap tercatat saat mode senyap.
- **AI Agent** — baca halaman layanan, klik, ketik, screenshot, baca CSV/Sheets, dan ingat konteks dengan memori lokal.
- **Balas dengan konfirmasi** — agent membantu menyiapkan balasan, manusia tetap yang memutuskan kirim atau tidak.
- **Bot Telegram** — kendali jarak jauh dari HP dengan konfirmasi YA/TIDAK.
- **Banyak akun** — layanan yang sama bisa ditambahkan berkali-kali dengan sesi login terpisah.
- **Download manager** — unduhan tercatat rapi dengan gerbang sesi untuk keamanan berkas.
- **PIN lock** — kunci aplikasi saat ditinggal, dengan dukungan Windows Hello bila tersedia.
- **Excel overpower lokal** — viewer/edit .xlsx berizin, evaluator formula lanjutan (SUMIFS/COUNTIFS/TEXT/DATE/teks/TEXTJOIN), audit, cleaning auto-apply terpilih dengan backup/undo, chart batang/garis/pie.
- **MCP + consent GUI** — tool baca/draft untuk client MCP; tool tulis wajib izin eksplisit per panggilan, timeout/deny tidak dieksekusi.
- **OCR lokal** — invoice/struk/screenshot dibaca di perangkat lewat Windows.Media.Ocr dengan field terstruktur.
- **Update checker** — cek rilis terbaru langsung dari GitHub Lokana, installer x64/x86/ARM64.

### Brand

<div align="center">
  <img src="assets/brand/lokana-palette.png" alt="Lokana color palette" width="760" />
  <br />
  <img src="assets/brand/lokana-palette-dark.png" alt="Lokana dark color palette" width="760" />
</div>

Warna utama Lokana adalah **Navy `#16324F`**, latar terang **Cloud `#F8FAFC`**, latar gelap **Ink `#0B1020`**, aksen **Sky `#38BDF8`** dan **Teal `#2DD4BF`**, notifikasi **Rose `#FB7185`**.

Logo dan aset brand tersedia di `assets/brand/` dalam beberapa versi dan ukuran: lockup, mark, dark, mono, ikon PNG 16–1024, ICO, palette JSON/CSS untuk terang dan gelap.

### Pengembangan

```bash
npm install
npm run tauri dev
```

Build rilis dibuat lewat GitHub Actions. Tag `v*` membuat installer Windows NSIS dan MSI.

### Asal-usul

Lokana dimulai dari pekerjaan Rizqi Nur Andi Putra pada fork Sodium dan AI Agent yang ia bangun, lalu dipindahkan menjadi proyek mandiri agar tidak lagi bergantung pada fork. Terima kasih kepada aindranto atas fondasi Sodium awal.

### Lisensi

Lihat [`LICENSE`](LICENSE). WhatsApp, Telegram, Instagram, YouTube, dan nama serta logo layanan lain adalah merek dagang pemiliknya masing-masing dan tidak berafiliasi dengan Lokana.

---

## English

Lokana is a lightweight desktop app for opening many social and messaging services in one place. WhatsApp, Telegram, Instagram, and other services can live side by side without a pile of browser windows, with a central notification panel you can pin and an AI Agent that helps read and reply to messages with confirmation.

> The name **Lokana** comes from the Sanskrit root *loka*: world or space. The idea is simple: every chat world you have, meeting in one space.

### Why Lokana?

- **Lightweight** — only the service you are using stays active; others can be parked to save RAM.
- **Pinned notification panel** — notifications from every service collect in one panel, can stay pinned beside your work, and keep recording during quiet mode.
- **AI Agent** — read service pages, click, type, screenshot, read CSV/Sheets, and remember context with local memory.
- **Reply with confirmation** — the agent helps draft replies; the human still decides whether to send.
- **Telegram bot** — remote control from your phone with YES/NO confirmation.
- **Multiple accounts** — add the same service more than once, each with its own login session.
- **Download manager** — downloads are tracked neatly with a session gate for file safety.
- **PIN lock** — lock the app when you step away, with Windows Hello support when available.
- **Local Excel power tools** — permitted .xlsx viewer/editor, advanced formula evaluator (SUMIFS/COUNTIFS/TEXT/DATE/text/TEXTJOIN), audit, selected cleaning auto-apply with backup/undo, bar/line/pie charts.
- **MCP + consent GUI** — read/draft tools for MCP clients; write tools require explicit per-call approval, timeout/deny means no execution.
- **Local OCR** — invoices/receipts/screenshots read on-device via Windows.Media.Ocr with structured fields.
- **Update checker** — check the latest Lokana release on GitHub, x64/x86/ARM64 installers.

### Brand

Lokana's primary color is **Navy `#16324F`**, light background **Cloud `#F8FAFC`**, dark background **Ink `#0B1020`**, accents **Sky `#38BDF8`** and **Teal `#2DD4BF`**, notifications **Rose `#FB7185`**.

Logo and brand assets live in `assets/brand/` in several versions and sizes: lockup, mark, dark, mono, PNG icons from 16 to 1024, ICO, and light/dark palette JSON/CSS.

### Development

```bash
npm install
npm run tauri dev
```

Release builds run on GitHub Actions. A `v*` tag produces Windows NSIS and MSI installers.

### Origin

Lokana started from Rizqi Nur Andi Putra's work on a Sodium fork and the AI Agent he built there, then moved into a standalone project so it no longer depends on a fork. Thanks to aindranto for the original Sodium foundation.

### License

See [`LICENSE`](LICENSE). WhatsApp, Telegram, Instagram, YouTube, and other service names and logos are trademarks of their respective owners and are not affiliated with Lokana.
