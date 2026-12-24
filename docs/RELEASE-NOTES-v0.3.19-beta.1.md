# Lokana v0.3.19-beta.1 (beta)

Kanal uji beta, terpisah dari stabil v0.3.18. Pengguna stabil tidak menerima update ini.

- Sidebar Floating Glass Premium: dock melayang, ikon modern satu set, logo #8, tombol Cek update + titik merah tetap terlihat.
- Perbaikan Excel COM timeout: stage marker + operasi + stderr di Detail teknis, marker workbook baru, gate tutup orphan, fail-fast dialog modal.
- Pesan error Excel sederhana untuk pengguna awam, istilah teknis hanya di Detail teknis.
- Updater beta terpisah: build beta hanya mengecek prerelease beta berikutnya.

Belum diklaim sembuh sebelum tes PC: buka 2 file, pindah WA↔Excel 10x ribbon File–View klikable, satu taskbar, edit/save, resize pas, login bertahan.

- Pindah layanan tidak reload lagi: penyebabnya batas "Hidup bareng" default 1, jadi setiap pindah menghancurkan webview sebelumnya lalu membuat ulang. Default sekarang 5 (lazy tapi cached, migrasi sekali dari 1), idle reaper menghormati cache, state/login/scroll bertahan selama di dalam cache.
