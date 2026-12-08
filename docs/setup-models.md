# Setup model

Aplikasi mencari folder `models/` berurutan di: `$OPENKINETIC_MODELS`, `~/Library/Application Support/dev.openkinetic.desktop/models`, `./models`, `../models`, dan di dalam bundel `.app`. Untuk aplikasi terpasang, taruh model di folder Application Support. Jika tidak ada yang ditemukan, pesan error menyebut jalur absolut di folder itu.

OpenKinetic tidak mengunduh model dan tidak memiliki kode jaringan (Requirement 13.1). Letakkan model secara manual di folder `models/`.

| Komponen | Berkas yang diharapkan | Status |
|---|---|---|
| Silero VAD (v5) | `models/silero_vad.onnx` (sekitar 2 MB) | Unduh dari https://github.com/snakers4/silero-vad/raw/master/src/silero_vad/data/silero_vad.onnx |
| Whisper.cpp | `models/ggml-<ukuran>.bin` (multilingual, bukan `.en`) | Untuk uji: `ggml-tiny.bin` (77 MB) dari https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-tiny.bin. Ukuran default belum ditentukan (D12), diputuskan setelah benchmark Task 9 |
| Sherpa-ONNX | Folder model di `models/sherpa/<nama>/` berisi `*encoder*.onnx`, `*decoder*.onnx`, `*tokens.txt` (ekspor Whisper dari sherpa-onnx) | Untuk uji: `sherpa-onnx-whisper-tiny.tar.bz2` dari https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/sherpa-onnx-whisper-tiny.tar.bz2 (116 MB, ekstrak ke `models/sherpa/`). Tidak ditemukan model streaming Bahasa Indonesia; backend memakai model offline dengan re-inference (D12). Kandidat Indonesia lain (Dolphin, Qwen3-ASR) dinilai setelah benchmark Task 9 |

Jika model tidak ada, sesi gagal dengan error `ModelLoadFailed` yang menyebut jalur berkas.

Uji yang butuh model dijalankan dengan `cargo test -- --ignored` dari `src-tauri/`. Library ONNX Runtime diunduh oleh crate `ort` saat build (bukan saat aplikasi berjalan).

## Prasyarat build

`whisper-rs` mengompilasi whisper.cpp saat build dan membutuhkan `cmake` di PATH (`brew install cmake`, atau `python3 -m pip install --user cmake`) dan Xcode Command Line Tools.

## Model Sherpa yang dikenali

Folder di `models/sherpa/<nama>/` dikenali dari isinya: Whisper (`*encoder*.onnx`, `*decoder*.onnx`, `*tokens.txt`), Qwen3-ASR (`conv_frontend.onnx`, `encoder*.onnx`, `decoder*.onnx`, `tokenizer/`), dan Omnilingual CTC (`model*.onnx`, `tokens.txt`). Hasil perbandingan ada di `docs/benchmarks.md`.
