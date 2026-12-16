# Review v0.1.7 — Excel di tengah, mudah untuk orang awam

## Masalah
Excel sebelumnya drawer kanan yang sempit dan penuh kotak. Orang awam harus memahami istilah workspace, diagnostik, STOP, dan banyak tombol sebelum bisa membuka file.

## Perubahan
- Ikon Excel di sidebar membuka ruang Excel penuh di area tengah seperti layanan chat, bukan drawer menimpa.
- Toolbar sederhana: Buka file, Pilih folder, Cari file, Simpan, Backup, Analisis, Kembali ke chat.
- Kiri daftar semua file dengan filter Semua/Excel/Dokumen/Gambar/Lainnya dan file terakhir dibuka.
- Tengah tabel Excel besar, tab lembar jelas, isi kotak terpilih mudah diubah.
- Keadaan kosong ramah dengan tombol besar Buka file Excel/Pilih folder dan petunjuk tarik file.
- Rapikan data, grafik, file terhapus, dan baca tulisan dari gambar masuk Alat lain.
- Detail teknis, alamat manual, contoh, muat ulang, dan berhenti akses disembunyikan sampai dibutuhkan.
- Layanan chat diparkir selama Excel terbuka dan kembali saat Kembali ke chat atau memilih layanan lain. Update dalam aplikasi v0.1.6 tidak diubah.

## Skill dipakai
design-taste, frontend-design, taste-accessibility, taste-ux-copy, taste-design-system, taste-design-review, motion-design. Prinsip: satu tindakan utama, bahasa Indonesia sederhana, target klik minimal 44px, fokus keyboard terlihat, gerak dikurangi bila diminta sistem, tema terang/gelap tetap.

## 5 pass review
1. Arsitektur: Excel keluar dari daftar modal; parkir layanan hanya selama pane tengah aktif; modal/konfirmasi tetap bisa tampil di atasnya dan tidak membuka layanan di belakang.
2. Efisiensi: tidak ada dependency baru; daftar/grid/cache lama dipakai ulang.
3. Correctness: feature test memeriksa sidebar, pane tengah, toolbar, empty state, filter semua file, simpan/backup, detail tersembunyi, responsive, fokus, reduced motion, versi, dan updater.
4. UI/UX dan aksesibilitas: hierarki file kiri/tabel tengah, label jelas, tombol besar, empty state punya tindakan, diagnostik tidak mengganggu.
5. Release: versi 0.1.7 konsisten; CI Windows x64/x86/ARM64, Linux/macOS build-check, installer, signature, latest.json, checksum, dan HEAD asset diverifikasi sebelum laporan.

## Batasan jujur
- Belum diuji langsung di PC pengguna dengan file aslinya.
- Installer belum Authenticode code-signed; SmartScreen mungkin muncul.
- ARM64 belum diuji di perangkat ARM asli.
- Nama Lokana belum clearance merek/domain.
