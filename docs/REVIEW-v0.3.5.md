# Review v0.3.5 — Excel memenuhi pane penuh

Foto PC Pak v0.3.4: ribbon terlihat, tetapi jendela Excel kecil,
gap gelap besar kanan dan bawah, panel Muse tidak terlihat.

## Akar masalah (5 pass)
1. Geometri: `body.drawerOccupied .excelMain{right:380px}` menyusutkan
   pane Excel walau panel Muse sembunyi; rect memakai panel.width.
2. DPI: skala CSS→fisik mengandalkan `devicePixelRatio` yang
   melaporkan 1 di display 125%, Excel mendarat ~80% pane.
3. Rect: lebar sekarang ke tepi jendela, tinggi ke bawah jendela,
   menyusut hanya ke panel Muse yang benar-benar terlihat.
4. Backend: pemetaan CSS→fisik dari `GetClientRect` owner vs
   viewport JS (vw/vh), bukan DPR; verifikasi ukuran setelah
   SetWindowPos dan paksa sekali bila Excel xlNormal meng-clamp.
5. Regresi: hide saat switch/modal/popup, popup dialog login,
   toggle Muse/API Key, ikon saja, ribbon rata atas tetap.

## Batasan
Belum terkonfirmasi di PC Pak; CI tanpa Excel berlisensi.
Installer belum Authenticode-signed; ARM64 belum run-test hardware;
nama Lokana belum clearance trademark/domain/legal.
