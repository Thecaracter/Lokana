# Lokana v0.3.19-8 (uji)

Palette kita menggantikan chrome cokelat hangat v0.3.19-7. Warna resmi dari repo: Lokana navy `#16324F`, ink `#0B1020`, cloud `#F8FAFC`, mist `#E2E8F0` (`assets/brand/palette.json`) + coding.in oranye terbakar `#C46A35`, aksen gelap `#A85527`, krem `#FFF8EE`. Sky/teal neon tidak dipakai.

- Chrome navy/ink: latar ink `#0B1020`, sidebar/topbar/panel AI `#0E1A2B` (turunan campuran ink–navy), panel/drawer/modal `#13263D`, raised navy resmi `#16324F`, hover `#1B3D5E`. Teks cloud `#F8FAFC`, sekunder mist `#E2E8F0`, muted `#A9BED4`, faint `#94A9BE`.
- Aksen oranye terbakar `#C46A35` untuk aktif/fokus/titik; teks aksen di latar gelap memakai turunan terang `#E8A06E`. Tombol primer: ink di atas `#C46A35`, ditekan krem di atas aksen gelap `#A85527`.
- Kontras terhitung di chrome `#0E1A2B`: cloud 16,7:1, mist 14,2:1, muted 9,2:1, faint 7,2:1, teks aksen `#E8A06E` 8,1:1 (6,6:1 di latar baris aktif), aksen `#C46A35` 4,6:1; ink di atas aksen 4,9:1, krem di atas `#A85527` 5,0:1.
- Sisa cokelat/krem kaca lama disapu ke navy/ink: panel/drawer/modal, toast, scrollbar, healthDot idle (slate `#64748B`), layar kunci, link bar, chip/switch AI, permukaan Excel sederhana. Token lama (`--navy/--sky/--teal/--warm-*`) dipetakan ke palette ini supaya tidak ada sky/teal neon yang kembali.
- Tidak berubah: sidebar 208px nama penuh, topbar 44px, panel AI, Cek update terlihat dengan titik merah, geometri/fungsi Excel asli di dalam Lokana, WhatsApp, dan login persisten.

Belum diklaim bagus/fixed sebelum veto korektor dan tes PC: nilai tampilan sendiri; Excel di dalam Lokana satu taskbar, ribbon File–View terlihat+klik sesudah WA↔Excel 10x, banyak workbook tab pilihan, fit/refit resize+panel slider+modal, login Muse persisten sesudah restart, switch tanpa reload, Cek update titik merah, skala 100/125/150%.
