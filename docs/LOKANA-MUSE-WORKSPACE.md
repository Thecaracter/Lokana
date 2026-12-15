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
