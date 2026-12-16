# Review v0.2.0 — Microsoft Excel asli di dalam Lokana

## Aturan versi
Update besar menaikkan nomor tengah (0.2.0), patch kecil menaikkan angka terakhir.

## Permintaan
Excel beneran dibuka DI DALAM Lokana seperti WhatsApp Web, bukan redirect,
bukan grid buatan yang disama-samakan. Layout: tengah Excel asli, sidebar
Muse tetap ada untuk kontrol/chat, header/sidebar lain bisa hide.
Grid buatan bukan tampilan utama dan tidak disebut Excel.

## Riset primer
- Microsoft Learn `Application.Hwnd`: handle jendela top-level Excel dari
  COM Automation. https://learn.microsoft.com/en-us/dotnet/api/microsoft.office.interop.excel._application.hwnd?view=excel-pia
- Microsoft Learn `SetParent`: mengubah parent window; DPI awareness beda
  bisa error. https://learn.microsoft.com/windows/win32/api/winuser/nf-winuser-setparent
- Cross-process SetParent + WS_CHILD: parent/child wajib satu proses;
  Excel 2013+ crash saat WS_CHILD dipasang, tanpa WS_CHILD sheet readonly.
  OLE embedding deprecated, dukungan Office berakhir era 2010.
- Office Web/Excel for web di WebView2: butuh akun Microsoft 365/cloud,
  file lokal harus diunggah — bukan Excel desktop penuh, ditolak.
- LibreOffice embed/UNO: bukan Microsoft Excel — hanya fallback eksternal,
  tidak dijadikan tampilan utama.
- Microsoft: automation Office unattended/server-side tidak didukung;
  Lokana interaktif di desktop user sendiri, Excel terpasang milik user,
  lisensi Excel tetap lisensi user (Lokana tidak mendistribusikan Excel).

## Arsitektur terpilih
```
Lokana (Tauri)                          EXCEL.EXE (proses sendiri)
┌ sidebar layanan (hideable)            ┌─────────────────────────┐
│ header (hideable)                     │ ribbon Excel asli       │
│ ┌ pane tengah ───────────────┐  glue  │ formula bar asli        │
│ │ host rect  ◄───────────────┼────────┤ grid/sheet asli         │
│ └────────────────────────────┘        │ status bar asli         │
│ sidebar Muse (drawer kanan)          └─────────────────────────┘
└───────────────────────────────────  owned + borderless + rect pane
```
1. COM `Excel.Application` membuka workbook terizin, ambil `Hwnd`.
2. Win32: strip WS_CAPTION/THICKFRAME/SYSMENU/min/max, owner =
   jendela Lokana (GWLP_HWNDPARENT), SetWindowPos persis rect pane.
3. Monitor thread 120ms: mengikuti move/resize/minimize/DPI Lokana,
   sembunyi saat Lokana minimize/modal, deteksi Excel ditutup user.
4. Rect frontend menyusut saat sidebar Muse terbuka; modal picker
   menyembunyikan Excel sementara agar tidak menutupi dialog.
5. Kontrol: COM action/edit v0.1.8/v0.1.9 (izin, backup, audit,
   consent), agent/MCP tetap. Lepas = restore style jadi jendela
   normal; Tutup = WM_CLOSE, Excel bertanya simpan bila kotor.
6. Fallback jujur: Excel tidak terpasang/gagal tempel/non-Windows →
   pratinjau cadangan Lokana tampil dengan pesan jelas, tidak disebut
   Excel asli dan bukan tampilan utama saat Excel tersedia.

## Review 5 pass
1. Fungsi: auto-embed saat file dibuka, tombol manual, lepas, tutup,
   status, resize/hide, Muse sidebar coexistence.
2. Keamanan: path terkunci workspace berizin, nilai COM lewat env,
   macro mengikuti pengaturan Excel user, tidak ada bypass lisensi.
3. Stabilitas: tanpa WS_CHILD cross-process (penyebab crash), owned
   window resmi Win32, monitor memulihkan posisi, crash Excel =
   event closed + fallback, Lokana tidak ikut crash (proses terpisah).
4. UX: header/sidebar hide (Alt+6/7), Mode Fokus, Muse tetap,
   pratinjau cadangan disembunyikan saat Excel asli tertempel.
5. Rilis: feature test v0.2.0, Rust unit test embed, CI Windows
   x64/x86/ARM64, updater signature/latest.json.

## Batasan jujur
- Jendela Excel adalah owned borderless window yang ditempel persis di
  pane, bukan child HWND (child cross-process membuat Excel crash).
  Secara visual/fungsi Excel asli berada di dalam Lokana.
- Belum terkonfirmasi di PC user dengan Excel aslinya; CI tidak punya
  Microsoft Excel berlisensi untuk uji embed nyata.
- Dialog modal Excel (macro, save, recovery) muncul sebagai dialog
  Excel asli di atas pane; multi-workbook dalam satu instance Excel
  mengikuti perilaku Excel sendiri.
- Installer belum Authenticode-signed; ARM64 belum run-test hardware
  asli; nama Lokana belum clearance merek/domain.
