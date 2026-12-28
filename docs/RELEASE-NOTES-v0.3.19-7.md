# Lokana v0.3.19-7 (uji)

Update dan optimasi saja — tampilan, sidebar 76px, topbar 44px, dan geometri Excel tidak berubah dari v0.3.19-6.

- Dependensi diperbarui: Tauri 2.13.0 → 2.13.1, Tauri CLI 2.12.6 → 2.13.1, serde_json 1.0.154 → 1.0.157 (menutup RUSTSEC-2026-0649/0650/0659), sha2 0.11.2 (yanked) → 0.11.3, rusqlite 0.32.1 → 0.44.0 / libsqlite3-sys 0.30.1 → 0.41.0 / SQLite 3.55 (menutup RUSTSEC-2026-0459). Total paket Cargo.lock 692 → 684.
- Update adblock YouTube sekarang diambil dari repo Lokana sendiri (sebelumnya repo Sodium upstream); hash pin dan aturan youtube.com-only tetap.
- Bundle UI ramping: logo welcome/kunci 1008px → 256px (tampil 84px, tetap tajam 3x) dan duplikat tak terpakai dibuang; total ui/ 985.493 → 792.097 byte (-19,6%). Logo asli utuh di assets/brand.
- Pindah layanan satu IPC lebih sedikit (alive_services tidak lagi dipanggil hanya untuk log); cache/state/login tidak berubah.
- CI: GitHub Actions naik ke major current (checkout/setup-node/upload-artifact v7, download-artifact v8, Node 24), lepas runtime Node 20 yang deprecated.

Belum diklaim fixed sebelum tes PC: Excel di dalam Lokana satu taskbar, ribbon File–View terlihat+klik sesudah WA↔Excel 10x, banyak workbook tab pilihan, fit/refit, login Muse persisten, switch tanpa reload, Cek update titik merah, adblock hanya YouTube.
