# Setup model

OpenKinetic tidak mengunduh model dan tidak memiliki kode jaringan (Requirement 13.1). Letakkan model secara manual di folder `models/`.

| Komponen | Berkas yang diharapkan | Status |
|---|---|---|
| Silero VAD (v5) | `models/silero_vad.onnx` (sekitar 2 MB) | Unduh dari https://github.com/snakers4/silero-vad/raw/master/src/silero_vad/data/silero_vad.onnx |
| Whisper.cpp | `models/ggml-<ukuran>.bin` (multilingual, bukan `.en`) | Untuk uji: `ggml-tiny.bin` (77 MB) dari https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-tiny.bin. Ukuran default belum ditentukan (D12), diputuskan setelah benchmark Task 9 |
| Sherpa-ONNX | Folder model di `models/sherpa/` | Ketersediaan model streaming Bahasa Indonesia belum diverifikasi (D12, Task 8) |

Jika model tidak ada, sesi gagal dengan error `ModelLoadFailed` yang menyebut jalur berkas.

Uji yang butuh model dijalankan dengan `cargo test -- --ignored` dari `src-tauri/`. Library ONNX Runtime diunduh oleh crate `ort` saat build (bukan saat aplikasi berjalan).

## Prasyarat build

`whisper-rs` mengompilasi whisper.cpp saat build dan membutuhkan `cmake` di PATH (`brew install cmake`, atau `python3 -m pip install --user cmake`) dan Xcode Command Line Tools.
