# Review — ribbon host 0 + read-only + kedip (sesudah v0.3.11)

Papah (PC v0.3.11): frame caption kembali tapi host ribbon
tetap 0; file jatuh read-only; jendela console berkedip.
Branch + PR; **tidak merge/tag/release sebelum korektor
sign-off tertulis dan bukti PC Papah**. Dokumen ini tidak
mengklaim sembuh: CI tidak punya Microsoft Excel berlisensi,
harness membuktikan geometri/diag/logika murni, bukan ribbon
Excel asli.

## Versi: sengaja tidak dinaikkan di branch ini

Papah minta kembali 0.3.10 sampai bisa. Tag `v0.3.10` dan
`v0.3.11` sudah ada dan tidak bisa dipakai ulang (tag
immutable; installer/updater butuh versi monoton naik).
Branch ini tetap 0.3.11 di semua file versi. Patch berikut
(0.3.12) hanya dibuat bila release teknis memang wajib —
sesudah korektor sign-off + bukti PC Papah — dan alasannya
dijelaskan saat itu, bukan dinaikkan sembarangan sekarang.

## 1. Kedip console

Akar: GUI tanpa console spawn powershell/cmd tanpa
`CREATE_NO_WINDOW`; Windows membuat console window baru yang
berkedip tiap COM jalan (open/reassert/watchdog/edit).

- `src-tauri/src/hidden_cmd.rs`: satu-satunya pintu spawn,
  `creation_flags(0x0800_0000)` di Windows, no-op di
  macOS/Linux. Semua 11 titik spawn lama (powershell COM,
  explorer, open/xdg-open, installer) lewat helper ini.
- `xl_open_external` Windows: `cmd /C start` diganti
  `ShellExecuteW` "open" (pola `open_file` lib.rs).
- Feature test grep: tidak ada `Command::new` di luar
  `hidden_cmd.rs`, tidak ada spawn `cmd`.

## 2. Read-only / lock file

Akar: COM edit/action `New-Object` + Visible tanpa
Close/Quit/Release memegang lock sesudah PowerShell keluar;
Reopen `excel_com_open` membuat instance kedua yang membuka
file yang sama read-only; `DisplayAlerts=$false` permanen
menelan dialog File in Use; diag membaca `ActiveWorkbook`
(workbook yang bisa salah).

- `Close-LokanaExcel` (finally di edit/action/status):
  `$wb.Close($false)`, DisplayAlerts dipulihkan ke nilai
  awal, `$excel.Quit()`, `ReleaseComObject`, GC finalizer —
  lock lepas sebelum PowerShell keluar. Pengecualian hanya
  embed open (instance memang harus hidup tertempel).
- Aksi baca membuka ReadOnly eksplisit (tidak ambil lock);
  aksi tulis + edit cek `$wb.ReadOnly` langsung sesudah
  Open dan throw jelas menyebut FullName, bukan Save gagal
  samar.
- Reopen file sama: tidak open ulang; reassert instance
  persis tertempel + aktivasi sekali.
- Ganti file: tunggu instance lama mati (lock lepas) maks
  3 detik sebelum COM open; diag `tungguLockLepasMs=`,
  `prevHwndHidup=` bila dialog simpan menahan.
- Diag workbook target (bukan ActiveWorkbook):
  `wbFullName`, `wbReadOnly`, `writeReserved`,
  `writeReservedBy`, `wbReadOnlyRecommended`,
  `protectedViewWindows`, `ownerFile`/`ownerName` (~$),
  `zoneId` (Zone.Identifier). Status embed menyebut
  READ-ONLY terang-terangan bila `wbReadOnly=True`.
- JS dedupe: auto-open kedua `xlOpenFile` untuk file sama
  yang sudah tertempel tidak invoke lagi
  (`xlEmbedOpenKey`); manual retry tetap jalan.

## 3. Ribbon host 0

Deviasi glue dari native yang belum pernah A/B dihapus
sebagai variabel, hati-hati satu per satu:

- `glued_style(cur, orig)`: style native dipertahankan
  persis termasuk `WS_POPUP`; hanya maximize/minimize
  (state + box) dicabut. Pengecualian sempit: sisa strip
  versi lama (orig caption ada, cur kehilangan caption)
  dipulihkan dari orig. `WS_VISIBLE` selalu dari cur.
- Strip `WS_EX_APPWINDOW` dihapus (tombol taskbar Excel
  dibiarkan native); DWM corner donotround dihapus.
- Owner + `SWP_NOACTIVATE` dipertahankan karena fungsional
  (hide/minimize/z-order/fokus; harness mengunci
  show-tidak-mencuri-fokus + z-order di atas owner).
- `Visible=$true` sebelum `Workbooks.Open`; sesudah COM
  open Rust menunggu child MsoCommandBar atas terukur
  h>=40 maks 2,5 detik sebelum glue (`msoWaitMs`/`msoTopH`
  di diag, timeout jujur).
- Aktivasi Excel sekali: reassert pasca-glue Fresh
  `activate=1`; watchdog `activate=0`; Reopen aktivasi di
  reassert-nya dan tidak diulang pasca-glue.
- Id `RibbonDisplayOptionsShowTabsAndCommands` dibuang
  (tidak terverifikasi ada di Excel asli, kemungkinan
  selalu throw).
- HideRibbon hanya di-toggle bila child MsoCommandBar
  terukur h=0 (`hideRibbonGateChildH=`); sebelum glue
  childH=-1, tidak toggle buta.
- Watchdog berhenti spawn bila COM melaporkan ribbon sehat
  (Height akhir >=100, Visible akhir True) tapi child
  tetap Hilang: restore berikutnya tidak mengubah apa pun,
  spawn berulang hanya kedip + risiko lock. Reset saat
  open/transisi visible. Diag menyebut alasannya.
- Diag: `orig_style` native, `deviasiDariNative`,
  `glueFight`, `excelPid`, `jumlahEXCEL.EXE` (instance
  kedua pemegang lock terlihat), hwnd Excel/owner.

Fit panel buka/tutup/drag, hide service switch/modal,
login Muse side-panel persisten: jalur lama tidak diubah.

## Test

- Unit murni: glued_style native persis (popup kept,
  max/min dicabut, leftover dipulihkan, idempotent),
  HideRibbon gate child_h, watchdog_should_stop
  (COM sehat child 0 berhenti; COM sakit lanjut;
  tabs-only lanjut), CREATE_NO_WINDOW flag.
- Harness dummy: caption/thickframe kept, max/min box
  dicabut, APPWINDOW native dibiarkan, diag PID/jumlah,
  skenario lama (panel/drag 260–640, matriks, race, clamp,
  reject, shift, fokus/z-order, minimize, target negatif,
  hide/show, NC 96px) tetap.
- Feature test grep kedip/read-only/ribbon di atas.

## Cara Papah verifikasi (wajib sebelum klaim sembuh)

Buka Excel di Lokana: tidak ada kedip console; title bar +
tab File/Home/Insert + ribbon penuh terlihat dan bisa
diklik; edit cell via COM lalu buka lagi file yang sama
tidak read-only; ganti file tidak read-only; drag panel
Muse; pindah layanan lalu kembali. Detail teknis harus
memuat `RIBBON: OK penuh`, `excelPid=… jumlahEXCEL.EXE=1`,
`wbReadOnly=False`, `msoTopH>=100`. Bila ribbon masih
hilang, satu screenshot Detail teknis menunjukkan lapis
yang gagal — dan watchdog akan berhenti spawn dengan
alasan tertulis, bukan berkedip terus.

## Batasan jujur

- Belum terkonfirmasi di PC Papah; CI tanpa Excel
  berlisensi. Harness ≠ ribbon asli.
- Title bar + tombol taskbar Excel tampil (native persis;
  ribbon menang atas kosmetik).
- Installer belum Authenticode-signed; ARM64 belum
  run-test hardware asli; nama Lokana belum clearance
  trademark.

## Korektor VETO iterasi 2 (PR #24, 4 syarat wajib)

1. **Watchdog-stop reset hide→visible + Reopen.** Akar:
   tick memeriksa `STOPPED` sebelum `!visible`, jadi hide
   saat stopped tidak mengosongkan `WAS_VISIBLE`; show
   berikutnya bukan transisi dan watchdog mati permanen.
   Fix: keputusan murni `watchdog_tick_decision` menangani
   `!visible` sebelum stopped (unit kunci
   `watchdog_stop_resets_on_hide_then_visible`); reset
   watchdog kini Fresh **dan** Reopen (lama hanya
   `spawn_monitor`/Fresh); penyelesaian inflight basi
   (`open_id` berganti/opening) tidak memasang `STOPPED`
   sesudah reset Reopen.
2. **Reopen reassert WindowState.** Reassert COM (dipakai
   Reopen, Fresh pasca-glue, watchdog) kini memasang
   application `xlNormal` (-4143) + workbook target
   `xlMaximized` (-4137) sebelum aktivasi/ribbon restore,
   diag `appWindowState=a->b wbWindowState=c->d
   windowStateErr=[...]`. Lama hanya Fresh open yang
   memasangnya; drift state pada Reopen tak pernah pulih.
3. **Gate HideRibbon absent.** `unwrap_or(0)` lama mengubah
   child absent (`None`) jadi "terukur h=0" dan membuka
   gate toggle. Fix fungsi murni
   `hide_ribbon_gate_child_h`: absent = -1 (belum terukur,
   jangan toggle), selaras desain `childH=-1` dan
   `ribbon_restore_plan` (toggle hanya `Some(0)`); unit
   kunci `hide_ribbon_gate_absent_is_minus_one_not_zero`.
4. **Harness dummy WS_POPUP.** Varian
   `LOKANA_HARNESS_POPUP=1` (`WS_POPUP|WS_OVERLAPPEDWINDOW`)
   dijalankan serial di akhir harness yang sama: glue/fit
   panel 380/drag 260/panel tertutup, hide show=false,
   show lagi fit + fokus tidak dicuri + z-order di atas
   owner, popup/caption/thickframe dipertahankan, max/min
   box dicabut, churn nol. Klaim harness tidak diturunkan;
   tetap harness ≠ Excel asli berlisensi (bukti PC Papah
   tetap wajib, versi tetap 0.3.11, tidak merge/tag/release
   sebelum korektor sign-off).


## Status akhir: korektor SIGN-OFF + release uji v0.3.12

Korektor memberi SIGN-OFF pada head PR #24 `a467881`.
PR #24 di-merge ke main (`6b00dd0`), lalu versi dinaikkan
0.3.11 -> 0.3.12 khusus sebagai nomor teknis release uji
(lihat `docs/REVIEW-v0.3.12.md`): tag v0.3.10/v0.3.11 sudah
ada dan updater hanya menerima versi lebih tinggi dari yang
terpasang, jadi nomor lama tidak bisa dipakai ulang untuk
installer uji. Ini bukan klaim ribbon sembuh — bukti PC
Papah tetap wajib dan belum ada saat release uji dibuat.
