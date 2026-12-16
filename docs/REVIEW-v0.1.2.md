# Review Lokana v0.1.2 — 5 Pass

Tanggal: 16 Desember 2026. Paket: MCP Server dasar, Muse side panel,
layout 1/2/4 pane, token budget UI, Excel power lokal.
Versi tetap **0.1.2** (bukan lompat ke 0.2.0), lewat branch fitur + PR.

## Riset teknologi (dipakai / ditolak)

| Area | Pilihan | Alasan | Ditolak/ditunda |
|---|---|---|---|
| MCP | Hand-rolled JSON-RPC 2.0 stdio, dual-era: legacy `initialize` (2025-11-25 s.d. 2024-11-05) + modern stateless `server/discover`/`_meta` (2026-07-28) | Rust SDK masih beta saat riset; permukaan tool sempit read-only+draft; tanpa dependency baru = ukuran/arch aman | MCP SDK Rust (beta), HTTP localhost endpoint (risiko DNS-rebinding/auth), tool tulis/hapus/kirim |
| Tauri layout | Child webview existing (`unstable`) + geometry manager Rust sendiri, ratio persisten, divider strip HTML | Sudah terbukti di split 2-pane; `auto_resize` bukan layout engine | CSS grid iframe (kehilangan isolasi/sesi native), library layout baru |
| Token | Estimasi lokal chars/4 × margin 1,15 + usage provider sebagai sumber kebenaran, budget harian, warn 70/90% | Tanpa dependency tokenizer besar per model; jujur dilabeli estimasi | tiktoken-rs/tokenizers (ukuran + hanya akurat per model tertentu) — kandidat bila model dikunci |
| Excel | Evaluator formula lokal sendiri di Rust (`excel.rs`) di atas umya-spreadsheet | SUM/AVERAGE/COUNT/COUNTA/COUNTIF/SUMIF/MIN/MAX/IF/IFERROR/ABS/ROUND/VLOOKUP/XLOOKUP/INDEX/MATCH, cross-sheet, cycle detection; nol dependency baru, semua arch | IronCalc/formula engine eksternal (dependency/ukuran/risiko integrasi hari ini), LibreOffice recalc (tidak bisa dibundel ringan) |
| OCR/UI Automation/local model | Ditunda | Di luar paket hari ini; risiko permission/ukuran | Windows UI Automation, OCR lokal, embedding lokal baru — roadmap, bukan klaim v0.1.2 |
| Accessibility | ARIA label/pressed/progressbar, keyboard divider, fokus, target klik existing | Tanpa dependency | — |

Sumber: modelcontextprotocol.io specification (transports, tools,
caching, 2026-07-28), blog.modelcontextprotocol.io 2026-07-28,
tauri.app multi-webview docs, docs.rs tiktoken-rs, skill xlsx
(formula bukan hardcode, zero formula errors, recalc/audit) dan
documents skill (preserve format/formula, editable source).

## Pass 1 — Arsitektur / keamanan / permission

Temuan & perbaikan:
- MCP default **mati**, token wajib (env `LOKANA_MCP_TOKEN`, bukan argumen
  CLI), token bisa dirotasi dari panel Muse, config hanya disalin user.
- MCP hanya read-only + `reply_draft` (eksplisit BELUM DIKIRIM). Tidak ada
  tool kirim/edit/hapus, tidak bypass login, workspace hanya folder berizin,
  STOP workspace dihormati, semua panggilan masuk audit log.
- Era MCP dikunci per proses; client modern wajib `_meta`, client legacy
  wajib `initialize`; tool tak dikenal = protocol error -32602, error
  permission/STOP = tool error `isError` yang bisa dikoreksi model.
- Output dibatasi (notifikasi maks 50, Excel range maks 100×30, teks maks
  12.000 char), baris input maks 4 MiB, stdout murni JSON-RPC.
- Grid pane memakai jalur create webview yang sama (izin notifikasi/media,
  bridge, zoom), label pane ekstra masuk protected set anti-eviction.

## Pass 2 — Efisiensi code / RAM / token / render

- Tanpa dependency baru sama sekali di v0.1.2.
- Excel audit/pivot/rekonsiliasi/cleaning/chart diproses lokal; model hanya
  menerima ringkasan (irit token), bukan isi file mentah.
- Evaluator Excel memakai cache per cell + cycle detection; range dibatasi
  200.000 cell; fixture 5.000 baris diaudit <0,1 detik di test lokal.
- Pane non-aktif tetap parked/lazy sesuai mesin existing; grid hanya
  menampilkan 4 pane terpilih, sisanya tidak dibuat.
- Token estimate dihitung lokal dari input+lampiran+8 pesan terakhir,
  bukan panggilan API.

## Pass 3 — Correctness / unit / feature / integration

- Unit Rust baru: MCP initialize/discover/auth/draft/notifikasi,
  grid rect tiling, Excel formula engine (SUM s.d. INDEX/MATCH),
  audit basi/dobel/kosong, rekonsiliasi+pivot, angka Indonesia,
  fixture besar 5.000 baris.
- Feature test Node: layout control, pane bar, Muse card, token,
  MCP invoke, drawer museOverPin, docs review/release ada.
- Bukti lokal: `node --check ui/main.js` OK; `rustc --test excel.rs`
  5/5 OK. Compile penuh Tauri lokal terhalang `gdk-3.0` di VM Linux —
  Windows CI adalah gerbang compile/test sebenarnya (lihat Pass 5).

## Pass 4 — UI/UX / accessibility / responsive

- Muse sekarang side panel drawer (layanan tetap terlihat di samping),
  bukan modal yang memarkir semua pane; bisa dilipat, pin notifikasi
  kembali setelah ditutup.
- Layout 1/2/4 sebagai segmented control berlabel; pane 3/4 punya header
  strip + health dot + pemilih layanan; divider vertikal & horizontal
  bisa diseret dan keyboard (panah).
- Token bar dengan progressbar ARIA, peringatan 70/90%, konfirmasi bila
  estimasi melebihi sisa budget, hint routing model kecil/besar.
- Empty state Muse ramah; status izin/token/MCP terlihat di satu kartu.
- Gate layar lebar existing tetap berlaku: layout 2/4 runtuh aman ke 1
  pane di jendela sempit.

## Pass 5 — Release / install / update / multi-arch

- Versi 0.1.2 konsisten: package.json, Cargo.toml, tauri.conf.json,
  Cargo.lock.
- Branch fitur + PR ke main; CI Build (x64/x86/ARM64 matrix existing,
  NSIS+MSI, silent install test, PE machine check) dan Test agent harus
  hijau sebelum merge; tag `v0.1.2` setelah merge; release bilingual
  dengan checksum; asset HEAD 200 diverifikasi; release lama tidak dihapus.
- Update checker per arsitektur + SHA-256 + session gate tidak berubah.

## Batasan jujur

- Evaluator Excel mendukung fungsi dasar di atas; fungsi lain dilaporkan
  `#NAME?` jelas, bukan ditebak. Macro/complex pivot round-trip tetap
  belum terbukti di file asli user; backup otomatis tetap pengaman.
- Chart v0.1.2 = data chart batang top-grup di ringkasan, belum menulis
  chart native ke workbook. Cleaning = usulan diff preview, belum
  menerapkan otomatis. Format rapi tanpa merusak rumus: edit existing
  mempertahankan formula; styling workbook baru belum ditambah.
- MCP belum punya consent GUI per panggilan karena semua tool read-only;
  tool tulis MCP sengaja tidak ada.
- ARM64 belum diuji jalan di perangkat ARM asli; installer belum
  code-signed; nama Lokana belum clearance legal/trademark.
