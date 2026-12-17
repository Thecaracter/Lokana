# Review v0.3.7 — harness bukti rect Excel + korektor B1–B9

Papah: Excel v0.3.6 masih tidak fit seperti pane WA. Dua worker:
Syifa ngoding (dokumen ini) + Syifa korektor dengan veto release.
Tidak merge/tag/release sebelum korektor sign-off tertulis.

Basis main: `4da542346fa1ec2b3b9d9691d88a18ddcf1da186` (PR #18 v0.3.6).
PR v0.3.7: https://github.com/Thecaracter/Lokana/pull/19
Head kode iterasi 2: `5ee211559703af7036c17d5c321434b499410d1b` (commit dokumen REVIEW ini di
atasnya, docs-only; run final commit dokumen dilaporkan di PR).

## Akar masalah yang terbukti di kode v0.3.6

1. **Race monitor (B1)**: `embed_monitor` snapshot state lalu glue
   di luar lock; hide/resize glue di dalam lock. Monitor bisa
   show Excel setelah hide (tembus ke layanan lain) dan menegakkan
   rect/diag lama setelah resize.
2. **Dedupe JS (B2)**: `xlEmbedLastRect` diset sebelum `await
   invoke`; invoke lama yang selesai belakangan menimpa backend,
   rect basi ditegakkan monitor 120ms selamanya.
3. **Floor 200px (B3)**: pane sah <200px (drag panel sampai
   innerWidth-220) dipaksa 200px overlap panel; clamp minimum
   Excel membuat SetWindowPos+FRAMECHANGED churn tiap 120ms.
4. **Rounding tepi (B4)**: x dan w dibulatkan terpisah; tepi
   kanan/bawah bisa meleset 1px dari tepi client pada viewport
   CSS pecahan (125%/150%). ClientToScreen/GetClientRect gagal
   diabaikan, fallback devicePixelRatio yang pernah bohong.
5. **Animasi drawer (B8)**: drawer_w diukur dari
   getBoundingClientRect saat drawerIn translateX(14px) →
   strip kurang 14px, Excel overlap tepi panel.
6. **Ex-style (B6)**: WS_EX_APPWINDOW/WINDOWEDGE tidak disentuh
   (tombol taskbar Excel sendiri, tepi frame terlihat);
   GWLP_HWNDPARENT diset ulang tiap tick.
7. **Kompensasi border**: iterasi percaya DWM bounds yang dibaca
   seketika setelah SetWindowPos (bisa basi satu frame komposisi)
   → delta kumulatif over-correct.

## Perbaikan iterasi 1

- `src-tauri/src/embed_glue.rs` (baru): satu jalur produksi glue,
  `pane_target` murni (tepi dibulatkan, flush tepi client),
  `frame_insets` plausibility 0–64px, `compensated_window_rect`,
  state machine `apply_resize/apply_hide/monitor_tick` dengan
  generation + lock dipegang selama glue (B1), anti-churn memory
  untuk clamp settle (B3), strip style+ex-style, owner hanya bila
  berubah, SWP_NOZORDER glue rutin, corner DWM square (B6),
  error mapping terlihat tanpa fallback DPR (B4), diag lengkap:
  seq, timestamp, sumber bounds, inset, percobaan, verdict
  fit/TIDAK BISA FIT, style+exstyle, DPI owner/Excel, awareness,
  monitor+work area, skala JS vs DPI (B5/B9).
- JS: dedupe dihapus, sync serial+coalesce rect terakhir menang
  (B2); drawer_w dari offsetWidth (B8).
- COM diag: appWindowState, wbWindowState, windows, workbooks
  di Detail teknis (B7/B9).
- CI: harness Windows (dummy proses terpisah, glue produksi).

Korektor MEMVETO iterasi 1 (head `fa5fe51`). Iterasi 2 di bawah
menjawab 5 syarat cabut veto satu per satu.

## Iterasi 2 — 5 syarat veto

### 1. B3 anti-churn hanya terverifikasi, sisanya retry backoff

`embed_glue.rs` GlueMemory kini menyimpan `verified/fails/
next_retry`. Memory hanya menekan re-glue bila fit tercapai
atau clamp minimum TERverifikasi (posisi persis, ukuran
ter-clamp ke atas di dimensi yang meleset, rect jendela stabil
di percobaan konfirmasi identik; diag "TIDAK BISA FIT
terverifikasi clamp"). Mendarat salah lain (inset basi,
SetWindowPos ditolak, Excel geser diri) = belum terverifikasi:
retry berkala backoff 100→200→400→800→cap 1000ms, diag
menulis jadwal retry + gagal ke-N, tidak dikunci permanen.
Jendela yang bergerak dari rect ingatan retry seketika; resize
eksplisit (force) melewati backoff; clamp terverifikasi dicek
ulang tiap 5 detik bila minimumnya hilang pada target sama.
Tick skip melaporkan inset TERUKUR (atau "tidak plausibel
(bukan 0)"), tidak pernah inset=0 palsu. Diag hide /
resize-visible=false kini baris pertama `seq=N visible=false`
+ alasan, diag rect terakhir di bawahnya.

Bukti harness (Test run 50092914938, tick monitor 60ms):
- Inset kustom sesudah strip (di bawah): pulih tick 1,
  percobaan=2, churn poschanged 63->63 stylechanged 7->7.
- SetWindowPos ditolak sekali: diag pertama TIDAK BISA FIT +
  "retry ~100ms (gagal ke-1)", bukan terverifikasi clamp;
  tick skip backoff ~99ms/~39ms inset terukur percobaan=0;
  pulih tick 3 target (204,165,1048x817) visible sama
  edges_d=(0,0,0,0); churn 65->65, 7->7, fg tetap.
- Dummy geser diri +37,+23 dua kali: edges_d=(37,23,37,23),
  backoff 100ms lalu 200ms (gagal ke-2), pulih tick 7
  edges_d=(0,0,0,0); churn 71->71, 7->7, fg tetap.
- Clamp 480x320 target 168x617: visible 480x617 diag
  terverifikasi clamp, churn 74->74; minimum dicabut pada
  target SAMA pulih tick 70 (~recheck 5 detik) fit OK.

### 2. B5 manifest dpiAwareness=PerMonitorV2 + assert RT_MANIFEST

Manifest bawaan tauri-build hanya Common-Controls, tanpa DPI
sama sekali (itu sebab dump iterasi 1 kosong). Kini
`src-tauri/windows-app-manifest.xml` (Common-Controls v6 +
dpiAware true/PM + dpiAwareness PerMonitorV2) ditanam via
`WindowsAttributes::app_manifest` di `build.rs`.
`.github/scripts/check-exe-manifest.ps1` mem-parse direktori
resource PE (RT_MANIFEST type 24 → id → bahasa → data entry),
mencetak XML, dan GAGAL (throw) bila dpiAwareness=
PerMonitorV2 atau Common-Controls absen — bukan grep string
diag. Dijalankan untuk x64/x86/ARM64. Di x64 exe juga
dijalankan: awareness jendela dibaca via
GetWindowDpiAwarenessContext + AreDpiAwarenessContextsEqual
(handle opaque, bukan nilai -4) dan di-assert PerMonitorV2.
Bukti Build run 50092914787: MANIFEST_RT id=1,
MANIFEST_DPI OK (1050 bytes) tiga arch,
RUNTIME_DPI_AWARENESS=PerMonitorV2 hwnd=524388 x64. Workflow mencetak
BUILD_EXIT/RUN_EXIT di setiap langkah build/test/harness.

### 3. B1/B2 serialisasi hide + placeholder sebelum COM

JS: satu antrean `xlEmbedChain` untuk hide+resize.
`xlEmbedHideNow` (5 call site: picker, link popup, login
Muse, hideExcelMain, sesudah open) masuk antrean yang sama,
tidak pernah di-coalesce hilang, dan pemanggil yang await
hide bangun sebelum job sesudahnya jalan. Sync berurutan
coalesce jadi satu job antre; `forceHide` = nilai TERAKHIR,
bukan OR (`xlEmbedQueuedForce` dihapus). Job membaca rect/DOM
saat eksekusi.
Backend: `xl_excel_embed_open` memasang placeholder state
(opening+open_id, excel_hwnd=0) SEBELUM COM; hide/resize
selama COM tercatat di visible/rect/gen dan menang saat
selesai (glue show=false, tanpa fokus, Excel tidak tembus).
Detach/close selama COM tercatat cancel dan diterapkan saat
selesai. Monitor tidak tick selama opening.

### 4. B7/B8 reopen, yatim, drag, cascade, closing

- Reopen file sama: WindowState di-reassert via COM yang sama
  (app xlNormal -4143, workbook xlMaximized -4137), bukan
  early-return; hide selama reassert menang; hwnd COM beda
  dari hwnd tertempel ditulis di diag COM.
- Ganti file (yatim): jendela lama di-restore ke frame/owner
  normal DULU (dialog simpan WM_CLOSE async terlihat dan bisa
  dijawab), baru WM_CLOSE; orig_style sebelum strip dibawa di
  placeholder dan dipakai lagi bila COM memakai instance/hwnd
  yang sama — tidak pernah menangkap style ter-strip sebagai
  "asli". restore() dengan orig_style=0 jatuh ke frame
  overlapped normal, bukan yatim borderless.
- SDI keputusan TETAP tertulis: jendela workbook kedua dan
  Protected View TIDAK ditempel; hanya jendela aplikasi Excel
  yang ditempel. Instance Excel lama user bisa dipakai COM;
  diag windows/workbooks menunjukkan jumlahnya.
- Drag panel: satu clamp `min(640, max(260, innerWidth-220))`
  untuk drag, restore localStorage, dan resize jendela
  (sebelumnya drag bisa >640 lalu restore mengecilkan diam-
  diam). Klaim docs/release notes dikoreksi: drag 260–640,
  pane WA hanya 380 sehingga kesamaan persis pane WA hanya
  pada panel default 380; drag lain Excel flush panel.
- Cascade: `.drawer` 360px pada <=900px dihapus; semua drawer
  satu formula min(380px,100vw-108px) = Rust drawer_width =
  #agentPanel di semua lebar.
- Panel closing ~110ms: strip masih ditempati sampai [hidden]
  (drawerStripOccupied), jadi xlEmbedRect menghitung
  offsetWidth panel closing — Excel tidak mengembang di bawah
  panel yang meluncur keluar; sesudah hidden syncDrawerStrip
  mengembang Excel ke pane penuh. Modal picker closing tetap
  menyembunyikan Excel (belum [hidden]).

### 5. Harness tambahan

- Inset nonzero SESUDAH strip: dummy WM_NCCALCSIZE kustom
  (8,6,8,6) di-arm muncul di tengah move glue. Bounds konten
  produksi = irisan DWM extended frame + client rect, jadi
  inset client terukur dan dikompensasi: tick 1 target
  (144,115,1048x817) visible sama win (136,109)-(1200,938)
  inset (8,6,8,6) src=client edges_d=(0,0,0,0)
  diag percobaan=2 — kompensasi benar-benar dieksekusi.
  Konsekuensi dinyatakan: rect jendela overshoot pane sebesar
  inset NC (strip NC menimpa chrome tetangga), konten flush.
- Fokus/z-order: show fg tetap (262208->262208) z dummy=10
  di atas owner=13; un-maximize fg tetap z sama. Glue tidak
  lagi SW_RESTORE: hide-dulu saat zoomed + strip +
  SWP_NOACTIVATE, HWND_TOP hanya transisi show, NOZORDER
  selain itu, fokus dikembalikan (AttachThreadInput fallback)
  bila tetap dicuri — dua kegagalan CI iterasi 2 membuktikan
  assert ini hidup sebelum perbaikan.
- Race hammer: 60x hide/resize bergantian melawan monitor
  10ms; final hide tetap hidden gen=64 diag seq=64
  visible=false; final resize drawer320 visible=target
  (144,115,988x817) edges_d=(0,0,0,0) gen=65.
- Minimize/restore owner: assert fit, bukan hanya visible:
  visible=target (144,115,988x817) edges_d=(0,0,0,0).
- Target negatif sungguhan: owner (-500,-200) target
  (-416,-125,728x717) visible sama edges_d=(0,0,0,0).
- Skenario iterasi 1 tetap: panel/drag 260/320/480/640,
  matriks 900/1280/1920 x drawer 0/260/380/640, ganjil 1401
  skala simulasi 1.25/1.5, origin, hide/show, maximized,
  frame-restore, clamp, race monitor — semua edges_d 0.
  Pre-glue inset (8,31,8,8) src=client; sesudah glue style
  0x94000000 exstyle 0x0. Unit tests 112 passed, harness
  1 passed ALL PASS, RUN_EXIT=0.

## CI final iterasi 2

Head kode `5ee211559703af7036c17d5c321434b499410d1b`: Test run 50092914938 success,
Build run 50092914787 success (x64/x86/ARM64 installer +
install test x64/x86, Linux/macOS build-check),
BUILD_EXIT=0/RUN_EXIT=0 tercetak di log. Commit dokumen
REVIEW ini di atas head kode (docs-only); run finalnya
dilaporkan di PR/laporan, bukan diklaim di sini sebelum ada.

## Keputusan B7 (workbook state)

- Reopen file sama me-reassert WindowState (iterasi 2);
  workbook xlMaximized + aplikasi xlNormal.
- Workbook kedua (SDI) membuka jendela Excel baru yang TIDAK
  ditempel; Protected View juga tidak ditempel. Ganti file:
  restore frame lama → WM_CLOSE async → COM spawn baru;
  dialog simpan Excel bisa menahan/menggagalkan COM, status
  error tampil dan jendela lama normal terlihat, bukan grid
  buatan dan bukan yatim borderless.
- Instance Excel lama user: COM bisa memakai instance
  berjalan; diag windows/workbooks + hwndCOM menunjukkan
  jumlah/instancenya. NC hit-test ribbon = milik Excel.

## Koreksi antar-worker

- Fase 1 korektor: B1–B9. Iterasi 1 menjawab; korektor
  MEMVETO head fa5fe51 dengan 5 syarat (anti-churn
  terverifikasi+backoff, manifest PerMonitorV2+assert
  RT_MANIFEST, serialisasi hide+placeholder COM, reopen/
  yatim/drag/cascade/closing, harness inset/fokus/hammer/
  minimize/negatif) + diag seq/visible, inset skip jujur,
  REVIEW run/head final, BUILD_EXIT/RUN_EXIT.
- Iterasi 2: kelimanya dikerjakan di atas dengan angka CI.
  Kegagalan CI selama iterasi 2 (fokus un-maximize dicuri,
  z-order show, parser manifest PowerShell, konteks DPI
  opaque) diperbaiki di produksi/workflow, bukan assert
  dilemahkan.
- Fase berikutnya: menunggu audit diff korektor + sign-off
  tertulis sebelum merge/tag/release.

## Batasan jujur

- Belum terkonfirmasi di PC Papah; CI tidak punya Microsoft
  Excel berlisensi, dummy meniru frame/clamp/inset, bukan
  Excel asli. Placeholder/hide-selama-COM dan reassert
  WindowState belum terbukti melawan Excel asli.
- Skala 1.25/1.5 di harness = simulasi aritmetika mapping,
  bukan DPI monitor asli; manifest+runtime awareness CI
  membuktikan proses PerMonitorV2, bukan fit di monitor Papah.
- Pane WA sama persis dengan Excel hanya pada drawer default
  380px; saat drag, Excel mengikuti tepi panel nyata.
- Installer belum Authenticode-signed; ARM64 belum run-test
  hardware asli; nama Lokana belum clearance trademark.
