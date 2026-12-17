# Lokana v0.3.8

## Bahasa Indonesia
- **Ribbon Excel utuh lagi.** Di v0.3.7 menu Excel terpotong
  (langsung Name Box) karena inset atas jendela Excel —
  caption + tab ribbon + badan ribbon yang digambar Office di
  area non-client di atas client/Name Box — ikut dikompensasi
  glue, sehingga seluruh jendela Excel terdorong ke atas pane
  dan strip ribbon-nya hilang di bawah topbar Lokana. Sekarang
  bounds terlihat = DWM extended frame bounds saja (semua piksel
  terlihat termasuk ribbon), inset atas tidak pernah
  dikompensasi, dan tepi atas jendela Excel persis tepi atas
  pane: File/Home/Insert/Page Layout/Formulas/Data/Review/View
  utuh dan bisa diklik, fit pane WA, panel dibuka/ditutup/drag
  Excel refit tanpa gap/bleed.
- Bila ribbon Excel tersimpan dalam keadaan minimized/auto-hide
  di profil Excel, Lokana kini membukanya lagi via COM saat
  membuka file (`GetPressedMso('MinimizeRibbon')` dicek dulu,
  `ExecuteMso` hanya bila minimized) dan keluar dari tampilan
  full-screen Excel. Detail teknis menampilkan
  `ribbonMinimized=…->…` dan `client_top_inset=…` (tinggi strip
  caption+ribbon) untuk audit screenshot.
- **Ikon Muse di sidebar kiri**, sejajar WhatsApp/YouTube/Excel:
  klik untuk buka/tutup side-panel Muse kanan gaya ekstensi;
  Excel refit mengikuti panel.
- **Login Muse gaya ekstensi**: modal tengah dan tombol
  Selesai/Tutup dihapus. Login resmi muse.ai dibuka di dalam
  side-panel kanan dengan profil persisten (sesi tetap login),
  Excel tetap terlihat dan refit, dan setelah login berhasil
  panel login otomatis tertutup + status refresh. Password
  tidak dibaca/disimpan, tanpa bypass. Toggle Muse | API Key
  tetap: mode terpilih saja yang tampil, backend keduanya tetap.
- **6 skill baru** (`.agents/skills/`, ikut terinstal di aplikasi): `excel-master-kongsi`
  (penjualan, stok gudang Cikupa/Pangjay, piutang, kas harian,
  VLOOKUP/HLOOKUP, Pivot, SUMIF/SUMIFS, Suggest
  Refill/PO/Tarik/Training; rumus copy-paste separator titik
  koma `;` + penjelasan + peringatan + self-check),
  `active-context-reader`, `data-audit`, `it-scripting-helper`,
  `whatsapp-quick-draft`, `report-formatter`. Semua melarang
  menimpa file asli tanpa konfirmasi.
- **Toggle Muse | API Key menutup login utuh**: beralih ke API
  Key saat login Muse terbuka kini menutup webview login native
  beserta badan+baris panel login (sebelumnya hanya kartu DOM
  yang disembunyikan, webview login tetap melayang).
- **6 skill ikut terinstal, bukan cuma di repo**: installer
  membawa keenamnya sebagai bundle resources
  (`skills/<nama>/SKILL.md`); aplikasi memuatnya dari resource
  terinstal, menampilkannya di Pengaturan → Agent dengan badge
  Bawaan + deskripsi, memuat ringkasannya ke system prompt
  agent, dan agent membaca isi lengkapnya via `read_skill`.
  CI silent-install membuktikan keenam file ada di folder
  instalasi.
- Bukti: harness Windows kini punya skenario ribbon NC 96px
  (strip caption+ribbon di atas client) yang membuktikan tepi
  atas jendela persis tepi atas pane dan strip ribbon di dalam
  pane; unit test membuktikan inset atas tidak pernah
  dikompensasi. CI tidak punya Microsoft Excel berlisensi —
  ribbon asli tetap perlu konfirmasi di PC Papah.

## English
- **The Excel ribbon is whole again.** In v0.3.7 the Excel menu
  was cut off (straight to the Name Box) because glue
  compensated Excel's top window inset — the caption + ribbon
  tabs + ribbon body Office draws in the non-client area above
  the client/Name Box — pushing the whole Excel window above
  the pane and hiding the ribbon strip under Lokana's topbar.
  Visible bounds are now the DWM extended frame bounds only
  (every visible pixel, ribbon included), the top inset is
  never compensated, and Excel's window top lands exactly on
  the pane top: File/Home/Insert/Page Layout/Formulas/Data/
  Review/View complete and clickable, WA-pane fit, panel
  open/close/drag refits Excel with no gap/bleed.
- If Excel's ribbon is persisted minimized/auto-hidden in the
  Excel profile, Lokana now un-minimizes it via COM when
  opening a file (`GetPressedMso('MinimizeRibbon')` probed
  first, `ExecuteMso` only when minimized) and leaves Excel
  full-screen view. Detail teknis shows
  `ribbonMinimized=…->…` and `client_top_inset=…` (caption+
  ribbon strip height) for screenshot audits.
- **Muse icon in the left sidebar**, aligned with
  WhatsApp/YouTube/Excel: click to toggle the extension-style
  right Muse side-panel; Excel refits with the panel.
- **Extension-style Muse login**: the center modal and its
  Done/Close button are gone. Official muse.ai login opens
  inside the right side-panel with a persistent profile (the
  session stays logged in), Excel stays visible and refits,
  and after a successful login the login panel auto-closes and
  status refreshes. No password is read/stored, no bypass. The
  Muse | API Key toggle remains: only the selected mode shows,
  both backends stay.
- **6 new skills** (`.agents/skills/`, shipped installed in the app): `excel-master-kongsi`
  (sales, Cikupa/Pangjay warehouse stock, receivables, daily
  cash, VLOOKUP/HLOOKUP, Pivot, SUMIF/SUMIFS, Suggest
  Refill/PO/Tarik/Training; copy-paste formulas with the
  semicolon `;` separator + explanation + warnings +
  self-check), `active-context-reader`, `data-audit`,
  `it-scripting-helper`, `whatsapp-quick-draft`,
  `report-formatter`. All forbid overwriting original files
  without confirmation.
- **Muse | API Key toggle closes the login whole**: switching
  to API Key while the Muse login is open now closes the native
  login webview plus the login body+row (previously only the DOM
  card was hidden and the login webview stayed floating).
- **The 6 skills ship installed, not repo-only**: the installer
  carries all six as bundle resources
  (`skills/<name>/SKILL.md`); the app loads them from the
  installed resources, lists them in Settings → Agent with a
  Built-in badge + description, loads their summaries into the
  agent system prompt, and the agent reads their full text via
  `read_skill`. CI silent-install proves all six files land in
  the install folder.
- Evidence: the Windows harness now has a 96px ribbon NC
  scenario (caption+ribbon strip above the client) proving the
  window top lands exactly on the pane top with the ribbon
  strip inside the pane; a unit test proves the top inset is
  never compensated. CI has no licensed Microsoft Excel — the
  real ribbon still needs confirmation on Papah's PC.
