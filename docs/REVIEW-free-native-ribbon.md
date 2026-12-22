# Review: arsitektur free-native ribbon Excel

Status: branch PR, korektor veto sign-off untuk
merge/release test; **ribbon belum terbukti sembuh
sebelum bukti PC Papah**. CI tidak punya Microsoft
Excel berlisensi; hijau CI bukan bukti ribbon sembuh.

## Bukti audit (masukan)

- COM ribbon sehat: Height ~178, Visible True,
  HideRibbon False, tapi child MsoCommandBar h=0.
  Artinya layout docking strip atas kolaps, bukan
  HideRibbon/minimize/DWM/DPI.
- Deviasi bersama kedua tab dari Excel native:
  owner transfer `GWLP_HWNDPARENT` sesudah CreateWindow,
  strip max/min state+box pada window live, `SW_HIDE`
  tab inactive sebelum target tampil, show
  NOACTIVATE, WindowState dipaksa (app xlNormal + wb
  xlMaximized) di open DAN tiap reassert/watchdog,
  reassert COM pada window hidden.
- `SetParent` + WS_CHILD terbukti buruk untuk Office
  (OLE mati), jadi bukan pilihan.

## Keputusan: free native

Excel tetap top-level window native **tanpa owner,
tanpa parent, tanpa strip style/exstyle**. Lokana
hanya position-sync rect ke pane pada intent/geometri
berubah (maks 1-2 SetWindowPos NOACTIVATE), settled
idle zero-touch. Fallback berdampingan bila PC gagal:
`LOKANA_EXCEL_NO_OWNER=0` = legacy owned+strip lama
(restart wajib). Env lama `=1`/unset = free-native
(default, no-op).

Sumber:
- SetWindowLongPtr / GWLP_HWNDPARENT mengubah owner
  top-level; window punya parent ATAU owner ATAU
  keduanya tidak, dan perubahan data window butuh
  SetWindowPos agar berlaku:
  https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-setwindowlongptra
- SetWindowPos SWP_NOACTIVATE tidak mengaktivasi;
  HWND_TOP mengubah z-order tanpa topmost:
  https://learn.microsoft.com/en-us/previous-versions/windows/embedded/aa453662(v=msdn.10)
- SDI Excel >=2013, Workbook.Windows(1).Hwnd,
  ribbon restore: lihat REVIEW-multi-workbook-tabs.md
  dan REVIEW-ribbon-readonly-kedip.md (sumber di sana).

## Implementasi

1. Default free-native: owner transfer + style strip
   keluar dari jalur default. Window adopsi yang
   owner-nya Lokana dibersihkan sekali ke 0, termasuk
   owner Lokana lama pasca-restart/upgrade/crash (hwnd
   owner sudah mati/se-proses; owner pihak lain yang
   hidup dibiarkan), dengan SWP_FRAMECHANGED agar
   perubahan owner/style berlaku. Sisa strip legacy
   dipulihkan: max/min box yang dicabut strip lama
   (caption utuh) dan frame caption yang hilang di
   cur+orig (orig tertangkap ter-strip saat adopsi)
   kembali native; restore/exit juga tidak
   meninggalkan window ter-strip. Diag: `mode=`,
   `ownerAktual=`, style aktual, `ribbonHealthPost=`.
2. Rect sync intent saja (Monitor/Geometry/Explicit),
   dedupe geometri, settled nol sentuhan, monitor
   tidak churn. Fokus Lokana raise Excel NOACTIVATE;
   dialog modal Excel = tidak raise.
   Modal/switch tetap hide.
2b. **Veto korektor CI merah (harness:790): invariant
   harness TIDAK dilemahkan.** Show sesudah hide dengan
   owner foreground menaruh dummy z=13 di bawah owner
   z=10: `HWND_TOP`+`SWP_NOACTIVATE` tidak melewati
   window foreground, dan tanpa owner itu berarti pane
   tertutup window Lokana sendiri di PC nyata (bukan
   artefak CI). Alternatif ditolak: aktivasi Excel lalu
   refokus Lokana (aktivasi owner menaikkan owner lagi
   + rebut fokus), topmost permanen (menutupi aplikasi
   lain), owner kembali (membatalkan free-native).
   Raise produk diperkuat **topmost-pulse sesaat**:
   `HWND_TOPMOST` lalu `HWND_NOTOPMOST`, keduanya
   NOACTIVATE/NOMOVE/NOSIZE, pada show transition,
   un-maximize/un-minimize reattach, intent Explicit
   yang menyentuh, dan monitor saat Lokana foreground
   tapi Excel terbaca di bawah Lokana (`z_above_owner`
   baca-saja, sembuh sendiri; sudah di atas = nol
   sentuhan, idle churn tetap 0). Excel tidak menetap
   topmost (harness mengassert `WS_EX_TOPMOST`=0
   sesudah show/reattach/popup; fokus yang dicuri
   SW_RESTORE reattach dikembalikan sebelum pulse-down
   supaya aktivasi owner tidak menaikkan owner lagi di
   atas Excel), status topmost native
   user tidak dicabut, dialog modal tetap tidak
   di-raise. Risiko sisa PC: pulse menyentuh exstyle
   topmost sesaat dua kali per raise; acceptance PC
   wajib membuktikan ribbon tetap Full + Save As aman
   sesudah raise, bukan hanya CI hijau.
3. Multi-tab: tab lama tidak di-hide sebelum target
   visible terverifikasi; sesudah target visible
   ditunggu ribbon Full (maks 1,5 dtk, diag
   `msoPostWait*`) dan reassert COM hanya bila
   sesudah tunggu ribbon tetap belum Full (bukan COM
   di tengah layout docking). Switch cepat tetap
   dedupe placeholder opening + antrean JS.
4. `wait_top_mso` menunggu health Full (h>=100,
   visible, lebar) sebelum glue; timeout jujur
   `msoWaitTimeout=`, `msoPreHealth=`, `msoPreTop=`.
   `visibleSebelumOpen` aktual dari COM, bukan hardcode.
5. `top_mso` hanya strip atas (status bar bawah tidak
   terpilih), cap child 128, gate HideRibbon hanya
   health Hilang terukur (h=0/invisible), PowerShell
   cermin persis `ribbon_restore_plan`, watchdog
   reset budget/stopped pada transisi hidden->visible
   (spawn pertama tetap menunggu backoff).
6. WindowState tidak dipaksa di reassert/watchdog;
   open minimal hanya minimized -> xlNormal, dicatat
   `windowStateDipaksa=`.
7. User geser/maximize/minimize Excel sesudah settled
   idle = detached, tidak dilawan (grace 1,5 dtk
   membedakan self-shift layout sesudah landing).
   Klik tab/open (Explicit) atau kembali dari
   modal/layanan (show transition) = reattach.
8. Unit test geometry/state/gate/top selection +
   harness dummy free-native (box utuh, owner 0,
   maximize detached, Explicit reattach).

## Risiko PC (belum terbukti)

- Tanpa owner, Excel bisa tertutup window lain /
  muncul di taskbar+Alt-Tab sebagai window sendiri
  (native). Raise-sekali saat Lokana foreground
  menutup celah pane tertutup Lokana sendiri, bukan
  aplikasi lain.
- Hide tab inactive + show NOACTIVATE masih ada
  (fungsional multi-tab/modal); bila strip atas tetap
  kolaps, variabel berikutnya adalah hide/show itu
  sendiri dan aktivasi COM.
- Workbook window state drift (MDI lama) tidak lagi
  dipaksa xlMaximized; SDI top-level diasumsikan.
- Detached: self-shift Excel >1,5 dtk sesudah landing
  bisa terbaca drag user; klik tab menempel lagi.

## Acceptance PC Papah

1. Buka 2-3 file: ribbon File..View + toolbar penuh
   terlihat dan klikable di tiap tab, diag
   `mode=free-native ownerAktual=0 ribbonHealthPost=Full`.
2. Switch tab cepat, panel drag, minimize/restore
   Lokana, pindah layanan/modal lalu kembali: fit
   tetap, fokus tidak dicuri, idle 60 dtk churn 0.
3. Geser/maximize Excel sendiri: tidak dilawan;
   klik tab: menempel lagi ke pane.
4. Dialog Excel (mis. Save As) tidak tertutup raise.
