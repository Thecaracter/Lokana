# MCP Lokana: kemampuan lokal, consent, dan batas koneksi Muse cloud

**Status:** implementasi MCP lokal stdio. Dokumen ini tidak menyatakan bahwa
Muse AI cloud telah tersambung.

## MCP itu apa

Model Context Protocol (MCP) adalah protokol agar aplikasi AI dapat menemukan
dan memanggil tool milik aplikasi lain. Client melakukan `tools/list`, lalu
memanggil tool dengan `tools/call`; Lokana memvalidasi nama/skema, izin, STOP,
dan consent sebelum tool berjalan. MCP bukan model AI, bukan remote desktop,
dan bukan mekanisme pemberian akses tanpa batas.

## Implementasi Lokana sekarang

- Entry point proses: `Lokana.exe --mcp-stdio`.
- Transport: JSON-RPC melalui stdin/stdout proses lokal. Stdout hanya protokol;
  diagnostik ditulis ke stderr.
- Aktivasi: MCP mati secara default; UI Lokana mengaktifkannya.
- Autentikasi lokal: client stdio mendapat `LOKANA_MCP_TOKEN` melalui
  environment pada konfigurasi yang ditampilkan Lokana. Token ini rahasia
  lokal dan **tidak boleh** ditempel ke prompt Muse atau URL.
- Tools `lokana_*` memakai registry bersama MCP dan agent API-key. Tool yang
  bekerja pada UI diteruskan melalui executor GUI Lokana.
- Tool baca workspace menghormati workspace yang didaftarkan dan izin `read`.
- Tool tulis/control meminta consent Lokana per aksi sesuai tingkat risiko,
  mencatat audit, memeriksa STOP, serta gagal jika consent ditolak/kedaluwarsa
  atau executor GUI tidak menjawab.

### Kemampuan Excel

1. `lokana_excel_read` membaca `.xlsx` tersimpan pada workspace berizin read.
2. `lokana_workbook_list` melihat tab workbook yang dikelola Lokana dan tab
   aktif.
3. `lokana_excel_read_active` (Windows/Excel asli) membaca nilai dan formula
   live dari range workbook yang sedang aktif/terbuka. Caller harus memberi
   path persis dari daftar tab, sheet dan range eksplisit; range dibatasi
   maksimal 500 cell. Tool hanya membaca workspace berizin read dan tidak
   menyimpan ulang workbook.
4. `lokana_excel_edit` mengubah file `.xlsx` tertutup dengan backup dan consent;
   workbook yang masih terbuka ditolak. Aksi Excel asli yang mengubah data
   tetap memerlukan consent.

### Memakai dari MCP client lokal

Pada MCP client yang mendukung server `stdio`, gunakan konfigurasi yang
ditampilkan di panel MCP Lokana (perintah executable, argumen
`--mcp-stdio`, dan environment token). Jangan menyalin token ke repository,
chat, issue, screenshot publik, atau log. Setelah konfigurasi berubah/rotasi,
salin konfigurasi terbaru dari Lokana.

Contoh bentuk konfigurasi (nilai token dan path hanya placeholder):

```json
{
  "mcpServers": {
    "lokana": {
      "command": "C:\\path\\to\\Lokana.exe",
      "args": ["--mcp-stdio"],
      "env": { "LOKANA_MCP_TOKEN": "<token-lokal-dari-Lokana>" }
    }
  }
}
```

Client harus berjalan pada PC yang sama agar dapat men-start proses Lokana.
Muse Code mendokumentasikan MCP `stdio` dan remote `streamable_http`, tetapi
itu tidak sama dengan Muse AI cloud di web/app.

## Muse AI cloud: belum tersambung

Mode Muse di UI Lokana membuka webview `muse.ai`; chat di webview tersebut
tidak diubah menjadi request ke MCP Lokana. MCP `stdio` tidak membuat URL
HTTPS dan VM Muse cloud tidak dapat memulai proses di PC pengguna.

Meta menyebut MCP sebagai salah satu interface connector, tetapi dokumen publik
yang diperiksa belum memastikan transport MCP cloud, alur autentikasi runtime,
atau bahwa setiap akun dapat menambahkan MCP pribadi. Karena itu **jangan
membuka endpoint publik atau meneruskan isi workbook ke cloud sebelum
kompatibilitas connector dan persetujuan pengguna dipastikan**.

Jika kemudian terbukti Muse menerima MCP remote, arsitektur harus memiliki
gateway HTTPS terautentikasi dan koneksi tunnel/relay dari PC ke endpoint.
Gateway perlu allowlist tool, pembatas workspace, rate/size limit, proteksi
replay, rotasi credential, minimisasi data, dan audit. MCP token lokal tidak
boleh dipakai sebagai credential publik. Consent tulis tetap ditampilkan dan
disetujui di Lokana; tunnel bukan autentikasi dan tidak boleh mengubah consent.

Sebelum fase remote, verifikasi:

1. Apakah Custom Connector di akun Muse pengguna dapat menerima endpoint MCP.
2. Transport dan versi protokol yang benar-benar didukung.
3. OAuth/API-key dan cara secret disimpan/dicabut.
4. Batas ukuran, timeout, durasi koneksi, kebutuhan review, plan/region, serta
   biaya aktual yang ditampilkan Meta.
5. Data mana yang akan dikirim dari PC ke Muse; workbook tidak boleh dikirim
   otomatis atau secara keseluruhan tanpa permintaan dan izin yang jelas.

## Rujukan

- [Meta Muse Connector Guidelines](https://platform.muse.ai/docs) — jenis
  interface, submission/review, dokumentasi/auth yang diminta, batas 200 tool.
- [Meta Help: How Muse works with Connectors](https://www.meta.com/help/artificial-intelligence/1687253048996149/)
  — flow connector pengguna dan Custom Connector.
- [Meta MCP client connection guide](https://developers.facebook.com/documentation/mcp/connect-an-mcp-client)
  — klien MCP Meta yang terdaftar; mencakup Muse Code, bukan bukti Muse AI
  cloud menerima konfigurasi MCP yang sama.
- [Muse Code MCP docs](https://dev.meta.ai/docs/muse-code/extending) — MCP
  `stdio`/`streamable_http` untuk Muse Code.
- [Riset Meta Muse remote MCP Lokana](RISET-META-MUSE-REMOTE-MCP-2027-01-01.md)
  — sumber, status kepastian dan opsi tunnel.

## Pemeliharaan

Tool baru harus ditambahkan ke registry `src-tauri/src/ai_control.rs`,
diverifikasi implementasinya di MCP/GUI executor, dan diberi klasifikasi risiko
yang sesuai. Jangan menandai operasi sebagai read-only bila ada efek samping.
Pertahankan test parity antara skema MCP dan agent serta test consent, STOP,
workspace permission, dan batas input.
