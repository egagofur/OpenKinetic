# Design Document: Overlay Fullscreen Visibility

**Spec:** `.kiro/specs/overlay-fullscreen-visibility/requirements.md`
**Terkait:** Requirement 11 (Floating Overlay) di `.kiro/specs/openkinetic-mvp/requirements.md`

## Overview

Floating_Overlay saat ini sudah memakai `NSWindowLevel` tinggi (`screenSaver`) dan `NSWindowCollectionBehavior` (`canJoinAllSpaces | stationary | ignoresCycle | fullScreenAuxiliary`) di `src-tauri/src/overlay/window.rs`, tetapi tetap tidak terlihat ketika aplikasi lain fullscreen. Penyebabnya bukan flag pada jendela overlay itu sendiri: macOS menyembunyikan **seluruh jendela milik aplikasi "reguler"** (aplikasi dengan ikon Dock, `NSApplicationActivationPolicyRegular`) dari Fullscreen_Space aplikasi lain, apa pun collection behavior yang dipasang pada jendela itu. Hanya aplikasi dengan `NSApplicationActivationPolicyAccessory` ("menu bar app" / agent app, tanpa ikon Dock) yang jendelanya diizinkan bergabung ke Fullscreen_Space aplikasi lain — ini pola yang dipakai utilitas overlay seperti DropOver.

**Keputusan kunci:**

1. **OpenKinetic berjalan sebagai Accessory_Mode di macOS** (`set_activation_policy(ActivationPolicy::Accessory)`), diterapkan di awal `run()` sebelum jendela mana pun dibuat. Flag `collectionBehavior`/`NSWindowLevel` yang sudah ada di `window.rs` dipertahankan tanpa ubah — itu tetap diperlukan sebagai pelengkap, bukan pengganti, dari Accessory_Mode.
2. **Tray_Icon menggantikan ikon Dock sebagai titik kontrol**, karena Accessory_Mode menghilangkan ikon Dock dan Cmd+Tab. Menu: "Show Panel" (tampilkan `Control_Panel` dan fokus) dan "Quit" (hentikan sesi, tutup overlay, keluar).
3. **Fallback ke mode reguler jika Tray_Icon gagal dibuat**, supaya pengguna tidak pernah berakhir tanpa cara mengendalikan aplikasi (tanpa Dock icon dan tanpa tray, aplikasi tidak bisa diakses).
4. **Non-macOS tidak terpengaruh**: `set_activation_policy` dan Tray_Icon hanya aktif di balik `#[cfg(target_os = "macos")]`; Windows/Linux tetap berjalan seperti sekarang (taskbar icon tetap ada di sana, bukan masalah yang sama).

## Architecture

```mermaid
sequenceDiagram
    participant Main as run()
    participant AppKit as macOS Activation Policy
    participant Tray as Tray_Icon
    participant Win as Control_Panel / Overlay

    Main->>Tray: build tray menu (Show Panel, Quit)
    alt tray berhasil dibuat
        Main->>AppKit: set_activation_policy(Accessory)
        Note over Win: window.rs tidak berubah:<br/>level + collection behavior tetap dipasang saat show_overlay()
    else tray gagal dibuat
        Main->>AppKit: tetap Regular (default Tauri)
        Note over Main: overlay tetap berfungsi seperti sekarang,<br/>fullscreen-visibility tidak terjamin
    end
    Tray->>Win: "Show Panel" -> window("main").show() + set_focus()
    Tray->>Main: "Quit" -> SessionManager::stop() -> close_overlay() -> app.exit(0)
```

Urutan **tray dulu, baru activation policy** memastikan Requirement 3.3 (fallback): kalau pembuatan tray gagal, OpenKinetic tidak pernah menjadi accessory app tanpa titik kontrol apa pun.

## Components and Interfaces

### `overlay::activation` (baru, `src-tauri/src/overlay/activation.rs`)

Fungsi murni yang memisahkan keputusan ("OS apa + hasil tray apa -> policy apa") dari pemanggilan API AppKit nyata, supaya testable tanpa GUI:

```rust
pub enum TargetOs { MacOs, Other }

/// Keputusan activation policy murni dari target OS dan apakah tray_icon berhasil dibuat.
/// Accessory hanya untuk macOS dan hanya ketika tray tersedia (Requirement 1.1, 3.2, 3.3).
pub fn desired_policy(os: TargetOs, tray_ready: bool) -> ActivationPolicyChoice {
    match (os, tray_ready) {
        (TargetOs::MacOs, true) => ActivationPolicyChoice::Accessory,
        _ => ActivationPolicyChoice::Regular,
    }
}

pub enum ActivationPolicyChoice { Accessory, Regular }
```

`run()` di `lib.rs` memanggil `desired_policy` lalu menerapkannya lewat `AppHandle::set_activation_policy` (API nyata, hanya `#[cfg(target_os = "macos")]`; no-op di platform lain karena `desired_policy(TargetOs::Other, _)` selalu `Regular`).

### `overlay::tray` (baru, `src-tauri/src/overlay/tray.rs`)

```rust
pub const TRAY_ITEM_SHOW_PANEL: &str = "show_panel";
pub const TRAY_ITEM_QUIT: &str = "quit";

/// Daftar item menu tray, sebagai data murni supaya isinya bisa dites tanpa event loop AppKit (Requirement 2.2).
pub fn tray_menu_items() -> Vec<(&'static str, &'static str)> {
    vec![(TRAY_ITEM_SHOW_PANEL, "Show Panel"), (TRAY_ITEM_QUIT, "Quit")]
}

pub fn build_tray(app: &AppHandle) -> tauri::Result<TrayIcon> { /* tauri::tray::TrayIconBuilder, pakai tray_menu_items() */ }

pub fn handle_tray_event(app: &AppHandle, item_id: &str) {
    match item_id {
        TRAY_ITEM_SHOW_PANEL => show_panel(app),
        TRAY_ITEM_QUIT => quit(app),
        _ => {}
    }
}

fn show_panel(app: &AppHandle) { /* window("main").show() + set_focus() */ }

/// Urutan tetap: stop session (melepas mic, menutup server) -> close overlay -> exit (Requirement 2.5).
fn quit(app: &AppHandle) {
    if let Some(state) = app.try_state::<commands::AppState>() {
        state.manager.stop();
    }
    overlay::window::close_overlay(app);
    app.exit(0);
}
```

`window.rs`, `session.rs`, dan `overlay_window_config()` **tidak berubah** — Requirement 3.1 bergantung pada ini.

### `Cargo.toml` / `tauri.conf.json`

- Tambah fitur `tray-icon` pada dependency `tauri` di `Cargo.toml`.
- Tambah ikon tray template (monokrom) di `src-tauri/icons/`, dirujuk dari `build_tray`.
- `tauri.conf.json` tidak perlu field baru: activation policy diterapkan secara programatik lewat `set_activation_policy`, bukan deklaratif.

## Data Models

Tidak ada model data baru. `ActivationPolicyChoice` dan konstanta item tray adalah nilai internal proses, tidak dikirim lewat event schema (`SubtitleEvent`) dan tidak melewati batas privasi.

## Error Handling

| Kondisi | Penanganan |
|---|---|
| `build_tray` gagal (`tauri::Error`) | Catat peringatan ke log (tanpa isi ucapan, sesuai aturan redaksi proyek), lanjut dengan `desired_policy(_, tray_ready = false)` → `Regular`. Aplikasi tetap berjalan seperti sekarang; overlay fullscreen-visibility tidak terjamin, tapi tidak ada regresi. |
| `set_activation_policy` gagal (platform API error) | Sama seperti di atas: anggap `tray_ready = false` secara efektif, tetap `Regular`, log peringatan. |
| `AppState` belum ter-manage saat "Quit" diklik (race saat startup) | `try_state` mengembalikan `None`; lewati `manager.stop()` dan langsung `close_overlay` + `exit(0)` — tidak ada sesi untuk dihentikan. |

Tidak ada varian `AppError` baru: kegagalan di jalur ini selalu punya fallback aman, bukan kegagalan yang menghentikan sesi (beda dengan `AppError::OverlayFailed`, yang tetap dipertahankan untuk kegagalan `show_overlay`).

## Testing Strategy

Property-based testing tidak cocok untuk fitur ini: setiap acceptance criteria adalah keputusan konfigurasi tetap (OS -> policy, hasil tray -> policy, urutan operasi saat Quit) atau perilaku window manager macOS nyata yang tidak bisa dijalankan headless di CI. Pendekatan: example-based test untuk logika murni, verifikasi manual untuk perilaku macOS nyata (mengikuti pola Task 13.3 yang sudah ada di `openkinetic-mvp`).

**Example-based (otomatis, `src-tauri`):**

- `desired_policy(MacOs, tray_ready=true) == Accessory`; `desired_policy(MacOs, tray_ready=false) == Regular`; `desired_policy(Other, true) == Regular` (Requirement 1.1, 3.2, 3.3).
- `tray_menu_items()` mengandung tepat `("show_panel", "Show Panel")` dan `("quit", "Quit")`, dalam urutan itu (Requirement 2.2).
- `quit()` memanggil `manager.stop()` sebelum `close_overlay`, dan `close_overlay` sebelum `exit` — diuji dengan `Overlay`/`ServerStarter` palsu yang mencatat urutan panggilan, memperluas pola `stop_closes_overlay_and_clears_text` yang sudah ada (Requirement 2.5).
- Regresi: `overlay_config_flags` (sudah ada di `window.rs`) tetap lulus tanpa diubah (Requirement 3.1).

**Manual, di macOS nyata (dicatat sebagai task, mengikuti pola 13.3):**

- Mulai sesi, jalankan aplikasi lain lalu masuk fullscreen (mis. Safari ⌃⌘F): Floating_Overlay tetap terlihat di atas Fullscreen_Space itu (Requirement 1.2).
- Pindah antar Space (termasuk Mission Control swipe) dengan overlay aktif: overlay ikut tampil tanpa perlu restart sesi (Requirement 1.3).
- Klik menembus overlay dan overlay tidak mengambil fokus, juga ketika tampil di atas Fullscreen_Space (Requirement 1.4).
- Tidak ada ikon Dock/Cmd+Tab untuk OpenKinetic; Tray_Icon muncul di menu bar; "Show Panel" membuka dan memfokuskan Control_Panel; menutup Control_Panel (tombol merah) tidak mematikan proses, Tray_Icon tetap ada; "Quit" benar-benar menghentikan proses (Requirement 2.1, 2.3, 2.4, 2.5).
