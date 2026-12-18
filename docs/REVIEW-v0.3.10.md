# Review v0.3.10 — ribbon Excel hilang (frame utuh + COM auto-hide + diag v2)

Papah (PC v0.3.9): topbar Lokana, lalu langsung Name Box
E14/formula bar. Tidak ada tab File/Home/Insert sama sekali.
Excel asli normal: title bar hijau, tab File…Help, ribbon
penuh, baru Name Box. Branch + PR; tidak merge/tag/release
sebelum korektor sign-off tertulis.

## Deduksi kunci (korektor)

Screenshot tanpa tab sama sekali = ribbon height 0 /
auto-hide / collapse di dalam Excel, bukan terdorong tertutup
topbar (owned window di atas owner; strip di atas pane akan
terlihat menimpa topbar) dan bukan minimized (minimized masih
menyisakan tab). v0.3.8 memperbaiki geometri ribbon yang
sudah tidak ada.

## Akar terbukti di kode (audit hipotesis)

1. **Strip caption membunuh ribbon (tersangka utama, B2)**:
   `embed_glue::glue` mencabut
   `WS_CAPTION|WS_THICKFRAME|WS_SYSMENU|WS_MINIMIZEBOX|
   WS_MAXIMIZEBOX|WS_MAXIMIZE|WS_MINIMIZE`, menambah
   `WS_POPUP`, `SWP_FRAMECHANGED` tiap perubahan. Ribbon
   Office hidup di custom frame/NC yang bergantung caption;
   tanpa caption strip itu collapse, client (Name Box) mulai
   di tepi atas jendela. Persis screenshot Papah.
2. **Premis NC v0.3.8 tak pernah diukur di Excel asli (B1)**:
   dummy harness menambah NC 96px tanpa syarat sesudah strip —
   memodelkan kebalikan Office, mensertifikasi bug sebagai
   sembuh. Office modern mungkin meng-host ribbon sebagai
   child `MsoCommandBar` di client; `client_top_inset` bisa
   ~0 dalam keadaan sehat. Diag v2 mengukur keduanya.
3. **COM tidak memulihkan auto-hide (B3)**: hanya
   `DisplayFullScreen=$false` + toggle `MinimizeRibbon`
   (tabs-only). Tidak ada probe `CommandBars("Ribbon").Height`
   (~178 full, ~78 tabs-only, ~0 auto-hide) dan tidak ada
   `SHOW.TOOLBAR("Ribbon",True)`.
4. **Error COM ditelan (B4)**: `catch {}` / `'?'` — probe yang
   selalu throw tak bisa dibedakan dari ribbon sehat.
5. **Urutan salah (B5)**: COM sebelum glue/strip; monitor
   hanya glue; tidak ada reassert sesudah strip.
6. **Fit verdict buta ribbon (B6)**: `fits()` hanya
   rect==pane; ribbon 0px disertifikasi "fit OK" dan
   anti-churn mengunci.
7. **Diag kurang (B7/B8)**: tidak ada enumerasi child
   `MsoCommandBar/XLDESK/EXCEL7`, ribbon Height COM, style
   decode sebelum/sesudah; `frame_insets` menolak >64px
   diam-diam.
8. **Klaim UI (B9)**: "ribbon utuh" di UI/README diturunkan
   sampai bukti PC Papah.

## Perbaikan

### 1. Frame Excel utuh (ribbon menang atas title bar)
- `glued_style(cur)` murni + unit test: pertahankan/pulihkan
  `WS_CAPTION|WS_THICKFRAME|WS_SYSMENU|min/max box`, cabut
  hanya `WS_POPUP|WS_CHILD|WS_MAXIMIZE|WS_MINIMIZE` (state).
  Jendela yang sudah dicabut v0.3.9 dipulihkan caption-nya
  pada tick glue pertama sesudah upgrade.
- Ex-style: cabut `WS_EX_APPWINDOW` saja (tombol taskbar);
  `WINDOWEDGE/CLIENTEDGE` tidak disentuh lagi.
- DWM bounds (title bar + tab + ribbon + client) flush pane;
  kompensasi border tak terlihat kiri/kanan/bawah dan inset
  atas tidak dikompensasi tetap seperti v0.3.8.
- **Trade-off jujur**: title bar Excel (hijau, min/max/close)
  ikut tampil di tepi atas pane, persis Excel asli. Offset
  negatif untuk menyembunyikannya butuh memisahkan caption
  dari tab ribbon di dalam satu strip NC — tidak ada API yang
  mengukurnya, dan menebak offset itulah yang memotong ribbon
  di v0.3.7. Ribbon wajib menang.
- Fit panel buka/tutup/drag-resize, hide saat service
  switch/modal/login, ikon Muse sidebar, login side-panel
  persisten, toggle Muse | API Key, 6 skill: tidak diubah.

### 2. COM pulihkan auto-hide + minimized, error verbatim
- Probe `CommandBars.Item('Ribbon').Height` sebelum/sesudah;
  bila <40: `ExecuteExcel4Macro('SHOW.TOOLBAR("Ribbon",True)')`
  + `CommandBars.Item('Ribbon').Visible=$true`.
- `MinimizeRibbon` toggle hanya bila pressed; fullscreen
  sebelum/sesudah; semua error verbatim di diag:
  `ribbonMinimized=a->b ribbonErr=[…] fullscreen=a->b
  fsErr=[…] ribbonHeight=a->b heightErr=[…]`.
- **Reassert pasca-glue** (`excel_com_ribbon_reassert`):
  attach Excel berjalan sesudah glue pertama, ulangi restore,
  `ribbonHeightPascaGlue=a->b … err=[…]` masuk diag. Gagal
  attach dilaporkan, tidak memblokir embed.

### 3. Diag v2 screenshot-able (Detail teknis)
Pane/target fisik, Excel terlihat (DWM) + sumber, GetWindowRect,
client rect layar, `client_top_inset`, verdict ribbon
(strip ≥40px di dalam pane / HILANG? <40px), style flags
decode sesudah + sebelum glue, inset mentah DWM-vs-window
(B8), enumerasi child `MsoCommandBar/XLDESK/EXCEL7` rect +
h + vis, fit verdict kini memuat verdict ribbon, COM Height
sebelum/sesudah + pasca-glue + error verbatim.

### 4. Harness model Office yang benar
Dummy `WM_NCCALCSIZE`: strip NC total 96px hanya bila
`WS_CAPTION` ada; caption dicabut → strip collapse ~0 (mock
collapse/auto-hide). Assert: caption/thickframe KEPT sesudah
glue, popup cleared, sisa strip v0.3.9 dipulihkan, A/B
collapse→restore mengembalikan strip 96px, diag memuat
`caption=1`, child enum, verdict ribbon. Skenario lama
(panel/drag 260–640, matriks, race, clamp, reject, shift,
fokus/z-order, minimize, target negatif) tetap.

### 5. Versi + klaim
0.3.10 di package.json, tauri.conf.json, Cargo.toml,
Cargo.lock (paket lokana), feature tests. Klaim "ribbon
utuh" UI/README → "beserta title bar dan ribbon-nya".
Release notes bilingual.

## Review 5 pass
1. Akar: strip caption + COM auto-hide + urutan + diag —
   semua hipotesis veto B1–B9 dijawab di kode, bukan dummy.
2. Geometri: frame utuh flush pane, inset atas tak
   dikompensasi, drag/panel/hide jalur lama tak berubah.
3. COM: Height probe + SHOW.TOOLBAR + reassert pasca-glue +
   error verbatim; toggle hanya bila minimized.
4. Diag: satu screenshot Detail teknis membedakan collapse
   (strip ~0 / MsoCommandBar h=0 / Height ~0) vs minimized
   (~62–78) vs sehat.
5. Klaim jujur: belum terkonfirmasi di PC Papah; CI tidak
   punya Excel berlisensi. Harness membuktikan model
   collapse/restore + geometri, bukan ribbon Excel asli.

## Cara Papah verifikasi
Buka Excel di Lokana → title bar hijau + tab File/Home/Insert
+ ribbon penuh harus terlihat dan bisa diklik di pane; drag
panel Muse buka/tutup; pindah layanan (Excel sembunyi);
Detail teknis harus memuat `caption=1`, `ribbonHeight=…->…`
(idealnya >100), `child Excel: MsoCommandBar … h=… vis=1`.
Bila ribbon masih hilang, screenshot Detail teknis itu
menunjukkan persis lapis mana yang gagal.

## Batasan
- Belum tes PC Papah (wajib sebelum klaim sembuh).
- Title bar Excel terlihat di pane (trade-off disengaja);
  tombol close/minimize Excel bisa diklik — monitor menutup/
  me-re-glue seperti sebelumnya.
- `GetActiveObject` reassert bisa attach instance Excel lain
  bila banyak instance; diag menyebut hwnd-nya.
- Installer belum Authenticode-signed; ARM64 belum run-test
  hardware asli; nama Lokana belum clearance trademark.

## Scope-2 (screenshot PC Papah): mode Muse ≠ agent API key

Panel Muse toggle Muse aktif, ada tombol Tutup aneh, chat
"halo" dibalas "API Base URL/Model belum diatur". Akar:
mode Muse hanya menampilkan kartu login DI ATAS chat agent
lokal yang tetap aktif; submit selalu `agent_send` tanpa
cek mode; tombol `museLoginClose` sisa modal masih ada;
event login-done menutup webview alih-alih menjadikannya chat.

Perbaikan:
- Mode Muse: chat agent lokal (list/form/quick/status)
  disembunyikan; panel = kartu Login/Chat Muse + webview
  muse.ai resmi mengisi badan side-panel kanan (profil
  persisten `profiles/muse-login`), bukan modal/popup.
- Login selesai: webview TIDAK ditutup — panel jadi chat
  Muse; flag `lokana.museLoggedIn` membuat panel dibuka
  langsung menampilkan chat; sesi persisten restart.
- Submit form agent di mode Muse tidak pernah memanggil
  `agent_send`: diarahkan login/chat panel. Error API Base
  URL hanya milik mode API Key.
- Tombol Tutup sisa modal dihapus (HTML+JS+assert lama).
- Gagal buka webview: error verbatim screenshot-able +
  tombol Coba lagi. Panel ditutup/service switch: webview
  ikut tutup (paintDrawer), Excel hide/refit tetap.
- Feature test: guard mode sebelum agent_send, tidak ada
  museLoginClose, login-done tidak menutup webview.
