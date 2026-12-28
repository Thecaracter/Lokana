# Lokana v0.3.19-18

Audit kesalahan sendiri sesudah v0.3.19-17, sebelum Papah yang menemukan:

- Split WA+Excel: modal/Ctrl+K ditutup tidak lagi meninggalkan WhatsApp parkir (separuh kiri kosong); mematikan split memarkir WhatsApp lagi supaya tidak menimpa panel Excel; pindah layanan keluar split dengan bersih; klik tab Excel saat split tidak memarkir WhatsApp; focus-hide sidebar Excel tidak lagi melebar menimpa WhatsApp.
- Render sidebar/inbox/tab: signature dicatat sesudah build tuntas, jadi render yang gagal di tengah tidak mengunci tampilan parsial selamanya; scroll daftar tab dipertahankan.
- Update: titik merah tidak lagi bergantung GitHub API bila Rust sudah tahu ada update; hasil "sudah terbaru" dari Rust tidak menutupi rilis GitHub lebih baru; installer arch lain tidak lagi jadi fallback; balapan cek/unduh/batal update diperbaiki; backup sebelum update jujur bila gagal; CI menolak tag yang versinya tidak sama dengan kode.
- Config/impor rusak (layanan bukan array, daftar rusak) tidak lagi membunuh aplikasi jadi kosong.
- Ctrl+K tidak dicuri saat terkunci/sedang mengetik; mengunci aplikasi menutup palet pencarian dan popup Buka file.
- Tutup tab yang sedang jadi pendamping split/pane grid membersihkan slotnya; peek sidebar/header ditahan saat kursor masuk chrome.

Belum disebut fixed sebelum Papah tes di PC: split WA+Excel + modal/Ctrl+K, pindah layanan saat split, check/uncheck nama sidebar, toggle sidebar cepat, WhatsApp↔Excel, dan titik merah update.
