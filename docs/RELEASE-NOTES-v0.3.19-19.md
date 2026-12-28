# Lokana v0.3.19-19

Audit dua putaran, perbaikan bug nyata prioritas tertinggi:

- Panel Muse: pin notifikasi + jendela sempit (<1100) tidak lagi membuat drawer/login memanggil dirinya tanpa akhir.
- Split WA+Excel dari layanan non-WA saat Excel tertutup tidak lagi membatalkan dirinya; keluar split tetap bersih.
- Panel modal: buka/tutup yang balapan tidak lagi membangkitkan panel lama atau membuka layanan di bawah modal.
- AI: poll berhenti saat aplikasi terkunci; MCP+agent mati berarti nol poll idle. STOP AI sekarang memblokir semua tool agent termasuk tool lama; read_csv hanya workspace berizin/folder unduhan; write_file wajib consent + batas 256 KB.
- MCP: tool parity lokana_* yang terdaftar di tools/list sekarang benar-benar bisa dipanggil (whitelist persis daftar); alias tersembunyi ditolak.
- Update: installer/digest versi lama tidak lagi berlabel versi baru; nama asset wajib versi+arch persis; phase/installer lama dibersihkan saat versi berubah.
- Config rusak (workspace/STOP/MCP/config.json) fail-closed dan dikarantina ke file .corrupt-<timestamp>, data tidak dihapus senyap. Daftar layanan dari mirror config disanitasi (id/URL/warna/tipe).
- Excel: edit/restore/cleaning file ditolak bila workbook sedang terbuka; embed hanya "verified" bila parent+geometry+style benar, SetParent gagal di-rollback.
- CI: PR hanya contents:read tanpa signing secret, npm ci, silent install wajib exit code 0.

Belum disebut fixed sebelum Papah tes di PC: drawer Muse pin+jendela sempit, split WA+Excel dari Gmail, lock saat consent AI menunggu, titik merah update, WhatsApp↔Excel, ribbon utuh.
