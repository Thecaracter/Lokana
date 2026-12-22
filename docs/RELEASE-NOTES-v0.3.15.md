# Lokana v0.3.15

Build uji PC: multi-workbook Excel dengan tab (PR #27). Ribbon dan tab **belum terbukti di PC pengguna** — CI hijau bukan klaim sembuh.

## Bahasa Indonesia

- **Tab workbook di atas pane Excel.** Beberapa file Excel bisa dibuka sekaligus; tab bar 40px di atas pane, tab per file dengan nama jelas, tombol +, tombol x untuk tutup, dan scroll horizontal bila tab banyak. Pane Excel digeser ke bawah tab bar agar title, ribbon, dan formula bar tidak tertutup tab Lokana.
- **Satu instance Excel, window per workbook.** Tab aktif ditempel ke pane, tab lain disembunyikan tanpa ditutup sehingga lock file tetap utuh (bukan copy read-only). Membuka file yang sama mengaktifkan tab yang sudah ada, tidak membuka ulang.
- **Tutup tab aman.** Workbook yang belum tersimpan memunculkan dialog Simpan/Buang/Batal sebelum ditutup; Excel hanya Quit bila tidak ada workbook tersisa. Menutup tab aktif mengaktifkan tab tetangga; workbook yang ditutup dari Excel ikut menutup tab-nya.
- **Sesi tab persisten.** Daftar tab tersimpan dan dipulihkan saat panel Excel pertama dibuka, termasuk tab aktif terakhir; file yang hilang tetap tampil bertanda hilang.
- **Ribbon per workbook.** Reassert ribbon mengaktifkan window workbook target dulu dan jalan juga saat switch tab bila ribbon belum penuh. Detail teknis menampilkan baris tab dan verdict ribbon tab aktif.
- **Panel Muse kanan tetap satu.** Multi-pick dan drag-drop banyak file membuka banyak tab berurutan; aksi COM tidak menutup workbook yang sudah jadi tab.

Acceptance PC (belum terbukti): buka 2-3 file, switch tab, ribbon penuh File..View + Clipboard/Font/Alignment/Number terlihat dan klikable di tiap tab, edit tidak read-only, dialog tutup kotor, restart restore, fit panel/resize, idle churn 0, tanpa CMD berkedip. Installer belum ditandatangani (unsigned); ARM64 belum diuji di perangkat ARM asli.

## English

- **Workbook tabs above the Excel pane.** Multiple Excel files can stay open at once; a 40px tab bar sits above the pane with a clearly named tab per file, a + button, an x to close, and horizontal scrolling on overflow. The Excel pane shifts below the tab bar so the title, ribbon, and formula bar are not covered by Lokana's tabs.
- **One Excel instance, one window per workbook.** The active tab is attached to the pane; other tabs are hidden without closing, so file locks stay intact (no read-only copy). Opening the same file again activates its existing tab instead of reopening it.
- **Safe tab closing.** An unsaved workbook prompts Save/Discard/Cancel before closing; Excel only quits when no workbooks remain. Closing the active tab activates a neighbour; closing a workbook inside Excel closes its tab too.
- **Persistent tab session.** Tabs are saved and restored when the Excel panel first opens, including the last active tab; missing files stay listed, marked missing.
- **Per-workbook ribbon.** Ribbon reassert activates the target workbook window first and also runs on tab switch when the ribbon is not full. Technical details show the tab rows and the active tab's ribbon verdict.
- **One Muse panel on the right.** Multi-pick and drag-and-drop of several files open several tabs in order; COM actions do not close workbooks that are already tabs.

PC acceptance (not yet proven): open 2-3 files, switch tabs, full File..View ribbon + Clipboard/Font/Alignment/Number visible and clickable on every tab, editing not read-only, dirty-close dialog, restart restore, panel/resize fit, idle churn 0, no flashing CMD. Installer is unsigned; ARM64 is not run-tested on real ARM hardware.
