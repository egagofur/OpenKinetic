# Setup model

Aplikasi mencari folder `models/` berurutan di: `$OPENKINETIC_MODELS`, folder data pengguna (tabel di bawah), `./models`, `../models`, dan di dalam bundel aplikasi. Untuk aplikasi terpasang, taruh model di folder data pengguna. Jika tidak ada yang ditemukan, pesan error menyebut jalur absolut di folder itu.

| Sistem | Folder model |
|---|---|
| macOS | `~/Library/Application Support/dev.openkinetic.desktop/models/` |
| Windows | `%APPDATA%\dev.openkinetic.desktop\models\` |
| Linux | `$XDG_DATA_HOME/dev.openkinetic.desktop/models/` (bawaan `~/.local/share/dev.openkinetic.desktop/models/`) |

OpenKinetic tidak mengunduh model dan tidak memiliki kode jaringan (Requirement 13.1). Letakkan model secara manual di folder `models/`.

| Komponen | Berkas yang diharapkan | Status |
|---|---|---|
| Silero VAD (v5) | `models/silero_vad.onnx` (sekitar 2 MB) | Unduh dari https://github.com/snakers4/silero-vad/raw/master/src/silero_vad/data/silero_vad.onnx |
| Whisper.cpp | `models/ggml-<ukuran>.bin` (multilingual, bukan `.en`) | Untuk uji: `ggml-tiny.bin` (77 MB) dari https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-tiny.bin. Ukuran default belum ditentukan (D12), diputuskan setelah benchmark Task 9 |

Jika model tidak ada, sesi gagal dengan error `ModelLoadFailed` yang menyebut jalur berkas.

Uji yang butuh model dijalankan dengan `cargo test -- --ignored` dari `src-tauri/`. Library ONNX Runtime diunduh oleh crate `ort` saat build (bukan saat aplikasi berjalan).

## Prasyarat build

`whisper-rs` mengompilasi whisper.cpp saat build dan membutuhkan `cmake` di PATH.

- macOS: `brew install cmake` (atau `python3 -m pip install --user cmake`) dan Xcode Command Line Tools.
- Windows: Rust (toolchain MSVC), Visual Studio Build Tools dengan workload C++, `cmake`, dan LLVM (libclang).
- Linux: `sudo apt-get install -y libwebkit2gtk-4.1-dev libgtk-3-dev libayatana-appindicator3-dev librsvg2-dev libasound2-dev cmake pkg-config build-essential libclang-dev`

Whisper.cpp berjalan di CPU pada Windows dan Linux, dan di Metal pada Apple silicon. Panel memakai Chrome (Web Speech) secara default; Whisper.cpp tersedia sebagai mesin offline. Tangkapan audio sistem hanya ada di macOS; di Windows dan Linux aplikasi mendengarkan mikrofon.
