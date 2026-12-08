# Setup model

OpenKinetic tidak mengunduh model dan tidak memiliki kode jaringan (Requirement 13.1). Letakkan model secara manual di folder `models/`.

| Komponen | Berkas yang diharapkan | Status |
|---|---|---|
| Silero VAD | `models/silero_vad.onnx` | Ditentukan pada Task 4 |
| Whisper.cpp | `models/ggml-<ukuran>.bin` (multilingual) | Ukuran default belum ditentukan (D12), diputuskan setelah benchmark Task 9 |
| Sherpa-ONNX | Folder model di `models/sherpa/` | Ketersediaan model streaming Bahasa Indonesia belum diverifikasi (D12, Task 8) |

Jika model tidak ada, sesi gagal dengan error `ModelLoadFailed` yang menyebut jalur berkas.
