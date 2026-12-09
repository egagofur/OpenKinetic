# OpenKinetic

Make every word move. Subtitle animasi real-time yang open source, universal, dan berjalan lokal.

Status: PoC dalam pengembangan (macOS lebih dulu). Rencana ada di `.kiro/specs/openkinetic-mvp/`. Diagram arsitektur: `docs/diagrams/openkinetic-architecture.png`.

## Pengembangan

```bash
pnpm install
pnpm test          # Vitest
pnpm typecheck
pnpm validate:ui   # token, metadata komponen, aturan craft
cd src-tauri && cargo test   # juga menghasilkan tipe TypeScript ke src/types/generated
```

Mesin pengenal: Whisper.cpp dan Sherpa-ONNX (lokal, default), atau Google via Chrome (online, opsional, lihat `docs/webspeech.md`).

Lisensi: Apache 2.0.
