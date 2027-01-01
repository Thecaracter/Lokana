# Riset: Meta Muse cloud dan MCP remote untuk Lokana

**Tanggal riset:** 2027-01-01
**Cakupan:** Meta Muse AI cloud (layanan konsumen/bisnis di `muse.ai`), bukan Muse Code. Dokumen ini membaca konteks MCP Lokana tetapi tidak mengubah kode dan tidak menjalankan aplikasi/test/build.

## Ringkasan eksekutif

- **Terverifikasi dari sumber Meta:** Meta menerima *connector* yang berkomunikasi melalui API/MCP dan punya alur submission/review. Dokumen submission meminta URL/endpoint, auth, scope, kredensial, dokumentasi tool, dan test account. Batas resmi yang tertulis ialah **200 tools per connector**. [1][2]
- **Tidak terverifikasi dari dokumentasi publik Meta:** transport MCP (Streamable HTTP/SSE), versi MCP, dukungan header bearer/API key, DCR/OAuth PKCE, kemampuan menambahkan arbitrary connector sendiri dalam chat, dan akses connector per plan. Meta meminta deskripsi integrasi, tetapi tidak menetapkan spesifikasi publik lengkap untuk klien MCP cloud. Laporan vendor/eksperimen pihak ketiga menunjukkan remote Streamable HTTP dapat bekerja, tetapi itu bukan jaminan kontraktual atau spesifikasi Meta. [1][3]
- **Syarat:** jalur resmi yang jelas adalah pengajuan connector di Connector Platform dan review Meta. Halaman platform meminta login; panduan mencantumkan verifikasi bisnis, pemeriksaan keamanan/hukum, test account, dokumentasi, dan tahapan review. Tidak ada bukti publik bahwa pelanggan Muse biasa bisa mendaftarkan MCP arbitrary langsung tanpa proses ini. [1][2]
- **Biaya connector:** tidak ditemukan tarif resmi submission/listing atau tarif per MCP/tool di halaman terms/policies/guidelines yang ditinjau. Ini berarti **biaya tidak dipublikasikan/terkonfirmasi**, bukan bukti pasti layanan gratis. Paket Muse pengguna dan biaya connector developer adalah hal berbeda. Muse for Business menyatakan gratis untuk memulai dan mengarahkan ke subscription plans; harga/fitur aktual dapat bergantung wilayah dan akun. [4][5]
- **Lokana:** MCP saat ini berupa proses **stdio**, token lewat environment `LOKANA_MCP_TOKEN`, server mati secara default, dan write tools menunggu consent GUI. Meta cloud tidak dapat menjalankan proses stdio di PC pengguna. Untuk mencapai MCP dari cloud diperlukan endpoint HTTPS remote; jangan expose stdio mentah atau port localhost ke internet. Perlu adapter/gateway HTTP yang mengautentikasi Muse, mem-proxy secara lokal ke stdio, dan mempertahankan approval Lokana. [6]

## 1. Yang dikatakan sumber resmi Meta

### Connector dan MCP

Meta mendefinisikan Connector secara luas sebagai integrasi yang berkomunikasi lewat Connector Interface, termasuk APIs, MCP interfaces/servers, SDKs, protocols, schemas, endpoints, dan tools. Dengan demikian, **MCP termasuk jenis integrasi yang diterima dalam kerangka platform**, bukan sekadar asumsi dari pihak ketiga. [1]

Panduan developer meminta endpoint, konfigurasi autentikasi, scope yang diminta, serta kredensial seperti OAuth client credentials atau API key. Panduan juga meminta dokumentasi input/output tool, klasifikasi read/write/sensitive, izin, side effects, error, dan rate limits. MCP server boleh mengiklankan sampai **200 tools**. [2]

Panduan yang dapat dibaca publik **tidak menetapkan** transport, endpoint discovery, versi protokol MCP, autentikasi wire-level yang didukung, atau kewajiban OAuth vs API key. Contoh autentikasi yang disebut adalah apa yang perlu diserahkan dalam submission; jangan menyimpulkan bahwa seluruh metode tersebut pasti dapat dikonfigurasi/dijalankan oleh Muse cloud. [2]

### Akun, review, dan plan

Halaman Connector Platform menyebut urutan: jelaskan produk, submit untuk review fungsional/keamanan/hukum serta end-to-end test, lalu connector yang disetujui dapat muncul di directory. Tombol submission mengarahkan pengguna ke login platform. Guidelines juga meminta test account khusus yang aktif dan data/izin yang cukup untuk pengujian. [2]

Terms/policies mengatur developer connector, namun halaman publik yang ditinjau tidak menyebut tier berbayar developer atau syarat plan Muse tertentu untuk memakai connector. **Belum terkonfirmasi** apakah submission dibatasi negara, akun, kategori developer, atau plan, di luar persyaratan yang ditampilkan di portal setelah login. [1][2]

Meta menyatakan Muse gratis untuk mulai digunakan dan menawarkan subscription plans bagi yang membutuhkan lebih. Pernyataan itu mengenai layanan Muse; bukan harga resmi pembuatan/pengajuan connector. Halaman platform dan connector terms yang ditinjau tidak mempublikasikan fee submission, listing, atau biaya per pemanggilan MCP. [4][5][1]

## 2. Transport, protokol, dan autentikasi: tingkat kepastian

| Pertanyaan | Status | Temuan |
|---|---|---|
| Apakah Meta menerima MCP? | **Terverifikasi** | Connector Terms secara eksplisit memasukkan MCP interfaces/servers. [1] |
| Apakah MCP remote dapat diakses dari Muse cloud? | **Masuk akal, belum ditentukan spesifikasi Meta** | Connector perlu memiliki endpoint; beberapa pihak ketiga melaporkan remote MCP bekerja. Meta tidak memublikasikan kontrak transport klien yang lengkap. [2][3] |
| Streamable HTTP | **Belum terkonfirmasi resmi** | Vendor melaporkan penggunaan Streamable HTTP; jangan menganggap ini dukungan resmi universal. [3] |
| SSE (transport lama), stdio | **Belum terkonfirmasi/stdio tidak cocok untuk remote** | Tidak disebut sebagai transport yang didukung di panduan Meta. stdio mensyaratkan client menjalankan proses lokal; layanan cloud tidak dapat langsung spawn proses pada PC Lokana. [2][7] |
| MCP version/versi protocol | **Belum terkonfirmasi** | Tidak ada versi MCP/negotiation yang ditetapkan pada halaman panduan connector yang ditinjau. [2] |
| OAuth / API key | **Terverifikasi sebagai jenis kredensial yang diminta saat submission; detail runtime tidak terkonfirmasi** | Panduan menyebut OAuth client credentials atau API key, tetapi tidak menjelaskan alur runtime, PKCE, DCR, refresh, header, atau dukungan per jenis connector. [2] |
| Header arbitrer/bearer | **Belum terkonfirmasi** | Bukan jaminan eksplisit di panduan Meta publik. [2] |

Artikel Arcade dan laporan integrator lain mendeskripsikan remote Streamable HTTP dan OAuth/API key pada eksperimen mereka. Itu bukti interoperabilitas yang dilaporkan, bukan sumber primer Meta dan tidak menjawab availability umum, versi, atau dukungan resmi. [3]

## 3. Kecocokan MCP Lokana saat ini

Pembacaan `src-tauri/src/mcp.rs` menunjukkan:

- Server Lokana menjalankan MCP **stdio/JSON-RPC 2.0**; komentar file menyatakan stdout khusus protokol dan diagnostik ke stderr. [6]
- Server default mati; authorization memerlukan token yang cocok dengan konfigurasi lokal, diberikan melalui environment `LOKANA_MCP_TOKEN`. Server tidak menyediakan listener HTTP/TLS/network. [6]
- Read tools dan draft tersedia menurut kebijakan server; create/edit/delete menuntut izin workspace, STOP tidak aktif, audit, serta consent eksplisit per panggilan lewat GUI dengan timeout default 120 detik. [6]
- Tool list memuat pembacaan workspace/Excel, notifikasi, draft, serta aksi tertentu `lokana_*`; batas file/permission dan pemeriksaan ulang sebelum eksekusi adalah pertahanan penting. [6]
- Dokumen workspace Lokana menetapkan read-only sebagai default, permission per workspace, audit log, kill switch, dan tidak mengirim token lokal ke cloud. Status dokumen itu menyebut MCP lokal sebagai roadmap pada tanggal update-nya; kode `mcp.rs` yang dibaca sudah menunjukkan implementasi server stdio. [8][6]

### Kesimpulan kompatibilitas

**Muse cloud tidak dapat langsung memakai server Lokana stdio sebagaimana adanya**: cloud tidak memiliki akses ke proses lokal/env PC dan tidak ada endpoint HTTP. Ini batas arsitektur, bukan temuan tentang kebijakan Meta. Menyediakan URL HTTPS saja belum cukup: perlu bridge yang memahami transport MCP yang benar-benar diterima klien Muse, auth, lifecycle/session, dan pemetaan consent ke UI Lokana.

## 4. Opsi aman untuk remote Muse → MCP lokal Lokana

### Pilihan terbaik: hindari mengekspos MCP tulis ke cloud

Mulai dari konektor **read-only** yang minim data (daftar workspace yang diizinkan, daftar file, range Excel terbatas), terpisah dari endpoint tulis. Jangan mengirim isi workspace penuh secara default. Untuk write/edit/delete, pertahankan konfirmasi Lokana yang terlihat pada PC; jangan mengubah approval menjadi “setujui semua” karena request datang dari cloud. Meta juga meminta opsi read-only bila memungkinkan. [2][6]

### Jika remote access memang diperlukan

Arsitektur konseptual:

```text
Muse cloud client
  └─ HTTPS + autentikasi kuat → MCP HTTP gateway publik
       └─ tunnel outbound terenkripsi → agent lokal di PC
            └─ stdio + token lokal → Lokana MCP
                 └─ consent GUI Lokana untuk write
```

Komponen tambahan berikut **bukan fitur yang telah ada di Lokana**; ini rancangan integrasi yang perlu dibuat dan ditinjau:

1. **Adapter/gateway** harus mentranslasi Streamable HTTP (jika benar-benar didukung oleh Muse) ke sesi stdio Lokana. Jangan menaruh `LOKANA_MCP_TOKEN` di prompt Muse, URL, log, atau penyimpanan cloud. Simpan token hanya di PC, gunakan token gateway terpisah berumur pendek/rotatable, dan ikat ke identitas pengguna/connector.
2. **Tunnel outbound** dari PC mencegah inbound port router, tetapi tunnel menghasilkan akses publik ke service. Autentikasi aplikasi tetap wajib; tunnel bukan pengganti auth/authorization. Batasi hostname, metode, rate, ukuran payload, dan tool allowlist. Jangan expose dashboard/admin endpoint.
3. **Consent harus fail-closed**: jika PC mati, GUI terkunci, request tidak terikat ke args/tujuan, timeout, atau tunnel reconnect, panggilan write gagal tertutup. Tampilkan nama workspace/path/aksi persis, audit, tombol STOP lokal. Hindari mengandalkan approval pada cloud saja.
4. **Data minimization**: endpoint per-user/per-workspace, scope read-only terpisah, jangan meneruskan filesystem arbitrer, hindari akses root, dan jangan menyimpan konten di relay/log. Lakukan revocation/rotasi segera bila credential bocor.
5. **Validasi kompatibilitas**: uji hanya setelah akses resmi tersedia; dokumentasi publik Meta belum menjamin transport/auth. Mulai pada test account dan tool read-only.

### Pilihan tunnel dan biaya layanan resmi (per 2027-01-01)

| Opsi | Fakta resmi yang dipublikasikan | Implikasi |
|---|---|---|
| Cloudflare Tunnel | Dokumentasi menyebut koneksi outbound-only terenkripsi; tunnel dapat dipakai tanpa membuka inbound port. Dokumen Tunnel menyebut produk ada pada plan Cloudflare, tetapi hostname/custom domain, Cloudflare Access, domain/DNS, serta plan Zero Trust dapat mempunyai syarat/biaya terpisah. [9][10] | Bukan biaya connector Muse. Hitung domain dan fitur Access/Zero Trust sesuai konfigurasi; jangan klaim semua setup berbiaya $0. Tunnel saja tidak mengautentikasi tool MCP. |
| Tailscale Funnel | Dokumen resmi menyebut Funnel tersedia untuk semua plan, berbagi service lokal ke internet, dan masih beta. [11] | Perlu memeriksa batas/policy Funnel dan auth aplikasi; tersedianya fitur tidak berarti semua kebutuhan produksi gratis/terjamin. |
| ngrok | Pricing resmi mencantumkan Free $0 dengan credit/limit (hingga 3 endpoint, 1 GB transfer dan 20k HTTP/S request pada halaman harga); Hobbyist/Pay-as-you-go berbayar dan batas/overage berlaku. [12] | Ada biaya/limit dari relay vendor; interstitial Free dapat mengganggu client MCP. Lihat tabel resmi terkini sebelum dipakai. |

**Tidak ada biaya tunnel yang otomatis diwajibkan Meta** dalam sumber resmi yang ditemukan. Biaya potensial ialah domain/hosting, relay/tunnel plan, egress, dan biaya langganan Muse/API/model yang dipakai. Hanya ngrok di sini memiliki tarif eksplisit pada sumber harga yang dikutip. Tarif dan kuota dapat berubah setelah tanggal riset.

## 5. Hal yang belum bisa dipastikan

1. Apakah account Muse konsumen dapat meminta Muse membuat connector arbitrary melalui chat, atau hanya connector yang lolos platform review.
2. Apakah remote MCP harus didaftarkan/di-approve terlebih dahulu untuk dipakai pribadi; bagaimana UX personal connector dan distribusinya.
3. Transport MCP yang dipakai Muse cloud, versi protokol, dukungan server-initiated notifications, session state, dan batas timeout.
4. Runtime auth persis: OAuth Authorization Code + PKCE, DCR, OAuth client credentials, API key, bearer/basic headers, credential refresh/rotation, dan apakah semua opsi berbeda bagi connector platform vs connector buatan Muse.
5. Plan/region/age/business eligibility untuk connector custom dan biaya submission/listing/runtime. Tidak ada tarif developer connector yang dipublikasikan pada sumber Meta yang ditinjau.
6. Apakah Muse cloud akan menjangkau PC terus-menerus, hanya saat aplikasi/session aktif, atau melalui gateway Meta tertentu; jangan mendesain berdasarkan asumsi koneksi permanen.

## Sumber primer

1. Meta, [Muse Connector Terms](https://platform.muse.ai/terms) — definisi Connector/Connector Interface dan ketentuan developer (efektif 1 Desember 2026).
2. Meta, [Connector Guidelines](https://platform.muse.ai/docs) — submission, test account, auth info, tool limit 200, dokumentasi tools dan review.
3. Meta, [Muse Connector Platform](https://platform.muse.ai/) dan [Meta Help: How Muse works with Connectors](https://www.meta.com/help/artificial-intelligence/1687253048996149) — directory/review dan cara pengguna menghubungkan connector. Untuk klaim transport, **tidak ada spesifikasi resmi rinci** di laman ini; laporan pihak ketiga tidak dipakai sebagai kepastian.
4. Meta, [Muse for Business](https://muse.ai/business) — Muse gratis untuk mulai; subscription plans untuk kebutuhan lebih.
5. Meta, [Muse Supplemental Terms](https://muse.ai/terms) — connected services dan tanggung jawab/transfer data yang diarahkan pengguna.
6. Lokana, [`src-tauri/src/mcp.rs`](../src-tauri/src/mcp.rs) — implementasi lokal yang dibaca; sumber repo, bukan klaim Meta.
7. MCP, [Streamable HTTP transport specification](https://modelcontextprotocol.io/specification/2026-07-28/basic/transports/streamable-http) — spesifikasi transport HTTP MCP sebagai pembanding; bukan bukti Muse mendukungnya.
8. Lokana, [`docs/LOKANA-MUSE-WORKSPACE.md`](LOKANA-MUSE-WORKSPACE.md) — tujuan, prinsip izin, status/roadmap workspace.
9. Cloudflare, [Cloudflare Tunnel docs](https://developers.cloudflare.com/tunnel/) — model tunnel outbound-only.
10. Cloudflare, [Cloudflare Zero Trust plans](https://www.cloudflare.com/plans/zero-trust-services/) — plan/fitur resmi; cek tarif dan limit saat penerapan.
11. Tailscale, [Funnel docs](https://tailscale.com/docs/features/tailscale-funnel) dan [Pricing](https://tailscale.com/pricing) — beta, ketersediaan plan, dan pricing resmi.
12. ngrok, [Pricing](https://ngrok.com/pricing) dan [Pricing limits docs](https://ngrok.com/docs/pricing-limits) — tarif, kredit, batas dan pemakaian.

### Catatan sumber

Tanggal dokumen adalah tanggal riset yang diminta, **2027-01-01**. Periksa ulang halaman harga dan syarat sebelum deployment karena dapat berubah. “Terverifikasi” berarti tertulis langsung pada sumber primer yang ditautkan; “belum terkonfirmasi” berarti sumber publik primer yang ditinjau tidak menjawabnya, bukan berarti fitur pasti tidak ada.
