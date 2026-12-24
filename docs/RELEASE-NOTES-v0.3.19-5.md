# Lokana v0.3.19-5 (uji)

Glass non-biru Arang Hangat + rail 76px berlabel
(geometri embed tidak berubah: kolom 76px, topbar 44px).

- Glass tetap, biru/neon/aurora dibuang: token dasar,
  chrome, panel AI, dan aksen hangat (#171512 / #EDE6DA /
  aksen #C8A165); saturate diturunkan ke 110% dan
  backdrop-filter dimatikan di atas webview native (RAM).
- AI keluar dari sidebar: tombol burger "AI" di kanan
  atas buka/tutup panel kanan; tepi panel bisa ditarik
  (slider 300–560px, tersimpan, sinkron ke Rust).
- Login/chat Muse: tutup panel = hide-park, bukan
  destroy/reload; sesi persisten, buka lagi tanpa
  navigate ulang.
- Slider ukuran ikon 32–56px di Pengaturan (tersimpan);
  group jadi list berlabel yang bisa dibuka-tutup;
  nama layanan tampil di rail secara default.
- Adblock hanya YouTube; layanan hidup dibatasi
  (maxAlive), panel dibuat sekali lalu disembunyikan.

Belum diklaim sembuh sebelum tes PC Papah: ribbon
File–View klikable tanpa strip kosong, WA↔Excel 10x,
resize + panel Muse tunggal, satu taskbar, edit/save
tidak read-only, tab kedua klikable, login persisten,
burger/slider/group/ikon sesuai tampilan.
