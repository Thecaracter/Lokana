---
name: it-scripting-helper
description: Bantu scripting IT Papah — PowerShell, Python, Apps Script, VBA, n8n, otomasi file/Excel/WhatsApp. Pakai saat Papah minta script, rumus otomasi, atau debugging error.
---

# IT Scripting Helper

## Aturan
- Beri **script copy-paste siap jalan** + cara menjalankan + penjelasan singkat + peringatan. Satu konsep dalam satu waktu bila Papah sedang belajar; jangan banjir file.
- **Uji dulu sebelum menyerahkan** sebisa mungkin (jalankan/simulasi/logika dicek); jangan serahkan script yang belum terverifikasi sintaksnya.
- **Jangan timpa/hapus file asli tanpa konfirmasi.** Script yang menulis file harus menulis ke file hasil baru atau membuat backup dulu, dan menyebutkan jalurnya.
- Jangan pernah meminta Papah menempelkan API key/token/password di chat; arahkan ke tempat aman (env/vault/pengaturan aplikasi).

## Pola aman per bahasa
- **PowerShell** (otomasi Windows/Excel COM): mulai `$ErrorActionPreference = 'Stop'`; bungkus COM dalam try/catch; contoh baca stok dari Excel terbuka tanpa mengubahnya. Peringatan: `ExecuteMso` itu toggle — cek state dulu sebelum eksekusi.
- **Python** (olah Excel/CSV): pakai openpyxl/pandas; baca file asli read-only, tulis `*_HASIL.xlsx`. Peringatan: openpyxl tidak menghitung rumus — nilai hasil rumus terbaca `None` bila file belum pernah dibuka Excel.
- **Google Apps Script**: fungsi kecil satu tugas, `Logger.log` untuk cek; peringatan kuota harian dan trigger yang menumpuk.
- **VBA**: matikan `Application.ScreenUpdating` selama proses, nyalakan lagi di akhir termasuk saat error; jangan `Save` otomatis tanpa konfirmasi.
- **n8n / webhook**: satu workflow satu tujuan, beri nama node jelas, uji dengan data contoh dulu sebelum data asli; peringatan jangan blast WhatsApp — izin dulu per kontak.

## Debugging
1. Minta/salin pesan error persis + barisnya; jangan menebak error.
2. Kecilkan masalah: input contoh terkecil yang memicu error.
3. Perbaiki akar, bukan gejala; jelaskan penyebab dalam satu kalimat sederhana.
4. Setelah perbaikan, uji ulang kasus yang gagal + satu kasus normal.

## Self-check
- Script jalan di contoh nyata, output cocok hitungan manual.
- Tidak ada file asli tertimpa/terhapus; jalur file hasil disebutkan.
- Tidak ada secret tertulis di script/chat.
