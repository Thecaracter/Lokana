# Lokana × Muse — melihat & mengontrol workspace lain dengan aman

Tujuan Papah: di dalam Lokana, Muse harus bisa melihat workspace lain dan
mengontrolnya, seperti ekstensi Muse di browser, karena Papah pasti membuka
Muse juga saat memakai Lokana.

Dokumen ini adalah desain/roadmap teknis yang aman. Ini **bukan** klaim ada
API internal Muse. Lokana tidak boleh bypass login, izin, atau batasan Muse.
Semua akses harus lewat jalur yang dipilih dan disetujui user.

## Prinsip keamanan (tidak bisa ditawar)

1. **Tidak ada akses diam-diam.** Muse/Lokana Agent hanya melihat workspace
   yang dipilih user lewat workspace picker.
2. **Read-only default.** Workspace baru selalu read-only sampai user
   menaikkan izinnya sendiri.
3. **Write/control butuh konfirmasi.** Menulis file, menjalankan perintah,
   mengklik, mengetik, atau mengirim pesan atas nama user harus menampilkan
   ringkasan aksi dan menunggu konfirmasi YA/TIDAK.
4. **Per-workspace permission.** Izin melekat pada workspace, bukan global.
   Mencabut izin satu workspace tidak memengaruhi workspace lain.
5. **Audit log.** Setiap baca/tulis/kontrol dicatat: waktu, workspace, aksi,
   target, hasil, dan apakah dikonfirmasi user.
6. **Stop / kill switch.** Tombol berhenti besar di panel Muse + shortcut
   keyboard menghentikan agent, membatalkan antrean aksi, dan mencabut sesi
   kontrol aktif saat itu juga.
7. **Tidak bypass Muse.** Login Muse tetap login Muse milik user di
   webview-nya sendiri. Lokana tidak menyimpan password Muse, tidak membaca
   cookie Muse, dan tidak meniru sesi Muse di luar webview.
8. **PIN lock menghormati kontrol.** Saat Lokana terkunci PIN, kontrol
   workspace dan bot Telegram tidak boleh mengeksekusi aksi.

## Bentuk produk

### 1. Muse sebagai layanan di sidebar
- Tambahkan Muse ke katalog layanan Lokana (web app Muse yang dibuka user
  sendiri dan login sendiri), sama seperti WhatsApp/Telegram.
- Muse bisa dipin agar webview-nya tidak dieviction, sehingga panel
  notifikasi dan konteks chat Muse tetap hidup.
- Split view: Muse di panel kanan, layanan/workspace lain di panel utama.

### 2. Muse side panel (extension-like)
Panel khusus di Lokana, mirip ekstensi browser:
- Status koneksi Muse (terbuka / belum login / terkunci).
- Workspace aktif yang sedang boleh dilihat Muse.
- Daftar izin per workspace (read-only / write dengan konfirmasi / control
  dengan konfirmasi).
- Antrean aksi yang menunggu konfirmasi, dengan tombol YA/TIDAK.
- Audit log terakhir.
- Tombol **STOP** (kill switch) yang selalu terlihat.

### 3. Workspace picker
- User memilih folder/workspace lewat dialog file sistem (bukan path ketik
  bebas dari agent).
- Lokana menyimpan daftar workspace terdaftar: nama, path, izin, terakhir
  dipakai. Path di luar daftar tidak bisa diakses agent.
- Workspace bisa dicabut kapan saja; pencabutan langsung memutus akses.

## Arsitektur bridge yang feasible

```text
[Muse webview]  <-- user chat seperti biasa
       |
[Lokana Muse Panel] -- konfirmasi YA/TIDAK, audit log, STOP
       |
[Lokana Agent tools] -- scrape/click/type untuk layanan web (sudah ada)
       |
[Local Workspace API] -- hanya folder terdaftar, read-only default
       |
[Folder workspace user]
```

- **Lokana Agent yang sudah ada** menangani kontrol layanan web
  (scrape/click/type/screenshot) dengan konfirmasi.
- **Local Workspace API** adalah lapisan Rust baru di Lokana:
  `list_workspaces`, `read_file`, `search_files`, `write_file` (konfirmasi),
  `run_command` (konfirmasi + allowlist perintah aman), semua dibatasi ke
  root workspace terdaftar dan menolak path traversal (`../` keluar root).
- **MCP bila memungkinkan:** Local Workspace API diekspos sebagai MCP server
  lokal (stdio/HTTP localhost dengan token sesi) supaya Muse/agent lain yang
  mendukung MCP bisa memakainya dengan izin yang sama. Token dibuat per sesi,
  kedaluwarsa saat Lokana ditutup/dikunci, dan tidak pernah dikirim ke cloud.
- **Tidak ada API Muse internal yang diasumsikan.** Integrasi Muse adalah:
  (a) Muse web sebagai layanan, (b) panel Lokana di sampingnya, dan
  (c) bridge lokal yang user setujui. Bila Muse menyediakan API/ekstensi
  resmi di masa depan, bridge tinggal diganti ke jalur resmi itu.

## Model izin

| Level | Boleh | Konfirmasi |
|---|---|---|
| None | tidak melihat apa pun | — |
| Read-only (default) | daftar file, baca file, cari teks | tidak, tapi tercatat audit |
| Write | buat/ubah/hapus file di workspace | YA/TIDAK per aksi atau per batch |
| Control | klik/ketik di layanan, jalankan perintah | YA/TIDAK per aksi, perintah berisiko selalu per aksi |

Perintah berisiko (hapus rekursif, install paket, kirim pesan, ubah config)
tidak boleh masuk mode "setujui semua".

## Roadmap implementasi

1. **Fase 0 — desain ini + Muse di katalog layanan** (split view + pin).
2. **Fase 1 — workspace picker + Local Workspace API read-only** + audit log.
3. **Fase 2 — Muse side panel** dengan status, izin, antrean konfirmasi, STOP.
4. **Fase 3 — write/control dengan konfirmasi** + allowlist perintah.
5. **Fase 4 — MCP server lokal** dengan token sesi.
6. **Fase 5 — multi-workspace switcher** dan profil izin per proyek.

## Saran fitur pengembangan Lokana

- **Workspace per proyek:** gabungkan layanan chat + folder proyek + Muse
  dalam satu "ruang" (mis. ruang Klinik, ruang Lokana, ruang Kerja).
- **Inbox cerdas:** ringkasan notifikasi belum dibaca per layanan oleh agent,
  dengan draf balasan yang menunggu konfirmasi.
- **Jadwal mode senyap** per layanan dan per jam kerja.
- **Template balasan seller** untuk WhatsApp bisnis (katalog, invoice, follow-up)
  dengan konfirmasi kirim.
- **Backup terenkripsi** config + daftar layanan + izin workspace.
- **Tema mengikuti jam:** Lokana Light siang, Lokana Dark malam.
- **Shortcut global** ganti layanan, buka panel notifikasi pin, STOP agent.
- **Health check layanan:** tandai layanan yang crash/logout dan tawarkan
  muat ulang tanpa kehilangan sesi.

## Persetujuan Papah (2026-12-15): side panel + workspace picker read/edit/delete

Papah menyetujui Muse side panel + workspace picker dengan izin **read,
edit, dan delete** per folder. Izinnya terpisah dan eksplisit:

| Izin folder | Arti | Default |
|---|---|---|
| Read | Muse melihat daftar file, isi file, dan isi Excel | hanya folder yang dipilih |
| Edit | Muse mengubah file/Excel | mati sampai Papah menyalakan |
| Delete | Muse menghapus file | mati; selalu konfirmasi per file |

Aturan delete: selalu konfirmasi, file dipindah ke trash/backup Lokana dulu
(bukan hapus permanen), tercatat di audit log, dan bisa dipulihkan selama
masa simpan trash.

## Excel di Lokana (wajib)

Lokana harus bisa membuka Excel, dan Muse bisa melihat serta mengakses file
Excel di folder yang Papah beri izin.

- **Excel viewer/preview sheet:** buka `.xlsx`/`.xls`/`.csv` di panel Lokana,
  tampilkan daftar sheet, grid cell, dan nilai terhitung.
- **Baca cell/range/formula:** Muse membaca cell, range, dan formula asli
  (bukan hanya nilai), supaya bisa menjelaskan VLOOKUP/SUMIF/pivot yang ada.
- **Edit dengan preview diff:** sebelum simpan, tampilkan diff cell lama vs
  baru; Papah konfirmasi; Lokana membuat backup file sebelum menulis.
- **Tidak merusak file:** simpan ke file sementara lalu ganti atomik; bila
  gagal, file asli utuh. File terkunci Excel lain hanya boleh dibaca.
- **Audit log Excel:** file, sheet, range, aksi, diff ringkas, hasil.

## Muse belajar dari file yang diizinkan

- Hanya file di folder berizin read yang boleh menjadi bahan belajar/memory.
- Memory menyimpan ringkasan dan provenance (file + sheet + range asal),
  bukan menyalin seluruh file diam-diam.
- Papah bisa melihat, menghapus, dan mencabut memory per workspace.
- Cabut izin folder = Muse berhenti mengakses dan memory turunan ditandai
  tidak aktif sampai Papah memutuskan hapus atau simpan.

## Workflow admin kongsi (Excel)

Lokana + Muse membantu kerja admin kongsi yang berhubungan dengan Excel:

1. **Cek piutang:** baca sheet piutang, tandai jatuh tempo, total per pelanggan,
   draf pesan pengingat (kirim tetap konfirmasi).
2. **Stok:** cek stok menipis, selisih stok fisik vs sheet, usulan PO.
3. **VLOOKUP/HLOOKUP/SUMIF/pivot:** jelaskan formula yang ada, perbaiki yang
   error (#N/A, #REF), buat ringkasan pivot dengan preview diff.
4. **Rekonsiliasi:** cocokkan dua sheet/file (penjualan vs pembayaran),
   tampilkan selisih per baris.
5. **Laporan:** buat laporan harian/mingguan dari sheet yang diizinkan,
   simpan sebagai file baru di folder berizin edit setelah konfirmasi.

Semua workflow di atas read-only secara default; menulis hasil kembali ke
Excel selalu lewat preview diff + backup + konfirmasi.

## Status implementasi

Update 2026-12-15 malam: workspace picker + Local Workspace API +
Excel viewer/edit sudah terimplementasi di `src-tauri/src/workspace.rs`
(izin create/read/edit/delete terpisah, default read-only, anti path
traversal, audit log, STOP, trash/restore, Excel .xlsx via
umya-spreadsheet dengan preview diff + backup + simpan atomik, agent tools
workspace_list/workspace_list_files/excel_read_range/excel_summarize/
excel_propose_edit/excel_apply_edit/workspace_delete_file). Yang masih
roadmap: Muse side panel UI penuh, MCP lokal, grid 4 pane, token budget
UI penuh. Nilai formula yang tampil adalah nilai tersimpan (cached);
Excel menghitung ulang saat file dibuka.

## CRUD file lengkap (create/read/edit/delete)

Papah menegaskan: create, edit, read, delete bisa semua — di folder yang
Papah beri izin, dengan permission terpisah per operasi:

| Operasi | Izin | Pengaman |
|---|---|---|
| Create | izin create per folder | nama file divalidasi, tidak menimpa tanpa konfirmasi |
| Read | izin read per folder | tercatat audit, hanya di dalam root folder |
| Edit | izin edit per folder | preview diff + backup sebelum simpan + simpan atomik |
| Delete | izin delete per folder | selalu konfirmasi, masuk trash/backup, bisa pulihkan |

Semua operasi menolak path di luar root folder berizin (anti path traversal),
mencatat audit log, dan berhenti saat kill switch/STOP ditekan atau Lokana
terkunci PIN.

## Health check layanan yang terlihat

Status tiap layanan harus terlihat jelas di sidebar dan panel:

- **Hijau** — sehat, login, notifikasi hidup.
- **Kuning** — perlu perhatian: logout sebagian, notifikasi mati, atau
  halaman lama tidak merespons.
- **Merah** — error/crash webview.
- **Abu** — parked/offline/evicted untuk hemat RAM.

Setiap ikon layanan punya status dot + badge unread; hover menampilkan
tooltip (status, terakhir aktif, notifikasi on/off); klik status membuka
panel detail berisi penyebab dan tombol pemulihan (muat ulang, login ulang,
nyalakan notifikasi) tanpa kehilangan sesi.

## Muse membalas chat di layanan Lokana

Muse boleh membantu membalas chat di layanan yang dibuka Lokana memakai
agent tools yang sudah ada (scrape/click/type/screenshot):

1. Baca konteks chat yang sedang terbuka (scrape), bukan chat lain.
2. Buat **draft reply** dan tampilkan ke Papah.
3. **Wrong-chat safeguard:** tampilkan nama layanan + nama kontak/grup tujuan
   persis seperti di layar; bila tujuan berubah sebelum kirim, batalkan.
4. **Konfirmasi sebelum kirim** selalu; tidak ada kirim otomatis diam-diam.
5. Kirim lewat click/type, lalu verifikasi pesan muncul di chat.
6. **Audit log:** layanan, kontak, ringkasan draft, waktu, hasil kirim.

Status: desain/fondasi. Implementasi health dot, CRUD API, dan reply flow
penuh belum teruji malam ini dan tidak diklaim selesai.

## Multi-akun: 5 akun WhatsApp sekaligus

Papah menegaskan: bila login 5 akun WA, Muse harus bisa membaca dan
menjalankan mereka juga.

- **Isolated session per akun:** tiap akun layanan punya profil webview,
  cookie, dan storage sendiri (fondasi multi-akun sudah ada di Lokana:
  layanan sama bisa ditambah berkali-kali dengan sesi terpisah).
- **Label akun jelas:** tiap akun diberi label user (mis. WA Pribadi,
  WA Toko 1..4) yang tampil di sidebar, panel notifikasi, dan draft reply.
- **Agent target akun tertentu:** perintah agent selalu menyebut akun target;
  **wrong-account safeguard** menampilkan label akun + kontak tujuan dan
  membatalkan kirim bila akun aktif berubah sebelum konfirmasi.
- **Health icon per akun** (hijau/kuning/merah/abu) dan **notifikasi per
  akun** di panel pin, tidak tercampur antar akun.
- **Parked/lazy webview:** akun tidak aktif diparkir/evicted untuk hemat RAM,
  kecuali akun yang dipin user; Muse membangunkan akun target saat perlu
  dengan izin, lalu memarkirnya lagi.

## Layout fleksibel & responsive: 1/2/4 pane

- Mode **1 pane** (fokus), **2 pane** split horizontal/vertikal (fondasi
  split sudah ada), dan **4 pane grid 2x2** untuk membuka 4 layanan/akun
  dalam satu workspace.
- Divider bisa di-resize per pane; layout tersimpan per workspace.
- **Responsive breakpoint:** jendela sempit otomatis turun ke 2 lalu 1 pane;
  sidebar menyusut jadi ikon; panel notifikasi pin jadi overlay.
- **Muse side panel** tetap bisa dibuka bersama grid (panel kanan yang
  menggeser grid, bukan menutup layanan).
- Pane kosong menampilkan picker layanan/akun; drag layanan ke pane untuk
  mengganti isi pane.

Status: multi-akun isolated session dan split 2 pane adalah fondasi yang
sudah ada; grid 4 pane, resize penuh, dan responsive breakpoint adalah
roadmap dan belum teruji malam ini.

## Strategi irit token

- **Token budget per tugas:** batas token yang Papah tetapkan per tugas/hari.
- **Estimasi sebelum jalan:** tampilkan estimasi token dan biaya sebelum
  agent mulai; **approval bila estimasi melewati batas Papah**.
- **Laporan usage sesudah:** token masuk/keluar, model, dan sisa budget.
- **Scrape structured, bukan full page:** ambil hanya elemen relevan
  (daftar chat, chat terbuka), bukan seluruh HTML halaman.
- **Hanya konteks relevan:** hanya chat yang dituju dan range Excel yang
  perlu, bukan seluruh workbook/riwayat.
- **Ringkasan cache:** ringkasan chat/file disimpan lokal dan dipakai ulang;
  hanya perubahan baru yang dikirim.
- **Diff-only:** file/Excel yang berubah dikirim sebagai diff cell/baris.
- **Deduplikasi notifikasi:** notifikasi identik digabung sebelum diringkas.
- **Model routing:** model murah untuk klasifikasi/ringkasan/draf pendek,
  model kuat hanya untuk keputusan dan tugas kompleks.
- **Local search dulu:** FTS/embedding lokal memilih potongan konteks paling
  relevan sebelum apa pun dikirim ke model.
- **Batas screenshot:** screenshot hanya bila scrape teks tidak cukup,
  dikompresi dan dipotong ke area relevan.
- **Kompresi konteks:** riwayat panjang diringkas bertingkat, bukan dikirim
  mentah setiap giliran.

## Koreksi arsitektur Muse + MCP (2027-01-01)

Bagian roadmap/status di atas mencerminkan keadaan saat ditulis. Implementasi
sekarang sudah memiliki **MCP lokal stdio** (`lokana --mcp-stdio`) dengan
registry `lokana_*`, consent GUI untuk aksi tulis, STOP, audit, serta akses
workspace/Excel. Karena itu, MCP lokal bukan lagi roadmap.

Namun MCP lokal **tidak sama dengan koneksi Muse AI cloud**:

- Mode Muse di Lokana membuka webview `muse.ai`; percakapan di webview itu
  tidak otomatis diteruskan ke agent Lokana atau MCP lokal.
- MCP stdio dijalankan oleh client lokal dan tidak menyediakan endpoint
  jaringan yang dapat dipanggil dari VM cloud Meta.
- Meta menyebut MCP sebagai salah satu interface connector dan mendokumentasi
  review connector developer, tetapi dokumentasi publik yang diperiksa belum
  menetapkan transport MCP, autentikasi runtime, atau jaminan bahwa custom
  MCP pribadi dapat ditambahkan langsung ke Muse AI cloud.
- Muse Code adalah produk berbeda; dukungan MCP di Muse Code tidak membuktikan
  bahwa Muse AI cloud memiliki konfigurasi MCP yang sama.

### Target tahap lokal

1. Pertahankan MCP stdio lokal yang ada dan perluas tool Lokana melalui
   registry tunggal yang dipakai MCP dan agent API-key.
2. Pastikan tool yang memerlukan UI diarahkan ke executor GUI, dan tool tulis
   tetap meminta consent Lokana per aksi. Read tetap dibatasi permission
   workspace; semua aksi melewati STOP/audit yang sama.
3. Dokumentasikan kontrak tool, transport lokal, consent, serta batasan
   workbook aktif vs file `.xlsx` tersimpan.
4. Jangan membuka port publik atau menaruh token MCP lokal di prompt Muse.

### Syarat sebelum tahap Muse cloud

Sebelum mengimplementasikan endpoint remote, verifikasi di akun Muse pengguna
apakah Custom Connector dapat menerima API/MCP endpoint, lalu pastikan
transport dan autentikasi yang benar. Endpoint yang dapat dijangkau cloud
memerlukan adapter HTTPS serta jalur tunnel/hosting yang dipilih pengguna.
Gateway wajib memakai kredensial terpisah/terputar, allowlist tool, batas
workspace, validasi origin/host, dan mempertahankan consent GUI Lokana.
Membuka tunnel saja tidak menggantikan autentikasi maupun otorisasi.

Tidak ada klaim bahwa tahap lokal ini sendiri menyambungkan chat Muse cloud.
Rincian sumber resmi dan hal yang belum terkonfirmasi ada di
[`RISET-META-MUSE-REMOTE-MCP-2027-01-01.md`](RISET-META-MUSE-REMOTE-MCP-2027-01-01.md).
