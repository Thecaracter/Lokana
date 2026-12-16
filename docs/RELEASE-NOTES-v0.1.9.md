# Lokana v0.1.9

## Indonesia
Excel sekarang benar-benar full seperti buka Excel asli: header Lokana dan sidebar Lokana bisa disembunyikan (👁 Header Alt+6, 👁 Sidebar Alt+7). Mode Fokus menyembunyikan semuanya kecuali grid dan sheet tabs. Tombol melayang "☰ Lokana" atau Esc mengembalikan tampilan; mouse ke tepi atas/kiri memunculkan header/sidebar sementara.

## English
Excel is now truly fullscreen like opening real Excel: the Lokana header and sidebar can be hidden (👁 Header Alt+6, 👁 Sidebar Alt+7). Focus Mode hides everything except the grid and sheet tabs. The floating "☰ Lokana" button or Esc restores the chrome; hovering the top/left edge peeks it temporarily.

## Excel asli (COM Automation)
Fitur penuh Excel ada di Microsoft Excel asli yang dibuka/dikontrol Lokana, bukan di grid tiruan. Grid Lokana adalah pendamping terkontrol.
- Deteksi Excel terpasang + versi (`xl_excel_status`).
- Buka file di Excel asli; kontrol COM workbook/sheet/cell/range/formula, format bold/fill/number-format, tambah sheet, grafik (ChartObjects), refresh pivot (PivotTables/RefreshAll), calculate+save (`xl_excel_com_action`).
- Izin folder, consent UI, backup sebelum tulis, audit, nilai lewat environment variable anti-injeksi.
- Riset: COM Automation = object model Excel penuh di Windows; Office JS hanya di dalam add-in Excel; VSTO/COM add-in Windows-only dan butuh instalasi/registrasi; OLE embedding container lama berisiko, tidak dipilih.
