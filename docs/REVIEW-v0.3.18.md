# REVIEW v0.3.18 — satu instance Excel + error layperson

Status: implementasi lokal, BELUM terbukti di PC Pak. Jangan klaim
sembuh sebelum acceptance PC (child-embed, satu taskbar, ribbon
File–View klikable sesudah switch WA↔Excel berkali-kali, banyak
workbook tab terlihat, edit/save tidak read-only, idle zero-touch,
tanpa CMD berkedip, satu panel Muse kanan).

## Bukti screenshot v0.3.17

Ribbon Excel muncul, 2 tab file terlihat, banner error mentah
PowerShell: `attach=nativeOM hwndCOM=132760 hwndTertempel=67140
windowsInstance=[]` + `At line:90 char:5 throw ... CategoryInfo
OperationStopped ... FullyQualifiedErrorId`.

## Akar (dari kode, bukan tebakan)

1. `attach=nativeOM` berarti attach BERHASIL ke instance persis:
   `ATTACH_BODY_PS` (workspace.rs) mengambil `Window` lewat
   `AccessibleObjectFromWindow(OBJID_NATIVEOM)` pada child EXCEL7
   dari `hwndTertempel`, lalu `$excel = $win.Application`. EXCEL7
   adalah descendant window tertempel itu, jadi Application-nya
   menurut konstruksi adalah pemilik window tertempel — bukan
   instance lain, bukan ROT, bukan New-Object kedua.
2. Verifikasi sesudahnya salah level dan menolak instance benar:
   `$instanceBenar = ($hwndCOM -eq hwndTertempel) -or
   ($winHwnds -contains hwndTertempel)`.
   - `Application.Hwnd` di SDI = window workbook AKTIF instance,
     boleh workbook tab lain (132760) ≠ window tertempel yang
     diminta (67140). Kode sendiri mencatat ini di komentar
     excel_com_open, tapi verifikasi attach tetap memakainya.
   - `$excel.Windows` terenumerasi `foreach` menghasilkan `[]`
     pada screenshot padahal instance jelas punya window aktif
     (hwndCOM terisi): koleksi Windows tidak memuat window
     workbook tersembunyi/child-embed/move-offset, dan/atau
     enumerasi COM `foreach` di PowerShell kosong. `[]` bukan
     bukti instance beda.
   Jadi throw "Attach instance Excel beda" adalah false-reject
   verifikasi, bukan bukti dua instance. Jalur open memang sudah
   satu instance: Fresh memakai `com_attach_hwnd_any()` (tab hidup,
   aktif didahulukan), New-Object hanya bila belum ada tab hidup,
   probe yatim mengadopsi workbook existing sebelum open.
3. Error mentah tampil karena `run_powershell_raw` meneruskan
   stderr PowerShell apa adanya (`Excel asli/COM gagal: {stderr}`),
   dan UI (`xlErr` toast + `xlEmbedErrorText`) menampilkan string
   itu utuh. Tidak ada pemisahan pesan layperson vs detail teknis.

## Perbaikan v0.3.18

1. Satu instance, verifikasi benar level:
   - nativeOM diterima hanya dengan identitas terbukti:
     `winHwndNativeOM == hwndTertempel` atau window tertempel
     ada di window set; tidak ditolak hanya karena
     Application.Hwnd workbook aktif berbeda / Windows=[].
   - Koleksi window dibaca lewat indeks `Item(1..Count)` (bukan
     `foreach` COM) DAN lewat `Workbooks[].Windows.Item(1).Hwnd`
     (window workbook tersembunyi tetap terjangkau), jadi
     `windowsInstance`/`workbookWindowsInstance` diag nyata.
   - Fallback ROT yang beda instance: pulih dengan adopsi —
     enumerasi kandidat XLMAIN dari Rust (`hwnd:excel7:pid`),
     nativeOM tiap kandidat, adopsi hanya bila PID kandidat
     sama dengan PID window tertempel dan bukan 0
     (`LOKANA_XL_PID` dari GetWindowThreadProcessId) DAN
     (`win.Hwnd == hwndTertempel` atau window tertempel ada
     di set workbook-window-nya). Tidak membuka
     instance/copy kedua; throw hanya bila adopsi pun gagal.
2. Error UI dua lapis:
   - Semua kegagalan COM (stderr, timeout, spawn, wait,
     antrean penuh) dibungkus `layperson_com_error`; substring
     watchdog/refund (`COM Excel timeout`, `antrean penuh`)
     tetap di detail. Rust `sanitize_powershell_error`: buang
     baris stack mentah
     (`At line:`, `CategoryInfo`, `FullyQualifiedErrorId`, baris
     `+ throw`/excerpt) dari semua kegagalan COM.
   - `layperson_com_error`: pesan Bahasa Indonesia singkat untuk
     banner/toast + penanda `|||LOKANA_DETAIL|||` + diag
     terstruktur (attach, hwndCOM, hwndTertempel,
     windowsInstance, workbookWindowsInstance, winHwndNativeOM,
     attachErr) hanya di bagian detail.
   - UI: banner `xlEmbedError` menampilkan pesan layperson +
     tombol "Detail teknis" yang membuka/tutup diag; `xlErr`
     toast layperson saja, detail masuk area Detail teknis
     (wsDiag). Token internal (lokanaWbHwnd/lokanaFreshOpenError)
     tetap di bagian detail supaya parsing rollback tidak berubah,
     dan tidak pernah tampil di banner.
3. Versi 0.3.18 di semua pin + feature test mengunci ketiganya.

## Risiko acceptance PC

- Enumerasi `Windows.Item`/`Workbooks` pada instance child-embed
  belum teramati di PC Pak; bila tetap kosong, nativeOM tetap
  diterima (itu intinya) dan diag menunjukkan kosongnya.
- Adopsi kandidat ROT-beda hanya jalan bila kandidat env terisi
  (open/edit/action/close/reassert); jalur lain tetap throw
  layperson, bukan diam-diam instance kedua.
- Ribbon/taskbar/idle tidak diubah rilis ini; tetap wajib tes PC.

## Riset desain + ikon/logo (tambahan Pak, v0.3.18)

Referensi workspace admin premium yang diteliti (inspirasi
pola, BUKAN aset yang disalin): Linear (sidebar lebih redup
dari kanvas, hairline, satu aksen, ikon outline 16px stroke
tipis, teks 13px), Arc (sidebar sebagai ruang, chrome
tenang, konten jadi pusat), Raycast (tile ikon konsisten,
baris padat, aksen tunggal), Notion/Ferdium (rail layanan +
panel kanan). Pola itu yang diterapkan di UI pass v0.3.18:
hairline, satu aksen sky/teal kecil, tab pill, panel Muse
tenang. Sumber riset: ringkasan publik design-research
Linear/Arc/Raycast di GitHub (MichielMAnalytics/lifeos
design-research-inspiration; CasualOffice/doc-hub
01-reference-spas) — dibaca sebagai referensi, tidak ada
kode/aset yang diambil.

Lisensi ikon:
- Logo layanan existing di `ui/icons.js`: Simple Icons
  CC0 1.0 (sudah ada sebelum rilis ini; CC0 mencakup
  gambarnya, merek dagang tetap milik brand masing-masing,
  dipakai hanya untuk menunjuk layanan itu). Glyph generik
  existing: adaptasi Feather Icons (ISC).
- Lucide diteliti sebagai kandidat (ISC, fork Feather MIT)
  tetapi TIDAK diambil: icon set UI v0.3.18 digambar sendiri
  (inline SVG sprite `lk-plus/lk-x/lk-spark/lk-sheet/
  lk-clip/lk-folder/lk-file/lk-send`, grid 24, stroke 1.75,
  ujung bulat) supaya konsisten dan bebas lisensi pihak
  ketiga. Motif `lk-spark` = konstelasi logo Lokana.
- Logo Lokana existing #8 Premium Minimal Tech (huruf L
  navy + jaringan konstelasi, `ui/lokana-mark.png` /
  `lokana-icon.png`) dipertahankan apa adanya, tidak
  digambar ulang, tidak diganti logo internet.
