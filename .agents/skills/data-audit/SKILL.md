---
name: data-audit
description: Audit data Excel/CSV sebelum diolah — duplikat, kosong, format campur teks-angka, total tidak cocok, outlier. Pakai sebelum rekap, suggest, atau laporan supaya angka hasil bisa dipercaya.
---

# Data Audit

## Aturan
- Separator rumus default titik koma `;` (Excel Indonesia Papah).
- Audit itu membaca dan melaporkan; **jangan mengubah/menimpa file asli tanpa konfirmasi Papah**. Perbaikan dilakukan di salinan.
- Laporkan temuan dengan angka nyata: berapa baris, berapa duplikat, berapa kosong, di kolom mana.

## Cek wajib (rumus copy-paste)
1. **Baris & kosong**: total baris `=COUNTA($A:$A)-1`; kosong di kolom kunci `=COUNTBLANK($A2:$A5000)`.
2. **Duplikat kunci** (kode produk/toko): penanda `=IF(COUNTIF($A:$A;$A2)>1;"DUPLIKAT";"")`; jumlah kunci unik vs total baris harus sama bila kunci memang unik.
3. **Teks vs angka campur**: `=SUMPRODUCT(--ISTEXT($F2:$F5000))` menghitung sel teks di kolom angka. Peringatan: angka tersimpan sebagai teks tidak ikut SUM/SUMIF dan gagal VLOOKUP.
4. **Error tersembunyi**: cari `#N/A`, `#VALUE!`, `#REF!`, `#DIV/0!` di seluruh sheet; hitung dan sebutkan lokasinya.
5. **Total cocok**: grand total kolom angka vs total laporan/pivot: `=SUM($F:$F)` dibandingkan angka yang diklaim; selisih harus 0 atau dijelaskan.
6. **Outlier**: nilai terbesar/terkecil `=MAX($F:$F)` dan `=MIN($F:$F)`; stok atau penjualan negatif `=COUNTIF($F:$F;"<0")` harus 0 kecuali memang retur.
7. **Tanggal sebagai teks**: `=SUMPRODUCT(--ISTEXT($A2:$A5000))` di kolom tanggal; tanggal teks tidak terhitung SUMIF per tanggal.
8. **Spasi ekstra nama**: `=SUMPRODUCT(--(TRIM($A2:$A5000)<>$A2:$A5000))` — nama toko ber-spasi ekstra gagal SUMIF/VLOOKUP diam-diam.

## Laporan audit (format ringkas)
- File + sheet + jumlah baris diaudit.
- Temuan per cek: angka + contoh lokasi (baris/kolom), bukan sekadar "ada duplikat".
- Dampak: temuan mana yang mengubah hasil rekap/suggest, mana yang tidak.
- Usulan perbaikan di salinan; tunggu konfirmasi Papah sebelum menerapkan.

## Self-check
- Apakah setiap temuan punya angka dan lokasi nyata?
- Apakah saya membedakan "data salah" vs "format beda tapi isi benar"?
- File asli utuh, tidak tertimpa.
