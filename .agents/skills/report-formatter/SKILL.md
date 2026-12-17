---
name: report-formatter
description: Format laporan Papah jadi rapi dan siap kirim — rekap toko, laporan harian/mingguan, ringkasan analisa. Pakai saat Papah minta laporan diringkas, dirapikan, atau dibuatkan tabel rekap.
---

# Report Formatter

## Aturan
- **Angka utama dulu**, rincian sesudahnya. Papah tidak boleh mencari-cari headline di tengah laporan.
- Angka harus cocok dengan sumber (file/sheet/kolom disebutkan); jangan membulatkan diam-diam — bila dibulatkan, tulis "≈" dan angka persisnya di rincian.
- Format rupiah Indonesia: `Rp16.668.000` (titik ribuan). Tanggal Indonesia: `9 Desember 2026`. Separator rumus Excel bila disertakan: titik koma `;`.
- **Jangan timpa file asli tanpa konfirmasi**; laporan hasil adalah file/teks baru.
- Ringkasan diminta di chat = beri di chat; jangan membuat file yang tidak diminta.

## Struktur laporan
1. **Judul + periode + sumber data** (file, sheet, tanggal data).
2. **Angka utama** satu baris: total unit, total nilai, jumlah toko, dsb.
3. **Tabel rincian** rapi: kolom seperlunya, urut dari terbesar, total di baris bawah yang cocok dengan angka utama.
4. **Catatan/anomali**: data kosong, duplikat, toko tidak terjangkau — apa adanya, jangan disembunyikan.
5. **Langkah berikut** bila relevan: satu-dua baris, bukan daftar panjang.

## Contoh pola (rekap refill)
> **Rekap Refill Urban Republic — 9 Desember 2026** (sumber: Plan Suggest Refill 091226)
> Total: **72 unit ke 15 toko, Rp16.668.000**, semua dari WH Cikupa.
> Tabel per toko di bawahnya, total tabel = 72 unit / Rp16.668.000.
> Catatan: toko X stok kosong di Cikupa, menunggu PO Pangjay.

## Self-check
- Total tabel = angka utama = total sumber? Hitung ulang, jangan percaya salinan.
- Nama toko/produk persis seperti sumber (tidak diubah ejaannya).
- Tidak ada angka karangan; yang tidak diketahui ditulis "belum ada data".
