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
