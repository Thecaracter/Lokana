# Review v0.1.5 — Hotfix Excel & Workspace

## Akar masalah (dari foto pengguna)
Panel menunjukkan STOP aktif, "Belum ada folder berizin", filter
Semua file, grid kosong. Audit kode menemukan rantai kegagalan:

1. `stopped` persisten di workspaces.json. Sekali STOP terklik,
   tetap aktif lintas restart tanpa penjelasan yang menonjol.
2. `ws_pick_folder` tidak membersihkan STOP dan tidak memaksa
   izin baca untuk folder yang sudah terdaftar. Jadi setelah
   Select Folder, `ws_list_files` selalu ditolak
   `get_workspace` ("STOP aktif") dan file Excel tidak pernah
   muncul — persis keluhan "cuma folder-folder mulu".
3. Tombol Lanjutkan akses hanya membuka STOP, tidak memindai
   ulang folder tersimpan.
4. Panel dibuka tidak memindai folder tersimpan otomatis;
   pengguna harus klik "Lihat file" lagi.
5. Daftar file menampilkan path relatif penuh, folder ikut
   tercampur, tanpa tanggal, panel sempit (780px), OCR
   mendominasi, teks UI memakai sapaan personal.

1b. **Bug nyata utama**: `save_store_at` menulis tmp lalu
   `fs::rename` menimpa workspaces.json. Di Windows rename
   GAGAL bila file tujuan sudah ada, jadi setelah tulis
   pertama, folder terpilih/STOP/izin tidak pernah tersimpan
   lagi. Itu sebabnya STOP aktif/mati terasa sama dan panel
   tetap "Belum ada folder berizin". Fix `replace_file`
   (hapus tujuan, rename, fallback copy) juga untuk simpan
   Excel dan config.json. Test `store_persists_across_repeated_saves`.
1c. Diagnostik UI: folder, izin baca, STOP, entri discan,
   jumlah Excel, error terakhir selalu terlihat di panel.

## Perbaikan
- `register_workspace`: memilih folder = aksi eksplisit pengguna,
  membersihkan STOP dan memaksa izin baca ON (folder baru maupun
  yang sudah terdaftar).
- Banner STOP merah jelas dengan satu tombol
  "Lanjutkan akses & pindai ulang" yang langsung rescan.
- Panel dibuka / resume / pilih folder: scan rekursif otomatis,
  file Excel/CSV tampil dulu, folder hanya grup/path kecil.
- `modified_ms` di FileEntry; urut terbaru; pencarian nama file;
  filter default Excel saja; jumlah ditemukan; empty state jujur.
- Redesign panel: lebar 980px, kartu folder/pratinjau, baris file
  52px dengan ikon Excel, nama, path, tanggal, ukuran, tombol
  Buka; OCR jadi details yang bisa dilipat; Kawung sangat halus;
  bahasa UI netral/profesional; target klik >=44px.

## Review 5 pass
1. Keamanan/izin: STOP tetap menghentikan agent/MCP; hanya aksi
   eksplisit pengguna (pilih folder / Lanjutkan) yang membuka.
   Izin edit/hapus tidak berubah.
2. Efisiensi: scan tetap terbatas kedalaman 8 / 2000 entri,
   symlink tidak diikuti; pencarian/filter di klien.
3. Correctness: unit test pick-clears-STOP, sort+modified,
   rekursif URBAN REP; feature test panel/banner/bahasa netral.
4. UI/UX/aksesibilitas: hierarki kartu, banner role=alert,
   aria-live jumlah file, fokus terlihat, light/dark.
5. Release: versi 0.1.5 konsisten, CI Windows x64/x86/ARM64,
   installer + checksum, release lama utuh.

## Batasan jujur
Belum diuji di PC pengguna dengan folder URBAN REP asli;
installer belum code-signed; ARM64 belum diuji perangkat asli;
.xls/.xlsb/.ods tampil berstatus belum didukung preview.
