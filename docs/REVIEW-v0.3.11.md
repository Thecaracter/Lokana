# Review v0.3.11 — ribbon tetap 0: restore ungated + instance persis + watchdog

Papah (PC v0.3.10): title bar Excel tampil, langsung Name
Box/formula bar, tab File/Home/Insert tidak ada, sheet tabs
tampil. Branch + PR; tidak merge/tag/release sebelum korektor
sign-off tertulis dan bukti PC Papah.

## Akar: v0.3.10 perlu, tidak cukup (veto korektor)

Caption kembali (title bar tampil) tapi ribbon tetap 0, jadi
strip caption bukan satu-satunya akar. Title bar ada + tab
tidak ada = ribbon host height 0 / Visible=false /
HideRibbon / auto-hide display-option. Bukan geometri (pane
flush, title bar di dalam pane), bukan minimized (tab akan
tersisa), bukan Protected View/Read-Only (ribbon + tab tetap
tampil di sana; bar kuning PV di bawah ribbon).

Kenapa restore v0.3.10 melewatkannya:

1. **Restore ter-gate probe Height**: SHOW.TOOLBAR + Visible
   hanya jalan bila COM `Height < 40`. Height adalah tinggi
   logis command bar, bukan rect child MsoCommandBar terukur;
   Height nominal (atau probe throw) melewatkan restore persis
   saat host child 0.
2. **Reassert instance salah**: `GetActiveObject` mengembalikan
   instance tertua di ROT, belum tentu yang tertempel;
   mismatch hanya dicatat, restore mengenai Excel lain.
   Sekali jalan sesudah glue; collapse sesudahnya (resize,
   panel drag, switch layanan) tidak pernah dicek lagi.
3. **Monitor buta ribbon**: hanya rect-glue; fit bisa
   "OK persis pane" di atas ribbon 0 dan anti-churn mengunci.
4. **Fight tak terukur**: bila Office menambah lagi
   WS_EX_APPWINDOW/owner/maximize, glue melawan tiap 120ms
   (FRAMECHANGED thrash) tanpa counter di diag.
5. **Error COM parsial**: error pertama per grup, Visible /
   HideRibbon / display-options / ProtectedView / ReadOnly /
   registry tidak diprobe, return SHOW.TOOLBAR dibuang.

## Perbaikan (veto 1–10)

1. Akar di atas; klaim jujur: belum terbukti di PC Papah.
2. Probe+pulihkan HideRibbon/auto-hide/display-options, bukan
   hanya MinimizeRibbon: `GetPressedMso('HideRibbon')` toggle
   hanya bila pressed; display-options
   `RibbonDisplayOptionsShowTabsAndCommands` dieksekusi hanya
   bila probe sukses dan belum terpilih (id invalid throw,
   verbatim, tidak dieksekusi buta); auto-hide lewat
   SHOW.TOOLBAR + Visible + DisplayFullScreen=false.
3. Restore **tanpa gate Height** (`Restore-LokanaRibbon`
   bersama untuk open + reassert): probe throw atau Height
   sehat tapi child rect 0 tetap SHOW.TOOLBAR + Visible +
   settle 400ms + re-probe. Semua error verbatim per langkah.
4. Syarat sukses: verdict/status GAGAL terlihat bila ribbon
   host akhir 0/belum penuh (`RIBBON: HILANG/BELUM PENUH`,
   status embed menyebutnya, fit TIDAK TERVERIFIKASI).
   Excel tidak ditutup paksa — workbook Papah tidak
   dikorbankan untuk verdict; watchdog terus mencoba.
   Keputusan ini eksplisit untuk korektor.
5. Reassert instance/workbook/hwnd persis tertempel:
   `AccessibleObjectFromWindow(OBJID_NATIVEOM)` pada child
   EXCEL7 jendela tertempel → Window.Application instance itu;
   aktifkan window + workbook target; GetActiveObject hanya
   fallback dan mismatch = restore TIDAK diterapkan, bukan
   sukses. Probe `wb.ReadOnly`, `ReadOnlyRecommended`,
   `ProtectedViewWindows.Count`.
6. Urutan akhir: COM restore di open → glue → reassert
   sesudah glue → ribbon watchdog di monitor 120ms (mencakup
   resize/panel buka-tutup-drag/switch kembali; budget reset
   saat transisi hidden→visible; cooldown 4s, maks 6×/open;
   tidak menghidupkan Excel yang disembunyikan).
7. Verdict diag dari child **MsoCommandBar atas** h>=100 +
   visible + lebar ≥½ jendela; `client_top_inset` diag saja.
   `orig_style` native bit-per-bit di diag.
8. Inventaris deviasi dari native: popup/maximize/minimize/
   appwindow/owner/corner/noactivate/framechanged + counter
   `glueFight` style/ex/owner. Anti-fight: berhenti mencabut
   APPWINDOW sesudah 8× Office menambahnya lagi (taskbar
   button kalah penting dari ribbon).
9. Read-Only diagnosis di COM diag (poin 5) + registry
   ribbon state probe **read-only** (Options values
   Ribbon/Toolbar/QAT/XML/FullScreen + Excel.officeUI bytes;
   registry pengguna tidak pernah diubah/dihapus).
10. Test: unit pure-logic probe-throw, Height sehat rect 0,
    HideRibbon, wrong-instance, fit tak terverifikasi bila
    ribbon 0, watchdog throttle/cap, anti-fight; harness
    dummy kini punya child MsoCommandBar h=110 + EXCEL7 dan
    assert verdict/orig/deviasi/fight/fit; feature test
    assert tidak ada gate Height tersisa.

Fit panel buka/tutup/drag, hide service switch/modal, login
Muse side-panel persisten: jalur lama tidak diubah; watchdog
hanya menambah reassert saat ribbon belum penuh dan Excel
visible.

## Cara Papah verifikasi

Buka Excel di Lokana → title bar + tab File/Home/Insert +
ribbon penuh harus terlihat dan bisa diklik; drag panel
Muse; pindah layanan lalu kembali. Detail teknis harus
memuat `RIBBON: OK penuh (MsoCommandBar atas h=...>=100)`,
`attach=nativeOM hwndCOM=... hwndTertempel=...` (sama),
`ribbonHeight=...->... ribbonVisible=...->True`,
`protectedViewWindows=... wbReadOnly=...`. Bila ribbon masih
hilang, satu screenshot Detail teknis menunjukkan lapis yang
gagal: attach, Height/Visible/HideRibbon, MsoCommandBar h,
glueFight, registry.

## Batasan

- Belum tes PC Papah (wajib sebelum klaim sembuh/sign-off).
- CI tidak punya Excel berlisensi; harness membuktikan
  geometri + verdict + diag, bukan ribbon Excel asli.
- Id display-options kandidat bisa throw di sebagian versi
  Excel; error-nya verbatim dan restore utama tidak bergantung
  padanya.
- Title bar Excel tetap terlihat di pane (trade-off v0.3.10).
- Installer belum Authenticode-signed; ARM64 belum run-test
  hardware asli; nama Lokana belum clearance trademark.
