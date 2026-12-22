# Lokana v0.3.17

Build uji PC: Excel child-embed sejati + AI parity Muse/API-key + tombol/UI/startup/performa (PR #29). Ribbon dan child-embed **belum terbukti sembuh di PC pengguna** — CI hijau bukan klaim sembuh; CI tidak punya Microsoft Excel berlisensi. Acceptance PC: Excel di dalam pane, WA->Excel 5x ribbon Full klikable, taskbar satu, Alt-Tab wajar, minimize/restore, modal tidak bleed, edit/save, idle churn 0.

- Excel child-embed sejati di dalam pane Lokana: satu
  taskbar, caption/QAT dipertahankan di dalam child
  (strip caption = ribbon kolaps, skenario terpisah dari
  SW_HIDE), move-hide saat switch (bukan SW_HIDE),
  aktivasi + reassert segera saat return, show(true)
  kembali ke pane/restore orphan terlihat. Lihat
  REVIEW-child-embed-ribbon.md. Menunggu PC test Papah;
  harness CI bukan bukti ribbon Excel asli.
- AI parity Muse (MCP) = API key: satu registry 23 tool
  lokana_* (context, service, baca/klik/ketik/navigasi,
  zoom, layout 1/2/4, pane, tab workbook, file, Excel
  edit+save, draft+konfirmasi kirim, STOP, audit).
  Mode Muse tidak di-route ke API-key agent.
  Consent semua tool menampilkan target + isi ringkas;
  draft terikat teks+hash+chat tujuan, diverifikasi
  sebelum kirim, tidak menimpa composer berisi; STOP
  dicek executor GUI dan antrean lama dibatalkan.
  lokana_excel_edit: save=true/absen tulis+save file
  tertutup (backup), save=false pratinjau diff; workbook
  terbuka ditolak (edit di Excel + lokana_excel_save
  dengan path tab aktif persis).
- Tab workbook + membuka popup Buka file lama
  (file/folder/terakhir/daftar/Lainnya) dengan focus trap
  Tab/Escape dan fokus kembali ke tab +.
- Tombol redundant disembunyikan (satu fungsi satu pintu,
  backend dipertahankan): agentBtn, xlCopilotBtn,
  excelBtn, excelClose, updateBtn, xlOpenFileBtn,
  parkedDone, apiKeySettingsBtn, compClose, lockNowBtn,
  splitBtn, notifBtn.
- Tampilan calm premium navy/sky/teal, icon-only
  responsive 1100/820/560.
- Startup langsung maximized (full work area, bukan
  fullscreen eksklusif); rect normal tersimpan jadi
  restore-down dan tidak ditimpa ukuran maximized.
- Performa: poll 1 detik saat MCP aktif (60 IPC/menit +
  baca disk tiap detik) dihapus. Watcher backend
  membandingkan signature metadata file dan meng-emit
  event ai-poll-wake hanya bila berubah; ai_poll
  meng-cache hasil per signature; frontend safety poll
  30 detik saat MCP aktif+terlihat, nol poll saat MCP
  mati; perintah agent lewat event ai-cmd.
