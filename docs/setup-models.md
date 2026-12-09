# Setup model

Aplikasi mencari folder `models/` berurutan di: `$OPENKINETIC_MODELS`, `~/Library/Application Support/dev.openkinetic.desktop/models`, `./models`, `../models`, dan di dalam bundel `.app`. Untuk aplikasi terpasang, taruh model di folder Application Support. Jika tidak ada yang ditemukan, pesan error menyebut jalur absolut di folder itu.

OpenKinetic tidak mengunduh model dan tidak memiliki kode jaringan (Requirement 13.1). Letakkan model secara manual di folder `models/`.

| Komponen | Berkas yang diharapkan | Status |
|---|---|---|
| Silero VAD (v5) | `models/silero_vad.onnx` (sekitar 2 MB) | Unduh dari https://github.com/snakers4/silero-vad/raw/master/src/silero_vad/data/silero_vad.onnx |
| Whisper.cpp | `models/ggml-<ukuran>.bin` (multilingual, bukan `.en`) | Untuk uji: `ggml-tiny.bin` (77 MB) dari https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-tiny.bin. Ukuran default belum ditentukan (D12), diputuskan setelah benchmark Task 9 |

Jika model tidak ada, sesi gagal dengan error `ModelLoadFailed` yang menyebut jalur berkas.

Uji yang butuh model dijalankan dengan `cargo test -- --ignored` dari `src-tauri/`. Library ONNX Runtime diunduh oleh crate `ort` saat build (bukan saat aplikasi berjalan).

## Prasyarat build

`whisper-rs` mengompilasi whisper.cpp saat build dan membutuhkan `cmake` di PATH (`brew install cmake`, atau `python3 -m pip install --user cmake`) dan Xcode Command Line Tools.

Sherpa-ONNX dihapus pada Desember 2026. Panel memakai Chrome (Web Speech) secara default; Whisper.cpp tetap tersedia sebagai mesin offline. Folder `models/sherpa/` tidak dipakai lagi dan boleh dihapus.
