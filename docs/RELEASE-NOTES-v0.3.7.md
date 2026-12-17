# Lokana v0.3.7

## Bahasa Indonesia
- Excel menempel persis pane: tepi kiri/atas/kanan/bawah dihitung
  dari tepi pane (bukan lebar dibulatkan terpisah), jadi tidak ada
  gap 1px di kanan/bawah pada layar 125%/150%.
- Panel Muse dibuka/ditutup/drag: Excel mengikuti tepi panel
  yang sebenarnya. Drag panel 260–640px (di jendela sempit
  maks lebar jendela −220px; restore/resize memakai clamp yang
  sama). Catatan jujur: pane WhatsApp menyusut tetap 380px,
  jadi kesamaan persis dengan pane WA hanya pada lebar panel
  default 380px; saat drag ke lebar lain, Excel flush dengan
  panel, bukan dengan pane WA.
- Excel tidak lagi bisa tembus ke layanan lain karena race
  monitor: hide/resize/monitor kini serial dengan nomor urut,
  termasuk hide yang datang selama Excel masih dibuka via COM
  dan hide dari modal/popup/layanan lain (satu antrean yang
  sama; hide tidak bisa ditimpa resize yang sudah antre).
- Rect basi dari drag cepat tidak lagi menang: sinkronisasi
  rect serial, yang terakhir selalu dipakai.
- Bila Excel mendarat salah (menolak ukuran sekali, menggeser
  dirinya, inset frame berubah), glue mencoba lagi berkala
  dengan backoff sampai fit — tidak dikunci permanen di posisi
  salah. Clamp ukuran minimum Excel yang terverifikasi tidak
  membuat churn, dan dicek ulang berkala bila minimumnya hilang.
- Manifest exe kini menyatakan dpiAwareness=PerMonitorV2
  (sebelumnya tidak ada sama sekali), jadi koordinat fisik di
  layar 125%/150% tidak divirtualisasi Windows. CI mem-parse
  RT_MANIFEST dari exe hasil build dan gagal bila absen.
- Jendela sempit: Excel tidak lagi dipaksa minimum 200px
  menimpa panel; bila Excel sendiri menolak ukuran sekecil
  pane, Detail teknis menulis "TIDAK BISA FIT" dengan angkanya.
- Excel tertempel tidak lagi punya tombol taskbar sendiri dan
  sudutnya kotak rata pane.
- Detail teknis jauh lebih lengkap: nomor urut, waktu, sumber
  bounds (DWM/fallback), inset frame, percobaan, verdict fit,
  style/ex-style, DPI jendela + awareness, monitor + work area,
  dan state COM Excel (WindowState aplikasi/workbook, jumlah
  jendela/workbook) — screenshot satu panel cukup untuk audit.
- Bukti CI baru: harness Windows dengan jendela dummy meniru
  frame Excel di proses terpisah, di-glue kode produksi yang
  sama, mencetak target vs visible per skenario (panel, drag,
  matriks ukuran, skala, origin negatif, hide/show, clamp,
  race monitor, pemulihan mendarat-salah, inset kustom sesudah
  strip, target negatif, fokus/z-order). Skala 125%/150% di
  harness adalah simulasi aritmetika mapping, bukan bukti DPI
  monitor asli.

## English
- Excel glues flush to the pane: left/top/right/bottom edges are
  rounded as edges, so no 1px right/bottom gap at 125%/150%.
- Muse panel open/close/drag: Excel follows the real panel
  edge. Panel drag is 260–640px (window width −220px on narrow
  windows; restore/resize use the same clamp). Honest note:
  the WhatsApp pane still shrinks by a fixed 380px, so exact
  WA-pane equality holds only at the default 380px panel width;
  dragged to any other width, Excel stays flush with the panel,
  not with the WA pane.
- No more Excel bleed-through from the monitor race:
  hide/resize/monitor are serialized with sequence numbers,
  including a hide that lands while Excel is still opening via
  COM and hides from modals/popups/service switches (one shared
  queue; a queued resize can no longer overtake a hide).
- Stale drag rects no longer win: rect sync is serialized and
  coalesced, last rect always applies.
- If Excel lands wrong (refuses a size once, shifts itself,
  frame insets change), glue retries on a backoff schedule
  until it fits — never locked permanently in the wrong place.
  A verified Excel minimum-size clamp causes no churn and is
  rechecked periodically in case the minimum clears.
- The exe manifest now declares dpiAwareness=PerMonitorV2
  (previously absent entirely), so physical coordinates at
  125%/150% are not virtualized by Windows. CI parses
  RT_MANIFEST from the built exe and fails if it is absent.
- Narrow windows: Excel is no longer forced to a 200px floor
  over the panel; if Excel itself refuses a pane-sized window,
  Detail teknis reports "TIDAK BISA FIT" with the numbers.
- Glued Excel no longer gets its own taskbar button and its
  corners are square with the pane.
- Much richer Detail teknis: sequence, timestamp, bounds source
  (DWM/fallback), frame insets, attempts, fit verdict,
  style/ex-style, window DPI + awareness, monitor + work area,
  and Excel COM state (app/workbook WindowState, window and
  workbook counts) — one screenshot audits the whole path.
- New CI evidence: a Windows harness with a dummy Excel-frame
  window in a separate process, glued by the same production
  code, printing target vs visible per scenario (panel, drag,
  size matrix, scales, negative origin, hide/show, clamp,
  monitor race, wrong-landing recovery, custom inset after
  strip, negative targets, focus/z-order). The 125%/150%
  harness scales simulate mapping arithmetic, not real
  per-monitor DPI.
