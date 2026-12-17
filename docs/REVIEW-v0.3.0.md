# REVIEW v0.3.0 — Excel simpel, Muse kanan

## Perubahan
- Toolbar atas Excel Lokana yang ramai dihapus.
- Panel kiri lama “File Anda”, filter jenis, izin checkbox, dan daftar panjang dihapus dari tampilan.
- Sidebar kiri simpel 260px: Buka file, Pilih folder, file terakhir, daftar Excel dari folder, Lainnya. Toggle ☰ File / ×, state tersimpan di `lokana.xlView`.
- Tengah Microsoft Excel asli maksimal; rect host mengikuti sidebar kiri dan drawer Muse kanan lewat `xlEmbedRect`/`xlEmbedSync`.
- Kanan sidebar Muse seperti extension: chat/agent, MCP consent, kontrol Excel asli via COM/agent/MCP dengan izin folder, backup, audit, consent.
- Header/sidebar Lokana tetap bisa hide (Alt+6/Alt+7), Mode Fokus Ctrl+Shift+M, Esc memulihkan.

## Login Muse — riset dan batas jujur
- Jalur resmi Muse web adalah muse.ai dengan akun Meta; tidak ada API login pihak ketiga untuk menanam sesi Muse ke aplikasi lain.
- Lokana menambahkan popup resmi `https://muse.ai/`. Sidebar layanan lama tidak diubah dan Muse tidak ditambah sebagai layanan. Tombol **Login Muse** di sidebar kanan baru khusus Excel membuka popup resmi itu; user login/verifikasi langsung ke Meta.
- Lokana tidak membaca, meminta, atau menyimpan password Muse. Sesi/cookie berada di profil layanan Muse Lokana.
- Batasan: halaman login resmi dibuka sebagai layanan Lokana penuh, bukan iframe sempit di drawer, karena webview native Lokana dan keamanan login Meta tidak cocok dipaksa ke iframe. Setelah login, kembali ke Excel dan buka sidebar Muse untuk chat/kontrol.
- Kontrol Excel tidak bergantung pada sesi web Muse: agent/MCP Lokana memakai COM/backend dengan izin, backup, audit, consent.

## Review 5 pass
1. UI: area merah foto Pak hilang; hanya sidebar file simpel, Excel tengah, Muse kanan.
2. Rect: toggle kiri/kanan dan Mode Fokus memicu `xlEmbedSync`; host Excel mengikuti ruang tersisa.
3. Keamanan: login hanya domain resmi muse.ai, tanpa password handling, tanpa bypass.
4. Kontrol: COM/agent/MCP lama dipertahankan; tombol toolbar yang dihapus tidak menghapus backend.
5. Regresi: feature test, node --check, CI PR/main/tag, asset updater diverifikasi sebelum klaim rilis.

## Batasan
- Belum terkonfirmasi di PC Pak sampai update v0.3.0 dicoba dengan Excel dan akun Muse aslinya.
- Installer belum Authenticode-signed; ARM64 belum run-test hardware asli; nama Lokana belum clearance merek/domain.

## Sidebar style foundation
- Referensi Pak: rail ikon hitam sempit + panel terang bersih, item aktif putih membulat.
- Tiga opsi disiapkan dan bisa dipilih di Lainnya → Gaya sidebar, tersimpan: 1 Dribbble Light (default fondasi), 2 Lokana Dark, 3 Icon Rail.
- Library kandidat dievaluasi: CoreUI Sidebar MIT narrow/hover/dark, Bootstrap Offcanvas, Web Awesome Page/Drawer, zesdk Tauri vanilla. Belum menambah dependency; fondasi vanilla agar pilihan Pak tidak terkunci library.

- Koreksi Pak: sidebar layanan lama tidak diutak-atik; yang dibuat sidebar baru khusus Excel (kiri file, kanan Muse) / popup login, palette Navy/Ink/Sky/Teal/Cloud, referensi Dribbble rail ikon + panel bersih.
