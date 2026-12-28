# Lokana v0.3.19-15

Clean code bertahap sesuai urutan yang disetujui, tanpa mengubah perilaku/tampilan/fitur selain perbaikan bug:

- 6 bug dampak: tema tidak jatuh ke obsidian saat reload, pane bar grid-4 tidak 36px terlalu ke atas, Mode Senyap me-repaint sidebar/tab, toast tidak mewarisi klik lama, Ctrl+K ter-guard kunci aplikasi, updater menolak installer arsitektur salah.
- Dead code terbukti dihapus: 24 simbol SVG tak terpakai, fungsi/field mati.
- Helper reusable: svcById/clamp diadopsi.
- Schema tool agent jadi tabel + snapshot test, JSON keluar sama.
- CSS: 244 deklarasi identik tertimpa dihapus mekanis.
- Keputusan produk aman: 11 IPC tanpa pemanggil UI dan chart_series dipertahankan sebagai API, tidak dihapus diam-diam.
- Pecah fungsi raksasa belum dilakukan: wajib satu per satu dengan uji PC.
