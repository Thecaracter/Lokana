# Lokana v0.3.18

Build uji PC: satu instance Excel + pesan layperson + UI calm
premium + tombol Cek update terlihat (PR #30). Ribbon dan
satu-instance **belum terbukti sembuh di PC pengguna** — CI
hijau bukan klaim sembuh; CI tidak punya Microsoft Excel
berlisensi. Acceptance PC: buka 2 file, switch WA↔Excel
ribbon File–View klikable, taskbar satu, edit/save, tanpa
banner error mentah, tombol Cek update terlihat di header.

- Akar banner v0.3.17: bukan dua instance. `attach=nativeOM`
  sudah benar; verifikasi sesudahnya salah level
  (`Application.Hwnd` SDI = window workbook aktif, bukan
  window tertempel; `Windows=[]` bukan bukti instance beda),
  lalu stderr PowerShell mentah diteruskan ke banner.
- Fix: gate nativeOM identitas `Window.Hwnd`/window set,
  adopsi kandidat hanya bila PID cocok + window cocok, tidak
  membuka instance/copy kedua, semua error COM jadi pesan
  layperson + tombol Detail teknis.
- UI calm premium: hierarki header/sidebar/tab Excel/panel
  Muse, spacing/typography/icon states, responsive, tombol
  redundant hidden-not-deleted, icon set digambar sendiri
  (lisensi aman, logo #8 Premium Minimal Tech dipertahankan),
  geometri embed tidak disentuh.
- Tombol **Cek update** kembali terlihat di header (bukan
  redundant): titik merah muncul saat update tersedia, klik
  membuka panel update / cek manual. Updater membaca
  `latest.json` dari release terbaru; cek otomatis jalan
  sesaat setelah startup lalu tiap 6 jam.
