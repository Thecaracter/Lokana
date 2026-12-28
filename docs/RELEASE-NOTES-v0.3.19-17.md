# Lokana v0.3.19-17

- Fix: daftar layanan di tengah sidebar tidak lagi kosong saat sidebar ditampilkan/di-check.
- Root cause: helper hasil clean-code `svcById()` memanggil dirinya sendiri tanpa henti, sehingga render sidebar gagal sebelum tile layanan dibangun.
- Saat sidebar dimunculkan lagi, daftar layanan di-render ulang.
- Belum dinyatakan fixed sebelum tes di PC pengguna: tampilkan/sembunyikan sidebar berulang, cek WhatsApp dan Excel.
