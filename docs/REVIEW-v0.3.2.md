# Review v0.3.2 — Excel full height, chat-first Muse, satu AI

Foto PC Pak v0.3.1: layout sudah sesuai, tetapi Excel asli belum sampai
bawah (ruang gelap besar), panel kanan masih jelek/belum seperti Muse
extension, dan AI Muse login ketumpuk AI API key (token/MCP/izin).

## Akar masalah gap bawah
`.excelMain.xlEmbedded .xlExcelHost{min-height:calc(100vh - 250px)}`
dan grid body tanpa baris penuh (`align-items:start` warisan) membuat
host Excel berhenti ~250px sebelum bawah jendela.

## Perubahan
- CSS v0.3.2: body grid `grid-template-rows:minmax(0,1fr)`,
  `align-items:stretch`, preview `height:100%;overflow:hidden`,
  host `flex:1;height:auto;min-height:0!important;width:100%`.
- `xlEmbedRect()`: tinggi rect diperpanjang sampai `panel.bottom`
  / `window.innerHeight` (no bottom gap), lebar sampai tepi panel
  kanan. Resize/DPI/minimize/collapse/drag-resize tetap sync
  (ResizeObserver + interval + resize listener yang sudah ada).
- Panel kanan chat-first seperti extension: header Muse ringkas,
  baris Login Muse jelas, status satu baris, area percakapan
  dominan (`flex:1`), chip "Analisis file Excel ini", input +
  attach + Kirim di bawah. Palette Lokana.
- Satu AI saja di panel utama: Muse. Kartu token/MCP/izin folder
  (AI API key) dipindah ke `details#museAdvanced` tersembunyi,
  dibuka lewat menu … → Pengaturan lanjutan. Backend kontrol Excel
  tetap izin/backup/audit/consent, tidak berubah.

## Review 5 pass
1. Rect: full height CSS + JS sampai bawah, tanpa gap; kanan collapse/resize.
2. UI: chat dominan, input bawah, login jelas, header ringkas, palette.
3. Satu AI: tidak ada UI token/MCP/API key di panel utama (test slice).
4. Login: popup resmi muse.ai; password tidak dibaca/disimpan/dibypass.
5. Regresi: feature test v0.3.2, node --check, CI PR/main/tag hijau.

## Batasan jujur
- Login Muse bukan iframe/form tertanam: popup resmi muse.ai di dalam
  Lokana karena keamanan login Meta; kontrol Excel lewat backend
  Lokana (COM/agent/MCP + izin/backup/audit/consent), bukan sesi web.
- Belum terkonfirmasi di PC Pak; CI tidak punya Excel berlisensi.
- Installer belum Authenticode-signed; ARM64 belum run-test hardware asli.
- Nama Lokana belum clearance trademark/domain/legal.
