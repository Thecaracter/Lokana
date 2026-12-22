# Lokana v0.3.17 (draft — belum release)

- Excel child-embed sejati di dalam pane Lokana: satu
  taskbar, move-hide saat switch (bukan SW_HIDE),
  aktivasi + reassert segera saat return. Lihat
  REVIEW-child-embed-ribbon.md. Menunggu PC test Papah.
- AI parity Muse (MCP) = API key: satu registry 23 tool
  lokana_* (context, service, baca/klik/ketik/navigasi,
  zoom, layout 1/2/4, pane, tab workbook, file, Excel
  edit+save, draft+konfirmasi kirim, STOP, audit).
  Mode Muse tidak di-route ke API-key agent.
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
- Performa: poll consent 2 detik selalu (30 IPC/menit)
  diganti poll gabungan ai_poll hanya saat MCP aktif +
  terlihat (1 detik), nol poll saat MCP mati; perintah
  agent lewat event. Bundle UI naik karena executor AI
  (+11.660 B lokal), idle churn target 0.
