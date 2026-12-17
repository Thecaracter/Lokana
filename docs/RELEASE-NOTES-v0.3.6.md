# Lokana v0.3.6

## Bahasa Indonesia
- Excel fit persis pane WhatsApp: backend menghitung rect pane yang
  sama dengan pane layanan WA, dikurangi strip panel kanan yang
  sedang terbuka (Muse/notifikasi/unduhan, termasuk lebar drag).
- Workbook Excel kini mengisi penuh frame Excel (xlMaximized di dalam
  frame; jendela aplikasi xlNormal agar posisi menempel).
- Kompensasi border tak terlihat (DWM visible bounds): Excel
  diposisikan sampai batas terlihatnya sama persis dengan pane,
  tanpa gap kanan/bawah dan tanpa offset, ribbon rata atas.
- Lebar panel Muse disamakan dengan lebar drawer backend (380px).
- Diagnostics rect di Detail teknis (popup Buka file > Lainnya):
  versi, pane JS/backend, client owner, skala, target fisik, dan
  rect Excel sesudah — bisa di-screenshot untuk verifikasi.
- Popup Buka file kini menyembunyikan Excel seperti modal lain,
  jadi Detail teknis selalu bisa dibuka.

## English
- Excel fits exactly like the WhatsApp pane: the backend computes
  the same service-pane rect, minus the occupied right drawer strip
  (Muse/notifications/downloads, including drag width).
- The Excel workbook now fills the Excel frame (xlMaximized inside
  the frame; application window xlNormal so positioning sticks).
- Invisible-border compensation (DWM visible bounds): Excel is
  positioned until its visible bounds equal the pane exactly, no
  right/bottom gap, no offset, ribbon top-aligned.
- Muse panel width unified with the backend drawer width (380px).
- Rect diagnostics in Detail teknis (Buka file popup > Lainnya):
  version, JS/backend pane, owner client, scale, physical target,
  and the resulting Excel rect — screenshot-able for verification.
- The Buka file popup now hides Excel like other modals, so Detail
  teknis is always reachable.
