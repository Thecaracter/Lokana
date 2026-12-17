# Review v0.3.3 — Popup Login Muse tidak muncul

Foto/laporan Pak v0.3.2: klik Login Muse, popup tidak muncul.

## Akar masalah
Tombol memakai `open_link_popup`: child webview di dalam jendela
utama pada `popup_bounds` di atas pane tengah — rect yang sama
dengan jendela Excel asli. Excel adalah owned borderless window
(selalu di atas Lokana) dan `embed_monitor` menempelnya ulang
dengan `HWND_TOP` + `BringWindowToTop` tiap 120 ms. Popup sebenarnya
dibuat, tetapi langsung tertutup Excel (link bar juga). Bukan command
tidak terdaftar dan bukan label duplikat.

## Perbaikan
- Command baru `open_muse_login`: jendela top-level terpisah
  `muse-login`, `https://muse.ai/`, 1100x820, center,
  always-on-top (di atas band non-topmost Excel), fokus.
- Klik lagi saat popup sudah ada: unminimize + show + fokus,
  tidak membuat label duplikat.
- Profil webview sendiri `profiles/muse-login` agar sesi login
  persisten di Lokana.
- Keamanan: capability hanya untuk jendela `main`; jendela remote
  muse.ai tidak mendapat IPC Tauri. Password tidak dibaca,
  diminta, atau disimpan; tidak ada bypass login/permissions.
- Error tampil jelas di status panel + toast, tombol aktif lagi
  untuk retry; status sukses menyebut popup di depan Excel.

## Review 5 pass
1. Jalur tombol → JS → command terdaftar → jendela terpisah.
2. Z-order: always-on-top vs Excel owned/HWND_TOP/BringWindowToTop.
3. Duplikat label: existing window difokuskan ulang.
4. Keamanan: tanpa capability IPC untuk remote, tanpa password.
5. Error/retry + feature test v0.3.3, node --check, CI hijau.

## Batasan jujur
- Belum terkonfirmasi di PC Pak; CI tidak punya Excel berlisensi
  untuk uji z-order nyata melawan Excel tertempel.
- Login tetap halaman resmi muse.ai; kontrol Excel lewat backend
  Lokana (COM/agent/MCP + izin/backup/audit/consent), bukan sesi web.
- Installer belum Authenticode-signed; ARM64 belum run-test asli;
  nama Lokana belum clearance trademark/domain/legal.
