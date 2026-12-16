# Review v0.1.9 — Excel fullscreen: header & sidebar Lokana bisa di-hide

## Masalah
Di v0.1.8 perintilan Excel bisa di-hide, tetapi header atas Lokana dan sidebar layanan kiri tetap terlihat, jadi Excel tidak benar-benar full seperti buka Excel asli.

## Perubahan
- Toggle 👁 Header (Alt+6) dan 👁 Sidebar (Alt+7) di view bar Excel, state tersimpan di `lokana.xlView`.
- Mode Fokus (Ctrl+Shift+M) sekarang juga menyembunyikan header + sidebar: hanya grid + sheet tabs minimal.
- Panel Excel melebar ke `left:0;top:0` saat keduanya hide.
- Tombol melayang "☰ Lokana" selalu muncul saat header/sidebar hide; klik atau Esc mengembalikan.
- Mouse ke tepi atas/kiri memunculkan header/sidebar sementara (peek), pergi lagi saat mouse menjauh.
- Keluar Excel mengembalikan header/sidebar seperti semula; tidak terjebak.

## Review 5 pass
1. Arsitektur: body class `xlHideHeader/xlHideSidebar` hanya efektif saat `excelOpen`; webview layanan tetap diparkir, geometri layanan tidak disentuh.
2. Efisiensi: CSS transform saja, tanpa re-render; transisi dimatikan pada reduced-motion/saveMotion.
3. Correctness: feature test header/sidebar toggle, peek, restore, shortcut, persist; node --check.
4. UI/UX & aksesibilitas: aria-pressed, tombol restore fokus-able, Esc, label Indonesia sederhana.
5. Release: versi 0.1.9 konsisten, updater signature/latest.json, asset x64/x86/ARM64.

## Batasan
Belum diuji di PC pengguna; installer belum Authenticode code-signed; ARM64 belum run-test perangkat asli.

## Excel asli (COM Automation)
Fitur penuh Excel ada di Microsoft Excel asli yang dibuka/dikontrol Lokana, bukan di grid tiruan. Grid Lokana adalah pendamping terkontrol.
- Deteksi Excel terpasang + versi (`xl_excel_status`).
- Buka file di Excel asli; kontrol COM workbook/sheet/cell/range/formula, format bold/fill/number-format, tambah sheet, grafik (ChartObjects), refresh pivot (PivotTables/RefreshAll), calculate+save (`xl_excel_com_action`).
- Izin folder, consent UI, backup sebelum tulis, audit, nilai lewat environment variable anti-injeksi.
- Riset: COM Automation = object model Excel penuh di Windows; Office JS hanya di dalam add-in Excel; VSTO/COM add-in Windows-only dan butuh instalasi/registrasi; OLE embedding container lama berisiko, tidak dipilih.
