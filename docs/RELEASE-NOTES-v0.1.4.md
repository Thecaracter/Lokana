# Lokana v0.1.4

## Bahasa Indonesia

Paket pembaruan tanpa mengurangi fungsi v0.1.3:

- **Fix picker folder (URBAN REP)**: setelah pilih folder, Excel di subfolder langsung dipindai rekursif dan ditampilkan dengan jumlah file, filter Excel, refresh/rescan, nama panjang/spasi/& utuh, file besar tetap terdaftar. `.xls`/`.xlsb`/`.ods` tetap tampil dengan status belum didukung, tidak hilang diam-diam.
- **Excel fungsi lanjutan**: SUMIFS, COUNTIFS, AVERAGEIF, AVERAGEIFS, TEXT, DATE, YEAR/MONTH/DAY, LEFT/RIGHT/MID, LEN, TRIM, SUBSTITUTE, UPPER/LOWER/PROPER, CONCAT, TEXTJOIN (termasuk prefix `_xlfn.` dari file Excel). Fungsi di luar daftar tetap error jelas, tidak ditebak.
- **Cleaning auto-apply**: preview diff per cell, centang per perubahan, validasi nilai lama sebelum apply, backup wajib, audit log, undo restore backup. Cell formula tidak disentuh.
- **Chart panel native**: batang, garis, dan pie dari top grup Excel, SVG lokal, legenda, tabel data aksesibel, tema terang/gelap. Workbook tidak diubah oleh chart.
- **MCP consent GUI**: tool tulis `workspace_create_file`, `excel_apply_edit`, dan `workspace_delete_file` hanya jalan setelah izin eksplisit per panggilan di Lokana. Token, izin folder, STOP, audit log, timeout/deny = tidak dieksekusi. Chat tidak pernah auto-send; draft tetap draft.
- **OCR lokal**: invoice/struk/screenshot lewat Windows.Media.Ocr di perangkat, hasil teks + baris/kata + kotak posisi + field terstruktur (merchant, nomor invoice, tanggal, total). Confidence tidak disediakan Windows.Media.Ocr, jadi ditampilkan jujur sebagai tidak tersedia. OS tanpa OCR memberi fallback jelas.

Unduh installer sesuai prosesor: x64, x86, atau ARM64. Update checker memilih arsitektur yang cocok dan memeriksa SHA-256.

Batasan jujur: installer belum code-signed; ARM64 terverifikasi CI/PE tetapi belum diuji di perangkat ARM asli; OCR bergantung bahasa OCR yang terpasang di Windows; macro/pivot kompleks Excel tetap sebatas kemampuan round-trip library.

## English

Update package with no v0.1.3 feature removed:

- **Folder picker fix (URBAN REP)**: after picking a folder, Excel files in subfolders are scanned recursively and shown immediately with a file count, Excel filter, refresh/rescan, long names/spaces/& preserved, and large files listed. `.xls`/`.xlsb`/`.ods` remain visible with an unsupported status instead of silently disappearing.
- **Advanced Excel functions**: SUMIFS, COUNTIFS, AVERAGEIF, AVERAGEIFS, TEXT, DATE, YEAR/MONTH/DAY, LEFT/RIGHT/MID, LEN, TRIM, SUBSTITUTE, UPPER/LOWER/PROPER, CONCAT, TEXTJOIN (including Excel `_xlfn.` prefixes). Unsupported functions still fail clearly instead of guessing.
- **Cleaning auto-apply**: per-cell diff preview, per-change selection, stale-value validation, mandatory backup, audit log, undo by restoring the backup. Formula cells are never cleaned.
- **Native chart panel**: bar, line, and pie charts from Excel top groups, local SVG, legend, accessible data table, light/dark themes. Charts never modify the workbook.
- **MCP consent GUI**: write tools `workspace_create_file`, `excel_apply_edit`, and `workspace_delete_file` run only after explicit per-call approval in Lokana. Token, folder permissions, STOP, audit log, and timeout/deny = no execution. Chat is never auto-sent; drafts stay drafts.
- **Local OCR**: invoices/receipts/screenshots via on-device Windows.Media.Ocr, with text, lines/words, bounding boxes, and structured fields (merchant, invoice number, date, total). Windows.Media.Ocr exposes no confidence score, so Lokana says so honestly. Unsupported OSes get a clear fallback.

Download the installer for your processor: x64, x86, or ARM64. The update checker picks the matching architecture and verifies SHA-256.

Honest limits: installers are not code-signed yet; ARM64 is CI/PE-verified but not yet tested on real ARM hardware; OCR depends on OCR languages installed in Windows; complex Excel macros/pivots remain bounded by library round-trip support.
