# OpenKinetic: aturan untuk agent dan kontributor

- Spec ada di `.kiro/specs/openkinetic-mvp/` (`requirements.md`, `design.md`, `tasks.md`). Kerjakan task sesuai urutan di `tasks.md`.
- Desain UI mengikuti `DESIGN.md` (diturunkan dari OpenShortcuts): kalimat dengan TokenPill di dalam Card, tanpa card bersarang.
- Sebelum membuat atau mengubah UI, baca `*.meta.json` di samping komponen terkait.
- Setelah setiap edit UI jalankan `pnpm validate:ui` dan perbaiki semua pelanggaran sebelum selesai.
- Semua warna, font, radius, dan spasi lewat token di `src/styles/tokens.css` (semantic roles). Tidak ada literal warna di luar berkas itu.
- Animasi hanya `transform` dan `opacity`. Caption (overlay dan OBS) boleh memakai `filter: blur()` dan `clip-path` untuk kata yang sedang masuk, diganti, atau terkunci, dan untuk pembukaan pelat sekali per halaman (lihat DESIGN.md §1 aturan 3). Tanpa `transition: all`, tanpa `ease-in`. Hover dibungkus `@media (hover: hover)`. Sediakan jalur `prefers-reduced-motion`.
- Isi ucapan tidak boleh muncul di log. Bungkus teks ucapan dengan `Redacted<T>`.
- Tidak ada kode jaringan keluar. Model STT disediakan manual (`docs/setup-models.md`).
- Tipe event TypeScript dihasilkan oleh `cargo test` (ts-rs) ke `src/types/generated`. Jangan diedit manual.
- Perintah: `pnpm test`, `pnpm typecheck`, `pnpm validate:ui`, `cargo test` (di `src-tauri`).
