# Penomoran Lokana

Bukan kanal beta terpisah — cuma penomoran kecil supaya angka
tengah tidak membesar:

- Build uji: `0.3.19-1`, `0.3.19-2`, `0.3.19-3`, ...
- Final: `0.3.19`
- Angka tengah tetap `3`; yang bergerak angka belakang dan
  nomor kecil sesudah strip.
- Updater semver menerima urutan ini
  (`0.3.19-2` > `0.3.19-1` > `0.3.18`, final `0.3.19` paling
  tinggi) lewat satu endpoint `latest.json` biasa.
- Prerelease numerik (`-1`) diterima MSI, jadi installer
  NSIS + MSI seperti biasa.
