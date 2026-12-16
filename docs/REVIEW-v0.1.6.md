# Review v0.1.6 — Update dalam aplikasi + diagnostik scan HMJTI

## Akar masalah update lama
Update lama hanya checker: unduh `setup.exe` lewat webview, verifikasi SHA-256 GitHub, lalu user menjalankan installer wizard manual. Tidak ada updater plugin, signing key, `latest.json`, progress in-app, silent/passive install, atau relaunch otomatis. Terasa seperti install ulang.

## Akar masalah scan 0 (HMJTI, D:)
Diagnostik lama hanya menampilkan jumlah dari state UI, tanpa path backend persis, hasil `read_dir`, ekstensi, atau alasan penolakan. `entries.flatten()` membuang error entri diam-diam, error subfolder disimpan lalu dibuang (`let _ = first_error`), dan folder kosong/shortcut/placeholder menghasilkan "scan 0, tidak ada error". Path dialog tidak divalidasi sebelum disimpan, dedupe path exact-string, dan tidak ada fallback pilih file/manual/drag-drop.

## Teknologi dipakai / ditolak
- Dipakai: `tauri-plugin-updater` 2.14.1 resmi (minisign signature wajib, `latest.json` GitHub Releases, NSIS passive + restart-after-install), Rust-driven commands (webview tidak bisa memberi URL/signature/bytes), SHA-256 legacy fallback tetap, `rfd` pick_file, drag-drop Tauri, scan report backend.
- Ditolak: updater custom tanpa signature; `installMode: quiet` (tidak bisa elevasi, passive direkomendasikan resmi); JS updater package + process plugin (tidak perlu, Rust command cukup); pause/resume asli (plugin tidak mendukung Range; jeda = batal + unduh ulang, dinyatakan jujur di UI).

## 5 pass review
1. Arsitektur/keamanan: signature minisign diverifikasi plugin saat download dan lagi sebelum install; private key hanya di GitHub Actions secret `TAURI_SIGNING_PRIVATE_KEY`, public key di `tauri.conf.json`; wrong-arch dan bad-digest ditolak unit test; backup config/workspace/notifikasi sebelum install; data/login tidak di-uninstall.
2. Efisiensi: download latar belakang dengan progress/speed/ETA, panel tetap bisa ditutup; scan rekursif tetap bounded 2000 entri/kedalaman 8.
3. Correctness: unit test updater arch/digest, scan HMJTI-like (subfolder, .XLSX kapital, .lnk ditolak beralasan), folder kosong/missing/tanpa-Excel selalu beralasan, normalisasi path Windows verbatim/quote/relatif; feature test UI/workflow/latest.json.
4. UI/UX: panel update lega (versi sekarang/baru/ukuran/arsitektur, progress bar, persen, kecepatan/sisa, Update sekarang/Nanti/Jeda/Batalkan/Pasang & restart, log diagnostik); panel Excel fallback pilih file/manual/contoh/drag-drop dan diagnostik multi-baris.
5. Release/multi-arch: `createUpdaterArtifacts`, CI signing env, verifikasi `.sig`, simulasi passive update-install menimpa instalasi lama di CI, `latest.json` platform windows-x86_64/i686/aarch64 (+nsis), asset setup+MSI+sig+latest.json.

## Batasan jujur
- Versi tanpa updater plugin (≤v0.1.5) adalah bridge: sekali ini user masih lewat installer lama untuk naik ke v0.1.6; mulai v0.1.6 update berikutnya in-app passive + restart otomatis.
- Pause/resume asli tidak didukung plugin; jeda membatalkan unduhan, lanjut mengunduh ulang.
- Installer belum Authenticode code-signed; SmartScreen masih mungkin muncul. Signature updater terpisah dari Authenticode.
- ARM64 belum diuji perangkat ARM asli; nama Lokana belum clearance merek/domain.
