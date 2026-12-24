# Kanal beta Lokana

- Stabil: tag `vX.Y.Z`, rilis `--latest`, manifest `latest.json`, endpoint `releases/latest/download/latest.json`. GitHub `releases/latest` mengecualikan prerelease.
- Beta: tag `vX.Y.Z-beta.N` (mis. `v0.3.19-beta.1`, berikutnya `v0.3.19-beta.2`), rilis `--prerelease` tidak pernah `--latest`, manifest `latest-beta.json`.
- Endpoint updater beta tetap satu URL: `releases/download/beta/latest-beta.json` dari rilis bergulir tag `beta` yang isinya hanya manifest menunjuk installer rilis beta terbaru.
- Build beta (versi mengandung `-beta.`) hanya mengecek prerelease beta; build stabil hanya mengecek rilis stabil. Keduanya tidak saling mengganggu.
- Promosi ke stabil: setelah beta lolos tes PC, naikkan versi jadi `vX.Y.Z` stabil berikutnya satu kali saja.
