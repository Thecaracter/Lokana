# Review v0.3.8 — ribbon Excel utuh + ikon Muse sidebar + login side-panel + 6 skill

Papah (PC v0.3.7): menu/ribbon Excel hilang terpotong, langsung
Name Box. Branch + PR; tidak merge/tag/release sebelum korektor
sign-off tertulis. Review 5 pass oleh korektor.

Basis main: v0.3.7 (PR #19).
PR v0.3.8 + head + run CI: dilaporkan di PR/laporan worker
(dokumen ini tidak mengklaim run yang belum ada).

## Akar masalah ribbon (audit embedding/probe/window/offset/DWM/caption/ribbon state)

1. **Inset atas dikompensasi (akar utama)**: Office menggambar
   caption + tab ribbon + badan ribbon di area NON-CLIENT di
   atas client rect; client top Excel adalah Name Box/formula
   bar. `visible_bounds` v0.3.7 = irisan DWM extended frame
   bounds ∩ client rect, jadi strip caption+ribbon terbaca
   sebagai inset atas, lalu `compensated_window_rect`
   mendorong seluruh jendela Excel ke atas sebesar inset itu
   supaya client top flush tepi atas pane. Hasil di PC Papah:
   strip ribbon di atas pane tertutup topbar Lokana, yang
   terlihat langsung Name Box. Inset ≤64px lolos plausibility
   v0.3.7 (mis. ribbon minimized: caption+tab ≈62px).
2. **Ribbon state tidak pernah disentuh COM**: probe
   `excel_com_open` hanya WindowState app xlNormal + workbook
   xlMaximized. Ribbon minimized/auto-hide yang tersimpan di
   profil Excel tetap minimized di dalam Lokana (tab saja /
   tidak ada), dan tidak ada diag ribbon sama sekali.
3. Offset/DWM/caption lain sehat: pane_target backend
   otoritatif (sidebar 76/topbar 44/drawer strip), strip
   WS_CAPTION/THICKFRAME/ex-style, kompensasi invisible border
   kiri/kanan/bawah — dipertahankan apa adanya.

## Perbaikan

### 1. Ribbon utuh, fit pane WA, panel buka/tutup/drag
- `embed_glue.rs`: `visible_bounds` = DWM extended frame
  bounds SAJA (semua piksel terlihat termasuk ribbon);
  fallback GetWindowRect. Client rect tidak lagi diiris.
- `compensation_insets` murni: inset atas dipaksa 0, hanya
  invisible border kiri/kanan/bawah dikompensasi. Tepi atas
  jendela Excel selalu persis tepi atas pane.
- Diag baru: `client_top_inset=N` (tinggi strip
  caption+ribbon di atas Name Box) + catatan inset atas tidak
  dikompensasi. Fit verdict sekarang terhadap DWM bounds.
- COM `excel_com_open`: `DisplayFullScreen=$false`;
  `GetPressedMso('MinimizeRibbon')` diprobe, `ExecuteMso`
  (toggle) hanya bila minimized; diag
  `ribbonMinimized=sebelum->sesudah`. Semua try/catch untuk
  Excel lama.
- Bukti harness: dummy WM_NCCALCSIZE inset (8,96,8,6) —
  strip NC setinggi ribbon di atas client, di-arm muncul di
  tengah move glue. Assert: win_top == pane_top (±1px),
  `client_top_inset=96` di dalam pane, diag memuat catatan
  tidak dikompensasi, churn nol sesudahnya. Skenario lama
  (panel/drag 260–640, matriks, race, clamp, reject, shift,
  fokus/z-order, minimize, target negatif) tetap.
- Unit test murni: `top_inset_never_compensated_ribbon_stays_in_pane`
  inset atas 0/6/31/62/96/140 → window top selalu pane top.

### 2. Ikon Muse sidebar kiri
- `#museSideBtn` class `svc` sejajar WA/YouTube/Excel (sesudah
  excelSideBtn, sebelum addBtn): toggle side-panel kanan gaya
  ekstensi lewat jalur yang sama dengan agentBtn
  (`toggleMuseSidePanel` → showDrawer/closeDrawer →
  syncDrawerStrip → Excel refit). `aria-pressed` disinkronkan
  di paintDrawer; klik sidebar dikecualikan dari outside-press.

### 3. Login Muse ekstensi (tanpa modal tengah)
- Modal `#museLoginDialog` + tombol Selesai/Tutup DIHAPUS dari
  HTML/CSS/JS. Webview muse.ai resmi dibuka di badan
  side-panel kanan (`#museLoginBody` di dalam agentPanel),
  profil persisten `profiles/muse-login` (sudah ada, sesi
  tetap login), tanpa capability IPC, password tidak
  dibaca/disimpan, tanpa bypass.
- Auto-tutup + refresh: backend `on_navigation` mencatat
  kunjungan auth/login, navigasi kembali ke muse.ai non-auth
  = selesai → event `muse-login-done` → UI menutup webview,
  status "Sudah login Muse", Excel refit. Unit test
  `muse_login_done_only_after_auth`.
- Login di panel TIDAK menyembunyikan Excel (syarat
  `!museLoginOpen` dicabut dari visibilitas embed): Excel
  tetap tampil fit pane tersisa; drag panel menggerakkan
  webview login mengikuti rect badan panel; panel ditutup saat
  login terbuka → webview ikut tutup, tidak yatim.
- Toggle Muse | API Key tetap: mode terpilih saja tampil,
  backend keduanya tetap (tidak dihapus).

### 4. Enam skill `.agents/skills/<nama>/SKILL.md`
Frontmatter name+description semua. Default separator rumus
titik koma `;` di semua contoh; rumus copy-paste + penjelasan
+ peringatan; self-check; larangan menimpa file asli tanpa
konfirmasi di keenamnya.
- `excel-master-kongsi`: lengkap kategori Papah — penjualan,
  stok gudang Cikupa/Pangjay, piutang, kas harian,
  VLOOKUP/HLOOKUP/INDEX+MATCH, Pivot, SUMIF/SUMIFS/COUNTIFS,
  Plan Suggest Refill/PO/Tarik/Training (definisi + ambang +
  minimal 3 + template tidak diubah + peringatan SUBTOTAL/
  COUNTA template asli).
- `active-context-reader`, `data-audit`, `it-scripting-helper`,
  `whatsapp-quick-draft` (izin dulu, draft dulu, kirim hanya
  setelah setuju, tanpa blast), `report-formatter` (angka
  utama dulu, rupiah Indonesia).

### 5. Versi
0.3.8 di package.json, src-tauri/tauri.conf.json,
src-tauri/Cargo.toml, Cargo.lock (paket lokana saja; fdeflate/
tauri-winres 0.3.7 bukan versi Lokana), feature tests.
Release notes bilingual `docs/RELEASE-NOTES-v0.3.8.md`.

## Batasan jujur
- Belum terkonfirmasi di PC Papah; CI tidak punya Microsoft
  Excel berlisensi. Harness membuktikan geometri strip NC
  96px tidak terdorong keluar pane dan COM probe ribbon
  terpasang, bukan ribbon Excel asli yang ter-render.
- Deteksi auto-tutup login bergantung pola URL auth muse.ai/
  Meta; bila alur login berubah, tombol Tutup kecil di panel
  tetap ada dan sesi persisten tetap tersimpan.
- Installer belum Authenticode-signed; ARM64 belum run-test
  hardware asli; nama Lokana belum clearance trademark.

## Iterasi 2 — dua veto korektor (head a32b762 diveto)
1. **Toggle API Key saat login terbuka**: sebelumnya `applyAiMode`
   mode API Key hanya menyembunyikan kartu login DOM; webview native
   login + `#museLoginBody` + `#museLoginPanelRow` tetap terbuka
   melayang. Sekarang `applyAiMode` mode API Key memanggil
   `museLoginHide(false)` bila login terbuka (backend
   `close_muse_login` menutup webview native) dan menyembunyikan
   body+row secara eksplisit. Feature test mengunci isi
   `applyAiMode` (slice fungsi): museLoginHide + body.hidden +
   panelRow.hidden.
2. **6 skill sampai aplikasi terinstal** (klaim repo-only TIDAK
   diturunkan — justru dibuktikan): `tauri.conf.json`
   `bundle.resources` memetakan eksplisit keenam
   `../.agents/skills/<nama>/SKILL.md` →
   `skills/<nama>/SKILL.md` di installer. Loader Rust
   (`BUNDLED_SKILL_NAMES`, `load_bundled_skills_from`,
   `parse_skill_frontmatter`) membaca dari
   `app.path().resource_dir()/skills` (fallback folder repo hanya
   untuk dev). Pemakaian nyata di aplikasi: daftar Pengaturan →
   Agent menampilkan keenamnya dengan badge **Bawaan** +
   deskripsi frontmatter dan tanpa tombol Hapus (backend menolak
   hapus skill bawaan); system prompt agent memuat ringkasan
   nama+deskripsi keenamnya; tool `list_skills` mencantumkannya
   dan `read_skill filename="<nama>"` (juga `<nama>.md` /
   `<nama>/SKILL.md`) melayani isi lengkap dari resource
   terinstal. Bukti: feature test memvalidasi peta
   bundle.resources persis 6 + sumber ada + wiring loader/prompt/
   read_skill/UI; unit test Rust memuat keenamnya dari layout
   tiruan resource terinstal `skills/<nama>/SKILL.md` dan
   memeriksa ringkasan system prompt; CI silent-install
   (x64+x86) assert keenam file ada di folder instalasi sesudah
   install senyap (`Bundled skill installed OK: …`), gagal bila
   satu saja hilang.

## Koreksi antar-worker
- Iterasi 1 diveto korektor (2 syarat di atas); iterasi 2
  mengerjakan keduanya. Menunggu sign-off tertulis korektor
  sebelum merge/tag/release.
