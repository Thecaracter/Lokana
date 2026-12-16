# Lokana v0.1.2

## Bahasa Indonesia

Baru di v0.1.2:
- **MCP Server lokal** (`lokana --mcp-stdio`): client MCP bisa membaca
  notifikasi, daftar workspace/file berizin, membaca & mengaudit Excel,
  dan membuat draft balasan. Default mati, wajib token, read-only + draft,
  audit log, hormati STOP. Tidak bisa kirim/edit/hapus.
- **Muse side panel**: panel samping nempel bersama layanan/Excel,
  bisa dilipat, status izin/token/MCP terlihat, empty state ramah.
- **Layout 1/2/4 pane**: grid 2×2, split, divider geser + keyboard,
  responsive, health dot per pane/akun, webview parked/lazy hemat RAM.
- **Token budget UI**: estimasi sebelum tugas, batas harian, usage,
  peringatan boros 70/90%, hint routing model.
- **Excel power lokal**: hitung ulang formula SUM/AVERAGE/COUNT/
  COUNTIF/SUMIF/VLOOKUP/XLOOKUP/INDEX/MATCH, audit formula basi/error,
  deteksi dobel/kosong/anomali, pivot, rekonsiliasi antar-sheet,
  usulan cleaning preview diff, data chart, laporan admin kongsi.
  Semua diproses lokal (irit token), permission + backup + audit tetap.

Catatan: installer belum code-signed (SmartScreen bisa memperingatkan).
ARM64 belum diuji di perangkat ARM asli. Formula Excel di luar daftar
di atas dilaporkan jelas, tidak ditebak.

## English

New in v0.1.2:
- **Local MCP Server** (`lokana --mcp-stdio`): MCP clients can read
  notifications, list permitted workspaces/files, read & audit Excel,
  and draft replies. Off by default, token required, read-only + draft,
  audit logged, respects STOP. No send/edit/delete.
- **Muse side panel**: attached beside services/Excel, collapsible,
  permission/token/MCP status, friendly empty state.
- **1/2/4 pane layout**: 2×2 grid, split, draggable + keyboard dividers,
  responsive, per-pane health dots, parked/lazy webviews.
- **Token budget UI**: pre-task estimate, daily limit, usage,
  70/90% waste warnings, model routing hints.
- **Local Excel power**: recalculates SUM/AVERAGE/COUNT/COUNTIF/SUMIF/
  VLOOKUP/XLOOKUP/INDEX/MATCH, stale/error formula audit, duplicate/
  blank/anomaly detection, pivot, cross-sheet reconciliation, cleaning
  diff proposals, chart data, admin kongsi report. All local
  (token-saving), with permission + backup + audit intact.

Note: installers are not code-signed yet (SmartScreen may warn).
ARM64 is not yet run-tested on real ARM hardware. Unsupported Excel
functions are reported clearly, never guessed.
