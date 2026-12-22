# REVIEW v0.3.17 — Excel child-embed sejati (gerbang utama)

Status: **belum terbukti di PC Papah**. CI hijau bukan bukti
ribbon; acceptance PC di bawah yang menentukan. Jangan
merge/tag/release sebelum corrector + PC test.

## Koreksi yang dijawab

v0.3.16 free-native: ribbon awal muncul, tetapi Excel
ngambang sebagai jendela top-level sendiri — tab taskbar
sendiri, dan sesudah pindah WA lalu kembali ribbon hilang.
Free-native **ditolak sebagai pengalaman akhir**.

## Beda jalur awal vs return (akar regresi switch)

- Awal: COM reassert `activate=true` + SetForegroundWindow
  + tunggu ribbon Full.
- Return lama: `SW_HIDE` saat pergi, lalu
  `SW_SHOWNOACTIVATE`/`SWP_SHOWWINDOW|NOACTIVATE` +
  topmost-pulse, fokus sengaja dikembalikan ke Lokana, dan
  watchdog reassert `activate=false` sesudah cooldown
  15 detik. Excel tidak pernah diaktifkan ulang, jadi
  ribbon host tidak layout ulang.
- Bukti sejenis: VirtuaWin — menyembunyikan XLMAIN dengan
  SW_HIDE membuat ribbon/menu Excel hilang saat kembali;
  perbaikan mereka "hide by moving window" (move-hide
  offset), persis pola regresi Papah.

## Arsitektur pilihan: child-embed (default)

XLMAIN menjadi **child HWND sejati** dari jendela utama
Lokana, urutan MSDN: style dulu, lalu SetParent.

- Style: `WS_CHILD|WS_CLIPSIBLINGS|WS_VISIBLE`; cabut
  `WS_POPUP|WS_CAPTION|WS_SYSMENU|WS_MIN/MAXBOX|
  WS_THICKFRAME|WS_MIN/MAXIMIZE`. Excel dibuka + ribbon
  Full terverifikasi jalur open sebelum reparent pertama.
- Switch WA/modal/lock/tab nonaktif: **move-hide** ke
  koordinat client (-10000,-10000) ukuran sama, tidak
  pernah SW_HIDE — layout ribbon tidak disentuh.
- Return: pindah balik ke pane (koordinat child), z-order
  sibling teratas, tanpa topmost-pulse/SHOWWINDOW, lalu
  aktivasi sekali: SetForegroundWindow(Lokana) +
  AttachThreadInput sesaat + SetFocus(EXCEL7) + detach.
  Dialog modal Excel terbuka = tidak mencuri fokus.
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
  menghapus risiko. Caption strip bisa memengaruhi
  Quick Access Toolbar/title Excel.
- Keyboard/focus lintas proses (AttachThreadInput sesaat)
  perlu dibuktikan: ketik cell, shortcut ribbon, Alt-Tab.
- CI tidak punya Excel berlisensi; harness dummy membuktikan
  geometri/style/switch 5x/move-owner/churn nol, bukan
  ribbon Excel asli.

## Acceptance PC Papah (wajib, urutan ini)

1. Buka Excel: terasa di dalam pane, ribbon Full klikable.
2. WA -> Excel **5x**: ribbon Full klikable setiap return.
3. Taskbar hanya Lokana satu identitas; Alt-Tab wajar,
   Excel tidak tampil terpisah.
4. Gerak/resize/minimize/restore Lokana: Excel menyatu.
5. Modal/service lain tidak bleed ke pane Excel.
6. Edit cell + save; tutup tab kotor minta keputusan.
7. Idle: diag churn 0, tidak ada jendela CMD.
8. Bila gagal: kirim baris diag `mode=child-embed ...`
   (ownerAktual, hideMethod, ribbonHealthPost) + screenshot.
