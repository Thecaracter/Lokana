# Lokana v0.1.1 — Semua dunia chat, satu ruang / Every chat world, one space

## Bahasa Indonesia

Rilis patch ini membuat Lokana cocok untuk semua keluarga prosesor Windows:

- **x64** — Intel/AMD 64-bit (mayoritas laptop/PC): `Lokana_0.1.1_x64-setup.exe`
- **x86** — Windows 10 32-bit: `Lokana_0.1.1_x86-setup.exe`
- **ARM64** — laptop Snapdragon/Windows on ARM: `Lokana_0.1.1_arm64-setup.exe`

Setiap arsitektur juga tersedia sebagai MSI. Update checker di dalam aplikasi sekarang memilih installer sesuai arsitektur perangkat secara otomatis, tetap dengan verifikasi SHA-256 dan session gate, jadi tidak perlu install manual berulang.

Catatan jujur: pada build x86 dan ARM64, memori semantik AI Agent (fastembed/ONNX Runtime) dimatikan dan recall memakai SQLite FTS5 kata kunci; semua fitur lain sama. Installer belum code-signed, jadi SmartScreen mungkin memberi peringatan. Nilai formula Excel adalah nilai tersimpan (cached) dan belum dihitung ulang oleh Lokana.

## English

This patch release makes Lokana fit every Windows CPU family:

- **x64** — Intel/AMD 64-bit (most laptops/PCs): `Lokana_0.1.1_x64-setup.exe`
- **x86** — 32-bit Windows 10: `Lokana_0.1.1_x86-setup.exe`
- **ARM64** — Snapdragon / Windows on ARM laptops: `Lokana_0.1.1_arm64-setup.exe`

Each architecture also ships as an MSI. The in-app update checker now picks the installer matching your device architecture automatically, still SHA-256 verified and session-gated, so no repeated manual installs.

Honest notes: on x86 and ARM64 builds, AI Agent semantic memory (fastembed/ONNX Runtime) is off and recall uses SQLite FTS5 keywords; everything else is the same. Installers are not code-signed yet, so SmartScreen may warn. Excel formula values are cached values, not recalculated by Lokana.
