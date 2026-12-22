# Lokana v0.3.14

Perbaikan zoom bersama untuk layout 2/4 pane (PR #26).

## Bahasa Indonesia

- **Zoom bersama semua pane.** Di mode 2 dan 4 pane, kontrol zoom top-bar sekarang menerapkan skala yang sama ke semua pane yang terlihat (sebelumnya hanya pane utama yang berubah, pane lain tetap di skala lamanya). Di mode 1 pane, perilaku lama tetap: zoom per layanan.
- **Pane baru menyelaraskan diri.** Pane yang baru bergabung ke layout (companion, pane 3/4, swap, restore saat boot, dan impor konfigurasi) langsung memakai skala bersama layout, termasuk rekonsiliasi slot pane ke backend saat impor.
- **Geometri divider grid persis.** Perhitungan tinggi baris atas di UI sekarang mencerminkan perhitungan backend persis (divider dikurangkan dulu, rasio ter-clamp), jadi tidak ada overlap atau celah di rasio ekstrem saat divider digeser.
- **Idle reaper bersih.** Webview yang di-reap karena idle sekarang membersihkan slot companion/pane tambahan dan catatan terakhir dipakai, sama seperti penutupan manual.

Belum terbukti di PC pengguna — CI hijau bukan klaim sembuh. Acceptance: mode 4 pane di zoom 70% keempat pane mengecil proporsional; mode 2 pane sama; mode 1 pane tetap per layanan. Installer belum ditandatangani (unsigned); ARM64 belum diuji di perangkat ARM asli.

## English

- **Shared zoom across panes.** In 2- and 4-pane layouts, the top-bar zoom control now applies the same scale to every visible pane (previously only the main pane changed). Single-pane mode keeps the old per-service zoom.
- **Joining panes align themselves.** A pane joining the layout (companion, panes 3/4, swap, boot restore, config import) adopts the layout's shared scale, including backend slot reconciliation on import.
- **Exact grid divider geometry.** The UI's top-row height math now mirrors the backend exactly (divider subtracted first, clamped ratio), so extreme ratios leave no overlap or gap while dragging.
- **Clean idle reaper.** Idle-reaped webviews now clear companion/extra-pane slots and last-used records, same as a manual close.

Not yet proven on the user's PC — green CI is not a claim of fixed. Acceptance: 4-pane mode at 70% zoom shrinks all four panes proportionally; 2-pane mode likewise; 1-pane mode stays per-service. The installer is unsigned; ARM64 is not run-tested on real ARM hardware.
