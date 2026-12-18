# Review v0.3.12 — release uji ribbon host 0 + read-only + kedip

## Status klaim (jujur)

**Belum terbukti di PC Papah.** v0.3.12 adalah release uji
sesudah korektor SIGN-OFF PR #24 head `a467881`; merge ke
main `6b00dd0`. Ribbon Excel hanya boleh disebut sembuh
sesudah Papah mengonfirmasi di PC-nya dengan Microsoft
Excel asli: tab File/Home/Insert + ribbon penuh terlihat
dan bisa diklik, tidak ada kedip console, file tidak
read-only. CI tidak punya Microsoft Excel berlisensi;
harness dummy membuktikan geometri/logika/diag, bukan
ribbon Excel asli.

Detail akar + fix: `docs/REVIEW-ribbon-readonly-kedip.md`
(kedip CREATE_NO_WINDOW satu pintu spawn; read-only COM
finally Close/Quit/Release + Reopen tanpa instance kedua;
ribbon style native persis termasuk WS_POPUP, Visible
sebelum Open, tunggu MsoCommandBar, HideRibbon gate child
terukur h=0, watchdog berhenti spawn bila COM sehat tapi
child tetap 0). Korektor VETO iterasi 2 (4 syarat) sudah
dipenuhi di head `a467881`: watchdog-stop reset
hide->visible + Reopen, Reopen reassert WindowState
xlNormal/xlMaximized, gate HideRibbon absent = -1 bukan 0,
harness dummy varian WS_POPUP.

## Kenapa versi naik ke 0.3.12 (teknis, wajib)

Papah minta kembali 0.3.10 sampai bisa. Substansinya
dihormati: tidak ada klaim "sudah bisa" sebelum bukti PC.
Tetapi nomor versinya secara teknis tidak bisa kembali:

- Tag `v0.3.10` dan `v0.3.11` sudah terbit; tag/release
  lama tidak bisa dipakai ulang untuk build baru tanpa
  menimpa asset yang sudah terdistribusi.
- Updater di aplikasi monoton: hanya menawarkan versi
  yang lebih tinggi dari yang terpasang. Installer uji
  bernomor 0.3.10/0.3.11 tidak akan terdeteksi sebagai
  update oleh instalasi 0.3.11 yang sekarang bermasalah.
- Jadi patch uji berikutnya wajib nomor baru di atas
  0.3.11, yaitu 0.3.12. Kenaikan ini murni agar build bisa
  dipasang/di-update dan diuji di PC Papah; bila uji gagal,
  patch berikutnya naik lagi dengan alasan yang sama,
  tetap tanpa klaim sembuh sampai bukti PC.

Versi 0.3.12 di package.json, src-tauri/tauri.conf.json,
src-tauri/Cargo.toml, src-tauri/Cargo.lock (paket lokana),
dan feature tests. Release notes bilingual:
`docs/RELEASE-NOTES-v0.3.12.md`.

## Bukti CI PR #24 (head a467881, log dibaca)

- Test run 50368879182 success: feature
  `korektor veto iterasi2 PR24 tests OK` RUN_EXIT=0, unit
  128 passed (termasuk 2 unit kunci veto), harness varian
  WS_POPUP PASS + ALL PASS RUN_EXIT=0.
- Build run 50368879171 success semua job (x64/x86/arm64 +
  linux/macos build-check), BUILD_EXIT=0, RUN_EXIT=0.
  Catatan jujur: attempt pertama x64 hang >30 menit di
  silent-install step (normalnya ~9 detik), run di-cancel
  lalu job x64 saja di-rerun dan hijau — bukan perubahan
  kode.

CI main sesudah merge + bump dan CI tag/release v0.3.12
dibaca lognya (BUILD_EXIT/RUN_EXIT) sebelum release
dinyatakan hijau; hasil akhirnya dilaporkan ke Papah
bersama link installer x64, ukuran, dan SHA-256.

## Cara Papah verifikasi

Update/pasang v0.3.12, buka file Excel di Lokana: tidak
ada kedip console; title bar + tab File/Home/Insert +
ribbon penuh terlihat dan bisa diklik; edit cell lalu
buka lagi file yang sama tidak read-only; ganti file
tidak read-only; drag panel Muse; pindah layanan lalu
kembali. Detail teknis harus memuat `RIBBON: OK penuh`,
`excelPid=... jumlahEXCEL.EXE=1`, `wbReadOnly=False`,
`msoTopH>=100`. Bila ribbon masih hilang, satu screenshot
Detail teknis menunjukkan lapis yang gagal.

## Batasan jujur

- Belum terkonfirmasi di PC Papah; CI tanpa Excel
  berlisensi. Harness bukan ribbon asli.
- Title bar + tombol taskbar Excel tampil (native persis;
  ribbon menang atas kosmetik).
- Installer belum Authenticode-signed; ARM64 belum
  run-test hardware asli; nama Lokana belum clearance
  trademark.
