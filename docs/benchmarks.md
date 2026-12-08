# Hasil benchmark

Dihasilkan oleh `okbench`. Angka di sini **tidak** mengubah status target di `docs/engineering-targets.md`: semuanya masih "belum terverifikasi".

## Kenapa belum menjadi bukti

- **Dataset sintetis.** Klip dibuat dengan suara TTS macOS (Damayanti) lewat `scripts/make-bench-fixtures.sh`: 3 klip `clean-id` dan 3 klip `mixed-id-en`, masing-masing 2 sampai 5 detik. Ini membuktikan harness bekerja dari ujung ke ujung. Ini bukan ucapan manusia, dan 6 klip terlalu sedikit untuk WER yang berarti.
- **Model terkecil.** Whisper `tiny` dan ekspor Whisper `tiny` dari sherpa-onnx. Target di spec menganggap model yang lebih besar.
- **Satu mesin, satu kali jalan.** Hasil antar-jalan berbeda (WER Whisper 43,5% pada jalan pertama, 48,9% pada jalan kedua), jadi selisih beberapa poin bukan perbedaan antar-engine.
- **Model Sherpa tanpa timestamp.** Ekspor Whisper sherpa tidak punya cross-attention, sehingga timestamp kata dibagi rata (`Approximate`).

## Jalan terakhir (smoke, 2026-12-08)

```
OpenKinetic benchmark (okbench 0.0.1)
machine: Apple M1, macOS 27.2, 8 cores
language: id
dataset: ../tests/fixtures/audio

engine      clips     WER     CER   1st partial ms       final ms          RTF  rev/segment  rev/word
                                         p50 / p95      p50 / p95    p50 / p95    p50 / p95       avg
whisper         6   48.9%   12.1%       649 / 1804      198 / 338  0.37 / 1.05   6.0 / 31.0      1.33
  clean-id            3 clips  WER  29.4%  CER   5.1%
  mixed-id-en         3 clips  WER  68.3%  CER  19.1%
sherpa          6   33.6%    6.9%        676 / 736      374 / 564  0.54 / 0.81   5.0 / 18.0      1.04
  clean-id            3 clips  WER  13.9%  CER   2.1%
  mixed-id-en         3 clips  WER  53.3%  CER  11.6%
```

## Cara mengukur yang benar

1. Rekam 30 sampai 60 klip ucapan Bahasa Indonesia milik sendiri (16 kHz mono 16-bit WAV), sebagian dengan istilah teknis Inggris. Tulis `<nama>.txt` untuk tiap klip.
2. Susun `dataset/<subset>/<nama>.wav` dan `<nama>.txt`.
3. Jalankan dengan model yang akan dipakai:

```bash
cd src-tauri
cargo run --release --bin okbench -- --dataset <dir> --whisper ../models/ggml-small.bin --sherpa ../models/sherpa/<model> --lang id --out ../docs/benchmarks
```

Hasil JSON memuat mesin uji dan ukuran model (Requirement 15.2). Jangan unggah rekaman orang lain.

## Perbandingan model dan optimasi encoder (2026-12-08)

Dataset yang sama (dengan satu klip panjang 22 detik ditambahkan: `long-id`), mesin Apple M1, jalur `okbench`. Semua klip TTS Damayanti, jadi angka ini hanya menunjukkan urutan kasar antar model, bukan akurasi pada suara manusia.

| Model | WER | WER `mixed-id-en` | RTF p50 | Kata pertama p50 | Cocok untuk live? |
|---|---|---|---|---|---|
| Whisper tiny | 34% | 47% | 0,48 | 1,7 s | Cepat tapi terlalu salah dan tidak stabil (1,8 revisi per kata) |
| Whisper base | 13,5% | 21% | 0,33 | 0,6 s | Ya |
| **Whisper small** | **7,1%** | 12,5% | 0,72 | 0,7 s | **Ya, dipilih sebagai default bila ada** |
| Whisper large-v3-turbo q5_0 | 5,4% | 8,3% | 10,1 | 5,3 s | Tidak: 10 kali lebih lambat dari ucapan |
| Sherpa Qwen3-ASR 0.6B int8 | 16,9% | 31% | 3,1 | 1,3 s | Hanya untuk final; clean-id 3% (terbaik), istilah Inggris lemah |

### Optimasi `trim_encoder` (Whisper tiny, base, small)

Whisper menambah padding setiap klip hingga 30 detik sebelum encoder. Memotong jendela encoder sesuai panjang audio (`audio_ctx`) memberi pada small: kata pertama 1,6 s menjadi 0,7 s, RTF 2,5 menjadi 0,7, dengan WER sama (8,3%). Pada large-v3-turbo opsi ini merusak hasil (WER 125%), jadi hanya dipakai untuk lebar encoder sampai 768 (`trim_supported`).

### Catatan

- Default model Whisper sekarang: small, lalu base, lalu tiny. Model besar hanya dipakai lewat `--model`.
- Qwen3-ASR dan large-v3-turbo menarik untuk kualitas, tetapi pada M1 ini terlalu lambat untuk partial real-time. Pendekatan hibrida (small untuk partial, model besar untuk final) belum dicoba.
- Hasil antar jalan bisa berbeda beberapa poin. Untuk keputusan, ukur ulang dengan rekaman nyata (lihat bagian "Cara mengukur yang benar").
