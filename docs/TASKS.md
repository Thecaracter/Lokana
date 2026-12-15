# Lokana — daftar tugas & status

Legenda: ✅ selesai terverifikasi · 🔄 diproses · ⏳ belum · 🧪 perlu tes manual Papah · ⚠️ risiko/blocker

## Brand & repo
- ✅ Nama Lokana dipilih (Sanskerta *loka*: dunia/ruang)
- ✅ Logo final nomor 8 Premium Minimal Tech (L navy konstelasi)
- ✅ Logo beberapa versi/ukuran (lockup, mark, dark, mono, PNG 16–1024, ICO)
- ✅ Color palette terang + dark (JSON/CSS/PNG di `assets/brand/`)
- ✅ Chat diganti nama Sodium → Lokana
- ✅ Repo mandiri non-fork: https://github.com/Thecaracter/Lokana
- ✅ README dua bahasa Indonesia + English, menarik, logo + palette
- ⚠️ Nama Lokana sudah dipakai pihak lain (app alamat lokana.africa, Google Play/iOS, domain lokana.com/.app/.africa terdaftar) — belum legal clearance; cek DJKI/merek sebelum publik serius

## Aplikasi dasar
- ✅ Pindah dari fork Sodium menjadi proyek mandiri Lokana v0.1.0
- ✅ Palette dark diterapkan ke UI, aksen Sky/Teal
- ✅ User-facing Sodium diganti Lokana (agent, update, lock, settings, workflow)
- ✅ Welcome/onboarding memakai logo Lokana asli (`ui/lokana-mark.png`)
- ✅ Ikon aplikasi/installer dari logo final (`assets/brand/lokana-icon-512.png` di workflow)
- ✅ Tema Lokana Light bisa dipilih di settings dan persist
- ✅ Migrasi kunci internal `sodium.*` → `lokana.*` dengan kompatibilitas data lama
- ✅ Screenshot lama era Sodium dihapus; screenshot baru menunggu aplikasi asli
- 🔄 Docs lama sebagian masih historis Sodium; status Lokana di `docs/LOKANA-STATUS.md`

## CI & release
- ✅ Diagnosis CI: error E0061 agent.rs kurang argumen InitialRole
- ✅ Fix CI satu baris `InitialRole::Parked`
- ✅ Test agent (Rust) hijau — run 49574835364 success
- ✅ Build Lokana hijau — run 49574814462 success
- 🔄 Build commit docs terbaru berjalan di GitHub Actions
- ⏳ Release pertama final — jangan tag sebelum tes manual Papah
- ✅ Draft release notes v0.1.0 di `docs/RELEASE-NOTES-v0.1.0.md`
- 🧪 Tes manual Papah opsional (bukan gate, keputusan 2026-12-15): WA, panel notif pin, AI Agent, Telegram, download, update, PIN
- ✅ Release checklist lengkap di `docs/RELEASE-CHECKLIST.md` (manual bukan gate, risiko residual dicatat)

## Muse workspace (desain di docs/LOKANA-MUSE-WORKSPACE.md)
- ✅ Desain Muse side panel + workspace picker aman
- ✅ Permission per folder read/edit/delete/create terpisah (desain)
- ✅ Delete selalu konfirmasi + trash/backup (desain)
- ✅ Audit log + STOP/kill switch (desain)
- ✅ Tidak ada akses diam-diam, tidak bypass login/izin Muse (prinsip)
- ✅ Implementasi workspace picker + Local Workspace API (izin CRUD terpisah, audit, STOP, trash)
- ⏳ Implementasi Muse side panel UI
- ⏳ MCP server lokal dengan token sesi

## Excel & admin kongsi
- ✅ Desain Excel viewer/preview sheet, baca cell/range/formula
- ✅ Desain edit Excel preview diff + backup sebelum simpan
- ✅ Desain workflow admin kongsi: piutang, stok, VLOOKUP/SUMIF/pivot, rekonsiliasi, laporan
- ✅ Desain memory/belajar hanya dari file berizin + provenance
- ✅ Implementasi Excel viewer di Lokana (sheet tabs, grid, formula bar, pencarian)
- ✅ Implementasi edit Excel + preview diff + backup + restore (umya-spreadsheet)

## CRUD, health, reply chat
- ✅ Desain CRUD file lengkap di folder berizin
- ✅ Desain health check ikon hijau/kuning/merah/abu + tooltip + panel detail
- ✅ Desain Muse balas chat: draft, wrong-chat safeguard, konfirmasi, audit
- ⏳ Implementasi health dot per layanan/akun
- ⏳ Implementasi reply flow Muse end-to-end teruji

## Multi-akun & layout
- ✅ Fondasi multi-akun isolated session (layanan sama, sesi terpisah)
- ✅ Desain 5 akun WA dibaca/dijalankan Muse dengan label + wrong-account safeguard
- ✅ Fondasi split 2 pane
- ⏳ Layout grid 4 pane 2x2 + resize divider penuh
- ⏳ Responsive breakpoint 4→2→1 pane
- ⏳ Muse side panel bersama grid teruji

## Irit token
- ✅ Strategi tertulis: budget, estimasi, laporan usage, scrape structured, konteks relevan, cache ringkasan, diff-only, dedup notifikasi, model routing, local search/FTS, batas screenshot, kompresi konteks, approval melewati batas
- ⏳ Implementasi token budget/estimasi/usage di UI agent

## Update & testing (tambahan Papah)
- ✅ Update checker diarahkan ke rilis Thecaracter/Lokana saja
- ✅ Alur update fleksibel: cek → download setup.exe → verifikasi SHA-256 → session gate → re-hash saat klik install
- ✅ Unit test Rust: token budget, permission CRUD, path traversal (plus test CSV/domain lama)
- ✅ Feature test UI/update/theme/logo/migrasi (`tests/feature.test.mjs`, jalan di CI)
- 🔄 CI install test: verifikasi artifact setup.exe + silent install + Lokana.exe terpasang
- 🧪 Install manual di PC Papah sebelum release final
