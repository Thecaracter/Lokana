# Lokana v0.3.19-7 (uji)

Redesign chrome + update dependensi + optimasi. Screenshot v0.3.19-6 di PC dinilai jelek: sidebar krem pucat, label terpotong, topbar bertabrakan konten gelap, tombol Cek update mendominasi, panel AI kosong "Warming up".

- Sidebar baru daftar berlabel lebar 208px: nama layanan penuh (Excel, WhatsApp, muse syifa smoo, grup MUSE collapsible, thecaracter, codingin), ikon chip brand 28px optik sama, baris aktif halus dengan aksen oranye terbakar, tombol bawah berlabel (Tambah layanan, Kunci aplikasi, Pengaturan).
- Chrome gelap hangat arang/cokelat sangat gelap menyatu konten Muse/WA; satu aksen oranye hanya untuk aktif/fokus/titik update. Kontras teks utama 15,9:1, muted 8,2:1. Google Material Symbols tetap.
- Topbar 44px ramping menyatu; Cek update ghost terlihat dengan titik merah bila update tersedia, tidak lagi tombol oranye besar; AI burger jelas.
- Panel AI: header, switch Muse/API Key, kartu login, dan status "Membuka Muse di panel ini…" dengan spinner terlihat di atas webview Muse; webview inset beradius, tidak lagi panel kosong. Tutup panel tetap hide, bukan destroy/reload; login persisten tidak berubah.
- Geometri disesuaikan konsisten: sidebar 208px di CSS (--sidebar-w), JS (SIDEBAR_W), Rust (SIDEBAR_W), dan embed glue Excel; topbar tetap 44px. Excel tetap asli di dalam Lokana, satu taskbar, ribbon di bawah tab bar workbook.
- Dependensi diperbarui: Tauri 2.13.0 → 2.13.1, Tauri CLI 2.12.6 → 2.13.1, serde_json 1.0.154 → 1.0.157 (menutup RUSTSEC-2026-0649/0650/0659), sha2 0.11.2 (yanked) → 0.11.3, rusqlite 0.32.1 → 0.44.0 / libsqlite3-sys 0.30.1 → 0.41.0 / SQLite 3.55 (menutup RUSTSEC-2026-0459). Total paket Cargo.lock 692 → 684. Audit OSV: 10 → 8 paket rentan (sisa terutama zip lewat umya-spreadsheet stabil dan stack Linux-only).
- Update adblock YouTube sekarang diambil dari repo Lokana sendiri (sebelumnya repo Sodium upstream); hash pin dan aturan youtube.com-only tetap.
- Bundle UI ramping: logo welcome/kunci 1008px → 256px (tampil 84px, tetap tajam 3x) dan duplikat tak terpakai dibuang; total ui/ 985.493 → 792.188 byte sebelum redesign (-19,6%). Logo asli utuh di assets/brand.
- Pindah layanan satu IPC lebih sedikit (alive_services tidak lagi dipanggil hanya untuk log); cache/state/login tidak berubah.
- CI: GitHub Actions naik ke major current (checkout/setup-node/upload-artifact v7, download-artifact v8, Node 24), lepas runtime Node 20 yang deprecated.

Belum diklaim bagus/fixed sebelum tes PC: nilai tampilan sendiri; Excel di dalam Lokana satu taskbar, ribbon File–View terlihat+klik sesudah WA↔Excel 10x, banyak workbook tab pilihan, fit/refit resize+panel slider+modal, login Muse persisten sesudah restart, switch tanpa reload, Cek update titik merah, adblock hanya YouTube, skala 100/125/150%.
