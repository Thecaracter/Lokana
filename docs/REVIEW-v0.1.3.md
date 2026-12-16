# Review v0.1.3 — Paket Efisiensi Lokana

Tanggal: 16 Desember 2026. Prinsip: lebih ringan tanpa mengurangi fungsi.
Semua fitur v0.1.2 (MCP, side panel, layout 1/2/4 pane, token budget,
Excel overpower, workspace berizin, update checker) tetap ada.

## Yang dikerjakan

1. **Webview parking/suspend aman** — webview yang di-park turun ke
   WebView2 `MemoryUsageTargetLevel=Low` (script & jaringan tetap hidup,
   notifikasi penting tidak mati); yang aktif kembali `Normal`.
   Reaper idle membuang webview non-pinned yang lama tidak dipakai
   (layanan berat 20 menit, ringan 45 menit, lebih cepat saat battery
   saver). Pinned/terlihat/download/crash tidak pernah disentuh.
2. **Scrape diff-only** — `scrape_text`/`scrape_structured` bacaan
   pertama penuh, berikutnya hanya baris baru sejak terakhir dibaca
   (+ hitungan terhapus & estimasi token hemat). `full=true` memaksa
   baca ulang penuh. Screenshot ditegaskan sebagai cadangan saja.
3. **Cache Excel** — preview & ringkasan/audit di-cache per path +
   ukuran + mtime (maks 24 entri); edit/restore/delete menginvalidasi;
   backup sebelum save tetap wajib dan tidak berubah.
4. **Index kolom Excel** — VLOOKUP/XLOOKUP/MATCH/COUNTIF/SUMIF exact
   memakai index kolom lazy; operator/wildcard tetap scan linear,
   semantik identik.
5. **Grid virtual** — preview Excel hanya me-render jendela ±60 baris
   di DOM dengan spacer; scroll/seleksi/edit tetap sama. Skeleton
   jujur "Memuat Excel…" saat parse.
6. **Polling adaptif** — Telegram long-poll 20/25/30 detik, order
   10/15/30/60 menit, health/reaper 30–300 detik, mengikuti
   fokus/visibilitas/battery saver dari UI (`set_power_hints`),
   backoff kegagalan terbatas.
7. **Render hemat** — rail & inbox hanya rebuild saat signature
   berubah; animasi dimatikan saat tidak fokus/hidden/battery
   saver/reduced-motion (`body.saveMotion`).
8. **Startup lazy** — favicon, cek update, cek adblock ditunda ke
   idle callback; pinned & restore sesi tidak menunggu. Command
   palette Alt+Space + shortcut lama tetap.
9. **Build ramping** — `[profile.release]` opt-level 3, thin LTO,
   codegen-units 1, strip symbols. `panic=abort` dan `opt-level=z`
   ditolak (keamanan plugin/MCP & throughput Excel).
10. **Token** — estimasi/cache budget tetap, model routing hint
    tetap, diff scrape memotong pengiriman ulang, screenshot
    cadangan saja.

## Angka terukur

Baseline installer v0.1.2 (asset release resmi):

| Asset | v0.1.2 |
|---|---:|
| x64 setup | 10.350.872 B |
| x64 MSI | 14.757.888 B |
| x86 setup | 4.629.027 B |
| x86 MSI | 6.414.336 B |
| ARM64 setup | 4.446.846 B |
| ARM64 MSI | 6.729.728 B |

Ukuran v0.1.3 dari artifact CI branch (run 49697205078), jujur
apa adanya — MSI semua arsitektur mengecil, setup x86/ARM64
mengecil, setup x64 naik tipis karena kode efisiensi baru:

| Asset | v0.1.2 | v0.1.3 | Selisih |
|---|---:|---:|---:|
| x64 setup | 10.350.872 B | 10.376.270 B | +25.398 B (+0,25%) |
| x64 MSI | 14.757.888 B | 14.639.104 B | −118.784 B |
| x86 setup | 4.629.027 B | 4.586.198 B | −42.829 B |
| x86 MSI | 6.414.336 B | 6.291.456 B | −122.880 B |
| ARM64 setup | 4.446.846 B | 4.385.171 B | −61.675 B |
| ARM64 MSI | 6.729.728 B | 6.537.216 B | −192.512 B |

Benchmark lokal (rustc -O, modul murni efficiency+excel):

- 200 lookup exact (100 VLOOKUP + 100 SUMIF) di sheet 50.000 baris:
  **±270 ms**, index dibangun 2×, hit 198×.
- Pembanding scan linear: 100 COUNTIF operator di 50.000 baris:
  **±3.411 ms**.
- Scrape diff 2.000 baris × 1.000: **±258 ms**.
- Contoh hemat token diff: teks 9.000 char → diff 120 char ≈
  **2.220 token** tidak dikirim ulang.
- Grid virtual: preview 200 baris → maks 60 baris DOM (turun 70%).
- Audit aset: `ui/` 758.121 B, `assets/` 971.179 B; tidak ada aset
  baru ditambah di v0.1.3. Dependensi tidak ditambah (674 package
  di Cargo.lock, sama seperti sebelumnya selain versi lokana).

## Teknologi dipakai / ditolak

Dipakai: WebView2 `ICoreWebView2_19::SetMemoryUsageTargetLevel`
(Microsoft Learn: script tidak terdampak, cocok untuk app tidak
aktif yang harus menjaga koneksi), Battery API + visibility/focus
event, cache LRU manual berbatas, index HashMap kolom, virtualisasi
DOM internal, thin LTO/strip Cargo.

Ditolak/ditunda: `TrySuspend` untuk layanan chat (memause timer &
jaringan, bisa memutus sesi WhatsApp), parser Excel baru
(calamine) di patch release, AG Grid/TanStack (UI vanilla, bobot
tidak sebanding), `moka` (cache kecil cukup manual), `notify`
(belum ada polling filesystem), `panic=abort`, `opt-level=z`,
`target-cpu=native`, allocator baru, semantic cache token.

## Review 5 pass

1. **Kebenaran** — policy murni di `efficiency.rs` diuji unit:
   polling memanjang saat hidden/battery, reaper tidak pernah
   membuang pinned/visible/download/crash, diff menghitung duplikat.
2. **Regresi fungsi** — semua jalur lama tetap: eviction limit,
   parking off-screen, backup Excel, konfirmasi aksi, MCP
   read-only, update checker hash+session gate. Feature test
   v0.1.0–v0.1.3 hijau.
3. **Keamanan** — tidak ada permukaan baru: `set_power_hints` hanya
   tiga bool, `efficiency_status` hanya hitungan agregat, cache
   Excel hanya turunan file berizin, diff tidak melewati izin.
4. **Performa** — benchmark di atas; index dibangun sekali per
   kolom-range; cache berbatas; DOM grid berbatas; polling
   memanjang saat idle. Risiko: aktivasi webview Low bisa terasa
   lambat sesaat (swap), diterima demi RAM.
5. **Rilis** — versi 0.1.3 konsisten (package.json, Cargo.toml,
   tauri.conf.json, Cargo.lock), branch fitur + PR, CI
   unit/feature/install/update, asset x64/x86/ARM64 setup+MSI,
   checksum + HEAD 200 diverifikasi sebelum dinyatakan selesai.

## Batasan jujur

- Penghematan RAM WebView2 Low bersifat best-effort dari Chromium;
  besarnya tergantung layanan, tidak diklaim angka pasti.
- ARM64 build/PE/artifact terverifikasi CI, belum diuji jalan di
  perangkat ARM asli. Installer belum code-signed.
- Excel: fungsi di luar daftar evaluator tetap `#NAME?`; index
  hanya untuk exact-match, operator tetap scan.
- Nama Lokana belum clearance merek/domain.
