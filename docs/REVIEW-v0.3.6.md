# Review v0.3.6 — Excel fit persis pane WA + diagnostics rect

Pak melaporkan v0.3.5 Excel masih tetap tidak fit seperti pane WhatsApp.
Audit seluruh jalur rect (bukan tebak rect lagi):

## Temuan audit
1. **Workbook window xlNormal (v0.3.4)**: COM menyetel
   `$wb.Windows.Item(1).WindowState = -4143`. Itu jendela workbook di
   dalam frame Excel; xlNormal membuatnya tetap pada ukuran tersimpan
   di dalam frame, tidak mengisi pane. Yang harus xlNormal adalah
   jendela aplikasi (`$excel.WindowState`), workbook harus
   xlMaximized (-4137) agar mengisi frame.
2. **Rect JS hanya menyusut untuk agentPanel**: drawer notifikasi /
   unduhan yang terbuka tidak menyusutkan Excel, padahal pane WA
   menyusut untuk drawer mana pun (Rust `drawer_width`).
3. **Lebar panel tidak sama**: CSS `#agentPanel` final 360px, Rust
   `drawer_width` 380px — tepi panel, pane WA, dan Excel tidak pernah
   sepakat saat panel terbuka.
4. **Tidak ada kompensasi invisible border**: verifikasi lama memakai
   `GetWindowRect`; jendela borderless bisa punya border resize tak
   terlihat sehingga rect "cocok" tetapi yang terlihat lebih kecil
   (gap kanan/bawah). Sekarang memakai DWM extended frame bounds
   (visible bounds) dan kompensasi delta sampai visible == target.
5. **Rect diputuskan pengukuran DOM** (`panel.left/top`): transform/
   transisi/state panel bisa menggeser hasil. Sekarang backend
   menghitung pane sendiri persis `service_bounds` WA (x=76, y=44,
   sampai tepi kanan/bawah jendela) minus strip drawer terisi yang
   dikirim JS (`drawer_w`, termasuk lebar drag). JS x/y/w/h hanya
   untuk diagnostics.
6. **Popup Buka file tertutup Excel** (owned window di atas Lokana),
   sehingga Detail teknis tidak bisa di-screenshot. Popup file kini
   termasuk modal: Excel sembunyi saat popup terbuka.

## Diagnostics (Detail teknis)
`xl_excel_embed_diag` mengembalikan teks screenshot-able: versi
Lokana, pane JS, pane backend logis, client rect owner + origin,
skala fisik sx/sy, target fisik, Excel sesudah (visible bounds),
GetWindowRect, style, zoomed, visible. Ditampilkan di Detail teknis
(`wsDiag`) dan di-refresh saat popup file dibuka / Excel ditempel.
Monitor 120ms dan resize menyimpan diag terbaru; dedupe JS tidak
bisa menyembunyikan rect basi karena monitor selalu glue rect
tersimpan dan diag menunjukkan target vs sesudah.

## Review 5 pass
1. Jalur rect: JS drawer_w -> Tauri command -> Rust pane otoritatif ->
   mapping client/vw -> SetWindowPos -> verifikasi visible bounds ->
   kompensasi. Tidak ada jalur kedua yang menimpa rect.
2. Panel buka/tutup/drag/resize/DPI: drawer_w dari tepi nyata drawer
   mana pun; syncDrawerStrip + drag handler + interval 450ms +
   monitor 120ms; mapping dari client rect owner, bukan DPR.
3. Ribbon atas / no gap / no offset: workbook xlMaximized di frame,
   aplikasi xlNormal, WS_MAXIMIZE di-strip, visible bounds == pane.
4. No bleed: hide saat switch layanan/modal/popup/login tetap;
   popup file kini juga menyembunyikan Excel.
5. Regresi: toggle Muse | API Key, ikon saja, backend teknis
   di-hide bukan dihapus, updater, COM control izin/backup/audit.

## Batasan jujur
- Belum terkonfirmasi di PC Pak; CI tidak punya Microsoft Excel
  berlisensi. Diagnostics Detail teknis adalah bukti yang diminta
  bila masih tidak fit: screenshot menunjukkan persis langkah mana
  yang meleset (target vs sesudah).
- Installer belum Authenticode-signed; ARM64 belum run-test hardware
  asli; nama Lokana belum clearance trademark/domain/legal.
