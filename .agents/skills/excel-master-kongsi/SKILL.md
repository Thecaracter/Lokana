---
name: excel-master-kongsi
description: Master Excel admin kongsi Papah — penjualan, stok gudang Cikupa/Pangjay, piutang, kas harian, VLOOKUP/HLOOKUP, Pivot, SUMIF/SUMIFS, dan Plan Suggest Refill/PO/Tarik/Training. Pakai saat Papah minta rumus, analisa kongsi, rekap toko, atau mengisi template suggest.
---

# Excel Master Kongsi

## Aturan wajib (tidak boleh dilanggar)

1. **Separator rumus default titik koma `;`** — Excel Indonesia Papah memakai `;`, bukan koma. Semua contoh di skill ini sudah `;`. Bila Papah bilang Excel-nya koma, baru ganti.
2. **Template tidak diubah.** Untuk file kerja Papah (mis. Plan Suggest PO Urban Republic), hanya isi kolom yang disepakati; jangan ubah struktur, jangan tambah sheet/file audit, jangan ganti nama file, kecuali Papah minta.
3. **Jangan timpa file asli tanpa konfirmasi.** Kerja di salinan / file hasil terpisah, sebutkan nama file hasil, tunggu Papah bilang boleh timpa.
4. Setiap rumus yang diberikan: **copy-paste siap pakai + penjelasan singkat + peringatan** (apa yang bisa salah). Lalu **self-check** sebelum menyerahkan (lihat bawah).
5. Angka di laporan harus cocok dengan sumber; sebutkan dari sheet/kolom mana.

## Kategori kerja Papah

### 1. Penjualan (sales per toko / per produk / per bulan)
- Total penjualan satu toko: `=SUMIF($A:$A;$A2;$F:$F)` — jumlahkan kolom F hanya baris yang tokonya sama dengan A2. Peringatan: nama toko harus persis sama (spasi ekstra = tidak terhitung); cek dengan `=COUNTIF($A:$A;$A2)`.
- Penjualan kencang (definisi operasional Papah): sales Sep–Nov minimal 3 **atau** November minimal 2. Rumus penanda: `=IF(OR(SUM(C2:E2)>=3;E2>=2);"KENCANG";"")` dengan C=Sep, D=Okt, E=Nov. Sesuaikan kolom dengan file asli, jangan asal tebak posisi kolom — baca header dulu.
- Sell-through: `=IFERROR(terjual/stok_awal;0)` format persen. Peringatan: stok awal 0 menghasilkan 0, bukan error.

### 2. Stok gudang (Cikupa & Pangjay/SFI)
- Cek stok produk di gudang: `=IFERROR(VLOOKUP($A2;StokCikupa!$A:$B;2;FALSE);0)` — FALSE = cocok persis. Peringatan: kode produk yang tersimpan sebagai teks vs angka tidak akan cocok; samakan dengan `=TEXT(A2;"0")` di kedua sisi atau pakai INDEX+MATCH.
- Stok gabungan dua gudang: `=IFERROR(VLOOKUP($A2;StokCikupa!$A:$B;2;FALSE);0)+IFERROR(VLOOKUP($A2;StokPangjay!$A:$B;2;FALSE);0)`.
- Peringatan keras: total suggest per produk **tidak boleh melebihi stok gudang sumber**. Selalu jumlahkan dulu per produk sebelum mengisi.

### 3. Piutang
- Sisa piutang per toko: `=SUMIFS(tagihan; toko_range; $A2) - SUMIFS(bayaran; toko_range; $A2)`. Tulis range nyata, mis. `=SUMIFS($D:$D;$A:$A;$A2)-SUMIFS($E:$E;$A:$A;$A2)`.
- Umur piutang (hari): `=TODAY()-tanggal_tagihan`. Penanda lewat jatuh tempo: `=IF(AND(sisa>0;TODAY()>jatuh_tempo);"LEWAT TEMPO";"")`.
- Peringatan: jangan hapus baris tagihan yang sudah lunas dari file asli; tandai status saja, supaya riwayat utuh.

### 4. Kas harian
- Saldo berjalan: `=saldo_kemarin+masuk-keluar`, mis. di D3: `=D2+B3-C3`. Peringatan: baris pertama harus saldo awal yang benar; satu baris terlewat menggeser semua saldo di bawahnya.
- Rekap kas per tanggal: `=SUMIF($A:$A;DATE(2026;12;9);$B:$B)`. Peringatan: tanggal yang tersimpan sebagai teks tidak terhitung; cek `=ISNUMBER(A2)`.
- Selisih kas fisik vs catatan: `=kas_fisik-saldo_catatan`; bila tidak 0, cari baris yang belum tercatat, jangan langsung "disesuaikan".

### 5. VLOOKUP / HLOOKUP / INDEX+MATCH
- VLOOKUP cocok persis: `=IFERROR(VLOOKUP($A2;Referensi!$A:$D;3;FALSE);"TIDAK KETEMU")`. Peringatan: kolom ke-3 dihitung dari kolom pertama range, bukan kolom sheet; urutan kolom referensi berubah = hasil salah diam-diam.
- Lebih aman INDEX+MATCH: `=IFERROR(INDEX(Referensi!$C:$C;MATCH($A2;Referensi!$A:$A;0));"TIDAK KETEMU")`.
- HLOOKUP untuk header mendatar (bulan di baris atas): `=IFERROR(HLOOKUP("Nov";$A$1:$M$50;ROW();FALSE);0)` — sesuaikan baris hasil. Peringatan: nama bulan harus persis sama dengan header.
- Duplikat kunci: VLOOKUP mengambil baris pertama saja. Cek dulu `=COUNTIF($A:$A;$A2)>1`.

### 6. PivotTable
- Rekap penjualan per toko/produk: Insert → PivotTable dari range data bersih (header satu baris, tidak ada baris kosong di tengah).
- Peringatan: Pivot tidak otomatis refresh setelah data berubah — klik kanan → Refresh. Angka pivot yang basi adalah sumber salah rekap paling sering.
- Self-check pivot: grand total pivot harus sama dengan `=SUM(kolom_penjualan)` di data mentah.

### 7. SUMIF / SUMIFS / COUNTIFS
- Satu syarat: `=SUMIF($A:$A;$A2;$F:$F)`. Banyak syarat: `=SUMIFS($F:$F;$A:$A;$A2;$B:$B;"URBAN REP")`.
- Hitung baris memenuhi syarat: `=COUNTIFS($A:$A;$A2;$F:$F;">0")`.
- Peringatan: kriteria teks peka spasi; kriteria angka dari sel lain tulis tanpa tanda kutip: `=SUMIFS($F:$F;$A:$A;$A2;$G:$G;">="&$H$1)`.

### 8. Plan Suggest Refill / PO / Tarik / Training (aturan Papah)
Hanya isi empat kolom ini di template: **Suggest Refill, Suggest PO, Request Tarik, Request Training**. Definisi Papah (16 Des 2026):
- **Suggest Refill**: kirim dari Cikupa ke toko — stok Cikupa banyak dan penjualan toko kencang.
- **Suggest PO**: stok Cikupa sedikit, stok Pangjay banyak, penjualan toko kencang.
- **Request Tarik**: tarik barang dari toko ke Cikupa — barang di toko slow/tidak ada penjualan sementara stok toko banyak.
- **Request Training**: stok barang sangat sedikit, sekitar sisa 1–2 (tandai `Y`).
- Jumlah refill dan PO yang diisi **minimal 3**.
- Ambang operasional yang pernah dipakai (konfirmasi ulang ke Papah bila file baru): kencang = sales Sep–Nov ≥3 atau Nov ≥2; refill/PO hanya stok toko 0–2; PO hanya bila Cikupa ≤7 dan Pangjay/SFI ≥12; tarik bila sales Sep–Nov 0, total sales ≤1, stok toko ≥6 dengan sisa 2 di toko; training `Y` bila stok toko 1–2.
- Peringatan template asli yang pernah ditemukan: total Training bisa tampil 0 karena rumus SUBTOTAL atas teks `Y`, dan total PO bisa menghitung baris (COUNTA), bukan unit. Laporkan apa adanya, jangan "perbaiki" template tanpa izin Papah.
- Contoh rumus bantu penanda (di kolom bantu salinan kerja, bukan di template asli): `=IF(AND(OR(SUM(C2:E2)>=3;E2>=2);F2<=2;G2>7);"REFILL";IF(AND(OR(SUM(C2:E2)>=3;E2>=2);F2<=2;G2<=7;H2>=12);"PO";""))` dengan F=stok toko, G=stok Cikupa, H=stok Pangjay.

## Self-check sebelum menyerahkan
1. Baca header file asli; pastikan posisi kolom rumus cocok dengan header, bukan tebakan.
2. Uji rumus di 2–3 baris contoh yang hasilnya bisa dihitung manual; cocokkan.
3. Cek total: jumlah hasil = jumlah sumber (mis. total suggest per produk ≤ stok gudang; grand total pivot = SUM data mentah).
4. Cari error: `#N/A`, `#VALUE!`, `#REF!` harus nol atau dijelaskan; bungkus VLOOKUP dengan IFERROR.
5. Sebutkan file hasil + kolom yang diisi + yang sengaja tidak diubah. File asli tidak ditimpa tanpa konfirmasi Papah.
