# Lokana v0.3.12

## Bahasa Indonesia
- **Release uji, belum terbukti di PC pengguna.** Di
  v0.3.11 frame caption Excel kembali tapi host ribbon tetap
  height 0, file bisa jatuh read-only, dan jendela console
  berkedip. v0.3.12 adalah build uji untuk tiga akar itu
  sekaligus; ribbon hanya boleh disebut sembuh sesudah
  terkonfirmasi di PC pengguna dengan Microsoft Excel asli.
  CI tidak punya Microsoft Excel berlisensi.
- **Kenapa nomornya 0.3.12, bukan kembali 0.3.10?** Tag
  v0.3.10 dan v0.3.11 sudah terbit dan tidak bisa dipakai
  ulang, dan updater di aplikasi hanya menerima versi yang
  lebih tinggi dari yang terpasang (monoton naik). Memakai
  ulang nomor lama membuat installer uji tidak terdeteksi
  sebagai update dan bertabrakan dengan asset lama. Jadi
  0.3.12 murni nomor teknis supaya build uji ini bisa
  dipasang/di-update dan diuji — bukan tanda perbaikan
  sudah terbukti bisa.
- **Ribbon host 0:** style jendela Excel dipertahankan
  persis seperti native (termasuk WS_POPUP), hanya
  maximize/minimize yang dicabut; deviasi glue yang belum
  terverifikasi (strip APPWINDOW, DWM corner, id
  display-options) dihapus. Excel dibuat Visible sebelum
  workbook dibuka, glue menunggu child ribbon MsoCommandBar
  terukur, aktivasi hanya sekali, HideRibbon hanya
  di-toggle bila child terukur height 0 (absent = belum
  terukur, bukan 0), dan watchdog berhenti spawn bila COM
  sehat tapi child tetap 0 — dengan reset sesudah
  hide->visible dan Reopen. Reopen juga memasang ulang
  WindowState (aplikasi xlNormal, workbook xlMaximized).
- **Read-only:** proses COM sekali-jalan kini selalu
  menutup workbook, memulihkan DisplayAlerts, Quit, dan
  melepas COM object (finally), jadi lock file tidak
  tertinggal. Reopen tidak membuka instance Excel kedua;
  ganti file menunggu lock lama lepas; status READ-ONLY
  ditampilkan terang-terangan dengan diagnostik workbook
  target (FullName/WriteReserved/owner/ZoneId).
- **Kedip console:** semua spawn proses lewat satu pintu
  dengan CREATE_NO_WINDOW, dan `cmd /C start` diganti
  ShellExecuteW, jadi jendela console hitam tidak lagi
  berkedip saat COM jalan.
- Batasan jujur: installer belum Authenticode-signed,
  ARM64 belum run-test di hardware asli, nama Lokana belum
  clearance trademark.

## English
- **Test release, not yet proven on a user's PC.** In
  v0.3.11 Excel's caption frame returned but the ribbon
  host stayed height 0, files could fall back to read-only,
  and console windows flashed. v0.3.12 is a test build for
  all three root causes; the ribbon may only be called
  fixed after confirmation on a user's PC with real
  Microsoft Excel. CI has no licensed Microsoft Excel.
- **Why 0.3.12 instead of going back to 0.3.10?** The
  v0.3.10 and v0.3.11 tags are already published and cannot
  be reused, and the in-app updater only accepts a version
  higher than the installed one (monotonic). Reusing an old
  number would make this test installer invisible to the
  updater and collide with old assets. So 0.3.12 is purely
  a technical number so this test build can be installed,
  updated to, and tested — not a sign the fix is proven.
- **Ribbon host 0:** Excel's window style is kept exactly
  native (including WS_POPUP), removing only
  maximize/minimize; unverified glue deviations (APPWINDOW
  strip, DWM corner, display-options id) are gone. Excel
  is made Visible before the workbook opens, gluing waits
  for a measurable MsoCommandBar ribbon child, activation
  happens once, HideRibbon is toggled only when the child
  measures height 0 (absent means unmeasured, not 0), and
  the watchdog stops spawning when COM is healthy but the
  child stays 0 — resetting after hide->visible and
  Reopen. Reopen also reasserts WindowState (app xlNormal,
  workbook xlMaximized).
- **Read-only:** one-shot COM runs now always close the
  workbook, restore DisplayAlerts, Quit, and release the
  COM object (finally), so no file lock is left behind.
  Reopen no longer opens a second Excel instance; switching
  files waits for the old lock to clear; READ-ONLY status
  is shown plainly with target-workbook diagnostics
  (FullName/WriteReserved/owner/ZoneId).
- **Console flash:** every process spawn goes through one
  helper with CREATE_NO_WINDOW, and `cmd /C start` is
  replaced by ShellExecuteW, so black console windows no
  longer flash while COM runs.
- Honest limits: the installer is not Authenticode-signed,
  ARM64 is not run-tested on real hardware, and the Lokana
  name has no trademark clearance.
