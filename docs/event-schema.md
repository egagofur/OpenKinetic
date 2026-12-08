# SubtitleEvent v1

Satu skema untuk Tauri Channel (overlay) dan WebSocket (OBS). Sumber kebenaran: `src-tauri/src/events/schema.rs`. Tipe TypeScript dihasilkan ke `src/types/generated` oleh `cargo test`. Fixture emas ada di `tests/fixtures/subtitle-events/` dan dibaca oleh test Rust dan Vitest.

Envelope: `v`, `seq`, `session_id`, `t_ms`, lalu payload dengan field `type`:

| `type` | Isi |
|---|---|
| `session_started` | `config` (RenderConfig) |
| `word` | `op` (`add`, `replace`, `commit`, `remove`), `segment_id`, `index`, `text` (tidak ada pada `remove`), `start_ms`, `end_ms`, `revision`, `timestamp_quality` |
| `snapshot` | `words[]`: `segment_id`, `index`, `text`, `state`, `age_ms` |
| `session_stopped` | `reason` (`user` atau `error`) |
| `error` | `component`, `code`, `message`, `hint`, `fatal` |

Aturan protokol (lihat `design.md`):

1. `seq` naik tepat 1 per envelope. `snapshot` membawa `seq` envelope terakhir yang sudah tercermin.
2. Klien baru menerima `session_started`, `snapshot`, lalu hanya envelope dengan `seq` lebih besar.
3. Klien mengabaikan `type` yang tidak dikenal dan menampilkan error bila `v` lebih besar dari 1.
4. Kata disisipkan berdasarkan `(segment_id, index)`, bukan urutan kedatangan.
5. `message` dan `hint` tidak pernah memuat teks ucapan.
