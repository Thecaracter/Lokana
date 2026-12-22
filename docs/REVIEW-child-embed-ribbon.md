# REVIEW v0.3.17 — Excel child-embed sejati (gerbang utama)

Status: **belum terbukti di PC Papah**. CI hijau bukan bukti
ribbon; acceptance PC di bawah yang menentukan. Jangan
merge/tag/release sebelum corrector + PC test.

## Koreksi yang dijawab

v0.3.16 free-native: ribbon awal muncul, tetapi Excel
ngambang sebagai jendela top-level sendiri — tab taskbar
sendiri, dan sesudah pindah WA lalu kembali ribbon hilang.
Free-native **ditolak sebagai pengalaman akhir**.

## Model kolaps ribbon — skenario TERPISAH (veto PR #29)

Tiga skenario berbeda, jangan dicampur jadi satu akar:

- **A. Caption-strip.** Office menggambar caption + Quick
  Access Toolbar + tab ribbon di strip non-client yang
  hanya ada selama `WS_CAPTION` dipertahankan. Mencabut
  caption mengkolapskan strip itu (bukti PC Papah
  v0.3.9/v0.3.10: title bar lalu langsung Name Box).
- **B. SW_HIDE/show saat switch.** Menyembunyikan XLMAIN
  lalu menampilkannya lagi mengkolapskan host ribbon saat
  kembali walau caption utuh (bukti sejenis VirtuaWin:
  hide-by-moving menyembuhkan; pola regresi switch
  WA->Excel v0.3.16, jalur return lama juga tidak pernah
  mengaktifkan Excel ulang). Hide/show sekali pada
  transisi reparent awal adalah skenario C, dimitigasi
  aktivasi+reassert jalur open sesudah glue pertama.
- **C. Reparent child lintas proses.** Risiko crash,
  input, dan fokus tersendiri; hanya PC Papah yang
  membuktikan.

Memperbaiki B (move-hide) **tidak** memberi izin melakukan
A (strip caption). Iterasi pertama PR #29 mencampur
keduanya dan harness dummy-nya tautologi (strip ribbon
dimodelkan tetap ada tanpa caption). Keduanya dikoreksi:
child mempertahankan caption/QAT, switch memakai
move-hide, harness memodelkan A dan B secara terpisah.

## Arsitektur pilihan: child-embed (default)

XLMAIN menjadi **child HWND sejati** dari jendela utama
Lokana, urutan MSDN: style dulu, lalu SetParent.

- Style: `WS_CHILD|WS_CLIPSIBLINGS|WS_VISIBLE` +
  **`WS_CAPTION|WS_SYSMENU` dipertahankan** (caption, QAT,
  dan tab ribbon Office tampil di dalam pane seperti Excel
  asli; caption ter-strip sisa versi lama dipulihkan glue).
  Yang dicabut hanya `WS_POPUP|WS_THICKFRAME|min/max box|
  WS_MIN/MAXIMIZE state` supaya Excel tidak bisa
  di-resize/minimize/maximize keluar pane. Tombol close
  sysmenu tetap ada: klik = WM_CLOSE Excel, dialog simpan
  Excel yang memutuskan. Drag caption dikoreksi glue
  monitor kembali ke pane. Excel dibuka + ribbon Full
  terverifikasi jalur open sebelum reparent pertama.
- Switch WA/modal/lock/tab nonaktif: **move-hide** ke
  koordinat client (-10000,-10000) ukuran sama, tidak
  pernah SW_HIDE — layout ribbon tidak disentuh (skenario B).
- Return: pindah balik ke pane (koordinat child), z-order
  sibling teratas, tanpa topmost-pulse/SHOWWINDOW, lalu
  aktivasi sekali: SetForegroundWindow(Lokana) +
  AttachThreadInput sesaat + SetFocus(EXCEL7) + detach.
  Dialog modal Excel terbuka = tidak mencuri fokus.
- `show(true)` pada child move-hidden kembali ke target
  pane terakhir; tanpa target/parent mati (orphan) restore
  jadi jendela normal terlihat, dan dialog Excel yang
  tersembunyi/di luar layar ditampilkan lagi — dialog
  simpan orphan tidak terjebak di offset.
- Watchdog: return-pending memicu probe segera; ribbon
  bukan Full = COM reassert `activate=true` sekali segera,
  lalu backoff normal. Cooldown 15 detik tidak menahan
  return pertama.
- Taskbar: child tidak punya tombol taskbar/Alt-Tab.
  `WS_EX_APPWINDOW` dicabut + `ITaskbarList::DeleteTab`
  sekali per reparent/transisi show sebagai sabuk.
  Detach/exit: SetParent(NULL), pulihkan style/exstyle
  asli, AddTab.
- Gerak/resize/minimize Lokana membawa Excel secara
  struktural (child), bukan dikejar glue tiap frame.
  Idle zero-touch dipertahankan (settled = nol panggilan).
- Fallback hanya eksplisit env (restart):
  `LOKANA_EXCEL_EMBED=free` free-native + WS_EX_TOOLWINDOW,
  `=legacy` owned lama. Default selalu child.

## Alternatif ditolak

- OLE in-place activation: objek dokumen, bukan aplikasi
  Excel penuh; ActiveX mati in-place, makro/Protected View
  bermasalah, implementasi container sangat besar.
- DWM thumbnail + input forwarding: gambar palsu, input
  rapuh, bukan Excel di dalam pane.
- WebView2 host native: tidak relevan untuk XLMAIN.
- AppUserModelID sama: hanya grouping, thumbnail tetap
  terpisah. WS_EX_TOOLWINDOW saja: taskbar hilang tetapi
  tetap ngambang. Owner transfer: akar masalah lama.

## Risiko jujur

- WS_CHILD lintas proses punya bukti crash/input-block
  pada Excel 2013 di project sejenis; Excel modern +
  urutan style-benars + show-dulu mengurangi, tidak
  menghapus risiko (skenario C).
- Caption+QAT di dalam child: apakah Office menggambar
  QAT persis seperti top-level, dan apakah drag caption/
  tombol close berperilaku wajar, wajib dibuktikan PC.
- Keyboard/focus lintas proses (AttachThreadInput sesaat)
  perlu dibuktikan: ketik cell, shortcut ribbon, Alt-Tab.
- CI tidak punya Excel berlisensi. Harness dummy
  memodelkan skenario A (caption-strip mengkolapskan host)
  dan B (SW_HIDE switch->show mengkolapskan host) secara terpisah
  dan membuktikan glue tidak memicu keduanya, plus
  geometri/style/switch 5x/move-owner/show-true/orphan/
  churn nol. Itu konsistensi model, **bukan bukti ribbon
  Excel asli**.

## Acceptance PC Papah (wajib, urutan ini)

1. Buka Excel: terasa di dalam pane, caption/QAT + ribbon
   File–View Full klikable.
2. WA -> Excel **5x**: ribbon Full klikable setiap return.
3. Taskbar hanya Lokana satu identitas; Alt-Tab wajar,
   Excel tidak tampil terpisah.
4. Gerak/resize/minimize/restore Lokana: Excel menyatu;
   drag caption Excel tidak meninggalkannya di luar pane.
5. Modal/service lain tidak bleed ke pane Excel; dialog
   Excel (mis. simpan) selalu terlihat.
6. Edit cell + save; tutup tab kotor minta keputusan.
7. Idle: diag churn 0, tidak ada jendela CMD.
8. Bila gagal: kirim baris diag `mode=child-embed ...`
   (ownerAktual, hideMethod, ribbonHealthPost) + screenshot.
