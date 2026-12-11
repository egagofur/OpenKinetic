# Requirements Document

## Introduction

Floating_Overlay (Requirement 11, spec `openkinetic-mvp`) harus selalu berada di atas jendela lain. Saat ini overlay hilang ketika aplikasi lain dijalankan dalam mode fullscreen macOS, karena macOS menyembunyikan jendela milik aplikasi "reguler" (dengan ikon Dock) dari Fullscreen_Space aplikasi lain, apa pun flag `NSWindowLevel` atau `NSWindowCollectionBehavior` yang dipasang pada jendela itu sendiri. Perbaikan ini mengubah OpenKinetic menjadi Accessory_Mode (tanpa ikon Dock) dan menambah Tray_Icon sebagai titik kontrol pengganti, sehingga Floating_Overlay dapat bergabung ke Fullscreen_Space aplikasi lain.

## Glossary

- **Floating_Overlay**: Jendela macOS transparan, selalu di atas, tanpa fokus, yang merender Render_Frame (didefinisikan di spec `openkinetic-mvp`).
- **OpenKinetic**: Aplikasi desktop ini secara keseluruhan.
- **Accessory_Mode**: Mode aktivasi macOS (`NSApplicationActivationPolicyAccessory`) di mana OpenKinetic tidak memiliki ikon Dock dan tidak muncul di Cmd+Tab.
- **Fullscreen_Space**: Space macOS khusus yang dibuat ketika sebuah aplikasi masuk ke mode fullscreen.
- **Tray_Icon**: Item status di menu bar macOS yang mewakili OpenKinetic ketika berjalan di Accessory_Mode.
- **Control_Panel**: Jendela utama OpenKinetic (label `main`) berisi kontrol mulai/berhenti sesi.

## Requirements

### Requirement 1: Overlay Terlihat di Atas Aplikasi Fullscreen Lain

**User Story:** Sebagai presenter, saya ingin Floating_Overlay tetap terlihat ketika aplikasi lain berjalan dalam mode fullscreen, sehingga saya tetap bisa melihat caption saat berbagi tampilan aplikasi lain tersebut.

#### Acceptance Criteria

1. THE OpenKinetic SHALL berjalan dalam Accessory_Mode pada macOS sejak aplikasi dimulai.
2. WHEN aplikasi lain masuk ke Fullscreen_Space selama sesi berjalan, THE Floating_Overlay SHALL tetap terlihat di atas Fullscreen_Space tersebut.
3. WHEN pengguna berpindah ke Fullscreen_Space aplikasi lain atau kembali ke Space normal, THE Floating_Overlay SHALL tetap tampil pada setiap Space tanpa perlu ditutup dan dibuka ulang.
4. THE Floating_Overlay SHALL tetap meneruskan klik mouse ke aplikasi di bawahnya dan tidak mengambil fokus ketika tampil di atas Fullscreen_Space.

### Requirement 2: Kontrol Aplikasi Tanpa Ikon Dock

**User Story:** Sebagai pengguna, saya ingin tetap bisa membuka Control_Panel dan menutup OpenKinetic meskipun tidak ada ikon Dock, sehingga Accessory_Mode tidak membuat aplikasi sulit dikendalikan.

#### Acceptance Criteria

1. WHEN OpenKinetic dimulai dalam Accessory_Mode, THE OpenKinetic SHALL menampilkan Tray_Icon di menu bar.
2. WHEN pengguna mengklik Tray_Icon, THE OpenKinetic SHALL menampilkan menu dengan opsi "Show Panel" dan "Quit".
3. WHEN pengguna memilih "Show Panel" pada menu Tray_Icon, THE OpenKinetic SHALL menampilkan Control_Panel dan memberinya fokus.
4. WHEN pengguna menutup Control_Panel, THE OpenKinetic SHALL tetap berjalan di latar belakang dengan Tray_Icon tetap tersedia.
5. WHEN pengguna memilih "Quit" pada menu Tray_Icon, THE OpenKinetic SHALL menghentikan sesi aktif jika ada, menutup Floating_Overlay, lalu keluar dari aplikasi.

### Requirement 3: Tidak Ada Regresi pada Perilaku Overlay yang Sudah Ada

**User Story:** Sebagai presenter, saya ingin seluruh perilaku Floating_Overlay yang sudah berfungsi tetap berjalan setelah perbaikan ini, sehingga perbaikan fullscreen tidak merusak fitur yang sudah ada.

#### Acceptance Criteria

1. THE Floating_Overlay SHALL tetap transparan, tanpa border, always-on-top, dan tidak muncul di taskbar/Dock sebagaimana ditetapkan pada Requirement 11.1 spec `openkinetic-mvp`.
2. IF OpenKinetic berjalan pada platform selain macOS, THEN THE OpenKinetic SHALL tetap berjalan sebagai aplikasi reguler tanpa mengaktifkan Accessory_Mode atau Tray_Icon.
3. IF pembuatan Tray_Icon gagal, THEN THE OpenKinetic SHALL tetap berjalan dalam mode aktivasi reguler (dengan ikon Dock) agar pengguna tetap memiliki cara mengendalikan aplikasi.
