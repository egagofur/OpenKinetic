# config.json

Berkas opsional dan **hanya-baca**: aplikasi tidak pernah menulis ke sana. Letaknya:

- macOS: `~/Library/Application Support/dev.openkinetic.desktop/config.json`
- Windows: `%APPDATA%\dev.openkinetic.desktop\config.json`
- Linux: `$XDG_CONFIG_HOME/dev.openkinetic.desktop/config.json` (bawaan `~/.config/dev.openkinetic.desktop/config.json`)
- atau jalur lain lewat variabel lingkungan `OPENKINETIC_CONFIG`

Urutan prioritas, dari terendah: nilai bawaan, berkas ini, lalu flag baris perintah.

```json
{
  "source": "mic",
  "engine": "whisper",
  "model": "/Users/saya/models/ggml-small.bin",
  "mic": "Wireless microphone",
  "port": 8787
}
```

| Kunci | Nilai | Flag setara |
|---|---|---|
| `source` | `"mic"` atau `"system"` (`"system"` hanya di macOS) | `--source` |
| `engine` | `"whisper"` (tanpa kunci ini panel mulai dengan Chrome) | `--engine` |
| `model` | jalur berkas atau folder model | `--model` |
| `mic` | nama persis perangkat input (lihat daftar di panel) | `--mic` |
| `port` | 1 sampai 65535 | `--port` |

Jika berkas tidak valid (JSON rusak, kunci tidak dikenal, nilai salah jenis), seluruh isinya diabaikan, nilai bawaan dipakai, dan panel menampilkan jalur berkas serta kunci yang salah. Berkas tidak diubah.
