# Implementation Plan: Overlay Fullscreen Visibility

> **Goal:** Floating_Overlay tetap terlihat di atas aplikasi lain yang fullscreen di macOS, dengan Tray_Icon sebagai pengganti ikon Dock untuk kontrol aplikasi.
> **Architecture:** `overlay::activation` (fungsi policy murni OS+tray -> policy) dan `overlay::tray` (menu Show Panel/Quit) baru di `src-tauri/src/overlay/`; `run()` di `lib.rs` memanggilnya di awal startup. `window.rs` tidak berubah. Detail di `design.md`.

## Overview

Lihat `design.md` untuk arsitektur dan alasan di balik Accessory_Mode + Tray_Icon. Setiap task memakai siklus TDD: tulis test gagal, jalankan, implementasi minimal, jalankan sampai lulus, commit.

## Tasks

- [x] 1. `overlay::activation`: fungsi policy murni
  - [x] 1.1 Tulis test gagal untuk `desired_policy`: `(MacOs, true) -> Accessory`, `(MacOs, false) -> Regular`, `(Other, true) -> Regular`, `(Other, false) -> Regular`
  - [x] 1.2 Implementasikan `TargetOs`, `ActivationPolicyChoice`, `desired_policy` di `src-tauri/src/overlay/activation.rs`; jalankan sampai lulus, commit
  - _Requirements: 1.1, 3.2, 3.3_

- [x] 2. `overlay::tray`: data menu dan urutan Quit
  - [x] 2.1 Tulis test gagal: `tray_menu_items()` mengandung `("show_panel", "Show Panel")` lalu `("quit", "Quit")`; `quit()` memanggil `manager.stop()` sebelum `close_overlay()` sebelum `exit` (pakai `Overlay`/`ServerStarter` palsu yang mencatat urutan, seperti `stop_closes_overlay_and_clears_text`)
  - [x] 2.2 Implementasikan `TRAY_ITEM_SHOW_PANEL`, `TRAY_ITEM_QUIT`, `tray_menu_items`, `handle_tray_event`, `show_panel`, `quit` di `src-tauri/src/overlay/tray.rs`; jalankan sampai lulus, commit
  - _Requirements: 2.2, 2.5_

- [x] 3. Bangun Tray_Icon nyata dan menyambungkannya
  - [x] 3.1 Tambah fitur `tray-icon` ke dependency `tauri` di `Cargo.toml`; tambah ikon tray template monokrom di `src-tauri/icons/`
  - [x] 3.2 Implementasikan `build_tray` dengan `tauri::tray::TrayIconBuilder` memakai `tray_menu_items()`, event handler memanggil `handle_tray_event`
  - [x] 3.3 Panggil `build_tray` dari `setup()` di `lib.rs`; pada error, catat peringatan (tanpa isi ucapan) dan lanjut tanpa tray
  - _Requirements: 2.1_

- [x] 4. Terapkan Accessory_Mode berdasar hasil tray
  - [x] 4.1 Di `run()` (`lib.rs`), setelah `build_tray` dicoba, hitung `desired_policy(TargetOs::MacOs, tray_ready)` (`#[cfg(target_os = "macos")]`; `TargetOs::Other` di platform lain) dan terapkan lewat `AppHandle::set_activation_policy`
  - [x] 4.2 Sambungkan "Show Panel" ke `window("main").show()` + `set_focus()`; sambungkan "Quit" ke `tray::quit`
  - [x] 4.3 Jalankan `cargo test` penuh, pastikan `overlay_config_flags` dan test existing lain tetap lulus tanpa perubahan (regresi Requirement 3.1), commit
  - _Requirements: 1.1, 2.3, 2.4, 2.5, 3.1, 3.2, 3.3_

- [x] 5. Verifikasi manual di macOS nyata
  - [x]* 5.1 Mulai sesi, jalankan aplikasi lain (mis. Safari) lalu masuk fullscreen: Floating_Overlay tetap terlihat di atas Fullscreen_Space
  - [ ]* 5.2 Pindah antar Space (termasuk Mission Control) dengan overlay aktif: overlay ikut tampil tanpa restart sesi; klik tetap menembus overlay dan overlay tidak mengambil fokus
  - [x]* 5.3 Tidak ada ikon Dock/Cmd+Tab untuk OpenKinetic; Tray_Icon muncul; "Show Panel" membuka dan memfokuskan Control_Panel; menutup Control_Panel tidak mematikan proses; "Quit" menghentikan proses
  - _Requirements: 1.2, 1.3, 1.4, 2.1, 2.3, 2.4, 2.5_

## Task Dependency Graph

```json
{
  "waves": [
    { "id": 0, "tasks": ["1.1"] },
    { "id": 1, "tasks": ["1.2"] },
    { "id": 2, "tasks": ["2.1"] },
    { "id": 3, "tasks": ["2.2"] },
    { "id": 4, "tasks": ["3.1"] },
    { "id": 5, "tasks": ["3.2"] },
    { "id": 6, "tasks": ["3.3"] },
    { "id": 7, "tasks": ["4.1"] },
    { "id": 8, "tasks": ["4.2"] },
    { "id": 9, "tasks": ["4.3"] },
    { "id": 10, "tasks": ["5.1"] },
    { "id": 11, "tasks": ["5.2"] },
    { "id": 12, "tasks": ["5.3"] }
  ]
}
```

## Notes

- `window.rs` tetap tidak berubah; `overlay_config_flags` yang sudah ada menjadi jaring regresi untuk Requirement 3.1.
- Task 5 bersifat manual (`*`), mengikuti pola Task 13.3 di spec `openkinetic-mvp` yang belum pernah dikonfirmasi lulus.
