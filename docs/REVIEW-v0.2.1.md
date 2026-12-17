# REVIEW v0.2.1 — Hotfix Excel asli auto-menempel

Foto PC Pak 17 Des 2026 07:02 WIB: v0.2.0 masih grid buatan Lokana, Excel asli tidak muncul otomatis.

## Audit (5 pass)
1. Jalur user: klik file -> xlOpenFile -> preview -> xlEmbedOpen -> COM PowerShell -> HWND -> glue owned borderless -> monitor. Auto-embed memang dipanggil, tanpa klik tambahan.
2. Root cause paling mungkin: Excel dibuat COM automation tanpa `UserControl=true`; saat PowerShell keluar dan referensi COM dilepas, Excel ikut quit, monitor mendeteksi jendela mati, UI fallback grid hanya dengan toast sementara. Foto konsisten: grid tampil, host hilang, tidak ada alasan terlihat.
3. Z-order/fokus: owned window + HWND_TOP sudah ada; ditambah BringWindowToTop.
4. Rect/DPI: rect host CSS px x devicePixelRatio, sync interval/ResizeObserver tetap.
5. Diagnostik: kegagalan kini banner persisten yang bisa di-screenshot + alasan persis + tombol Coba lagi; tidak diam-diam fallback.

## Perbaikan
- `$excel.UserControl = $true`, `Interactive=true`.
- Setelah glue: verifikasi HWND alive + visible, retry 6x250ms; gagal = error persis.
- Auto-embed langsung saat file spreadsheet dibuka, tidak menunggu parse preview; panggilan kedua setelah preview jadi retry/reposisi.
- Banner error persisten + retry; event Excel tertutup juga banner.
- Sidebar Muse tetap; grid tetap pratinjau cadangan.

## Batasan
CI tidak punya Microsoft Excel berlisensi; bukti final di PC Pak setelah update v0.2.1: buka file Excel, Excel asli harus langsung di tengah; bila gagal banner menyebut alasan persis.

## Grid buatan dihapus
Atas instruksi Pak: UI grid/pratinjau cadangan, sheet tabs buatan, formula bar buatan, dan kode render grid dihapus. Tengah hanya Excel asli tertanam, kanan sidebar Muse. Gagal = banner error + coba lagi, bukan grid. Backend kontrol file/COM untuk Muse dipertahankan.
