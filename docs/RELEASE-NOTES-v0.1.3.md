# Lokana v0.1.3 — Paket Efisiensi / Efficiency Package

## Bahasa Indonesia

Lokana lebih ringan tanpa mengurangi fungsi:

- Layanan yang tidak aktif memakai memori lebih hemat (WebView2
  Low), notifikasi penting tetap hidup; layanan berat yang lama
  idle dibersihkan otomatis, yang pinned tidak pernah dibuang.
- Agent membaca chat/halaman secara diff-only sejak terakhir
  dibaca — hemat token; screenshot hanya cadangan.
- Excel: cache preview/ringkasan, index kolom untuk
  VLOOKUP/XLOOKUP/MATCH/COUNTIF/SUMIF, grid virtual untuk file
  besar, backup sebelum save tetap aman.
- Polling Telegram/order/health adaptif: cepat saat aktif, lambat
  saat idle/tidak fokus/battery saver.
- Panel hanya render saat berubah, animasi hemat saat tidak
  fokus, startup lazy dengan skeleton jujur.
- Build lebih ramping (thin LTO + strip), asset Windows
  x64/x86/ARM64 setup + MSI.

Catatan jujur: installer belum code-signed; ARM64 terverifikasi
build/artifact CI, belum diuji di perangkat ARM asli.

## English

Lokana is lighter with no feature removed:

- Inactive services use less memory (WebView2 Low) while
  important notifications stay alive; long-idle heavy services
  are reclaimed, pinned ones are never evicted.
- The agent reads chats/pages diff-only since the last read to
  save tokens; screenshots are fallback only.
- Excel: preview/summary cache, column indexes for
  VLOOKUP/XLOOKUP/MATCH/COUNTIF/SUMIF, virtualized grid for
  large files, backup-before-save unchanged.
- Adaptive Telegram/order/health polling: fast when active,
  slow when idle/unfocused/on battery saver.
- Panels render only on change, animations save power when
  unfocused, lazy startup with an honest skeleton.
- Slimmer build (thin LTO + strip), Windows x64/x86/ARM64
  setup + MSI assets.

Honest notes: the installer is not code-signed yet; ARM64 is
CI build/artifact-verified, not yet run-tested on real ARM
hardware.
