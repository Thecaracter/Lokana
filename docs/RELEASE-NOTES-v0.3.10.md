# Lokana v0.3.10

## Bahasa Indonesia
- **Ribbon Excel hilang diperbaiki dari akarnya.** Versi
  sebelumnya mencabut caption/frame jendela Excel saat
  menempelkannya di pane — dan ribbon Office hidup di frame
  itu, jadi yang tersisa hanya Name Box/formula bar tanpa tab
  File/Home/Insert. Sekarang frame Excel dipertahankan utuh:
  title bar hijau + tab + ribbon penuh tampil di pane, persis
  Excel asli. Title bar ikut terlihat adalah trade-off
  disengaja: ribbon wajib menang.
- Excel yang ribbon-nya auto-hide/minimized dipulihkan
  otomatis (probe tinggi ribbon + SHOW.TOOLBAR), diverifikasi
  lagi sesudah ditempel, dan error COM kini tampil apa adanya
  di Detail teknis.
- Detail teknis diperkaya: tinggi ribbon sebelum/sesudah,
  child window ribbon (MsoCommandBar), style jendela, dan
  verdict ribbon — satu screenshot cukup untuk diagnosis.
- Klaim "ribbon utuh" diturunkan sampai terkonfirmasi di PC
  pengguna; CI tidak punya Microsoft Excel berlisensi.

## English
- **Missing Excel ribbon fixed at the root.** Previous
  versions stripped Excel's caption/frame when gluing it into
  the pane — and the Office ribbon lives in that frame, so
  only the Name Box/formula bar remained, with no
  File/Home/Insert tabs. Excel's frame now stays intact:
  green title bar + tabs + full ribbon show in the pane,
  exactly like real Excel. The visible title bar is a
  deliberate trade-off: the ribbon must win.
- Auto-hidden/minimized ribbons are restored automatically
  (ribbon-height probe + SHOW.TOOLBAR), re-verified after
  gluing, and COM errors now appear verbatim in diagnostics.
- Richer diagnostics: ribbon height before/after, ribbon
  child window (MsoCommandBar), window style decode, and a
  ribbon verdict — one screenshot is enough to diagnose.
- The "full ribbon" claim is downgraded until confirmed on a
  user's PC; CI has no licensed Microsoft Excel.
