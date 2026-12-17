# Review v0.3.7 — harness bukti rect Excel + korektor B1–B9

Papah: Excel v0.3.6 masih tidak fit seperti pane WA. Dua worker:
Syifa ngoding (dokumen ini) + Syifa korektor dengan veto release.
Tidak merge/tag/release sebelum korektor sign-off tertulis.

Basis main: `4da542346fa1ec2b3b9d9691d88a18ddcf1da186` (PR #18 v0.3.6).
PR v0.3.7: https://github.com/Thecaracter/Lokana/pull/19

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

## Perbaikan

- `src-tauri/src/embed_glue.rs` (baru): satu jalur produksi glue,
  `pane_target` murni (tepi dibulatkan, flush tepi client),
  `frame_insets` plausibility 0–64px, `compensated_window_rect`,
  state machine `apply_resize/apply_hide/monitor_tick` dengan
  generation + lock dipegang selama glue (B1), anti-churn memory
  untuk clamp settle (B3), strip style+ex-style, owner hanya bila
  berubah, SWP_NOZORDER glue rutin, corner DWM square (B6),
  error mapping terlihat tanpa fallback DPR (B4), diag lengkap:
  seq, timestamp, sumber bounds DWM/fallback, inset, percobaan,
  verdict fit/TIDAK BISA FIT, style+exstyle, DPI owner/Excel,
  awareness, monitor+work area, skala JS vs DPI (B5/B9).
- JS: dedupe dihapus, sync serial+coalesce rect terakhir menang
  (B2); drawer_w dari offsetWidth, panel closing tidak dihitung
  (B8). CSS breakpoint panel 330/320 mati dihapus; panel 380 =
  Rust drawer_width, drag inline 260–640 (B8).
- COM diag: appWindowState, wbWindowState, windows, workbooks
  di Detail teknis (B7/B9).
- CI: harness Windows + dump manifest DPI exe (B5).

## Harness (bukti angka)

`src-tauri/tests/embed_glue_harness.rs`: dummy Excel proses
terpisah, PerMonitorV2, style awal persis Excel
(caption+thickframe+APPWINDOW+WINDOWEDGE), di-glue kode produksi
yang sama. Skenario: panel tutup/buka, drag 260/320/480/640,
drag 20 langkah, matriks jendela 900/1280/1920 × drawer
0/260/380/640, lebar ganjil 1401 skala 1.25/1.5 (simulasi
aritmetika mapping, bukan DPI monitor asli — jujur), origin
260,170 dan -60,80, hide/show, maximized, frame dipulihkan
dummy, clamp minimum 480×320 (diag TIDAK BISA FIT + churn
WM_WINDOWPOSCHANGED/style/fokus = 0 setelah settle), race
monitor vs hide/resize (hidden tetap hidden, rect+diag akhir =
generation terakhir), minimize/restore owner. Assert tiap tepi
visible == target toleransi maks 1px (rounding/DWM).
Invisible border pre-glue dicetak; delta=0 → log INCONCLUSIVE,
bukan lulus diam-diam.

Angka CI (Test run 50061718995, screen CI 1024x768, dummy style
awal 0x14cf0000 exstyle 0x40100, pre-glue inset DWM (7,0,7,7)
delta>0 terukur; sesudah glue style 0x94000000 exstyle 0x0).
Semua skenario fit: edges_d=(0,0,0,0) ticks=1, visible == target
persis (toleransi assert 1px, hasil 0px):

| skenario | target (x,y,wxh) | visible |
|---|---|---|
| panel tutup s1.0 | 144,115 1308x817 | sama |
| panel buka 380 | 144,115 928x817 | sama |
| drag 260/320/480/640 | 1048/988/828/668 x817 | sama |
| drag 20 langkah final 640 | 144,115 668x817 | sama |
| matriks 900 drawer 0/260/380/640 | 808/548/428/168 x717 | sama |
| matriks 1280 drawer 0/260/380/640 | 1188/928/808/548 x817 | sama |
| matriks 1920 drawer 0/260/380/640 | 1828/1568/1448/1188 x917 | sama |
| ganjil1401 s1.25 drawer 260/380/640 | 965/815/490 x807 | sama |
| ganjil1401 s1.5 drawer 260/380/640 | 881/701/311 x796 | sama |
| origin 260,170 / -60,80 | 344,245 / 24,155 728x717 | sama |
| hide/show, maximized, frame-restore | 144,115 928x817 | sama |
| clamp min 480x320 target 168x617 | visible 480x617, diag TIDAK BISA FIT, churn poschanged 58->58 stylechanged 6->6 fg tetap | terdefinisi |
| race monitor hide | hidden tetap, gen=2 | lulus |
| race final drawer260 | 144,115 1048x817 gen=3 diag seq=3 | lulus |
| minimize/restore owner | hide lalu show+fit | lulus |

Diag produksi contoh (panel tutup): seq=1, client owner
1384x861 origin (68,71), sx=sy=1.000, target 144,115 1308x817,
sesudah sama sumber=DWM, inset 0, percobaan=1, fit OK,
DPI owner=96 excel=96 awareness=PerMonitorV2, monitor
(0,0)-(1024,768) work (0,0)-(1024,720).
Unit tests: 112 passed. Harness: 1 passed, ALL PASS.
CI final head 73d74f7: Test run 50066552319 success, Build run
50066552360 success (x64/x86/ARM64 + Linux/macOS build-check).
Manifest exe (B5): dump CI tidak menemukan string
dpiAware/dpiAwareness di exe (hanya string diag kita) — awareness
proses produksi dibuktikan baris DPI di Detail teknis di PC
Papah, bukan manifest.

## Keputusan B7 (workbook state)

- Workbook xlMaximized + aplikasi xlNormal hanya diset saat open;
  reopen file sama early-return tanpa reassert COM (diag COM dari
  open pertama tetap tampil). Risiko: user un-maximize workbook
  manual → tidak mengisi frame sampai file dibuka ulang.
- Workbook kedua (SDI) membuka jendela Excel baru yang TIDAK
  ditempel; Protected View juga tidak ditempel. Ganti file:
  WM_CLOSE async ke Excel lama lalu COM spawn baru — dialog simpan
  Excel bisa menahan; status error tampil, bukan grid buatan.
- Instance Excel lama user: COM New-Object bisa memakai instance
  berjalan; diag windows/workbooks menunjukkan jumlahnya.
  NC hit-test ribbon = milik Excel, tidak diubah.

## Koreksi antar-worker

- Fase 1 korektor: B1–B6, B8, B9 wajib tutup; B7 keputusan+diag.
  Jawaban per blocker = perbaikan di atas + harness/unit test.
- Fase 2: _menunggu audit diff korektor_.

## Batasan jujur

- Belum terkonfirmasi di PC Papah; CI tidak punya Microsoft
  Excel berlisensi, dummy meniru frame/clamp, bukan Excel asli.
- Skala 1.25/1.5 di harness = simulasi aritmetika mapping.
- Pane WA sama persis dengan Excel hanya pada drawer default
  380px; saat drag, Excel mengikuti tepi panel nyata (WA tetap
  menyusut 380) — Excel flush panel, itu yang terlihat benar.
- Installer belum Authenticode-signed; ARM64 belum run-test
  hardware asli; nama Lokana belum clearance trademark.
