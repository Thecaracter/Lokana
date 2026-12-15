# Lokana — Release Checklist & Requirement

Dokumen ini adalah syarat sebelum release Lokana. Status harus jujur:
centang hanya bila ada bukti (run CI, test, atau verifikasi nyata).

Legenda: ✅ lulus terverifikasi · 🔄 berjalan · ⏳ belum · ⚠️ risiko residual ·
🧪 opsional/manual (bukan gate)

> Keputusan Papah (2026-12-15): **test manual Papah bukan gate wajib.**
> Fokus gate release adalah automated unit/feature/integration/install/
> update/security/Excel tests di CI. Hal yang hanya bisa dibuktikan di PC
> Papah dicatat sebagai risiko residual singkat, tidak memblokir release
> bila Papah sudah mengizinkan. **Tetap: jangan tag/release tanpa instruksi
> eksplisit Papah berikutnya.**

## 1. Requirement fungsional

- [ ] Layanan chat multi-akun: tambah layanan sama berkali-kali dengan sesi
  terpisah (mis. 5 akun WA), label akun jelas, badge unread per akun.
- [ ] Panel notifikasi pusat + pin, mark-all-read, clear, klik notifikasi
  membuka layanan yang benar.
- [ ] AI Agent/Muse: baca layanan aktif, draft reply, konfirmasi sebelum
  kirim/klik/ketik, wrong-chat & wrong-account safeguard, audit log.
- [ ] Muse side panel + workspace picker: hanya folder berizin, izin
  create/read/edit/delete terpisah, default read-only, STOP/kill switch.
- [ ] Excel .xlsx lokal: daftar sheet, grid, formula bar, pencarian,
  edit cell/range dengan preview diff + backup + simpan atomik.
- [ ] Admin kongsi: ringkasan piutang/stok/SUMIF/pivot sederhana diproses
  lokal (irit token), Muse hanya menerima range/ringkasan relevan.
- [ ] Telegram bot remote dengan konfirmasi YA/TIDAK, tidak jalan saat PIN
  terkunci.
- [ ] Download manager: progres, pause/resume/cancel, buka file, salin file,
  reveal folder dengan session gate.
- [ ] Update checker: cek rilis Thecaracter/Lokana, download setup.exe,
  verifikasi SHA-256, session gate, re-hash sebelum install.
- [ ] PIN lock aplikasi + auto-lock idle + Windows Hello bila tersedia.
- [ ] Tema light/dark, batik Kawung halus/mati, health dot per layanan.
- [ ] Layout fleksibel 1/2 pane (split) — grid 4 pane 2x2 masih roadmap,
  tidak boleh diklaim ada sebelum terimplementasi dan teruji.
- [ ] Token budget: estimasi sebelum tugas besar, laporan usage sesudah,
  batas screenshot, scrape structured, cache ringkasan, diff-only.

## 2. Requirement nonfungsional

- [ ] Ringan: webview layanan tidak aktif diparkir/evicted, RAM tidak tumbuh
  tanpa batas saat banyak akun.
- [ ] Cepat dibuka, UI responsif di jendela kecil dan besar.
- [ ] Aman: secret (API key/token) terenkripsi, tidak masuk config export,
  tidak pernah tampil di log/chat.
- [ ] Privasi: tidak ada akses folder/layanan di luar izin user, tidak ada
  bypass login Muse/layanan lain.
- [ ] Aksesibel: kontras teks lulus, fokus keyboard terlihat, target klik
  cukup besar, reduced motion dihormati, label ARIA pada kontrol utama.
- [ ] Bahasa Indonesia ramah di UI, error message jelas dan bisa ditindak.
- [ ] Data lama tidak hilang saat upgrade/migrasi kunci `sodium.*` →
  `lokana.*` dan saat update aplikasi.

## 3. Unit test (otomatis, CI)

- [ ] Rust `cargo test --lib` hijau di Windows CI.
- [ ] Agent: memory, CSV/Sheets parsing, semicolon delimiter, domain check
  navigate (exact-or-dot), token budget, permission CRUD, path traversal.
- [ ] Workspace/Excel: permission default read-only, path traversal ditolak,
  parse cell ref, preview nilai+formula, edit+backup+diff, analisis kongsi
  piutang/SUMIF, ringkasan formula/total.
- [ ] Update: versionNewer (termasuk prerelease), hash/session gate logic.

## 4. Feature test (otomatis, CI)

- [ ] `node tests/feature.test.mjs` hijau.
- [ ] UI: tema light bisa dipilih+persist, logo onboarding, batik Kawung
  halus/mati, health dot, ikon layanan visual, shortcut hint, copy keamanan
  agent, target klik.
- [ ] Excel panel: tombol Excel, panel, workspace picker, STOP, sheet tabs,
  grid, formula bar, preview diff, simpan, ringkasan, backup/trash ada di UI
  dan terhubung ke command Rust yang benar.
- [ ] Fixture `tests/fixtures/kongsi-contoh.xlsx` ada untuk test Excel.

## 5. Integration test (otomatis, CI)

- [ ] Build Windows menghasilkan installer NSIS + MSI/artifact
  `lokana-windows`.
- [ ] Build-check Linux + macOS hijau (compile lintas platform).
- [ ] Agent tools schema dan execute match sinkron (tidak ada tool yang
  dideklarasikan tapi tidak dikenal, atau sebaliknya).
- [ ] Command Tauri terdaftar semua yang dipanggil UI (`invoke` tidak
  menunjuk command yang tidak ada).

## 6. Install test (otomatis, CI)

- [ ] Artifact setup.exe ada dan tidak expired.
- [ ] Silent install `/S` di runner Windows berhasil.
- [ ] `Lokana.exe` terpasang di lokasi install dan bisa diverifikasi ada.
- [ ] Ikon installer dari logo final `assets/brand/lokana-icon-512.png`,
  bukan ikon lama/Na-tile.

## 7. Update test

- [ ] Update checker hanya menunjuk rilis `Thecaracter/Lokana`.
- [ ] Hanya asset `setup.exe` yang diterima; SHA-256 diverifikasi; installer
  dari luar sesi download ditolak; re-hash saat klik install.
- [ ] Versi release lebih tinggi dari versi terpasang (versionNewer benar),
  versi di package.json/Cargo.toml/tauri.conf.json sinkron.
- [ ] Update tidak menghapus config, sesi login, workspace berizin, backup,
  dan trash.

## 8. Security / permission test

- [ ] Workspace baru default read-only; create/edit/delete mati sampai user
  menyalakan.
- [ ] Path traversal (`../`, path absolut, symlink keluar root) ditolak.
- [ ] Delete selalu konfirmasi dan masuk trash (bisa restore), bukan hapus
  permanen.
- [ ] STOP menghentikan semua operasi workspace; resume hanya oleh user.
- [ ] PIN terkunci: agent/Telegram/workspace tidak mengeksekusi aksi.
- [ ] Secret tidak masuk CFG_KEYS/export/import/log; config lama tetap aman.
- [ ] CSP tidak dilonggarkan; agent network lewat Rust, bukan fetch UI bebas.
- [ ] Download reveal/copy file session-gated (riwayat impor tidak bisa
  menunjuk file lokal sembarang).

## 9. Excel test

- [ ] Buka .xlsx contoh: sheet Piutang + Stok terbaca, nilai dan formula
  tampil benar (SUM, SUMIF, perkalian stok).
- [ ] Pencarian/filter sheet bekerja; preview dipotong aman untuk file besar.
- [ ] Edit cell angka/teks/formula: diff benar, backup dibuat, file hasil
  bisa dibuka lagi, formula lama tidak rusak.
- [ ] Edit ditolak bila izin edit mati; baca ditolak bila izin read mati.
- [ ] Restore backup mengembalikan isi lama dan membackup file saat ini dulu.
- [ ] Ringkasan kongsi: total piutang belum lunas per pelanggan, stok
  menipis, SUMIF per grup benar pada data contoh.
- [ ] File .xlsx rusak/terkunci memberi error jelas, file asli tidak rusak.

## 10. Multi-akun WA & notifikasi

- [ ] 5 akun WA bisa ditambah dengan sesi terpisah dan label berbeda
  (fondasi multi-akun; bukti akhir di PC Papah = risiko residual).
- [ ] Notifikasi per akun tidak tercampur; health dot per akun benar.
- [ ] Panel notifikasi pin tetap bekerja saat panel Agent/Excel dibuka lalu
  ditutup (pin kembali, geometri tidak rusak).
- [ ] Parked service tetap menerima notifikasi bila dipin.

## 11. Agent/Muse, Telegram, download, PIN

- [ ] Agent membaca chat terbuka, membuat draft, konfirmasi sebelum kirim,
  batal bila tujuan berubah.
- [ ] Agent Excel tools: list workspace/file, read range, summarize,
  propose edit (diff), apply edit setelah konfirmasi + backup.
- [ ] Telegram: token valid, chat ID terdeteksi, YA/TIDAK bekerja, tidak
  jalan saat PIN terkunci.
- [ ] Download: file selesai bisa dibuka/disalin/di-reveal; cancel/pause/
  resume tidak merusak daftar unduhan.
- [ ] PIN: setup, verify salah/benar, change, disable, auto-lock idle.

## 12. Tema, batik, health dot, layout, token

- [ ] Tema light/dark terbaca di semua panel, tidak ada teks tak terlihat.
- [ ] Batik Kawung sangat halus (aksen pojok), bisa dimatikan, tidak rame.
- [ ] Health dot hijau/kuning/merah/abu + tooltip status per layanan.
- [ ] Layout 1 pane dan split 2 pane bekerja; grid 4 pane ditandai roadmap
  sampai benar-benar ada.
- [ ] Token: estimasi/usage tampil, scrape structured, range Excel relevan
  saja, screenshot hanya bila perlu.

## 13. Rollback

- [ ] Backup Excel dan trash bisa dipulihkan.
- [ ] Config export/import bisa mengembalikan layanan+pengaturan.
- [ ] Rilis sebelumnya tetap tersedia di GitHub Releases untuk downgrade
  manual bila rilis baru bermasalah.
- [ ] Migrasi kunci lama tidak menghapus kunci lama (rollback-safe).

## 14. Manual test Papah (opsional, bukan gate)

- [ ] 🧪 Install di PC Papah, login WA multi-akun, buka Excel kongsi asli,
  coba edit satu cell, cek update dari versi sebelumnya.
- [ ] 🧪 Rasa UI/UX: betah, mudah, batik tidak mengganggu.

## 15. Risiko residual (dicatat, tidak memblokir bila Papah mengizinkan)

- ⚠️ Login WA/Telegram asli, notifikasi OS Windows, dan Windows Hello hanya
  bisa dibuktikan penuh di PC Papah.
- ⚠️ File Excel kongsi asli Papah mungkin punya format/fitur (pivot table,
  macro, conditional formatting rumit) yang round-trip-nya perlu dibuktikan
  pada file aslinya; backup otomatis adalah pengaman utamanya.
- ⚠️ Nama Lokana sudah dipakai pihak lain; belum legal clearance merek/
  domain (cek DJKI sebelum publik serius, siapkan nama cadangan).
- ⚠️ Grid 4 pane, Muse side panel penuh, MCP lokal, dan token budget UI
  penuh masih roadmap, bukan fitur release ini.

## 16. Kriteria go / no-go release

**GO** bila semua ini benar:
1. CI Build + Test hijau pada commit yang akan ditag.
2. Install test CI lulus dan artifact installer terverifikasi.
3. Tidak ada bug keamanan/permission terbuka (traversal, secret bocor,
   delete tanpa konfirmasi, edit tanpa backup).
4. Versi sinkron di semua file dan lebih tinggi dari rilis sebelumnya.
5. Release notes jujur: fitur yang ada vs roadmap dibedakan jelas.
6. Papah memberi instruksi eksplisit untuk tag/release.

**NO-GO** bila salah satu ini terjadi:
1. CI merah atau artifact tidak terverifikasi.
2. Edit Excel bisa merusak file tanpa backup, atau delete permanen.
3. Workspace bisa diakses di luar izin / path traversal lolos.
4. Update checker menunjuk repo lain atau hash tidak diverifikasi.
5. Klaim fitur yang belum ada (4 pane, MCP, side panel penuh) di release
   notes/README.
