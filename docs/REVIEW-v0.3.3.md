# Review v0.3.3 — Popup dialog Login Muse di dalam Lokana

Laporan Pak v0.3.2: klik Login Muse, popup tidak muncul. Koreksi
berikutnya: yang terbuka bukan popup dialog sebagaimana dimaksud.

## Akar masalah
Tombol memakai `open_link_popup`: child webview di rect pane
tengah yang sama dengan Excel owned window. `embed_monitor`
menempel Excel ulang `HWND_TOP` + `BringWindowToTop` tiap 120 ms,
jadi popup tertutup Excel. Bukan command tidak terdaftar.

## Perbaikan: popup dialog melayang di dalam Lokana
- Dialog modal `museLoginDialog` (scrim + kartu melayang, header
  Login Muse, tombol ✕, footer Selesai/Tutup) di atas Excel/panel
  Muse. Bukan jendela terpisah, bukan halaman layanan penuh.
- Webview resmi `https://muse.ai/` ditempatkan persis di badan
  dialog (`open_muse_login {rect}`, `muse_login_resize` saat resize).
- Selama dialog terbuka layanan di-park dan Excel tertempel
  disembunyikan (`xlEmbedModalOpen` melihat `.picker`/scrim), agar
  dialog benar-benar di atas. Tutup (✕/Selesai/Esc/klik scrim)
  menutup webview, mengembalikan Excel di pane yang sama tanpa
  mengganti pane/layanan.
- `window.open` dari alur login diarahkan tetap di popup yang sama.
- Error tampil jelas di dialog + status panel, tombol Coba lagi.
- Keamanan: capability IPC hanya jendela `main`; webview remote
  muse.ai tanpa IPC. Password tidak dibaca/disimpan, tanpa bypass.

## Review 5 pass
1. Jalur tombol → dialog → command terdaftar → webview di badan dialog.
2. Z-order: Excel disembunyikan selama modal, layanan di-park.
3. Tutup/Esc/scrim mengembalikan Excel pane sama.
4. Keamanan: tanpa IPC remote, tanpa password, login resmi.
5. Error/retry/resize + feature test v0.3.3, CI hijau.

## Batasan jujur
- Belum terkonfirmasi di PC Pak; CI tanpa Excel berlisensi untuk
  uji z-order nyata. Selama dialog login terbuka Excel tersembunyi
  di belakang scrim (kembali persis saat dialog ditutup).
- Kontrol Excel lewat backend Lokana (COM/agent/MCP + izin/backup/
  audit/consent), bukan sesi web Muse.
- Installer belum Authenticode-signed; ARM64 belum run-test asli;
  nama Lokana belum clearance trademark/domain/legal.

## Bersihkan tampilan utama
Hanya Excel asli, popup Login Muse, chat Muse, input kirim, dan Buka file yang tampil. Teks teknis, token, MCP, API key, izin, chip analisis, status panjang, attach, dan menu agent di-hide dari panel utama, bukan dihapus: backend token/MCP/API key/izin/audit tetap ada dan berfungsi, akses lewat menu … → Pengaturan lanjutan/pengaturan bila perlu. Tanpa fitur baru.

## Excel tembus ke layanan lain
Foto Pak: Excel menimpa YouTube saat pindah layanan. Hide sebelumnya tidak ditunggu dan bisa tertelan dedupe/flag. Sekarang switch/lock/modal/link popup/popup login menunggu `xl_excel_embed_hide` langsung ke backend; Excel hanya tampil saat pane Excel aktif tanpa modal/popup; kembali ke Excel menampilkan lagi. Test switch Excel→YouTube→Excel di feature test (jalur kode), belum terkonfirmasi di PC Pak.

Panel kanan ditiru bentuk Muse extension: sempit gelap bersih, header Muse ringkas, status kecil, bubble percakapan dominan, input membulat di bawah dengan + dan Kirim, palette Lokana, tanpa kartu teknis tampil.

Switch segmented Muse | API Key tersimpan (`lokana.aiMode`): mode Muse tampil login/chat Muse, mode API Key tampil chat agent API key ringkas + Pengaturan; backend keduanya tetap, yang tidak dipilih di-hide, tidak bertumpuk.
