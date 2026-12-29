# Lokana v0.3.19-26

- Panel Notifikasi WhatsApp kini rinci per chat: nama kontak/grup, cuplikan pesan terakhir, waktu, jumlah unread per chat, dan akun WhatsApp/WhatsApp 2.
- Klik baris atau tombol **Lihat chat** membuka akun terkait lalu mencari dan membuka chat tepatnya. Bila ada chat ambigu bernama sama, Lokana tidak menebak.
- Detail diambil langsung dari daftar chat WhatsApp Web yang sedang dirender. Karena daftar WhatsApp virtualized, sisa unread di luar daftar terlihat ditampilkan jujur sebagai pesan lain belum dibaca.
- Cuplikan chat hanya disimpan di memori selama aplikasi hidup, tidak dipersist ke disk/config/export, dan dibersihkan saat aplikasi dikunci atau notifikasi dibersihkan.
- Label **Pengaturan** di sidebar bawah kini tampil konsisten dengan Tambah layanan/Kunci aplikasi; mode ikon saja tetap memakai tooltip dan aria-label.
- Belum disebut fixed sebelum tes di PC pengguna: detail WA1/WA2, klik chat tepat, akun mati/evict, Mode Senyap, restart, dan label Pengaturan semua tema.
