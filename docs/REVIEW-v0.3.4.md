# Review v0.3.4 — Ribbon Excel top-align + ikon saja

Foto Pak v0.3.3: setelah ada apa-apa/login, bagian atas Excel
hilang, area hijau kosong besar di atas, formula bar/grid baru
muncul di bawah. Pak juga protes tulisan Excel asli, maunya logo
Excel saja.

## Akar masalah
Workbook window dipaksa maximized (`WindowState = -4137`) dan
`glue()` melepas caption/border tetapi membiarkan `WS_MAXIMIZE`.
Jendela maximized mengabaikan `SetWindowPos`; setelah hide/show
(popup login, modal, pindah layanan) Excel memulihkan placement
maximized-nya yang offset, ribbon terpotong di atas formula bar
dan host hijau Lokana terlihat di atasnya. Ditambah rect JS
diukur dari kotak host yang bisa terdorong sibling welcome/error,
dan `embed_monitor` mengirim `SWP_FRAMECHANGED` tiap 120 ms.

## Perbaikan
- COM: `WindowState = -4143` (xlNormal), bukan maximized.
- `glue()`: `IsZoomed` -> `SW_RESTORE`, strip `WS_MAXIMIZE` dan
  `WS_MINIMIZE`, `SWP_FRAMECHANGED` hanya saat style berubah,
  `SetWindowPos` dilewati bila rect sudah sama.
- Rect JS = rect pane itu sendiri: ribbon di paling atas pane,
  grid sampai paling bawah, mengikuti panel Muse kanan.
- Tutup popup login: re-glue paksa setelah layout settle.
- Host bukan slab hijau lagi (background netral, pesan host
  disembunyikan saat tertempel).
- Chrome: identitas Excel jadi ikon/logo saja (sidebar, header,
  host), tooltip/aria tetap boleh; tidak ada label teks
  "Excel asli" di chrome. Isi file Excel tidak diubah.

## Review 5 pass
1. Jalur login tutup -> re-glue -> rect pane top-align.
2. Switch layanan kembali -> show dengan rect pane yang sama.
3. Maximized dilepas di COM dan di glue, monitor tanpa churn.
4. Label chrome ikon saja, tooltip/aria dipertahankan.
5. Feature test v0.3.4 + CI hijau sebelum release.

## Batasan jujur
- Belum terkonfirmasi di PC Pak; CI tanpa Microsoft Excel
  berlisensi untuk uji ribbon nyata.
- Installer belum Authenticode-signed; ARM64 belum run-test
  hardware asli; nama Lokana belum clearance trademark/domain.
