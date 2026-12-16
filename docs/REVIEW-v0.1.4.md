# Review Lokana v0.1.4 — 5 pass

Paket: fix picker folder rekursif (URBAN REP), Excel fungsi lanjutan, cleaning auto-apply terpilih, chart panel native, MCP consent GUI, OCR lokal. Tanpa mengurangi fungsi v0.1.3.

## Teknologi dipakai / ditolak

- **Dipakai: evaluator Excel sendiri di atas umya-spreadsheet** — SUMIFS/COUNTIFS/AVERAGEIF(S)/TEXT/DATE/teks/CONCAT/TEXTJOIN ditambah ke evaluator v0.1.2/v0.1.3, termasuk normalisasi prefix `_xlfn.`/`_xlfn._xlws.` dari file .xlsx asli. Tanpa dependency baru.
- **Dipakai: Windows.Media.Ocr (WinRT) via crate `windows` yang sudah ada** — OCR on-device, tanpa unduhan model, tanpa upload. Fitur Cargo ditambah hanya `Media_Ocr, Graphics_Imaging, Storage_Streams, Globalization`. Confidence tidak diekspos API ini, jadi UI menampilkannya jujur sebagai tidak tersedia.
- **Ditolak: Tesseract/OCR cloud** — Tesseract menambah binari/data bahasa besar untuk x64/x86/ARM64; OCR cloud melanggar privasi invoice/struk. Windows.Media.Ocr adalah jalur lokal paling ringan di target utama Windows.
- **Dipakai: consent MCP file-based di app data dir** — proses MCP stdio terpisah dari GUI, jadi antrean request/decision JSON atomik adalah jembatan yang tidak butuh port jaringan. Decision terikat id + hash argumen, sekali pakai, expired/timeout/deny = tidak eksekusi. Ini sejalan dengan prinsip human-in-the-loop MCP: server yang akan bertindak meminta persetujuan eksplisit untuk argumen persisnya.
- **Ditolak: MCP elicitation client-only sebagai satu-satunya gerbang** — jawaban elicitation datang dari client dan tidak membuktikan user menyetujui di Lokana; gerbang GUI Lokana sendiri lebih kuat untuk tool tulis.
- **Dipakai: SVG chart native** — batang/garis/pie tanpa library chart, tema mengikuti CSS variable light/dark, legenda + tabel data aksesibel. Workbook tidak diubah.
- **Dipakai: listing workspace rekursif terbatas** — kedalaman maks 8, entri maks 2000, symlink folder tidak diikuti, spreadsheet diurutkan pertama. `.xls/.xlsb/.ods` tampil dengan status belum didukung.

## Pass 1 — Arsitektur & keamanan

- Picker: root error dilaporkan jelas (izin Windows/OneDrive), subfolder tak terbaca tidak menggagalkan seluruh daftar, path tetap di dalam root via `resolve_in_root`, symlink keluar root tetap ditolak.
- MCP write: token + enabled + izin folder + STOP dicek sebelum consent dan dicek ulang sebelum eksekusi; argumen invalid tidak memunculkan prompt; create tidak menimpa (`create_new`), delete ke trash Lokana, Excel edit backup dulu. Chat tidak punya tool kirim.
- Cleaning: hanya perubahan tercentang, nilai lama divalidasi ulang (stale ditolak), cell formula tidak disentuh, backup wajib, audit, undo restore backup.
- OCR: file dipilih user lewat dialog sistem, diproses lokal, batas 20 MB dan dimensi engine, bahasa recognizer yang benar-benar dipakai dilaporkan.

## Pass 2 — Efisiensi

- Listing rekursif dibatasi dan spreadsheet-first; file 31 MB tetap terdaftar tanpa dibaca isinya.
- Evaluator IFS memakai jalur cepat kriteria teks persis; benchmark lokal: 20.000 baris, 10× (SUMIFS 2 kriteria + TEXTJOIN range penuh) ≈ 1,79 detik di build debug.
- Chart SVG lokal tanpa dependency; OCR tanpa model unduhan; consent poll GUI 2 detik hanya membaca antrean kecil.
- Cache Excel v0.1.3 tetap: edit/cleaning/restore menginvalidasi cache path terkait.

## Pass 3 — Korektnes

- Excel: kriteria operator/wildcard/tanggal, range beda ukuran `#VALUE!`, AVERAGE tanpa cocok `#DIV/0!`, TEXT format umum + locale ID/EN + fallback jelas, DATE sistem 1900 termasuk bug leap terdokumentasi, string Unicode, CONCAT/TEXTJOIN + prefix `_xlfn.`.
- Fixture `tests/fixtures/kongsi-v014.xlsx` diverifikasi LibreOffice recalc: 6 formula, 0 error (TEXTJOIN ditulis `_xlfn.TEXTJOIN` sesuai format file Excel).
- Fixture struktur `tests/fixtures/urban-rep/Weekly Stock/URBAN REP/...` + unit test rekursif membuktikan Excel subfolder, nama spasi/&, `.xls/.xlsb` tampil berstatus.
- MCP consent unit test: approve sekali, deny, timeout, STOP, expired/replay, delete ke trash. OCR parser struk ID/EN + fallback non-Windows.
- Standalone harness: excel 15/15 test lulus; mcp+ocr 13/13 test lulus; `cargo check --target x86_64-pc-windows-msvc` untuk modul mcp/ocr bersih. Build penuh lokal Linux terhalang `gdk-3.0`, CI Windows adalah bukti compile penuh.

## Pass 4 — UI/UX & aksesibilitas

- Setelah pilih folder: langsung rescan rekursif, jumlah Excel ditemukan ditampilkan, filter Excel/semua/belum didukung, tombol Refresh/rescan, klik file langsung preview, pesan jelas bila kosong/tidak ada izin.
- Cleaning: diff per cell dengan checkbox per perubahan, apply terpilih, undo.
- Chart: pilihan batang/garis/pie, `role="img"` + aria-label berisi data, legenda, tabel data aksesibel, warna tema light/dark.
- Consent: dialog alertdialog, fokus awal ke Tolak (aman), ringkasan eksak tool/path/cell, izin hanya sekali.
- OCR: status engine/bahasa/confidence jujur, field terstruktur ditampilkan terpisah dari teks mentah.

## Pass 5 — Release & multi-arch

- Versi 0.1.4 konsisten: package.json, Cargo.toml, Cargo.lock, tauri.conf.json.
- Branch fitur + PR, CI Build (x64/x86/ARM64, unit/feature/install/PE) + Test agent harus hijau sebelum merge/tag.
- Release asset setup+MSI tiga arsitektur, checksum SHA-256, HEAD 200, release lama tidak dihapus.
- Batasan jujur: installer belum code-signed; ARM64 belum diuji perangkat ARM asli; OCR runtime bergantung language pack Windows dan belum diuji di Windows asli oleh agent; `.xls/.xlsb/.ods` preview belum didukung (tampil berstatus); TEXT format di luar pola umum error jelas; nama Lokana belum clearance merek/domain.
