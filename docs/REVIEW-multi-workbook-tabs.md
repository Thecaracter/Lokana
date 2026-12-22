# Review: multi-workbook tabs + ribbon per workbook

## Permintaan
Excel bisa banyak workbook sekaligus dengan pilihan/daftar
yang TERLIHAT (bukan dibagi 4 pane layanan), panel Muse
kanan tetap satu. Ribbon Excel penuh (File/Home/Insert/
Draw/Page Layout/Formulas/Data/Review/View + Clipboard/
Font/Alignment/Number) terlihat dan klikable di TIAP tab;
tab bar Lokana tidak boleh menutup/menggeser ribbon.

## Riset (sumber)
- Microsoft Learn `Application.Workbooks`: koleksi semua
  workbook terbuka di satu instance; `Workbook.Activate`
  mengaktifkan window pertama workbook; `Workbook.Saved`
  True bila tidak ada perubahan sejak simpan terakhir;
  `Workbook.Close(SaveChanges)` menutup dengan/tanpa simpan
  (SaveChanges diabaikan bila workbook tampil di window lain).
  https://learn.microsoft.com/en-us/office/vba/api/excel.application.workbooks
  https://learn.microsoft.com/en-us/dotnet/api/microsoft.office.interop.excel._workbook?view=excel-pia
- Excel >= 2013 = SDI: tiap workbook top-level window sendiri
  + ribbon sendiri, tetap satu instance secara default.
  `Workbook.Windows(1).Hwnd` = HWND window workbook itu;
  `Application.Hwnd` = window AKTIF instance (bisa workbook
  lain). https://www.ablebits.com/office-addins-blog/excel-workbooks-separate-windows-instances/
- File terkunci/read-only: owner file `~$nama` + instance
  lain yang membuka file yang sama; membuka copy kedua dari
  instance lain = read-only. Satu instance + dedupe tab
  menghindari itu. https://helpdeskgeek.com/excel-file-locked-for-editing-by-another-user/
- Ribbon hilang: auto-hide/HideRibbon (toggle ExecuteMso),
  MinimizeRibbon (tabs-only), SHOW.TOOLBAR("Ribbon",True),
  DisplayFullScreen, frame/caption dicabut (collapse),
  kompensasi inset atas mendorong ribbon keluar pane.
  Restore existing (probe + toggle hanya bila terukur)
  dipertahankan; sekarang dijalankan per workbook aktif
  sesudah aktivasi window target.
  https://www.wps.com/office-quick-solution/excel-data-problems/show-hide-or-minimize-the-excel-ribbon-with-vba/

## Akar masalah lama
State tunggal `Option<EmbedState>`; membuka file lain
me-restore + WM_CLOSE window lama. Daftar file hanya
recent tersembunyi di popup Buka file. Tidak ada tab.
Ribbon: reassert lama menganggap `Application.Hwnd` harus
sama dengan HWND tertempel — di SDI multi-window itu salah
saat workbook lain aktif, dan WindowState/CommandBars
mengikuti window aktif sehingga restore bisa mengenai
ribbon workbook lain.

## Desain window management
- Satu instance Excel (SDI), satu tab per file, HWND =
  `$wb.Windows.Item(1).Hwnd` per workbook.
- Tab aktif ditempel ke pane (glue/monitor/watchdog lama
  utuh, zero-touch saat diam, tanpa polling COM); tab lain
  window-nya disembunyikan (owned, lock file utuh seperti
  window Excel minimize; bukan lock yatim, bukan copy
  read-only).
- Dedupe per path ternormalisasi: file sama mengaktifkan
  tab existing, tidak pernah open ulang.
- Tab bar Lokana 40px di atas pane; `tab_h` di rect embed
  menggeser pane Excel ke bawah tab bar (geometry teruji),
  rect embed memuat title+ribbon+formula bar utuh.
- Tutup tab: probe `Workbook.Saved`; belum tersimpan =
  dialog Simpan/Buang/Batal; lalu `Workbook.Close(bool)`;
  Quit hanya bila Workbooks kosong (tab lain tidak mati).
  Tab terakhir = state kosong Buka file terlihat; tab aktif
  ditutup = tetangga diaktifkan. Workbook ditutup dari
  Excel sendiri = tab ikut tertutup, tetangga diaktifkan.
- Sesi persisten `excel-workbook-tabs.json` (daftar tab +
  aktif); restore saat panel Excel pertama dibuka: semua
  tab yang file-nya ada dibuka lagi (aktif terakhir), file
  hilang tetap tampil bertanda "hilang".
- COM edit/action/status tidak lagi Close workbook yang
  sudah terbuka sebagai tab dan tidak Quit instance yang
  masih berisi workbook lain.
- Diag Detail teknis: baris tab (jumlah/nama/aktif/hilang)
  + verdict ribbon workbook aktif dari glue/watchdog.

## Acceptance (PC Pak, belum terbukti)
1. Buka 2-3 file: tab terlihat, nama jelas, aktif jelas,
   + membuka lagi, x menutup, overflow scroll.
2. Switch tab cepat: window workbook benar, ribbon penuh
   File..View + toolbar terlihat dan klikable di tiap tab.
3. Edit di tab A, switch B, balik A: edit utuh, tidak
   read-only. Buka file yang sama lagi: tab existing aktif.
4. x tab kotor: dialog Simpan/Buang/Batal bekerja; x tab
   terakhir: state kosong Buka file.
5. Restart Lokana: tab sesi kembali, aktif sama; file
   dipindah: tab bertanda hilang.
6. Panel Muse buka/tutup/drag, resize, minimize: fit
   tetap, ribbon tidak tertutup tab bar, tidak ada CMD
   berkedip, idle 60 dtk churnPerMenit 0.
CI tidak punya Microsoft Excel berlisensi: hijau CI bukan
bukti ribbon/tab di PC.

## Perbaikan veto PR #27 (7 blocker)

1. Buka tab baru gagal: snapshot tab lama sebelum COM;
   semua error Fresh/Reopen (COM, hwnd mati, verifikasi
   gagal) me-rollback state+aktif+glue tab lama mengikuti
   intent visible terakhir. Window baru yang masih hidup
   terdaftar sebagai tab. Tutup-tetangga gagal mencoba
   kandidat kanan->kiri berikutnya. UI memulihkan diri
   dari state backend (`xlTabsRecoverUi`); klik tab aktif
   yang belum tertempel mencoba lagi, bukan no-op.
2. Detach menyimpan HWND + flag detached: klik tab
   re-glue window yang sama (tidak Fresh read-only), x
   menutup workbook lewat COM window itu. Detach selama
   COM mendaftarkan workbook baru sebagai detached dan
   melepas semua tab, tidak ada hidden yatim.
3. Satu instance SDI nyata: acquire COM attach instance
   pemilik tab (nativeOM) untuk Fresh/edit/action/status;
   New-Object hanya instance pertama. Workbook yang sudah
   terbuka dipakai apa adanya (keepWb hidup), instance
   existing tidak pernah di-Visible paksa/di-Quit, copy
   read-only baru ditutup lagi dan open gagal jujur.
4. Timeout COM close memakai varian attached tanpa
   orphan cleanup. DisplayAlerts dipulihkan dulu ke
   instance persis (nativeOM); orphan visible boleh
   WM_CLOSE (dialog simpan tampil), orphan hidden
   ditampilkan normal — tidak pernah WM_CLOSE hidden
   unsaved yang mem-bypass dialog simpan.
5. Multi-pick/drop/restore/klik tab/tutup/detach satu
   antrean serial UI (`xlEnqueueOpen`) dengan await nyata;
   polling xlEmbedBusy dibuang. Semua file jadi tab
   dengan urutan deterministik.
6. Workbook ditutup dari Excel: aktif pindah ke tetangga
   kanan, lalu kiri terdekat, file hilang dilewati
   (`neighbour_candidates`); UI mengaktifkan tab aktif
   baru itu, bukan tab pertama.
7. Exit normal memulihkan semua window tab jadi jendela
   Excel normal sebelum proses mati. Sesudah crash,
   sebelum glue/open/close workbook dicari di semua
   window XLMAIN lewat nativeOM (probe read-only) dan
   diadopsi — tab hidden yatim tidak dibuka copy kedua
   read-only; read-only yatim ditolak jujur dengan
   rollback tab lama.

Tab bar, tab_h, ribbon per tab, idle zero-touch (probe
hanya pada aksi eksplisit buka/edit/action/tutup/status),
zoom, dan panel Muse kanan dipertahankan. Regresi tiap
blocker: unit test murni Rust (`veto_pr27_blocker_decisions`,
`workbook_tabs_neighbour_right_then_left_skip_missing`)
+ feature tests UI/COM markers. CI tidak punya Microsoft
Excel berlisensi: hijau CI bukan bukti PC; acceptance
manual di atas tetap wajib sebelum merge/release.

## Perbaikan veto2 PR #27 (V1-V3)

V1. Fresh timeout/error sesudah `Workbooks.Open`: marker
HWND workbook (`hwnd|alerts0|wb`) ditulis segera sesudah
Open lolos cek read-only, sebelum Activate/WindowState/
ribbon/diag. Runner COM mempropagasikannya lewat token
error dan tidak meng-orphan-close window itu; jalur error
open mendaftarkan window hidup sebagai tab + persist sesi
SEBELUM rollback tab lama. Marker tidak sampai (hang di
dalam Open) = probe yatim jalur error + register window
hidup non-read-only yang sama. Window hidup selalu tab.

V2. Restore atomik resume: `xlTabsRestore` satu job
`xlEnqueueOpen` yang memanggil `xlTabActivateNow` langsung
(anti-deadlock). Pick/klik tab user antre di belakang
seluruh restore sehingga aktif akhir pilihan user; flag
restored hanya diset bila tuntas terverifikasi state
backend. Terputus (panel ditutup) atau tab gagal = show
berikut me-resume tab belum terbuka, target aktif sesi
diingat antar-resume dan diaktifkan terakhir.

V3. Exit fase glue/verify: registry + persist tab pada
completion SEBELUM glue/reassert/verify, opening tetap
true sampai verify tuntas sehingga exit/detach/close di
fase itu tercatat cancel dan ditangani completion. Flag
exit-restore ditandai sebelum detach exit dan dicek glue
di dalam serializer yang sama dengan restore, jadi glue
tidak menempelkan lagi window yang sudah dipulihkan.
Window baru selalu ikut restore exit + sesi persisten.

Regresi: unit test Rust
`veto2_marker_error_registration_decisions`, feature test
urutan marker/registrasi/restore/exit, dan behavior test
restore sungguhan (atomik vs pick, gagal resume, terputus
resume) di `tests/feature.test.mjs`.
