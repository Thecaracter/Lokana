# Review v0.1.8 — Excel seperti Excel desktop, perintilan bisa di-hide

## Masalah
Tampilan Excel masih terasa panel aplikasi, bukan membuka Microsoft Excel. Daftar file, toolbar, formula, alat, dan status selalu tampil sehingga grid tidak maksimal dan perintilan tidak bisa disembunyikan.

## Perubahan
- Excel full tengah seperti Excel desktop: ribbon ringkas, Name Box, fx formula bar, grid header A/B/C dan nomor baris, sheet tabs di bawah grid, status bar hijau, zoom 60–160%.
- Semua perintilan bisa hide/tampil: daftar file kiri (collapse jadi ikon sempit), ribbon, formula bar, alat analisis/chart/cleaning/OCR, diagnostik di Detail teknis, status bar. Tombol mata selalu terlihat, shortcut Alt+1 sampai Alt+5.
- Mode Fokus grid saja: Ctrl+Shift+M atau tombol Mode Fokus, Esc keluar. State tampilan dan zoom tersimpan.
- Grid: seleksi cell/range Shift+klik dan Shift+panah, keyboard panah/Enter/Tab, klik dua kali edit, header kolom/baris terpilih menyala, freeze header, virtualized scroll, lebar kolom bisa ditarik dan tersimpan.
- Awam tetap mudah: Buka file, Pilih folder, Simpan, Backup, Analisis tetap di ribbon saat tampil.

## Skill dipakai
design-taste, frontend-design, taste-accessibility, taste-ux-copy, taste-design-system, taste-design-review, motion-design, xlsx. Prinsip: grid adalah panggung utama, chrome bisa hilang, satu tindakan utama jelas, fokus keyboard terlihat, reduced motion, tema terang/gelap.

## 5 pass review
1. Arsitektur: hanya lapisan tampilan Excel; backend scan/file/updater v0.1.7 tidak diubah.
2. Efisiensi: tanpa dependency baru; virtualized grid dan cache lama dipakai; hide chrome mengurangi paint.
3. Correctness: feature test hide/show, mode fokus, persist state, Name Box/formula/status/zoom, seleksi range/keyboard/resize, sheet tabs, scan semua file, updater.
4. UI/UX aksesibilitas: tombol mata berlabel dan aria-pressed, shortcut, status bar terbaca, target klik cukup, light/dark, responsive, reduced motion.
5. Release: versi 0.1.8 konsisten; CI x64/x86/ARM64, signature, latest.json, checksum, HEAD asset diverifikasi.

## Batasan jujur
- Belum diuji di PC pengguna dengan file aslinya.
- Installer belum Authenticode code-signed; SmartScreen mungkin muncul.
- ARM64 belum diuji perangkat ARM asli.
- Nama Lokana belum clearance merek/domain.

## Excel asli dan kontrol Lokana
Riset resmi:
- COM Automation: Microsoft Learn Range.Value dan Range.Formula membuktikan Excel asli bisa dibaca/ditulis cell/range/formula dari aplikasi Windows lain. Dipakai untuk tombol Tulis via Excel asli, dengan izin edit, backup, audit, nilai lewat environment variable.
- Office JS: Excel.Range values/formulas kuat, tetapi hanya berjalan di dalam add-in yang dimuat Excel; bukan cara menanam Excel ke Lokana.
- OLE embedding: teknologi container lama MFC, dokumentasi tidak lagi dikembangkan; berisiko keamanan/kompatibilitas dan tidak dipilih.
- Excel Web/WebView2: butuh akun/cloud dan file online; kontrol lokal file pengguna tidak setara dan tidak dipilih sebagai jalur utama.
- LibreOffice UNO: bisa kontrol cell/formula, tetapi butuh LibreOffice terpasang dan bukan Microsoft Excel; fallback masa depan, bukan klaim Excel asli.

Keputusan jujur: grid Lokana adalah grid Excel-like terkontrol penuh oleh Lokana/agent/MCP, bukan Excel asli tertanam dan bukan iframe/screenshot. Tombol Buka di Excel asli membuka file terizin di aplikasi spreadsheet desktop. Tombol Tulis via Excel asli memakai COM Automation bila Excel terpasang di Windows. Agent/MCP tetap membaca range, mengusulkan edit, menerapkan edit dengan izin/consent, preview diff, backup, dan audit.
