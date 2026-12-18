<div align="center">

<img src="assets/brand/lokana-lockup.png" alt="Lokana" width="520" />

# Lokana

### Ruang kerja admin: WA pelanggan + Excel asli + AI yang minta izin dulu.
### The admin workspace: customer WhatsApp + real Excel + an AI that asks permission first.

[![Build Lokana](https://github.com/Thecaracter/Lokana/actions/workflows/build.yml/badge.svg)](https://github.com/Thecaracter/Lokana/actions/workflows/build.yml)
[![Test agent (Rust)](https://github.com/Thecaracter/Lokana/actions/workflows/test.yml/badge.svg)](https://github.com/Thecaracter/Lokana/actions/workflows/test.yml)
![Tauri](https://img.shields.io/badge/Tauri-2-38BDF8)
![Rust](https://img.shields.io/badge/Rust-agent-16324F)
![License](https://img.shields.io/badge/license-see%20LICENSE-2DD4BF)

**Bahasa Indonesia** · [English](#english)

</div>

---

## Bahasa Indonesia

Lokana adalah ruang kerja admin di desktop: **WhatsApp pelanggan** di pane layanan, **Microsoft Excel asli** tertanam di pane tengah, dan **AI controller** di side-panel kanan yang **minta izin dulu** sebelum menulis apa pun. Order masuk WA, cek stok dan piutang di Excel, balas pelanggan — satu pekerjaan, tanpa alt-tab.

> Nama **Lokana** berasal dari akar Sanskerta *loka*: dunia atau ruang. Ruang kerja admin Anda, dalam satu tempat.

### Kenapa Lokana?

- **Excel asli, bukan kloningan** — Microsoft Excel sungguhan tertanam di pane tengah beserta title bar dan ribbon-nya. Template bos, macro, format, dan print setting semua asli.
- **WA + Excel + AI satu ruang** — chat pelanggan dan file kerja berdampingan; panel Muse dibuka, ditutup, atau ditarik lebarnya, Excel menyesuaikan.
- **AI minta izin dulu** — izin folder per create/read/edit/delete, backup sebelum edit, pratinjau diff, audit log, STOP switch. Tool tulis MCP wajib consent per panggilan; balas chat wajib konfirmasi manusia.
- **6 skill admin kongsi terinstal** — `excel-master-kongsi` (rumus copy-paste separator titik koma `;`, rekonsiliasi, margin, piutang, Suggest Refill/PO/Tarik/Training), `active-context-reader`, `data-audit`, `it-scripting-helper`, `whatsapp-quick-draft`, `report-formatter`.
- **Login Muse gaya ekstensi** — ikon Muse di sidebar kiri, side-panel kanan, sesi persisten; password tidak dibaca atau disimpan.
- **File tidak di-upload** — Excel dan dokumen dibaca lokal di PC Anda; folder hanya diakses sesuai izin yang Anda berikan.
- **OCR lokal** — invoice/struk/screenshot dibaca di perangkat lewat Windows.Media.Ocr.
- **Pendukung multi-chat** — Telegram, Instagram, YouTube, dan layanan lain tetap bisa ditambah banyak akun, dengan panel notifikasi pin, download manager, dan PIN lock.
- **Ringan dan update dalam aplikasi** — Tauri, layanan lain bisa diparkir agar RAM hemat; update dari dalam aplikasi, installer x64/x86/ARM64.

> Screenshot produk asli belum ditambahkan di README ini; tampilan akan didokumentasikan dari PC pengguna setelah konfirmasi visual, bukan gambar fabrikasi.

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

Lokana is a desktop admin workspace: **customer WhatsApp** in the service pane, **real Microsoft Excel** embedded in the centre pane, and an **AI controller** in the right side-panel that **asks permission first** before writing anything. An order arrives on WhatsApp, you check stock and receivables in Excel, you reply to the customer — one job, no alt-tabbing.

> The name **Lokana** comes from the Sanskrit root *loka*: world or space. Your admin workspace, in one place.

### Why Lokana?

- **Real Excel, not a clone** — genuine Microsoft Excel embedded in the centre pane with its own title bar and ribbon. Your boss's templates, macros, formatting, and print settings stay real.
- **WhatsApp + Excel + AI in one space** — customer chat and work files side by side; open, close, or drag the Muse panel and Excel refits.
- **AI asks permission first** — per-folder create/read/edit/delete permissions, backup before edit, diff preview, audit log, STOP switch. MCP write tools require per-call consent; chat replies require human confirmation.
- **6 built-in admin skills** — `excel-master-kongsi` (copy-paste formulas with the semicolon `;` separator, reconciliation, margin, receivables, Suggest Refill/PO/Tarik/Training), `active-context-reader`, `data-audit`, `it-scripting-helper`, `whatsapp-quick-draft`, `report-formatter`.
- **Extension-style Muse login** — Muse icon in the left sidebar, right side-panel, persistent session; your password is never read or stored.
- **Files are not uploaded** — Excel and documents are read locally on your PC; folders are accessed only with the permission you grant.
- **Local OCR** — invoices/receipts/screenshots read on-device via Windows.Media.Ocr.
- **Multi-chat as support** — Telegram, Instagram, YouTube, and other services can still be added with multiple accounts, a pinned notification panel, download manager, and PIN lock.
- **Lightweight with in-app updates** — Tauri-based, idle services can be parked to save RAM; update from inside the app, x64/x86/ARM64 installers.

> A real product screenshot has not been added to this README yet; it will be documented from a user's PC after visual confirmation, not fabricated.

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
