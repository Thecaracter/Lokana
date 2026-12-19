# REVIEW hang/berat v0.3.12 — audit akar + fix (belum terbukti di PC Papah)

Gejala: Excel `TEST DASAR.xlsx - Excel (Not Responding)`, blank pucat,
Name Box E14, ribbon File/Home/Insert hilang, berat banget.
Update finisher 19 Des 2026: korektor sign-off kuat PR #25 head
621673b, di-merge ke main (075be647), lalu bump teknis wajib
updater 0.3.12 -> 0.3.13 sebagai release UJI (nomor lama tidak
bisa dipakai ulang updater; Papah minta kembali 0.3.10 sampai
bisa, tetapi updater mewajibkan nomor naik). TIDAK ada klaim
sembuh sebelum acceptance PC di bawah lulus.

## Akar terbukti dari kode (sebelum)

1. Blocking berantai: command embed/COM sinkron di thread utama
   Tauri; lock `embed_state` dipegang selama glue Win32
   cross-process; `SetWindowPos`/style tanpa async ke Excel hung
   memblokir pemanggil sambil memegang lock; PowerShell COM
   `output()` tanpa timeout menggantung selamanya.
2. Fight geometri/style/owner: monitor 120ms (8,33/dtk) glue+diag
   penuh, frontend interval 450ms invoke resize force (2,22/dtk,
   melewati backoff), glue sampai 4 SetWindowPos + FRAMECHANGED
   tiap attempt, hide zoomed, fokus AttachThreadInput,
   EnumChildWindows ±25-29/dtk. Rect tak pernah fit persis =
   SetWindowPos sampai ±13/dtk tanpa henti. Excel tak pernah idle.
3. COM watchdog maks 6, reset tiap show/open, fresh open
   2 PowerShell, Add-Type compile tiap reassert, set
   unconditional, sleep 400ms, tanpa single-flight/timeout.
4. Dialog modal Excel tersembunyi tidak terdeteksi.
5. Ownership GWLP_HWNDPARENT sesudah CreateWindow tidak
   didukung docs; SetParent WS_CHILD cross-process juga
   berisiko — A/B flag diag disediakan, default tidak diganti.

## Fix

- Steady-state settled: monitor hanya membaca rect/style/owner/
  hung; idle 60dtk = 0 SetWindowPos/ShowWindow/style/owner/
  PowerShell/COM. Frontend polling 450ms dihapus (event:
  ResizeObserver/resize/drag/MutationObserver modal + dedupe
  geometry >1px frontend & backend, hide dedupe).
- Glue maks 2 SetWindowPos per perubahan geometri (attempt ke-2
  hanya koreksi inset/konfirmasi clamp), FRAMECHANGED hanya
  bila style berubah, token bucket retry target sama 1/2dtk,
  circuit breaker 30dtk sesudah 3 gagal, circuit hung
  IsHungAppWindow (glue/watchdog berhenti menyentuh Excel hung).
- Lock tidak dipegang selama glue/ShowWindow/COM/spawn
  (snapshot -> kerja di luar lock -> reacquire cek gen).
  Command embed/COM async (bukan thread utama).
- COM single-flight global, timeout kill PowerShell:
  open/edit/action/status 20dtk, reassert watchdog 8dtk.
  Excel tidak dibunuh saat timeout.
- Watchdog maks 2 reassert/open, cooldown 15dtk lalu 30dtk,
  show TIDAK me-reset budget/stopped (reset hanya open),
  dialog modal #32770 + hung = tidak spawn COM.
- PowerShell: Add-Type compile sekali ke DLL cache TEMP,
  set hanya bila probed salah, tanpa sleep 400ms, fresh open
  sehat = 1 PowerShell (reassert pasca-glue hanya bila ribbon
  belum penuh).
- Diag screenshot-able: watchdog state/attempts/inflight/
  hungStreak/hung/circuit/lastError/PID/dialogModal; counter
  style/owner/setWindowPos/frameChanged/showWindow + laju
  per menit; abNoOwner.
- A/B ownership: env `LOKANA_EXCEL_NO_OWNER=1` = tanpa transfer
  owner + tanpa strip max/min box, untuk dibandingkan di PC.
  Default tidak berubah tanpa bukti.

## Counter idle diam: sebelum -> sesudah

| Jalur | Sebelum | Sesudah |
|---|---|---|
| Monitor glue+diag penuh | 8,33/dtk | 0 saat settled (baca rect saja 2/dtk) |
| Frontend invoke resize/hide | 2,22/dtk | 0 (tanpa polling, dedupe) |
| EnumChildWindows | ±25-29/dtk | ±0,2/dtk (probe Full 5dtk) |
| SetWindowPos rect misfit | sampai ±13/dtk | retry maks 1/2dtk, circuit 30dtk |
| Watchdog COM | maks 6, reset tiap show | maks 2/open, 15/30dtk, tanpa reset show |
| COM timeout | tidak ada | kill PS 20dtk / reassert 8dtk |

## Acceptance PC Papah (belum terbukti)

- [ ] Buka TEST DASAR.xlsx: ribbon File/Home/Insert utuh klikable
- [ ] Edit + simpan cell tidak read-only, tidak Not Responding
- [ ] Diam 60dtk: diag churnPerMenit semua 0, tidak berat
- [ ] Drag panel/resize: Excel fit persis + refit, ribbon utuh
- [ ] Pindah layanan/modal: Excel hide, kembali tanpa spawn COM
- [ ] Login Muse side-panel persisten, Excel tetap tampil
- [ ] Tidak ada jendela CMD berkedip
- [ ] Bila masih hang: screenshot Detail teknis (watchdog +
      churnPerMenit + dialogModal + hung) untuk A/B no-owner

## Ronde 2: veto korektor PR #25 (9 blocker)

Belum terbukti di PC Papah; CI tidak punya Excel berlisensi.
(Ronde ini awalnya tanpa merge/tag/release; sesudah korektor
sign-off kuat, finisher merge + release UJI 0.3.13 — tetap
bukan klaim sembuh, acceptance PC di atas belum lulus.)

1. Fight style/owner/zoomed/visibility masuk token bucket
   yang sama dengan rect; 3 revert beruntun = circuit 30dtk
   + diag "Excel melawan", berhenti menyentuh. Reverts
   tidak reset oleh landed_fit, hanya stabil >=5dtk.
2. Satu glue-serializer mutex; semua Win32 cross-process di
   luar lock state; intent terakhir dicek sesudah glue.
3. Command COM/Excel spawn_blocking; antrean single-flight
   berdeadline; timeout kill tree proses; reader pipe
   berbatas; try_wait Err kill tree; cleanup DisplayAlerts
   + orphan WM_CLOSE dari marker sebisa mungkin + diag.
4. Monitor settled sleep 1000ms, glue/diag monitor maks
   1/dtk, diag penuh Enum maks 1/dtk, stabil eksplisit
   (bukan substring), clamp terverifikasi = settled, satu
   monitor per hwnd.
5. Frontend: lastSent/hidden hanya sesudah invoke sukses,
   drag throttle rAF + 50ms trailing, MutationObserver
   hanya modal dikenal (.picker/#scrim/#xlFilePopup)
   hidden/class/style + childList tanpa subtree.
6. DLL Oleacc nama hash konten SHA-256, compile temp unik
   + rename, load gagal hapus + compile ulang sekali.
7. churnPerMenit jendela geser 60dtk; show/hide dihitung
   sekali per transisi nyata, hide terhitung.
8. Watchdog hung pulih sesudah cooldown 30dtk tanpa reset
   budget; RPC rejected berhenti; inflight guard RAII +
   catch_unwind, diag jujur.
9. Test perilaku: fight berhenti, settled nol sentuhan
   lewat monitor_tick (harness), churn jendela, dedupe
   gagal frontend, observer/drag, DLL korup, kill/join/
   antrean logic murni.

Counter idle settled: monitor baca rect 1/dtk, sentuhan
Excel 0, EnumChild/EnumWindows 0 (diag penuh hanya sekali
sesudah diag murah), frontend invoke 0.
