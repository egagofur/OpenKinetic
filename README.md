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

Mesin pengenal: Google via Chrome (online, default, lihat `docs/webspeech.md`) atau Whisper.cpp (lokal, offline). Gaya caption default: sorotan oranye.

Lisensi: Apache 2.0.
