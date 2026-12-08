# Izin macOS

OpenKinetic meminta dua izin. Tidak ada audio atau teks yang disimpan atau dikirim ke jaringan.

| Sumber | Izin di System Settings > Privacy & Security | Dipakai oleh |
|---|---|---|
| Microphone | Microphone | `MicrophoneSource` (CPAL) |
| System audio | Screen & System Audio Recording | `LoopbackSource` (ScreenCaptureKit) |

Jika izin belum diberikan, sesi gagal dengan error `PermissionDenied` yang menyebut nama izin di atas (Requirement 1.4 dan 2.2).

## Memverifikasi izin

Pada `tauri dev` macOS mengaitkan izin dengan terminal yang menjalankan aplikasi, bukan dengan OpenKinetic. Verifikasi izin pada build `.app` bertanda tangan ad-hoc:

```bash
pnpm tauri build --debug --bundles app
codesign --force --deep --sign - src-tauri/target/debug/bundle/macos/OpenKinetic.app
open src-tauri/target/debug/bundle/macos/OpenKinetic.app
```

Setelah mengganti tanda tangan, macOS dapat meminta izin ulang. Reset dengan `tccutil reset ScreenCapture dev.openkinetic.app` dan `tccutil reset Microphone dev.openkinetic.app`.

## Backend system audio

| macOS | Backend terpilih | Backend yang berjalan sekarang |
|---|---|---|
| 13.0 sampai 14.1 | ScreenCaptureKit | ScreenCaptureKit |
| 14.2 atau lebih baru | Core Audio Process Taps | **ScreenCaptureKit** (Process Taps belum ditulis, `PROCESS_TAPS_IMPLEMENTED = false`) |
| di bawah 13 | tidak didukung | error `Unsupported` |

ScreenCaptureKit diakses lewat binding `objc2-screen-capture-kit`, tanpa toolchain Swift, sehingga Command Line Tools cukup untuk build.

## Uji perangkat keras (belum dijalankan)

Dua uji berikut ditandai `#[ignore]` dan belum diverifikasi pada perangkat nyata:

- `audio::microphone::tests::real_default_mic_opens_and_stops_quickly`
- `audio::loopback::tests::real_capture_for_5_seconds_then_stops_within_1s` (memutar audio selama uji, `stop()` harus kembali kurang dari 1 detik)

Jalankan dari `.app` bertanda tangan (lihat atas) atau dari terminal yang sudah diberi izin: `cargo test -- --ignored`.
