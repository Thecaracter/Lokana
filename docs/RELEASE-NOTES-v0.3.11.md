# Lokana v0.3.11

## Bahasa Indonesia
- **Ribbon Excel masih hilang di v0.3.10 — diperbaiki lapis
  berikutnya.** Title bar sudah kembali tapi tab
  File/Home/Insert tetap tidak ada: ribbon host-nya yang
  height 0 / tersembunyi (HideRibbon/auto-hide), dan restore
  v0.3.10 ter-gate probe tinggi COM sehingga bisa melewatkan
  pemulihan persis saat ribbon benar-benar hilang. Sekarang
  restore selalu jalan tanpa gate, diverifikasi ulang sesudah
  settle, dan diulang watchdog selama ribbon belum penuh.
- Reassert kini mengenai instance Excel yang persis tertempel
  (bukan instance Excel lain yang kebetulan berjalan), dengan
  aktivasi window/workbook target; instance salah dilaporkan
  sebagai gagal, bukan sukses.
- Verdict ribbon dari rect child MsoCommandBar atas
  (h>=100, visible, lebar): fit tidak lagi disertifikasi
  "OK" di atas ribbon hilang, dan status Excel menyebut
  terus terang bila ribbon hilang/belum penuh.
- Detail teknis: Height/Visible/HideRibbon/display-options
  sebelum-sesudah, Protected View + Read-Only, registry
  ribbon state (probe read-only), orig_style native
  bit-per-bit, inventaris deviasi frame, dan counter
  perlawanan style — satu screenshot cukup untuk diagnosis.
- Klaim jujur: belum terkonfirmasi di PC pengguna; CI tidak
  punya Microsoft Excel berlisensi.

## English
- **Excel ribbon still missing in v0.3.10 — next layer
  fixed.** The title bar came back but File/Home/Insert tabs
  did not: the ribbon host itself was height 0 / hidden
  (HideRibbon/auto-hide), and v0.3.10's restore was gated on
  a COM height probe that could skip recovery exactly when
  the ribbon was truly gone. Restore now always runs
  ungated, re-verifies after settling, and a watchdog repeats
  it while the ribbon is not full.
- Reassert now targets the exact glued Excel instance (not
  another running Excel), activating its window/workbook;
  a wrong instance is reported as failure, never success.
- Ribbon verdict from the top MsoCommandBar child rect
  (h>=100, visible, wide): fit is no longer certified "OK"
  over a missing ribbon, and Excel status says plainly when
  the ribbon is missing/not full.
- Diagnostics: Height/Visible/HideRibbon/display-options
  before-after, Protected View + Read-Only, registry ribbon
  state (read-only probe), native orig_style bit-per-bit,
  frame deviation inventory, and style-fight counters — one
  screenshot is enough to diagnose.
- Honest claim: not yet confirmed on a user's PC; CI has no
  licensed Microsoft Excel.
