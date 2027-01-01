# Lokana v0.3.23-3

## Muse/MCP dan Excel aktif

- Dokumentasikan MCP Lokana yang berjalan lokal lewat stdio, cara konfigurasi
  client, permission workspace, consent tulis, audit, STOP, dan batas koneksi
  dengan Muse AI cloud.
- Tambahkan tool MCP/agent `lokana_excel_read_active` untuk membaca nilai dan
  formula live dari range workbook yang aktif/terbuka di Excel asli Windows.
  Tool mewajibkan path tab aktif, sheet, range, workspace berizin read, dan
  membatasi permintaan sampai 500 cell.
- Tambahkan validasi unit untuk ukuran/format Excel range.
- Tegaskan bahwa rilis ini tidak mengaktifkan connector Muse cloud atau
  membuka endpoint publik; kompatibilitas connector Meta perlu diverifikasi
  dahulu.

## YouTube dan file Excel

- Toggle adblock YouTube kini menghentikan pruning response fetch/XHR dan
  fallback initial-player saat dimatikan, selain menghentikan auto-skip serta
  menghapus CSS.
- Sinkronkan versi dan SHA-256 script adblock dengan manifest serta tambahkan
  pemeriksaan CI untuk perilaku toggle.
- Restore backup Excel kini membuat backup kondisi saat ini dan memakai
  penggantian file tanpa menghapus tujuan terlebih dahulu.

## Validasi/release

- Test, compile/build installer, dan release dijalankan lewat GitHub Actions;
  jangan menjalankan build/test aplikasi secara lokal untuk rilis ini.
