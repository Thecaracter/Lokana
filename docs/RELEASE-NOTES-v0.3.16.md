# Lokana v0.3.16

Build uji PC: arsitektur free-native untuk ribbon Excel (PR #28). Ribbon **belum terbukti sembuh di PC pengguna** — CI hijau bukan klaim sembuh; CI tidak punya Microsoft Excel berlisensi.

## Bahasa Indonesia

- **Excel jadi window native bebas.** Excel tetap top-level window native tanpa owner transfer `GWLP_HWNDPARENT`, tanpa parent, dan tanpa strip style max/min. Itu deviasi yang diduga membuat layout docking Office kolaps: COM ribbon sehat (Height ±178, Visible True, HideRibbon False) tapi child `MsoCommandBar` tingginya 0 sehingga strip File..View hilang.
- **Position-sync intent saja.** Lokana hanya menyelaraskan rect Excel ke pane saat ada intent/perubahan geometri (maks 1-2 `SetWindowPos` NOACTIVATE); saat settled idle tidak ada sentuhan sama sekali (zero-touch), jadi Excel tidak dibuat berat/Not Responding oleh polling.
- **Cleanup legacy.** Window adopsi yang owner-nya Lokana (termasuk owner lama yang sudah mati pasca-restart/upgrade/crash) dibersihkan sekali ke 0 dan sisa strip lama dipulihkan ke native; owner pihak lain yang masih hidup dibiarkan.
- **Switch tab menunggu ribbon Full.** Tab lama tidak disembunyikan sebelum target terlihat; sesudah target visible ditunggu ribbon Full (maks 1,5 dtk) dan reassert COM hanya jalan bila sesudah tunggu ribbon tetap belum Full.
- **Detached/reattach.** User menggeser/maximize/minimize Excel sendiri sesudah settled tidak dilawan; klik tab/open atau kembali dari modal/layanan menempelkan lagi ke pane. Dialog modal Excel (mis. Save As) tidak ditutup raise.
- **Pane tidak tertutup Lokana sendiri.** Raise Excel memakai topmost-pulse sesaat (`HWND_TOPMOST` lalu `HWND_NOTOPMOST`, NOACTIVATE) karena `HWND_TOP` tidak melewati window Lokana yang foreground; Excel tidak menetap topmost dan fokus tidak dicuri. Dialog modal Excel tidak di-raise.
- **Diagnostik jujur.** Detail teknis menampilkan `mode=free-native`, `ownerAktual=`, style aktual, dan `ribbonHealthPost=`. Fallback berdampingan bila PC gagal: `LOKANA_EXCEL_NO_OWNER=0` = legacy owned+strip lama (restart wajib).

Acceptance PC (belum terbukti): diag `mode=free-native ownerAktual=0 ribbonHealthPost=Full`; buka 2-3 file, ribbon File..View + toolbar penuh terlihat dan klikable di tiap tab; switch tab cepat, panel drag, minimize/restore, pindah layanan/modal lalu kembali fit tetap dan fokus tidak dicuri; idle 60 dtk churn 0; geser/maximize Excel tidak dilawan lalu klik tab menempel lagi; Save As aman; edit/save tidak read-only; tanpa CMD berkedip; panel Muse tetap satu. Installer belum ditandatangani (unsigned); ARM64 belum diuji di perangkat ARM asli.

## English

- **Excel is a free native window.** Excel stays a native top-level window with no `GWLP_HWNDPARENT` owner transfer, no parent, and no max/min style strip. Those deviations are the suspected cause of the collapsed Office docking layout: the COM ribbon was healthy (Height ±178, Visible True, HideRibbon False) while the `MsoCommandBar` child was 0px tall, so the File..View strip vanished.
- **Intent-only position sync.** Lokana aligns the Excel rect to the pane only on intent/geometry change (at most 1-2 NOACTIVATE `SetWindowPos` calls); once settled it touches nothing (zero-touch idle), so polling cannot make Excel heavy or Not Responding.
- **Legacy cleanup.** An adopted window owned by Lokana (including a dead owner from before a restart/upgrade/crash) is cleaned back to owner 0 once and leftover legacy stripping is restored to native; a live third-party owner is left alone.
- **Tab switch waits for a Full ribbon.** The old tab is not hidden before the target is visible; after the target shows, Lokana waits for the ribbon to reach Full (max 1.5s) and only reasserts COM if it is still not Full after the wait.
- **Detached/reattach.** Moving/maximizing/minimizing Excel yourself after settle is not fought; clicking a tab/open or returning from a modal/service reattaches it to the pane. Excel modal dialogs (e.g. Save As) are never covered by a raise.
- **The pane is not covered by Lokana itself.** Raising Excel uses a momentary topmost pulse (`HWND_TOPMOST` then `HWND_NOTOPMOST`, NOACTIVATE) because `HWND_TOP` cannot pass the foreground Lokana window; Excel does not stay topmost and focus is not stolen. Excel modal dialogs are never raised over.
- **Honest diagnostics.** Technical details show `mode=free-native`, `ownerAktual=`, the actual style, and `ribbonHealthPost=`. Side-by-side fallback if the PC test fails: `LOKANA_EXCEL_NO_OWNER=0` = the old legacy owned+strip mode (restart required).

PC acceptance (not yet proven): diag `mode=free-native ownerAktual=0 ribbonHealthPost=Full`; open 2-3 files with the full File..View ribbon + toolbar visible and clickable on every tab; fast tab switch, panel drag, minimize/restore, service/modal switch and back keep the fit without stealing focus; 60s idle churn 0; moving/maximizing Excel is not fought and clicking a tab reattaches; Save As is safe; edit/save is not read-only; no flashing CMD; one Muse panel. Installer is unsigned; ARM64 is not run-tested on real ARM hardware.
