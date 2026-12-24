# Lokana v0.3.19-4 (uji)

Screenshot Papah v0.3.19-3: ribbon File–View hilang lagi,
strip atas kosong besar, hanya Name Box/formula bar.

- Frame native Excel dipertahankan utuh di child-embed:
  caption, sysmenu, thickframe, dan min/max box tidak lagi
  dicabut (deviasi frame keluarga kolaps ribbon). Yang
  dicabut hanya WS_POPUP dan state minimize/maximize;
  drag/resize/min-max dikoreksi glue monitor ke pane.
- Watchdog ribbon tidak menyerah permanen: sesudah COM
  sehat tapi host MsoCommandBar tetap h=0, satu relayout
  frame (SWP_FRAMECHANGED rect sama) per transisi visible
  dicoba, lalu budget COM segar satu putaran. Dialog
  modal/hung menunda relayout tanpa membakarnya.

Belum diklaim sembuh sebelum tes PC Papah: buka Excel
ribbon File–View penuh klikable, WA↔Excel 10x ribbon tetap,
resize/panel Muse Excel pas, satu taskbar, edit/save.
