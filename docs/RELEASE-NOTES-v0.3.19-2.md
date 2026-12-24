# Lokana v0.3.19-2 (uji)

Perbaikan dari screenshot v0.3.19-1 (WhatsApp aktif tapi blank, panel Muse melayang, ikon Muse dobel):

- Root cause WA blank: parkir modal/Excel (services_parked) tertinggal saat pindah dari Excel ke layanan; switch_service sekarang membersihkannya, jadi layanan aktif selalu tampil.
- Pindah layanan menutup drawer Muse sementara; race buka/tutup panel tidak lagi meninggalkan webview login Muse yatim di kanan; resize basi tidak menghidupkan webview tertutup.
- Satu lebar panel Muse 380px di CSS+JS+Rust; drag-resize bebas 260-640 yang membuat panel menimpa layanan dimatikan, simpanan lebar lama dibuang.
- Area layanan menampilkan "Membuka <layanan>…" selama memuat, bukan blank polos.
- Duplikat layanan persis (host+nama sama) dibuang saat muat; akun Muse berbeda nama tetap ada dan diberi tag nama kecil di ikon.

Belum diklaim sembuh sebelum tes PC: Excel->WA tampil (tidak blank), WA<->Excel 10x ribbon klikable satu taskbar, panel Muse buka/tutup berulang tidak yatim, pindah layanan tidak reload.
