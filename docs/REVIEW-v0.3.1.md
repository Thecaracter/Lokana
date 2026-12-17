# Review v0.3.1 — Hapus sidebar kiri, satu AI controller kanan

Foto PC Pak v0.3.0 menunjukkan sidebar kiri File jelek dan dua panel Muse
(putih + Muse Agent gelap). Pak hanya mau AI controller di kanan.

## Perubahan
- Sidebar/panel kiri khusus Excel dihapus dari tampilan (`xlFilesPane`,
  gaya sidebar, toggle file). Buka file cukup tombol kecil **＋ Buka file**
  yang membuka popup file (Buka file, Pilih folder, terakhir, daftar,
  Lainnya). Popup tertutup otomatis saat file dibuka.
- Panel Muse putih (`xlMuseSidebar`) dihapus. Login Muse + Analisis
  dipindah ke satu panel kanan `agentPanel` (Muse · AI Controller):
  login popup resmi muse.ai, chat, token/MCP, kontrol Excel.
- Tengah Excel asli maksimal: grid satu kolom; rect Excel mengikuti
  panel kanan saja (`xlEmbedRect` mengurangi lebar agentPanel bila terbuka).
- Warna palette Lokana: Navy #16324F, Ink #0B1020, Sky #38BDF8,
  Teal #2DD4BF, Cloud #F8FAFC.
- Tombol Muse membuka/menutup AI controller; membuka Excel membuka
  controller bila state muse aktif. Mode Fokus/header/sidebar hide tetap.

## Review 5 pass
1. UI: tidak ada sidebar kiri permanen; satu panel kanan; popup file kecil.
2. Kontrol: COM/agent/MCP, izin, backup, audit, consent tidak berubah.
3. Login: popup resmi muse.ai, password tidak dibaca/disimpan.
4. Rect: Excel host penuh, dikurangi agentPanel kanan saja; resize sync tetap.
5. Regresi: feature test v0.3.1 (tidak ada sidebar kiri, satu controller,
   popup, login, rect, palette), node --check, CI PR/main/tag.

- Responsive semua ukuran jendela: panel kanan collapse via tombol Muse,
  drag-resize tepi kiri panel (260–640px, tersimpan), media query
  1100/820/560px, teks wrap, tombol Buka file/Muse tetap terjangkau,
  Excel rect mengikuti lebar panel kanan dan resize jendela.

## Batasan jujur
- Belum terkonfirmasi di PC Pak; CI tidak punya Excel berlisensi.
- Installer belum Authenticode-signed; ARM64 belum run-test hardware asli.
- Nama Lokana belum clearance trademark/domain/legal.
