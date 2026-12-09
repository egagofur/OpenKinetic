# Design Document: OpenKinetic MVP

> **Untuk agentic worker:** Dokumen ini adalah design sekaligus plan header. `tasks.md` (fase berikutnya) memecah setiap Task pada bagian "Build Order" menjadi langkah TDD (test gagal, jalankan, implementasi, jalankan, commit). Gunakan `superpowers:subagent-driven-development` atau `superpowers:executing-plans`.

**Goal:** Aplikasi desktop macOS yang mengubah ucapan (system audio atau mikrofon) menjadi kinetic typography real-time, ditampilkan di Floating Overlay dan OBS Browser Source, 100% lokal.

**Architecture:** Pipeline Rust di `src-tauri` (capture, VAD, `SpeechEngine`, Reconciler, EventHub) menghasilkan aliran `SubtitleEvent` ber-versi. Satu renderer TypeScript (Animation Engine + CSS + Motion) mengonsumsi aliran yang sama, baik lewat Tauri Channel (overlay) maupun WebSocket (OBS), sehingga hasil visual identik di semua output.

**Tech Stack:** Tauri 2, Rust, CPAL, ScreenCaptureKit, Core Audio Process Taps, Whisper.cpp, Sherpa-ONNX, Silero VAD, Axum + WebSocket (127.0.0.1), React + TypeScript, CSS + Motion.

**Spec:** `.kiro/specs/openkinetic-mvp/requirements.md`

## Overview

OpenKinetic memproses audio dalam enam tahap: capture, normalisasi, VAD, STT, reconciliation, lalu animasi. Empat tahap pertama dan reconciliation berjalan di Rust. Animasi dan layout berjalan di renderer TypeScript karena hanya browser engine yang dapat mengukur teks dengan font sebenarnya, dan karena overlay dan OBS memakai bundle renderer yang sama.

Prinsip desain:

1. **Satu format audio internal:** mono, float32, 16 kHz, frame tetap 512 sampel (32 ms), sama dengan jendela Silero VAD.
2. **Satu trait STT:** `SpeechEngine` (istilah requirements: `STT_Engine`). Reconciler dan renderer tidak mengenal backend.
3. **Satu skema event:** `SubtitleEvent` v1 dipakai semua output. Lihat bagian "Subtitle Event Schema".
4. **Reconciler adalah fungsi murni:** tanpa I/O, tanpa wall-clock, tanpa `HashMap` iteration. Ini menjamin determinisme (Requirement 9.10).
5. **Privasi by construction:** teks ucapan dibungkus tipe `Redacted` yang tidak pernah mencetak isinya.

## Asumsi dan Keputusan yang Perlu Konfirmasi

> **PERLU KONFIRMASI PENGGUNA.** Brief produk lengkap tidak tersedia di workspace saat requirements.md ditulis. Bagian "Asumsi" pada requirements.md karenanya adalah tebakan terbaik, bukan keputusan pengguna. Semua baris di bawah berstatus **Belum dikonfirmasi** sampai pengguna menjawab. Jika jawaban berbeda, bagian design yang terdampak (kolom "Dampak jika salah") perlu direvisi sebelum Task terkait dimulai.

### A. Asumsi dari requirements.md (dicerminkan apa adanya)

| ID | Asumsi | Dipakai di design pada | Dampak jika salah | Status |
|---|---|---|---|---|
| A1 | Bahasa target Bahasa Indonesia, dengan istilah teknis Inggris di tengah kalimat | `language = "id"` pada Whisper_Backend; subset benchmark campuran (Task 9) | Ganti parameter bahasa, model Sherpa, dan dataset benchmark | Belum dikonfirmasi |
| A2 | macOS minimum 13; Process Taps butuh 14.2+ | `select_loopback_backend` (Task 3), `LSMinimumSystemVersion` | Jika minimum 14.2, ScreenCaptureKit path dapat dibuang dan Task 3 menyusut | **Dikonfirmasi: macOS 13+** (dua backend loopback tetap dibangun) |
| A3 | Bahasa implementasi inti Rust | Seluruh pipeline di `src-tauri` | Lihat D1 (Animation Engine di TypeScript) | **Dikonfirmasi** (Rust inti, TypeScript renderer) |
| A4 | Model STT disediakan lokal; tidak ada model downloader | `models/` berisi README dan skrip `docs/setup-models.md`; `ModelLoadFailed{path}` | Jika downloader diwajibkan, tambah task dan izinkan jaringan hanya untuk unduhan model (menyentuh Requirement 13.1) | **Dikonfirmasi: manual** |

### B. Keputusan yang diambil design ini (mengisi celah atau menyimpang dari requirements)

| ID | Keputusan | Alasan | Alternatif | Status |
|---|---|---|---|---|
| D1 | **Animation_Engine ditulis di TypeScript** (`src/renderer/engine`), bukan Rust. Aliran kabel membawa `Word_Event` dan `snapshot`; `Render_Frame` adalah struktur internal renderer, tidak dikirim lewat jaringan | Word-wrap memerlukan pengukuran font nyata; satu bundle untuk overlay dan OBS menjamin visual identik; bandwidth WebSocket kecil. Requirement 10.6 dan 10.7 tetap terpenuhi (rAF + `Clock` yang dapat disuntikkan) | Engine di Rust dengan `TextMeasurer` estimasi lebar karakter; ketidakcocokan font berisiko tinggi | **Dikonfirmasi pengguna** |
| D2 | **Word_Event mendapat op keempat: `Remove`.** Glossary hanya menyebut Add, Replace, Commit, tetapi Requirement 9.7 dan 9.3 (kata final lebih pendek) memerlukan penghapusan kata tentative | Tanpa `Remove`, kata hantu tersisa di layar | Menghapus lewat `Replace` dengan teks kosong (hack, ambigu untuk renderer) | Belum dikonfirmasi |
| D3 | Penamaan kode: trait `SpeechEngine` = `STT_Engine`; `Reconciler` tetap; `Word_Event` = `WordEvent` | Mengikuti permintaan pengguna (SpeechEngine); requirements memakai `STT_Engine` | Rename trait menjadi `SttEngine` | Belum dikonfirmasi |
| D4 | **Build order mengikuti permintaan pengguna:** Audio Capture, STT, Animation Engine, Floating Overlay, OBS Browser Source. Reconciler masuk tahap STT (Task 6). Benchmark_Harness masuk akhir tahap STT (Task 9), bukan terakhir seperti di requirements.md | Benchmark hanya bergantung pada STT dan menentukan engine default sebelum UI dibangun | Benchmark di akhir proyek (urutan requirements.md) | Belum dikonfirmasi |
| D5 | `presets/` berisi preset bawaan read-only (JSON). Menyimpan preset pengguna dan style playground tetap Out of Scope | `presets/` ada di struktur repo; "Save configuration" ada di Out of Scope | Hapus `presets/` dari PoC dan hard-code nilai animasi | Belum dikonfirmasi |
| D6 | Permukaan kontrol PoC: flag CLI (`--source`, `--engine`, `--port`, `--no-overlay`) dan satu panel kontrol kecil (Start/Stop, pilih sumber) di `src/features/audio`. Bukan "Full Desktop UI" | User Flow langkah 1 dan 3 memerlukan cara memilih sumber dan memulai sesi | Hanya CLI tanpa jendela | Belum dikonfirmasi |
| D7 | Overlay transparan di macOS memakai Tauri `macOSPrivateApi: true` | Diperlukan Tauri 2 untuk window transparan di macOS. Akibatnya: tidak dapat dikirim ke Mac App Store | Distribusi di luar App Store (diasumsikan) | Belum dikonfirmasi |
| D8 | Tafsir Requirement 9.8: urutan dijamin oleh `order_key = (segment_id, index)` pada setiap event, bukan oleh urutan emisi. Konsumer menyisipkan kata berdasarkan `order_key` | Menahan segmen baru sampai segmen lama final menambah latency 1 detik lebih | Head-of-line blocking (urut emisi, lebih lambat) | Belum dikonfirmasi |
| D9 | Tafsir Requirement 9.7: kata tentative yang absen dipertahankan selama 2 revision berturut-turut dan dihapus pada revision ke-3 absen berturut-turut | "maksimal 2 revision" ambigu antara hapus di ke-2 atau ke-3 | Hapus pada revision ke-2 absen | Belum dikonfirmasi |
| D10 | Latency end-to-end (Requirement 15.3) diukur dari `captured_at` Audio_Frame sampai `Word_Event` pertama segmen itu dikirim ke sink (Tauri Channel atau WebSocket). Waktu paint browser tidak termasuk | Rust tidak dapat mengamati paint | Renderer mengirim ack balik (menambah protokol) | Belum dikonfirmasi |
| D11 | WebSocket memeriksa header `Origin` dan `Host`; hanya `http://127.0.0.1:{port}` dan `http://localhost:{port}` diterima | Halaman web lain di browser pengguna dapat terhubung ke `ws://127.0.0.1` dan membaca teks ucapan (melanggar Requirement 13.1 secara tidak langsung) | Tanpa pemeriksaan | Belum dikonfirmasi |
| D12 | Ukuran model default (mis. Whisper `small`) dan model Sherpa untuk Bahasa Indonesia **belum ditentukan**. Ketersediaan model Sherpa-ONNX streaming Bahasa Indonesia belum diverifikasi | Requirement 7.1 mensyaratkan model berbahasa Indonesia; tidak ada model yang disebut | Jika tidak ada model streaming ID, `Sherpa_Backend` memakai Whisper multilingual via Sherpa (non-streaming) dan partial lewat re-inference | Belum dikonfirmasi |
| D13 | Forced split 30 detik memotong pada batas frame, bisa memotong kata. PoC menerima batas ini tanpa overlap audio | Requirement 4.4 melarang kehilangan sampel; overlap akan menggandakan kata | Cari titik jeda terendah setelah 25 detik (ditunda) | Belum dikonfirmasi |
| D14 | **Design system dua lapis** mengikuti skill `agent-design-system`: `src/styles/tokens.css` (primitives lalu semantic roles), `*.meta.json` di samping setiap komponen UI, dan `scripts/validate-ui.mjs` sebagai gerbang CI. Berlaku untuk `CaptionView`, `ControlPanel`, dan `src/components`. **Tooling: Tailwind CSS + shadcn/ui di atas `tokens.css`** (dikonfirmasi); variabel tema shadcn dipetakan ke semantic roles, komponen shadcn disalin ke `src/components` dan diberi `*.meta.json` | Mencegah drift UI oleh agent; nilai visual hanya lewat token | Tailwind ad-hoc tanpa validator | **Dikonfirmasi pengguna** |
| D15 | **Aturan visual dan motion mengikuti skill `craft`** (Floor dan House values): token untuk semua warna, font, radius, shadow; skala spasi 4px; tanpa `transition: all`; hanya `transform` dan `opacity` dianimasikan; ada jalur `prefers-reduced-motion`; hover di dalam `@media (hover: hover) and (pointer: fine)` | Konsistensi dan aksesibilitas | Aturan ad-hoc | Disetujui pengguna (meminta skill ini) |
| D16 | **Animasi per kata adalah fitur produk**, jadi dikecualikan dari Frequency Gate craft (§5). Angka PoC 150/100/300 ms mengikuti Requirement 10 dan menggantikan nilai House. Di luar caption (ControlPanel, StatusPill) berlaku Frequency Gate penuh: tanpa animasi pada aksi keyboard, hover maksimal 150 ms warna atau opacity | Requirement 10 menetapkan durasi; panel kontrol dipakai sering | Menyeragamkan semua durasi ke House values | Belum dikonfirmasi |
| D17 | **P1 masuk spec ini** (Requirement 17), dikerjakan setelah Task 16: (a) pemilihan mikrofon (`--mic`, `Select` di panel), (b) indikator level audio, (c) `config.json` hanya-baca. Level audio memakai payload baru `audio_level { source, dbfs }` pada `SubtitleEvent` v1 (klien yang tidak mengenal tipe ini mengabaikannya, Aturan protokol 3), dikirim hanya lewat Tauri Channel, tidak lewat WebSocket OBS | Dikonfirmasi pengguna. `audio_level` tidak membawa isi audio sehingga tidak menyentuh Requirement 13 | Level lewat command polling | **Dikonfirmasi pengguna** |
| D18 | **ScreenCaptureKit lewat binding `objc2-screen-capture-kit`**, bukan crate `screencapturekit`. Crate itu menjalankan `swift build` saat kompilasi dan gagal tanpa Xcode penuh (hanya Command Line Tools). **Core Audio Process Taps belum ditulis** (`PROCESS_TAPS_IMPLEMENTED = false`): `select_loopback_backend` tetap memilih Process Taps pada macOS 14.2+ sesuai spec, tetapi `LoopbackSource` menjalankan ScreenCaptureKit di semua versi sampai Process Taps selesai | Build harus bisa dilakukan kontributor tanpa Xcode; Process Taps tidak dapat diverifikasi tanpa perangkat dan izin | Mewajibkan Xcode; atau menunda Process Taps sepenuhnya ke fase berikutnya | Belum dikonfirmasi |
| D19 | **Sherpa-ONNX memakai crate resmi `sherpa-onnx` 2.0 dengan fitur `shared`**, dan backend-nya model offline dengan re-inference (sama seperti Whisper, lewat `ReinferenceBackend`). Hasil verifikasi D12: tidak ditemukan model streaming Bahasa Indonesia; model offline yang menyebut Bahasa Indonesia antara lain Qwen3-ASR, Dolphin, dan Whisper multilingual. Fitur `static` ditolak karena menautkan ONNX Runtime kedua ke biner yang sama dengan `ort` (simbol ganda, linker hanya memberi peringatan). Dengan `shared`, tidak ada simbol ganda dan uji nyata menjalankan Silero (`ort`) dan Sherpa dalam satu proses. Akibatnya bundel aplikasi harus menyertakan `libsherpa-onnx-c-api.dylib` dan `libonnxruntime.dylib` | Hindari ONNX Runtime ganda yang tidak terdefinisi | Ganti Silero ke Sherpa VAD (tidak memberi probabilitas per frame); atau ganti `ort` dengan Sherpa untuk semua | Belum dikonfirmasi |
| D20 | **Level audio dikirim di luar hub.** D17 menempatkan `audio_level` sebagai payload `SubtitleEvent`. Dalam implementasi, level lewat callback `PipelineOpts.on_level` dan event Tauri `audio-level`, bukan hub, supaya nomor `seq` klien OBS tetap tanpa celah dan klien OBS tidak menerima data yang tidak mereka perlukan. Skema `SubtitleEvent` v1 tidak berubah | Menjaga aturan protokol 1 dan 3 | Payload `audio_level` yang disaring di server WebSocket | Belum dikonfirmasi |
| D21 | **Mesin online lewat Web Speech API Chrome** (Requirement 18), atas permintaan pengguna. Analisis produk pembanding (trivisual Subtitle Studio PC) dari dokumentasinya sendiri menunjukkan akurasi Indonesia mereka berasal dari Google Speech API di Chrome, bukan model lokal. Rancangan: halaman `speech.html` dari Local_Server menjalankan `webkitSpeechRecognition` (`id-ID`, continuous, interim) dan mengirim hasil lewat `/ws/speech?token=` ke `WebSpeechSession`, yang memakai Reconciler dan EventHub yang sama. Token acak per sesi dan `Origin` sendiri wajib, agar proses lain tidak bisa menyuntikkan teks. Kode Rust tidak membuat koneksi keluar; Chrome yang melakukannya. Gratis, tetapi tidak resmi dari Google, hanya di Chrome, dan audio keluar dari perangkat | Akurasi Indonesia setara produk pembanding tanpa biaya | Apple Speech `id-ID` (server Apple, batas harian tidak dipublikasikan); Google Cloud Speech-to-Text (berbayar per menit) | Dikonfirmasi pengguna |

### C. Ambiguitas requirements yang sudah diselesaikan design

| Requirement | Ambiguitas | Penyelesaian |
|---|---|---|
| 4.5 | "awal ucapan terdeteksi": saat deteksi atau saat onset? | Padding 7 frame (224 ms, minimal 200 ms) sebelum frame **pertama** pada run onset, bukan sebelum saat deteksi |
| 9.3 | "berbeda": teks persis atau kunci ternormalisasi? | Kunci ternormalisasi (huruf kecil, tanda baca tepi dibuang). Perbedaan kapitalisasi atau tanda baca hanya dibawa oleh event `Commit` yang berisi teks final |
| 9.4 | "menggeser Committed_Word" | Berlaku pada identitas `(segment_id, index)`. Reflow posisi layar akibat word-wrap adalah urusan Animation_Engine dan tidak melanggar 9.4 |
| 12.3 | "Render_Frame atau Word_Event" | Kabel membawa `word` dan `snapshot`; lihat D1 |

## Architecture

```mermaid
flowchart LR
    MIC["Mic_Source<br/>CPAL"] --> RAW
    SYS["System_Audio_Source<br/>Process Taps / ScreenCaptureKit"] --> RAW
    RAW[("RawRing<br/>drop-oldest")] --> NORM["Normalizer<br/>downmix + resample 16 kHz"]
    NORM --> FRING[("FrameRing<br/>drop-oldest")]
    FRING --> VAD["VAD<br/>Silero + Segmenter"]
    VAD -->|"SegmentMsg"| WORKER["SpeechWorker<br/>owns Box dyn SpeechEngine"]
    WORKER -->|"Hypothesis"| REC["Reconciler<br/>pure state machine"]
    REC -->|"WordEvent"| HUB["EventHub<br/>seq + SnapshotStore"]
    HUB --> TCH["Tauri Channel"] --> OV["Overlay webview"]
    HUB --> WS["Axum WebSocket<br/>127.0.0.1:8787"] --> OBS["OBS Browser Source"]
    OV --> ENG["AnimationEngine (TS)<br/>CSS + Motion"]
    OBS --> ENG
```

### Threading dan backpressure

| Thread | Memiliki | Masukan | Keluaran | Perilaku saat lambat |
|---|---|---|---|---|
| Audio callback (CPAL / CoreAudio / SCK) | tidak ada | buffer OS | `RawBlock` ke RawRing | Tanpa alokasi, tanpa lock. RawRing penuh: `force_push` membuang blok tertua, `dropped_frames += 1` (Requirement 3.3 sampai 3.5) |
| Normalizer | resampler (`rubato`, buffer pra-alokasi) | RawRing | `AudioFrame` ke FrameRing | FrameRing penuh: buang tertua, `dropped_frames += 1` |
| VAD | model Silero, `Segmenter` | FrameRing | `SegmentMsg` ke channel `bounded(4096)` | Channel penuh: frame dibuang, `speech_dropped_frames += 1`, kirim `Error{speech, Overloaded, fatal=false}` |
| SpeechWorker | `Box<dyn SpeechEngine>` | `SegmentMsg` | `Hypothesis` | Sebelum menjalankan inferensi partial, worker mengosongkan antrean frame yang sudah ada (coalescing), sehingga partial yang usang tidak pernah dihitung |
| Pipeline task (tokio) | `Reconciler`, `EventHub` | `Hypothesis` | `SubtitleEnvelope` | `broadcast` lag: klien menerima snapshot baru (resync), bukan disconnect |

`SegmentMsg` adalah `Begin{id}`, `Frame{id, AudioFrame}`, `End{id}`. Urutan pesan per segmen dijamin oleh satu channel FIFO.

## Repository Structure

```
OpenKinetic/
├── src/
│   ├── components/            # komponen UI generik (Button, Select, StatusPill)
│   ├── features/
│   │   ├── caption/           # CaptionStage: menghubungkan source -> engine -> view
│   │   ├── audio/             # panel kontrol minimal (pilih sumber, Start/Stop)
│   │   ├── overlay/           # entry overlay.html (halaman jendela overlay)
│   │   └── presets/           # validasi dan default preset (read-only, D5)
│   ├── renderer/
│   │   ├── engine/            # AnimationEngine, layout, easing, Clock (murni, tanpa DOM)
│   │   ├── view/              # CaptionView (React + CSS + Motion)
│   │   ├── sources/           # SubtitleSource: TauriChannelSource, WebSocketSource
│   │   └── obs/               # entry obs.html (disajikan oleh Axum)
│   ├── hooks/                 # useSubtitleStream, useAnimationLoop
│   ├── stores/                # sessionStore (zustand)
│   └── types/                 # subtitle-event.ts (dihasilkan ts-rs), preset.ts
├── src-tauri/
│   ├── src/
│   │   ├── audio/
│   │   │   ├── mod.rs         # AudioFrame, AudioSource, FrameRing, dropped_frames
│   │   │   ├── normalizer.rs  # downmix + resample ke 16 kHz
│   │   │   ├── microphone.rs  # CPAL
│   │   │   └── loopback.rs    # Process Taps + ScreenCaptureKit
│   │   ├── vad/               # silero.rs (model), segmenter.rs (state machine murni)
│   │   ├── speech/
│   │   │   ├── mod.rs         # SpeechEngine, Hypothesis, Token, factory
│   │   │   ├── worker.rs      # SpeechWorker (thread pemilik engine)
│   │   │   ├── reconciler.rs  # Reconciler (murni)
│   │   │   ├── whisper.rs     # Whisper_Backend
│   │   │   └── sherpa.rs      # Sherpa_Backend
│   │   ├── events/            # schema.rs (SubtitleEnvelope), hub.rs, snapshot.rs
│   │   ├── overlay/           # window.rs (jendela transparan, click-through)
│   │   ├── server/            # mod.rs (Axum), ws.rs, assets.rs (embed halaman OBS)
│   │   ├── commands/          # start_session, stop_session, subscribe_events
│   │   ├── pipeline.rs        # orkestrasi sesi (hidup-mati semua thread)
│   │   ├── metrics.rs         # LatencyProbe, counter
│   │   ├── redact.rs          # Redacted<T>
│   │   ├── error.rs           # AppError -> ErrorPayload
│   │   ├── lib.rs / main.rs
│   │   └── bin/okbench.rs     # Benchmark_Harness
│   └── tests/                 # integration test Rust
├── presets/default.json       # preset bawaan
├── models/                    # gitignored; README + skrip setup
├── tests/
│   ├── fixtures/subtitle-events/  # golden JSON dipakai Rust dan Vitest
│   ├── fixtures/audio/            # WAV pendek + transkrip referensi
│   └── e2e/
├── docs/                      # engineering-targets.md, event-schema.md, permissions.md, setup-models.md
└── .github/workflows/ci.yml   # macos-14: cargo test, clippy, tsc, vitest
```

Dependensi kandidat (versi dan API diverifikasi pada Task 0 lewat `cargo add` dan build; belum diverifikasi): `cpal`, `crossbeam-queue`, `crossbeam-channel`, `rubato`, `ort` (Silero ONNX), `whisper-rs` (fitur `metal`), `sherpa-rs` atau `sherpa-onnx`, `screencapturekit`, `objc2` + `objc2-core-audio` (Process Taps), `axum`, `tokio`, `rust-embed`, `ts-rs`, `serde`, `tracing`, `proptest`; TS: `react`, `motion`, `zustand`, `vitest`, `fast-check`.

## Data Models

### Tipe inti (Rust)

```rust
// audio/mod.rs
pub const SAMPLE_RATE: u32 = 16_000;
pub const FRAME_SAMPLES: usize = 512;               // 32 ms

pub struct AudioFrame {
    pub samples: [f32; FRAME_SAMPLES],
    pub seq: u64,                                   // naik 1 per frame yang diproduksi Normalizer
    pub captured_at: Instant,                       // untuk LatencyProbe
}

// speech/mod.rs
#[derive(Copy, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct SegmentId(pub u64);                      // naik monoton dari 1, ditetapkan VAD

pub enum TimestampQuality { Word, Approximate }

pub struct Token {
    pub text: Redacted<String>,                     // satu kata; tidak pernah kosong atau hanya spasi
    pub start_ms: u32,                              // relatif awal segmen
    pub end_ms: u32,                                // start_ms <= end_ms
}

pub struct Hypothesis {
    pub segment_id: SegmentId,
    pub revision: u32,                              // naik monoton per segment_id
    pub is_final: bool,
    pub tokens: Vec<Token>,
    pub timestamp_quality: TimestampQuality,
}
```

`Redacted<T>` mengimplementasikan `Debug` dan `Display` sebagai `"<redacted>"`, dan hanya mengekspos isi lewat `.expose()`. `Reconciler` memfilter token berteks kosong sebelum diff.

### Output Reconciler

```rust
pub struct WordKey { pub segment_id: SegmentId, pub index: u32 }   // order_key, Ord = (segment_id, index)

pub enum WordOp { Add, Replace, Commit, Remove }

pub struct WordEvent {
    pub op: WordOp,
    pub key: WordKey,
    pub text: Option<Redacted<String>>,             // Some untuk Add, Replace, Commit; None untuk Remove
    pub start_ms: u32,
    pub end_ms: u32,
    pub revision: u32,                              // revision hypothesis penyebab
    pub timestamp_quality: TimestampQuality,
}
```

### Subtitle Event Schema

Satu skema untuk semua output: Tauri Channel (overlay), WebSocket (OBS), fixture test, dan `Benchmark_Harness` (menghitung revisi per segmen). Sumber kebenaran adalah tipe Rust di `events/schema.rs`; `types/subtitle-event.ts` dihasilkan oleh `ts-rs`. Golden JSON di `tests/fixtures/subtitle-events/` dibaca oleh test Rust dan Vitest agar kedua sisi tidak menyimpang.

```rust
#[derive(Serialize, Deserialize, TS, PartialEq, Debug)]
pub struct SubtitleEnvelope {
    pub v: u8,                      // versi skema, saat ini 1
    pub seq: u64,                   // naik 1 per envelope dalam satu sesi, mulai dari 1
    pub session_id: String,         // UUID v4 per sesi
    pub t_ms: u64,                  // ms sejak sesi mulai (monotonic Rust)
    #[serde(flatten)]
    pub payload: SubtitlePayload,
}

#[derive(Serialize, Deserialize, TS, PartialEq, Debug)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum SubtitlePayload {
    SessionStarted { config: RenderConfig },
    Word(WordPayload),
    Snapshot { words: Vec<SnapshotWord> },
    SessionStopped { reason: StopReason },          // User | Error
    Error(ErrorPayload),
}

pub struct WordPayload {
    pub op: WordOp,                                 // "add" | "replace" | "commit" | "remove"
    pub segment_id: u64,
    pub index: u32,
    pub text: Option<String>,                       // absen pada "remove"
    pub start_ms: u32,
    pub end_ms: u32,
    pub revision: u32,
    pub timestamp_quality: TimestampQualityWire,    // "word" | "approximate"
}

pub struct SnapshotWord {
    pub segment_id: u64,
    pub index: u32,
    pub text: String,
    pub state: WordState,                           // "tentative" | "committed"
    pub age_ms: u32,                                // umur sejak Commit (committed) atau sejak Add (tentative)
}

pub struct ErrorPayload {
    pub component: String,                          // "audio" | "vad" | "speech" | "server" | "overlay"
    pub code: String,                               // mis. "PermissionDenied", "PortInUse"
    pub message: String,                            // tidak pernah memuat isi ucapan
    pub hint: String,                               // tindakan perbaikan (Requirement 14.1)
    pub fatal: bool,
}

pub struct RenderConfig {                           // berasal dari presets/default.json
    pub enter_ms: u32,                              // 150
    pub crossfade_ms: u32,                          // 100
    pub exit_ms: u32,                               // 300
    pub display_ms: u32,                            // 6000, dihitung sejak Commit
    pub tentative_opacity: f32,                     // 0.7
    pub committed_opacity: f32,                     // 1.0
    pub max_words: u32,                             // 200
    pub max_width_px: u32,
    pub max_height_px: u32,
    pub font_family: String,
    pub font_size_px: u32,
    pub line_height: f32,
}
```

Contoh envelope di kabel:

```json
{"v":1,"seq":7,"session_id":"2f0c8c1e-6f58-4a52-9c1b-0b7f5b1d9a11","t_ms":5230,
 "type":"word","op":"replace","segment_id":3,"index":2,
 "text":"production","start_ms":640,"end_ms":1010,"revision":4,"timestamp_quality":"word"}
```

Aturan protokol:

1. `seq` naik tepat 1 per envelope. Envelope `snapshot` membawa `seq` sama dengan `seq` envelope terakhir yang sudah tercermin di dalamnya.
2. Klien baru menerima: `session_started`, lalu `snapshot`, lalu hanya envelope dengan `seq` lebih besar dari `snapshot.seq`. Hub mengambil snapshot dan melakukan `subscribe` di bawah satu lock sehingga tidak ada celah atau duplikat (Requirement 12.5).
3. Klien mengabaikan `type` yang tidak dikenal. Klien menampilkan error "versi skema tidak didukung" jika `v` lebih besar dari 1.
4. Konsumer menyisipkan kata berdasarkan `(segment_id, index)`, tidak berdasarkan urutan kedatangan (D8).
5. `snapshot` hanya memuat kata yang belum kedaluwarsa. `age_ms` memungkinkan klien baru menghitung sisa umur tanpa berbagi clock.
6. `message` dan `hint` pada `error` tidak boleh memuat teks ucapan. Dijaga oleh property 14.

## Reconciliation Algorithm

Reconciler (Requirement 9) mengubah urutan `Hypothesis` (partial dan final, bisa datang tidak berurutan antar segmen) menjadi aliran `WordEvent` yang stabil. Lokasi: `src-tauri/src/speech/reconciler.rs`. Tidak bergantung pada `whisper.rs`, `sherpa.rs`, atau renderer (Requirement 5.4).

### Antarmuka

```rust
pub struct ReconcilerConfig {
    pub stable_n: usize,              // 2   (Requirement 9.2)
    pub max_missing_revisions: u8,    // 2   (Requirement 9.7, D9)
}

pub struct Reconciler { /* BTreeMap<SegmentId, SegmentState> */ }

impl Reconciler {
    pub fn new(cfg: ReconcilerConfig) -> Self;
    pub fn ingest(&mut self, h: Hypothesis) -> Vec<WordEvent>;
    pub fn abort_segment(&mut self, id: SegmentId) -> Vec<WordEvent>;   // InferenceFailed atau stop sesi
    pub fn reset(&mut self);                                            // sesi baru (Requirement 14.3)
}
```

### State per segmen

```rust
struct SegmentState {
    last_revision: Option<u32>,
    finalized: bool,                       // tombstone setelah final; slot dibuang (hemat memori, privasi)
    slots: Vec<Slot>,                      // slot[i] = kata pada indeks i
    history: VecDeque<Vec<Key>>,           // key hypothesis partial terakhir, panjang maks stable_n
    stable_len: usize,                     // jumlah slot awal yang terkunci; tidak pernah turun
}

struct Slot {
    key: Key,                              // norm_key(text), dipakai untuk membandingkan
    text: String,                          // teks yang sedang ditampilkan
    start_ms: u32, end_ms: u32,
    missing: u8,                           // jumlah revision berturut-turut kata ini absen
}
```

`norm_key(text)`: `to_lowercase()` Unicode, lalu buang karakter non-alfanumerik di **awal dan akhir** saja. Karakter di tengah dipertahankan agar istilah teknis tidak rusak: `"Next.js,"` menjadi `"next.js"`, `"CI/CD"` menjadi `"ci/cd"`, `"deploy"` tetap `"deploy"`.

### Algoritma `ingest`

```rust
fn ingest(&mut self, h: Hypothesis) -> Vec<WordEvent> {
    let seg = self.segments.entry(h.segment_id).or_default();
    if seg.finalized { return vec![]; }                                   // 9.6
    if matches!(seg.last_revision, Some(r) if h.revision <= r) { return vec![]; }  // 9.5
    seg.last_revision = Some(h.revision);

    let tokens: Vec<&Token> = h.tokens.iter().filter(|t| !t.is_blank()).collect();
    let keys: Vec<Key> = tokens.iter().map(|t| norm_key(t.text.expose())).collect();
    let mut out = Vec::new();
    if h.is_final { apply_final(seg, &tokens, &keys, &h, &mut out) }
    else          { apply_partial(seg, &tokens, &keys, &h, &mut out) }
    out
}
```

**`apply_partial`** (Requirement 9.1, 9.2, 9.7):

```rust
fn apply_partial(seg, tokens, keys, h, out) {
    let n = max(seg.slots.len(), tokens.len());
    for i in seg.stable_len..n {                     // indeks < stable_len dilewati: terkunci
        match (seg.slots.get_mut(i), tokens.get(i)) {
            (None, Some(t)) => { seg.slots.push(Slot::from(t, keys[i])); emit(Add, i) }
            (Some(s), Some(t)) => {
                s.missing = 0;
                if s.key != keys[i] { s.set(t, keys[i]); emit(Replace, i) }
                else { s.start_ms = t.start_ms; s.end_ms = t.end_ms }       // senyap: tanpa event
            }
            (Some(s), None) => s.missing += 1,
            (None, None) => unreachable!(),
        }
    }
    // Hapus ekor yang absen lebih dari max_missing_revisions, dari indeks tertinggi (D9)
    while matches!(seg.slots.last(), Some(s) if s.missing > cfg.max_missing_revisions) {
        let i = seg.slots.len() - 1; seg.slots.pop(); emit(Remove, i)
    }
    // Perbarui Stable_Prefix SETELAH diff, memakai key hypothesis ini
    seg.history.push_back(keys.to_vec());
    if seg.history.len() > cfg.stable_n { seg.history.pop_front(); }
    if seg.history.len() == cfg.stable_n {
        seg.stable_len = max(seg.stable_len, lcp_all(&seg.history)).min(seg.slots.len());
    }
}
```

Mengapa ekor yang absen bisa dihapus dengan `pop` dari belakang: slot di indeks `i` absen berarti `i >= tokens.len()`, sehingga semua slot setelahnya juga absen. Penghitung `missing` pada indeks lebih tinggi selalu lebih besar atau sama, jadi slot yang melewati batas selalu membentuk sufiks yang kontigu.

**`apply_final`** (Requirement 9.3, 9.4):

```rust
fn apply_final(seg, tokens, keys, h, out) {
    for i in 0..tokens.len() {                       // indeks naik
        match seg.slots.get(i) {
            None => emit(Add, i),
            Some(s) if s.key != keys[i] => emit(Replace, i),
            Some(_) => {}
        }
        emit(Commit, i)                              // selalu membawa teks final
    }
    for i in (tokens.len()..seg.slots.len()).rev() { emit(Remove, i) }   // final lebih pendek
    seg.finalized = true; seg.slots.clear(); seg.history.clear();
}
```

Kunci stabil tidak membatasi final: final adalah otoritas terakhir dan dapat meng-Replace kata di dalam Stable_Prefix (kata tersebut masih Tentative_Word sampai Commit).

**`abort_segment`:** untuk segmen yang tidak akan mendapat final (`InferenceFailed`, atau sesi dihentikan). Slot dengan `missing > 0` di-`Remove`, sisanya di-`Commit` dengan teks saat ini, lalu segmen ditandai `finalized`. Alasan: pengguna sudah melihat kata itu; membiarkannya tentative selamanya (opacity 0,7, tidak pernah kedaluwarsa) lebih buruk daripada meng-commit-nya.

### Contoh jalan: "Deploy ke production sekarang."

| # | Masukan (keys) | Event | stable_len sesudah | Catatan |
|---|---|---|---|---|
| 1 | r1 partial `[deploy, ke]` | Add 0 `deploy`, Add 1 `ke` | 0 | history baru satu entri |
| 2 | r2 partial `[deploy, ke, produksi]` | Add 2 `produksi` | 2 | LCP(r1, r2) = 2, kata 0 dan 1 terkunci |
| 3 | r3 partial `[deploy, ke, production, sekarang]` | Replace 2 `production`, Add 3 `sekarang` | 2 | LCP(r2, r3) = 2; indeks 2 tidak terkunci, boleh berubah |
| 4 | r4 partial `[deploy, ke, production]` | (tidak ada) | 3 | indeks 3 `missing = 1`, dipertahankan (9.7); LCP(r3, r4) = 3 |
| 5 | r2 partial lagi (revision lebih kecil) | (tidak ada) | 3 | dibuang (9.5) |
| 6 | r5 final `[Deploy, ke, production, sekarang.]` | Commit 0 `Deploy`, Commit 1 `ke`, Commit 2 `production`, Commit 3 `sekarang.` | n/a | Kunci sama, tanpa Replace; Commit membawa teks final berkapitalisasi |
| 7 | r6 partial untuk segmen sama | (tidak ada) | n/a | segmen sudah final (9.6) |

### Antar segmen (Requirement 9.8, 9.9)

Reconciler menyimpan `SegmentState` terpisah per `segment_id` di `BTreeMap`, sehingga hypothesis dari segmen berbeda tidak saling memengaruhi. Event segmen lama yang terlambat (final segmen 3 setelah partial segmen 4) dipancarkan saat tiba dengan `WordKey` miliknya; konsumer menempatkannya di posisi `(3, index)` (D8). Tidak ada event untuk segmen 4 yang berubah karenanya.

### Invarian

| ID | Invarian | Property |
|---|---|---|
| I1 | Setelah event `Commit` untuk `WordKey` k, tidak ada event lain dengan kunci k | P3 |
| I2 | Event pada `index < stable_len` tidak pernah `Replace` atau `Remove` sebelum final | P3 |
| I3 | Menerapkan semua event ke `DisplayModel` kosong menghasilkan kata sama dengan hypothesis terakhir yang diterima; setelah final, sama persis dan semua committed | P4 |
| I4 | Hypothesis stale (revision tidak naik atau segmen sudah final) tidak mengubah state dan tidak menghasilkan event | P2 |
| I5 | Fungsi murni: masukan sama, keluaran sama | P1 |

Kompleksitas: `O(n)` per hypothesis, `n` = jumlah token. Memori: `O(token aktif)` per segmen terbuka, plus satu `SegmentId` tombstone per segmen final.

Keterbatasan yang diterima PoC: diff bersifat posisional di wilayah tidak terkunci. Jika engine menyisipkan satu kata di awal wilayah tidak terkunci, seluruh ekor menghasilkan `Replace` berantai. Ini dibatasi oleh Stable_Prefix dan dicatat sebagai metrik "revisi per kata" pada benchmark (Requirement 8.4).

## Components and Interfaces

### Audio (`src-tauri/src/audio`)

```rust
pub trait AudioSource: Send {
    fn kind(&self) -> SourceKind;                                        // Mic | System
    fn start(&mut self, out: RawProducer) -> Result<DeviceFormat, AudioError>;
    fn stop(&mut self);                                                  // melepas resource < 1 s (1.5)
}
pub struct DeviceFormat { pub sample_rate: u32, pub channels: u16 }

pub enum AudioError {
    PermissionDenied { permission: Permission },     // ScreenRecording | AudioCapture | Microphone
    NoInputDevice,
    DeviceLost,
    Unsupported { macos: String },
    Backend { source: String },
}

pub struct FrameRing { /* ArrayQueue<AudioFrame>; force_push; dropped_frames: AtomicU64 */ }
impl FrameRing { pub fn push(&self, f: AudioFrame); pub fn pop(&self) -> Option<AudioFrame>; pub fn dropped_frames(&self) -> u64; }

pub struct Normalizer { /* rubato resampler, downmixer */ }
impl Normalizer {
    pub fn new(fmt: DeviceFormat) -> Self;
    pub fn reconfigure(&mut self, fmt: DeviceFormat);                    // 3.2
    pub fn process(&mut self, interleaved: &[f32], out: &mut Vec<AudioFrame>);
}

pub fn select_loopback_backend(macos: MacosVersion) -> Result<LoopbackBackend, AudioError>;
// >= 14.2 -> ProcessTaps ; >= 13.0 -> ScreenCaptureKit ; selain itu Unsupported
```

Callback audio hanya menyalin buffer OS ke `RawBlock` berukuran tetap dan memanggil `force_push`; downmix dan resample terjadi di thread Normalizer (Requirement 3.5).

### VAD (`src-tauri/src/vad`)

```rust
pub trait SpeechProbability { fn probability(&mut self, f: &AudioFrame) -> Result<f32, VadError>; }  // SileroModel atau stub

pub struct VadConfig { pub start_threshold: f32 /*0.5*/, pub end_threshold: f32 /*0.35*/,
                       pub start_frames: u32 /*3 = ceil(96/32)*/, pub end_frames: u32 /*16 = ceil(500/32)*/,
                       pub preroll_frames: u32 /*7 = ceil(200/32)*/, pub max_frames: u32 /*937 = floor(30000/32)*/ }

pub enum SegmentMsg { Begin { id: SegmentId }, Frame { id: SegmentId, frame: AudioFrame }, End { id: SegmentId, forced: bool } }

pub struct Segmenter { /* state machine murni */ }
impl Segmenter {
    pub fn new(cfg: VadConfig) -> Self;
    pub fn push(&mut self, frame: AudioFrame, prob: f32, out: &mut Vec<SegmentMsg>);
    pub fn flush(&mut self, out: &mut Vec<SegmentMsg>);                  // akhir sesi: tutup segmen terbuka
}
```

Aturan state machine:

1. **Idle:** simpan frame ke ring riwayat 16 frame. Hitung run berturut-turut `prob >= start_threshold`; `prob < start_threshold` mereset run. Saat run mencapai `start_frames`, buka segmen: `Begin`, lalu kirim `preroll_frames` frame sebelum frame pertama run (jika tersedia), lalu frame run.
2. **Open:** kirim setiap frame. Hitung run berturut-turut `prob < end_threshold`; frame dengan `prob >= end_threshold` mereset run (histeresis antara 0,35 dan 0,5). Saat run mencapai `end_frames`, kirim `End{forced:false}`.
3. **Forced split:** saat jumlah frame segmen mencapai `max_frames`, kirim `End{forced:true}`, lalu segera `Begin` segmen baru berisi frame berikutnya tanpa preroll dan tanpa membuang frame. Penghitung silence dibawa ke segmen baru (D13).
4. Urutan seluruhnya hanya keheningan atau di bawah ambang tidak pernah mencapai langkah 1 (Requirement 4.6).

### Speech (`src-tauri/src/speech`)

```rust
pub trait SpeechEngine: Send {
    fn name(&self) -> &'static str;
    fn begin_segment(&mut self, id: SegmentId) -> Result<(), SpeechError>;
    /// Mengembalikan 0 atau 1 hypothesis partial. Aturan penjadwalan partial milik backend (Whisper: tiap 500 ms audio).
    fn push_frame(&mut self, id: SegmentId, f: &AudioFrame) -> Result<Option<Hypothesis>, SpeechError>;
    /// Tepat satu hypothesis final; revision lebih besar dari semua partial segmen ini.
    fn end_segment(&mut self, id: SegmentId) -> Result<Hypothesis, SpeechError>;
    fn abort_segment(&mut self, id: SegmentId);
}

pub enum EngineKind { Whisper, Sherpa }
pub struct EngineConfig { pub kind: EngineKind, pub model_path: PathBuf, pub language: String /*"id"*/, pub partial_interval_ms: u32 /*500*/ }
pub fn create_engine(cfg: &EngineConfig) -> Result<Box<dyn SpeechEngine>, SpeechError>;

pub enum SpeechError { ModelLoadFailed { path: PathBuf, reason: String }, InferenceFailed { segment_id: SegmentId, reason: String } }
```

`SpeechWorker` memiliki engine pada satu thread, memproses `SegmentMsg` berurutan, dan mengirim `Hypothesis` ke channel Reconciler. `InferenceFailed` menghasilkan `Error{speech, InferenceFailed, fatal=false}` dan `abort_segment` pada Reconciler; segmen berikutnya tetap diproses (Requirement 5.6).

`WhisperBackend`: menjalankan ulang inferensi pada audio terakumulasi segmen setiap `partial_interval_ms` audio (dihitung dari jumlah sampel, bukan wall-clock, agar dapat diuji). Token subword dikelompokkan menjadi kata pada batas spasi awal. Risiko: biaya inferensi tumbuh linear dengan panjang segmen (hingga 30 detik); `SpeechWorker` melakukan coalescing sehingga partial melambat, tetapi tidak menumpuk.

`SherpaBackend`: jika model mendukung streaming, partial inkremental per frame; jika tidak (D12), perilaku sama dengan Whisper. `map_token_timestamps(tokens) -> (Vec<Token>, TimestampQuality)` mengisi `Approximate` bila model hanya memiliki timestamp tingkat token (Requirement 7.4).

### EventHub dan Server (`src-tauri/src/events`, `server`)

```rust
pub struct EventHub { /* Mutex<{ seq, SnapshotStore }>, broadcast::Sender<Arc<SubtitleEnvelope>> */ }
impl EventHub {
    pub fn publish(&self, p: SubtitlePayload);                           // beri seq, perbarui snapshot, broadcast; satu lock
    pub fn subscribe(&self) -> (SubtitleEnvelope /*snapshot*/, broadcast::Receiver<Arc<SubtitleEnvelope>>);  // atomik
}
pub struct SnapshotStore { /* BTreeMap<WordKey, SnapshotEntry> */ }
impl SnapshotStore { pub fn apply(&mut self, w: &WordPayload, t_ms: u64); pub fn snapshot(&mut self, now_ms: u64, cfg: &RenderConfig) -> Vec<SnapshotWord>; }
```

`SnapshotStore.snapshot` membuang kata yang `age_ms` sejak Commit melebihi `display_ms + exit_ms`, lalu menerapkan batas `max_words`, memakai `RenderConfig` yang sama dengan renderer sehingga satu sumber nilai.

Server (Axum):

| Route | Perilaku |
|---|---|
| `GET /` | Halaman `obs.html` dari aset yang di-embed |
| `GET /ws` | Upgrade WebSocket. Periksa `Origin` dan `Host` (D11). Kirim `session_started`, `snapshot`, lalu stream. Pada `Lagged`, kirim snapshot baru |

Bind hanya `127.0.0.1:{port}` (default 8787). `TcpListener::bind` yang gagal dengan `AddrInUse` menjadi `ServerError::PortInUse{port}`; `start_session` dibatalkan dan tidak ada thread audio yang dimulai (Requirement 12.6).

### Overlay (`src-tauri/src/overlay/window.rs`)

Jendela label `overlay`: `transparent`, tanpa dekorasi, `always_on_top`, `skip_taskbar`, tanpa shadow, `focus: false`, `visible_on_all_workspaces`, dan `set_ignore_cursor_events(true)`. Dibuat saat sesi mulai dan ditutup saat sesi berhenti (teks hilang bersama webview, Requirement 11.4). `--no-overlay` melewati pembuatan jendela. Webview menerima event lewat `tauri::ipc::Channel<SubtitleEnvelope>` dari command `subscribe_events`, yang mengirim `snapshot` lebih dulu. Risiko: overlay di atas aplikasi fullscreen memerlukan collection behavior NSWindow tambahan; diverifikasi manual pada Task 13.

### Renderer (`src/renderer`)

```ts
export interface Clock { now(): number }                   // ms; produksi: performance.now
export interface TextMeasurer { width(text: string, font: string): number }

export interface RenderWord {
  id: string;                                              // `${segment_id}:${index}`
  text: string; x: number; y: number;                      // target layout (px)
  opacity: number; scale: number;
  phase: "entering" | "tentative" | "committed" | "exiting";
  crossfadeFrom?: { text: string; progress: number };      // 0..1
}
export interface RenderFrame { t: number; words: RenderWord[]; scrollY: number }

export class AnimationEngine {
  constructor(o: { clock: Clock; measurer: TextMeasurer; config: RenderConfig; warn?: (m: string) => void });
  apply(ev: WordPayload): void;                            // add | replace | commit | remove
  applySnapshot(words: SnapshotWord[]): void;
  tick(): { frame: RenderFrame; nextWakeMs: number | null };   // null = diam, tidak perlu rAF
  reset(): void;
}

export interface SubtitleSource { subscribe(on: (e: SubtitleEnvelope) => void): () => void }
// TauriChannelSource, WebSocketSource
```

Perilaku engine:

1. `Add`: kata `entering`, opacity 0 menuju `tentative_opacity` dan scale 0,9 menuju 1,0 selama `enter_ms` (150).
2. `Replace`: `crossfadeFrom` dari teks lama ke baru selama `crossfade_ms` (100). Posisi kata lain dihitung ulang hanya bila lebar berubah.
3. `Commit`: opacity menuju `committed_opacity`; mencatat `committedAt = clock.now()`. Teks diganti dengan teks `Commit` bila berbeda (hanya kapitalisasi atau tanda baca).
4. `Remove`: fase `exiting` selama `exit_ms` lalu dihapus.
5. Setelah `display_ms` (6000) sejak `committedAt`: fase `exiting` selama `exit_ms` (300), lalu dihapus.
6. Layout: kata diurutkan berdasarkan `(segment_id, index)`, word-wrap pada `max_width_px`, kata yang lebih lebar dari `max_width_px` menempati baris sendiri. `scrollY` menggulung baris lama saat tinggi melebihi `max_height_px`.
7. Event untuk id yang tidak ada: `warn(...)` dan abaikan (Requirement 10.8). Kata `committed` tertua dihapus bila total melebihi `max_words` (Requirement 10.9).
8. `tick()` murni terhadap `clock.now()`: tidak memanggil `Date.now` atau `performance.now` langsung.

`CaptionView` (React) merender daftar `RenderWord` ber-key `id`. Setiap frame, loop rAF menulis `--ok-opacity` dan `--ok-scale` langsung ke elemen lewat ref (tanpa re-render React per frame). Motion dipakai untuk perpindahan `x`, `y`, dan `scrollY` (spring) agar reflow terasa halus. Loop berhenti ketika `nextWakeMs === null` dan dijadwalkan ulang oleh `setTimeout(nextWakeMs)` atau event berikutnya. Latar belakang `body` dan `#root` adalah `transparent` (Requirement 12.4).

### Commands (`src-tauri/src/commands`)

| Command | Efek |
|---|---|
| `start_session(opts)` | Bangun pipeline; mulai Local_Server dulu, gagal berarti batal; lalu overlay, engine, capture. Mengembalikan `session_id` |
| `stop_session()` | Hentikan capture, `abort_segment` untuk segmen terbuka, publish `session_stopped`, hentikan server dan overlay, buang semua buffer |
| `subscribe_events(channel)` | Daftarkan Tauri `Channel` ke `EventHub` dengan snapshot awal |

Flag CLI: `--source mic|system`, `--engine whisper|sherpa`, `--model <path>`, `--port <n>`, `--no-overlay`.

### Metrics (`src-tauri/src/metrics.rs`)

```rust
pub struct LatencyProbe { /* ring 1024 sampel, Clock disuntikkan */ }
impl LatencyProbe {
    pub fn mark_segment_start(&self, id: SegmentId, captured_at: Instant);
    pub fn mark_first_word_dispatched(&self, id: SegmentId, now: Instant);   // sekali per segmen (D10)
    pub fn samples(&self) -> Vec<Duration>;
}
```

## Error Handling

`AppError` membungkus `AudioError`, `VadError`, `SpeechError`, `ServerError`, `OverlayError`. `error.rs` memetakan setiap varian ke `ErrorPayload{component, code, message, hint, fatal}` (Requirement 14.1). Pesan tidak pernah menyertakan isi ucapan.

| Kondisi | Code | Fatal | Tindakan sistem | Hint kepada pengguna |
|---|---|---|---|---|
| Izin Screen Recording atau Audio Capture belum ada | `PermissionDenied` | ya | Sesi tidak dimulai | "Buka System Settings > Privacy & Security > Screen & System Audio Recording, aktifkan OpenKinetic, lalu mulai ulang" |
| Izin Microphone belum ada | `PermissionDenied` | ya | Sesi tidak dimulai | "Aktifkan Microphone untuk OpenKinetic di Privacy & Security" |
| Tidak ada perangkat input | `NoInputDevice` | ya | Sesi tidak dimulai | "Hubungkan mikrofon atau pilih System audio" |
| Perangkat terputus | `DeviceLost` | ya | Stop teratur, buang buffer | "Hubungkan kembali perangkat lalu mulai sesi baru" |
| macOS di bawah 13 | `Unsupported` | ya | Sesi tidak dimulai | "Perbarui ke macOS 13 atau lebih baru" |
| Model tidak ada atau gagal dimuat | `ModelLoadFailed` (memuat path) | ya | Sesi tidak dimulai | "Letakkan model di path tersebut, lihat docs/setup-models.md" |
| Inferensi gagal untuk satu segmen | `InferenceFailed` | tidak | `abort_segment`, lanjut segmen berikutnya | "Segmen dilewati; periksa model jika berulang" |
| Port dipakai | `PortInUse` (memuat nomor port) | ya | Sesi tidak dimulai | "Ubah `--port` atau tutup aplikasi yang memakai port itu" |
| Channel VAD ke speech penuh | `Overloaded` | tidak | Frame dibuang, counter naik | "Gunakan model lebih kecil" |
| `Origin` WebSocket tidak diizinkan | (tidak ada pesan ke pengguna) | tidak | Tolak koneksi, log tanpa isi ucapan | n/a |

Error fatal: `stop_session` teratur (Requirement 14.2), urutan: hentikan capture, `abort_segment`, publish `error` lalu `session_stopped{reason: Error}`, buang buffer. Sesi baru membuat `Reconciler`, `Segmenter`, `FrameRing`, dan `AnimationEngine.reset()` baru, sehingga tidak ada state sisa (Requirement 14.3).

## Privacy

1. Tidak ada crate HTTP client; `connect-src` CSP webview dibatasi `'self' ws://127.0.0.1:* http://127.0.0.1:*` (Requirement 13.1).
2. Tidak ada kode yang menulis audio atau teks ke disk. Test memantau direktori sementara dan direktori kerja selama sesi (Requirement 13.2).
3. `Redacted<T>` pada semua teks ucapan di Rust. `tracing` tidak pernah menerima `.expose()`. Pada sisi TS, `console.*` tidak dipanggil dengan `text`; lint rule `no-restricted-syntax` melarang pemanggilan `console` di `src/renderer` (Requirement 13.4).
4. `stop_session` memanggil `reset()` pada setiap komponen berstate; `Reconciler` membuang slot setelah final.
5. Origin check pada WebSocket (D11).

## Correctness Properties

*A property is a characteristic or behavior that should hold true across all valid executions of a system-essentially, a formal statement about what the system should do. Properties serve as the bridge between human-readable specifications and machine-verifiable correctness guarantees.*

**Property Reflection.** Dari prework, 9.2 dan 9.4 digabung menjadi P3 (kata terkunci tidak berubah) karena keduanya adalah invarian "tidak ada event setelah kunci". 9.5 dan 9.6 digabung menjadi P2. 9.8 dan 9.9 digabung menjadi P6. 3.3 dan 3.4 digabung menjadi P8. 4.2 sampai 4.6 digabung menjadi P10. 13.3 dan 14.3 digabung menjadi P15. 3.1 dan 3.2 digabung menjadi P9. Kriteria klasifikasi INTEGRATION, SMOKE, dan EXAMPLE pada prework diuji dengan unit atau integration test, bukan property.

### Property 1: Reconciler deterministik

*For any* urutan `Hypothesis` yang valid, dua instance `Reconciler` baru yang menerima urutan itu menghasilkan urutan `WordEvent` yang sama persis.

**Validates: Requirements 9.10**

### Property 2: Hypothesis stale tidak berpengaruh

*For any* state `Reconciler` dan *any* hypothesis dengan revision kurang dari atau sama dengan revision terakhir untuk segmennya, atau untuk segmen yang sudah final, `ingest` mengembalikan daftar kosong dan state tidak berubah.

**Validates: Requirements 9.5, 9.6**

### Property 3: Kata terkunci dan kata committed tidak berubah

*For any* urutan hypothesis, setelah sebuah `WordKey` di-`Commit`, tidak ada event lain dengan kunci itu; dan sebelum final, tidak ada `Replace` atau `Remove` pada indeks di bawah `stable_len` yang dihitung model referensi (LCP dari `stable_n` partial terakhir yang diterima).

**Validates: Requirements 9.2, 9.4**

### Property 4: Konvergensi ke hypothesis final

*For any* urutan partial yang diikuti hypothesis final F, menerapkan seluruh `WordEvent` ke `DisplayModel` kosong menghasilkan kata yang teksnya sama dengan token F, urut menurut indeks, dan semuanya berstatus committed. Sebelum final, tampilan sama dengan token hypothesis terakhir kecuali sufiks yang ditahan (absen paling banyak 2 revision).

**Validates: Requirements 9.1, 9.3**

### Property 5: Diff minimal

*For any* state dan *any* partial yang kunci tokennya sama dengan `Slot` saat ini di setiap posisi tidak terkunci, `ingest` menghasilkan nol event; dan untuk partial apa pun, jumlah event `Add` dan `Replace` tidak melebihi jumlah posisi tidak terkunci yang kuncinya berbeda.

**Validates: Requirements 9.1**

### Property 6: Penahanan kata tentative yang absen

*For any* kata tentative di luar Stable_Prefix dan *any* `n` partial berturut-turut yang tidak memuatnya, kata itu masih ada setelah `n <= 2` revision dan dihapus (`Remove`) pada revision absen ke-3; kemunculannya kembali mereset hitungan.

**Validates: Requirements 9.7**

### Property 7: Urutan dan isolasi antar segmen

*For any* interleaving hypothesis dari beberapa segmen (termasuk final segmen lama yang tiba setelah partial segmen baru), `DisplayModel` yang diurutkan menurut `(segment_id, index)` selalu menempatkan seluruh kata segmen lebih kecil sebelum segmen lebih besar, dan kata committed segmen lain tidak berubah oleh event suatu segmen.

**Validates: Requirements 9.8, 9.9**

### Property 8: Ring buffer membuang yang tertua

*For any* urutan push dan pop pada `FrameRing` berkapasitas C, isi ring sama dengan model referensi `VecDeque` berkapasitas C yang membuang elemen terdepan saat penuh, dan `dropped_frames` sama dengan jumlah elemen yang dibuang model.

**Validates: Requirements 3.3, 3.4**

### Property 9: Normalizer menghasilkan format tetap

*For any* sample rate (8 kHz sampai 192 kHz), jumlah kanal (1 sampai 8), dan urutan blok masukan termasuk perubahan sample rate di tengah aliran, setiap `AudioFrame` keluaran berisi tepat 512 sampel pada 16 kHz, dan jumlah sampel keluaran kumulatif berbeda paling banyak satu frame dari `total_masukan_per_kanal * 16000 / rate` (dihitung per segmen rate).

**Validates: Requirements 3.1, 3.2**

### Property 10: Segmenter mematuhi aturan VAD

*For any* urutan probabilitas per frame, `Segmenter` menghasilkan segmen yang: tidak saling tumpang tindih, tidak dibuka sebelum 3 frame berturut-turut dengan `prob >= 0,5`, ditutup (tanpa paksaan) hanya setelah 16 frame berturut-turut `prob < 0,35`, tidak pernah lebih dari 937 frame, menyertakan preroll 7 frame bila riwayat tersedia, dan tidak ada segmen sama sekali bila semua probabilitas di bawah 0,5. Pada forced split, gabungan frame segmen berurutan sama dengan frame masukan kontigu tanpa celah atau duplikat.

**Validates: Requirements 4.2, 4.3, 4.4, 4.5, 4.6**

### Property 11: Kontrak SpeechEngine

*For any* urutan `begin_segment`, `push_frame`, `end_segment` pada engine yang sah, setiap hypothesis memiliki `segment_id` yang cocok, `revision` naik monoton per segmen, token berstempel `start_ms <= end_ms` dengan `start_ms` tidak menurun, tepat satu hypothesis final per segmen, dan tidak ada partial setelah final.

**Validates: Requirements 5.2, 5.3, 6.3, 7.3**

### Property 12: Animation Engine menghapus kata kedaluwarsa dan membatasi jumlah

*For any* urutan `WordPayload` dan waktu `Clock` yang tidak menurun, setiap kata `committed` hilang dari `RenderFrame` pada waktu `>= committedAt + display_ms + exit_ms`, jumlah kata pada frame tidak pernah melebihi `max_words` (yang dihapus adalah kata committed tertua), dan event untuk id yang tidak ada tidak mengubah state.

**Validates: Requirements 10.4, 10.8, 10.9**

### Property 13: Layout menghormati lebar dan urutan

*For any* daftar kata, lebar `max_width_px`, dan `TextMeasurer` deterministik, tidak ada baris yang lebih lebar dari `max_width_px` kecuali baris berisi satu kata tunggal yang memang lebih lebar, dan urutan kata pada frame sama dengan urutan `(segment_id, index)`.

**Validates: Requirements 10.5**

### Property 14: Animation Engine deterministik terhadap clock

*For any* urutan event dan urutan waktu, dua `AnimationEngine` dengan `Clock` palsu identik menghasilkan `RenderFrame` yang sama.

**Validates: Requirements 10.7**

### Property 15: Round trip skema event

*For any* `SubtitleEnvelope` valid, serialisasi ke JSON lalu deserialisasi menghasilkan nilai yang sama; dan setiap golden fixture di `tests/fixtures/subtitle-events/` dapat di-parse oleh tipe Rust dan tipe TypeScript.

**Validates: Requirements 12.3**

### Property 16: Snapshot dan stream setara dengan stream penuh

*For any* urutan `WordPayload` dan titik gabung klien `k`, menerapkan `snapshot` pada waktu `k` lalu envelope dengan `seq` lebih besar menghasilkan kumpulan kata aktif yang sama dengan klien yang menerapkan seluruh urutan dari awal (di antara kata yang belum kedaluwarsa).

**Validates: Requirements 12.5**

### Property 17: Reset menghasilkan state seperti baru

*For any* urutan hypothesis dan event yang diterapkan lalu diikuti `reset()` (atau stop dan start sesi), `Reconciler`, `Segmenter`, `SnapshotStore`, dan `AnimationEngine` berperilaku identik dengan instance baru pada masukan berikutnya.

**Validates: Requirements 13.3, 14.3**

### Property 18: Isi ucapan tidak pernah dicetak

*For any* string teks ucapan (termasuk Unicode dan karakter kontrol), keluaran `Debug` dan `Display` dari `Hypothesis`, `Token`, `WordEvent`, dan log `tracing` yang dihasilkan pipeline pada pemrosesan teks itu tidak memuat string tersebut.

**Validates: Requirements 13.4**

### Property 19: Setiap error memiliki komponen dan tindakan

*For any* varian `AppError`, `ErrorPayload` hasil pemetaan memiliki `component`, `message`, dan `hint` tidak kosong, dan `message` tidak memuat teks ucapan.

**Validates: Requirements 14.1**

### Property 20: Normalisasi benchmark idempoten

*For any* string, `normalize(normalize(s)) == normalize(s)`, `WER(s, s) == 0`, dan `CER(s, s) == 0`.

**Validates: Requirements 8.2**

## Testing Strategy

**Dual approach.** Property test untuk logika murni (P1 sampai P20), unit test untuk contoh konkret, integration test untuk OS dan jaringan.

| Lapisan | Alat | Cakupan |
|---|---|---|
| Rust property | `proptest`, minimal 100 iterasi per property | P1 sampai P11, P15 sampai P20 (sisi Rust) |
| TS property | `fast-check` (Vitest), minimal 100 iterasi | P12 sampai P16 (sisi TS) |
| Rust unit | `cargo test` | `select_loopback_backend` (1.2, 1.3), pemetaan error (1.4, 2.2), `NoInputDevice` (2.4), `DeviceLost` (2.3), `ModelLoadFailed` (5.5), `InferenceFailed` lalu lanjut (5.6), jadwal partial Whisper (6.2), `map_token_timestamps` (7.4), persentil dan revisi per segmen (8.3, 8.4), `PortInUse` (12.6), bind loopback (12.2), parser flag (11.5), `LatencyProbe` (15.3) |
| TS unit | Vitest + jsdom | Animasi masuk, crossfade, opacity commit (10.1 sampai 10.3), snapshot komponen (11.3), stop mengosongkan (11.4), CSS transparan (12.4) |
| Integration | `cargo test --test` | Server HTTP dan WebSocket (12.1, 12.7), loopback WS dua klien |
| Real hardware / model | `#[ignore]`, dijalankan manual | Capture sistem dan mic (1.1, 1.5, 2.1), timestamp kata Whisper (6.4), Sherpa (7.1, 7.2), click-through (11.2), fps (10.6) |
| Allocation | `assert_no_alloc` pada jalur callback | 3.5 |
| Smoke | skrip CI | Tanpa HTTP client crate dan CSP (13.1), tanpa penulisan file (13.2), label "belum terverifikasi" pada `docs/engineering-targets.md` (15.1) |

**Tag property:** `Feature: openkinetic-mvp, Property {n}: {judul}`. Setiap property test mengacu ke nomor property di dokumen ini.

**Generator utama:**

- `arb_hypothesis_stream`: beberapa segmen, revision acak (termasuk duplikat dan mundur), token dari kamus berisi kata Indonesia, istilah Inggris (`deploy`, `Next.js`, `CI/CD`), tanda baca di tepi, dan variasi kapitalisasi.
- `arb_prob_stream`: urutan probabilitas campuran: keheningan, ucapan pendek, ucapan kontinu lebih dari 937 frame, dan nilai tepat di ambang.
- `arb_audio_blocks`: sample rate dan kanal acak, dengan perubahan rate di tengah.

**Uji hardware:** Capture berbasis TCC pada `tauri dev` mengaitkan izin dengan terminal, bukan aplikasi. Verifikasi izin dilakukan pada build `.app` bertanda tangan ad-hoc; dicatat di `docs/permissions.md`.

## Design System dan UI Craft

Berlaku untuk seluruh permukaan UI: `CaptionView` (overlay dan OBS), `ControlPanel`, dan `src/components`. Sumber aturan: skill `agent-design-system` (struktur dan validator) dan skill `craft` (nilai dan Floor).

### Token dua lapis (`src/styles/tokens.css`)

- **Layer 1, primitives:** nilai mentah tanpa makna (mis. `--ink-1000`, `--sand-100`, `--accent-500` dalam OKLCH). Tidak pernah dirujuk langsung oleh komponen fitur.
- **Layer 2, semantic roles:** `--content-primary`, `--content-secondary`, `--surface-primary`, `--border-subtle`, `--caption-text`, `--caption-text-tentative`, `--caption-highlight`, `--caption-outline`. Pergantian tema hanya mengganti binding primitive di bawah `[data-theme="dark"]`.
- **Token motion:** `--ease-out: cubic-bezier(0.23, 1, 0.32, 1)`, `--dur-enter: 150ms`, `--dur-crossfade: 100ms`, `--dur-exit: 300ms` (sama dengan `RenderConfig`; preset JSON menimpa lewat CSS variable pada `CaptionView`).
- **Skala spasi:** 0, 2, 4, 8, 12, 16, 24, 32, 40, 48, 64.
- Overlay dan OBS memakai token **caption** saja. Latar `body` tetap `transparent` (Requirement 12.4); keterbacaan di atas latar apa pun dijaga oleh `--caption-outline` (text-shadow berlapis) dan opsional kotak latar dari preset, bukan oleh warna latar halaman.

### Component metadata (`*.meta.json`)

Setiap komponen di `src/components` dan `src/renderer/view` punya `*.meta.json` berisi `component`, `aliases`, `replaces`, `whenToUse`, `whenNotToUse`, `limits`, `example`. Komponen PoC: `Button` (`replaces: ["<button>"]`, `maxPrimaryPerView: 1`, `maxLabelChars: 24`), `Select` (`replaces: ["<select>"]`), `StatusPill`, `CaptionView` (`limits.maxActiveWords: 200`, selaras Requirement 10.9).

### Validator (`scripts/validate-ui.mjs`)

Disalin dari skill, dijalankan sebagai `npm run validate:ui` setelah setiap edit UI dan di CI. Memeriksa: hex mentah, nilai arbitrary Tailwind (`p-[13px]`), tag HTML yang tercantum di `replaces`, dan pelanggaran `limits` per view. Aturan tambahan proyek (skrip kecil di samping validator): larangan `transition: all`, larangan `ease-in` pada UI, dan setiap blok `:hover` harus berada di dalam `@media (hover: hover)`.

### Aturan Craft yang dikunci

| Aturan | Penerapan |
|---|---|
| Tidak ada literal warna atau font di luar blok token | validator |
| Hanya `transform` dan `opacity` dianimasikan; tidak pernah `scale(0)` | `caption.css`; kata masuk dari `scale(0.9)` (Requirement 10.1 via `RenderConfig`) |
| Jalur `prefers-reduced-motion` | kata hanya crossfade opacity, tanpa scale dan tanpa gerak `x`/`y`/`scrollY` (langsung ke posisi akhir); konten tetap terlihat bila animasi tidak berjalan |
| Gerak tidak menjadi satu-satunya sinyal | fase `tentative` dan `committed` juga dibedakan opacity statis (0,7 dan 1,0) |
| Fokus | `:focus-visible` ring instan pada kontrol; target sentuh dan klik minimal 24x24, 40px pada panel |
| Kontras | teks panel minimal 4,5:1; teks caption mengandalkan outline, tidak diukur terhadap latar dinamis |
| Press feedback | `scale(0.97)` 150 ms `--ease-out` pada `:not(:disabled):active` untuk `Button` |
| Tanpa slop | tanpa gradien ungu, glow, atau emoji sebagai ikon; label panel dalam huruf kecil kalimat (sentence case) |
| Copy panel | Bahasa Indonesia, istilah teknis Inggris tidak diterjemahkan (Global Constraints) |

### Verifikasi visual

Karena kualitas gerak tidak dapat dibuktikan oleh unit test, Task 12 dan 15 menyertakan checklist manual yang dicatat sebagai "Not verified" bila tidak dijalankan: render pada lebar 375, 768, 1280; mode gelap; hanya keyboard; reduced motion; zoom 200%; scrub animasi pada 10% kecepatan di panel Animations DevTools; picu event berulang untuk menguji interupsi.

## Build Order

Urutan sesuai permintaan: Audio Capture, STT, Animation Engine, Floating Overlay, OBS Browser Source (D4). Setiap Task menghasilkan deliverable yang dapat diuji sendiri. Langkah TDD rinci (test gagal, jalankan, implementasi, jalankan, commit) ditulis di `tasks.md`; di sini hanya Files, Interfaces, dan test yang mengunci Review Focus.

### Review Focus

Lima kondisi yang tersirat dari spec tetapi mudah terlewat, paling mungkin dahulu. Masing-masing dikunci oleh test pada Task pemiliknya.

1. **Partial berkedip.** Engine merevisi kata di tengah kalimat berulang kali; pengguna mengharapkan kata dalam Stable_Prefix tidak berubah. Test: `stable_prefix_never_changes` (Task 6, P3).
2. **Hypothesis terlambat atau tidak berurutan.** Final segmen lama tiba setelah partial segmen baru; urutan kata tetap benar. Test: `late_final_keeps_position_and_isolates_other_segments` (Task 6, P7).
3. **Izin macOS belum diberikan.** Pesan jelas menyebut izin, bukan keheningan. Test: `permission_denied_names_the_missing_permission` (Task 2 dan 3), `every_error_has_component_and_hint` (Task 16, P19).
4. **Ucapan campuran Indonesia dan Inggris.** Istilah teknis tidak rusak oleh normalisasi atau hilang di benchmark. Test: `norm_key_preserves_internal_punctuation` (Task 6), subset `mixed-id-en` pada dataset (Task 9).
5. **Ucapan kontinu lebih dari 30 detik.** Teks tetap mengalir tanpa kehilangan sampel di batas segmen. Test: `forced_split_conserves_every_frame` (Task 4, P10).

Tambahan yang diuji: perangkat berganti sample rate (Task 1, P9), perangkat terputus (Task 2), port 8787 dipakai (Task 14), klien OBS terhubung di tengah kalimat (Task 14, P16), kata tunggal lebih lebar dari area (Task 11, P13), final tanpa token (Task 6).

### Tahap 0: Fondasi

#### Task 0: Skeleton proyek dan skema event

**Files:**
- Create: `package.json`, `vite.config.ts`, `tsconfig.json`, `src-tauri/Cargo.toml`, `src-tauri/tauri.conf.json`, `src-tauri/src/{lib.rs,main.rs,redact.rs,error.rs}`
- Create: `src-tauri/src/events/schema.rs`, `src/types/subtitle-event.ts` (generated)
- Create: `presets/default.json`, `tests/fixtures/subtitle-events/{word_add.json,word_remove.json,snapshot.json,error.json}`
- Create: `.github/workflows/ci.yml`, `docs/event-schema.md`, `docs/engineering-targets.md`, `models/README.md`
- Create: `src/styles/tokens.css`, `scripts/validate-ui.mjs` (dari skill `agent-design-system`), `scripts/validate-ui-extra.mjs`, `AGENTS.md` (aturan: baca `*.meta.json` sebelum mengubah UI, jalankan `npm run validate:ui`), skrip `validate:ui` di `package.json`

**Interfaces:**
- Consumes: tidak ada.
- Produces: `Redacted<T>` (`new`, `expose`, `Debug`/`Display` = `"<redacted>"`); `SubtitleEnvelope`, `SubtitlePayload`, `WordPayload`, `SnapshotWord`, `ErrorPayload`, `RenderConfig` (lihat Data Models); `AppError` dan `fn to_payload(&AppError) -> ErrorPayload`; `presets/default.json` dengan nilai 150, 100, 300, 6000, 0,7, 1,0, 200.

**Tests:** `schema_round_trip` (P15), `golden_fixtures_parse_in_rust`, `golden_fixtures_parse_in_vitest`, `redacted_never_prints` (P18), `docs/engineering-targets.md` memuat "belum terverifikasi" untuk semua 8 target, `validate_ui_passes_on_skeleton` (D14), `tokens_define_every_semantic_role_in_light_and_dark` (D14).

### Tahap 1: Audio Capture

#### Task 1: Normalizer dan FrameRing

**Files:**
- Create: `src-tauri/src/audio/mod.rs`, `src-tauri/src/audio/normalizer.rs`
- Test: `src-tauri/src/audio/normalizer.rs` (modul `tests`), `src-tauri/tests/audio_ring.rs`

**Interfaces:**
- Consumes: `DeviceFormat`.
- Produces: `AudioFrame`, `FRAME_SAMPLES = 512`, `SAMPLE_RATE = 16_000`, `FrameRing::{push, pop, dropped_frames}`, `Normalizer::{new, reconfigure, process}`, `AudioSource`, `AudioError`.

**Tests:** `ring_matches_vecdeque_model` (P8), `normalizer_outputs_fixed_frames_for_any_rate_and_channels` (P9), `normalizer_survives_rate_change_mid_stream` (P9), `callback_push_does_not_allocate` (3.5).

#### Task 2: Microphone Capture (CPAL)

**Files:**
- Create: `src-tauri/src/audio/microphone.rs`
- Test: `src-tauri/src/audio/microphone.rs` (modul `tests` dengan enumerator palsu)

**Interfaces:**
- Consumes: `AudioSource`, `RawProducer`, `AudioError` (Task 1).
- Produces: `MicrophoneSource::new(enumerator: impl DeviceEnumerator) -> Self` implementasi `AudioSource`; `trait DeviceEnumerator { fn default_input(&self) -> Result<DeviceHandle, AudioError> }`.

**Tests:** `no_input_device_reports_no_input_device`, `permission_denied_names_the_microphone_permission`, `device_lost_stops_session_without_panic`.

#### Task 3: System Audio Capture (Loopback)

**Files:**
- Create: `src-tauri/src/audio/loopback.rs`
- Modify: `src-tauri/Info.plist` (`NSAudioCaptureUsageDescription`, `NSMicrophoneUsageDescription`), `docs/permissions.md`
- Test: `src-tauri/src/audio/loopback.rs` (modul `tests`)

**Interfaces:**
- Consumes: `AudioSource`, `AudioError`, `Permission` (Task 1).
- Produces: `LoopbackSource::new(macos: MacosVersion) -> Result<Self, AudioError>`; `select_loopback_backend(MacosVersion) -> Result<LoopbackBackend, AudioError>`; `enum LoopbackBackend { ProcessTaps, ScreenCaptureKit }`.

**Tests:** `backend_selection_by_version` (13.0 menjadi ScreenCaptureKit, 14.1 menjadi ScreenCaptureKit, 14.2 dan 15.0 menjadi ProcessTaps, 12.x menjadi `Unsupported`), `permission_denied_names_the_missing_permission`. Uji manual (`#[ignore]`): capture 5 detik audio sistem, `stop()` kurang dari 1 detik.

#### Task 4: VAD (Silero + Segmenter)

**Files:**
- Create: `src-tauri/src/vad/{mod.rs,silero.rs,segmenter.rs}`
- Test: `src-tauri/src/vad/segmenter.rs` (modul `tests`), `tests/fixtures/audio/silence.wav`

**Interfaces:**
- Consumes: `AudioFrame` (Task 1), `SegmentId` (lihat Task 5; tipe ini didefinisikan di `speech/mod.rs` pada Task 5, dan Task 4 memakai definisi sementara yang dipindahkan di Task 5).
- Produces: `trait SpeechProbability`, `SileroModel: SpeechProbability`, `VadConfig`, `SegmentMsg`, `Segmenter::{new, push, flush}`.

**Tests:** `segmenter_obeys_thresholds_and_durations` (P10), `silence_yields_no_segments` (4.6), `preroll_is_at_least_200ms` (4.5), `forced_split_conserves_every_frame` (P10, Review Focus 5), `silero_returns_one_probability_per_512_samples` (4.1).

### Tahap 2: STT

#### Task 5: SpeechEngine, tipe, dan MockEngine

**Files:**
- Create: `src-tauri/src/speech/mod.rs`, `src-tauri/src/speech/mock.rs`, `src-tauri/src/speech/contract.rs`
- Modify: `src-tauri/src/vad/mod.rs` (impor `SegmentId` dari `speech`)

**Interfaces:**
- Consumes: `AudioFrame`.
- Produces: `SegmentId`, `Token`, `Hypothesis`, `TimestampQuality`, `trait SpeechEngine`, `EngineKind`, `EngineConfig`, `create_engine`, `SpeechError`, `MockEngine` (skrip hypothesis), `check_engine_contract(&mut dyn SpeechEngine, segments) -> Result<(), ContractViolation>`.

**Tests:** `mock_engine_satisfies_contract` (P11), `create_engine_returns_model_load_failed_with_path` (5.5), `factory_builds_either_kind_without_touching_reconciler` (5.4).

#### Task 6: Reconciler

**Files:**
- Create: `src-tauri/src/speech/reconciler.rs`
- Test: `src-tauri/src/speech/reconciler.rs` (modul `tests`), `src-tauri/tests/reconciler_props.rs`

**Interfaces:**
- Consumes: `Hypothesis`, `Token`, `SegmentId` (Task 5).
- Produces: `ReconcilerConfig`, `WordKey`, `WordOp`, `WordEvent`, `Reconciler::{new, ingest, abort_segment, reset}`, `norm_key(&str) -> Key`, `DisplayModel` (model referensi untuk test, `apply(&WordEvent)`).

**Tests:** `reconciler_is_deterministic` (P1), `stale_and_post_final_hypotheses_are_ignored` (P2), `stable_prefix_never_changes` (P3, Review Focus 1), `committed_word_gets_no_further_events` (P3), `final_converges_display_to_final_tokens` (P4), `identical_keys_emit_no_events` (P5), `missing_tail_survives_two_revisions_then_removed` (P6), `late_final_keeps_position_and_isolates_other_segments` (P7, Review Focus 2), `norm_key_preserves_internal_punctuation` (`"Next.js,"` menjadi `"next.js"`, `"CI/CD"` menjadi `"ci/cd"`; Review Focus 4), `final_with_zero_tokens_removes_tentative_words`, `walkthrough_deploy_ke_production` (tabel contoh jalan), `abort_segment_commits_visible_words`.

#### Task 7: Whisper_Backend dan SpeechWorker

**Files:**
- Create: `src-tauri/src/speech/whisper.rs`, `src-tauri/src/speech/worker.rs`
- Test: `src-tauri/src/speech/worker.rs` (modul `tests`), `src-tauri/tests/whisper_real.rs` (`#[ignore]`)

**Interfaces:**
- Consumes: `SpeechEngine`, `EngineConfig`, `Hypothesis` (Task 5); `SegmentMsg` (Task 4).
- Produces: `WhisperBackend::new(&EngineConfig) -> Result<Self, SpeechError>`; `SpeechWorker::spawn(engine: Box<dyn SpeechEngine>, rx: Receiver<SegmentMsg>, tx: Sender<WorkerOut>) -> JoinHandle`; `enum WorkerOut { Hypothesis(Hypothesis), SegmentFailed { id: SegmentId, error: SpeechError } }`.

**Tests:** `partial_scheduled_every_500ms_of_audio` (6.2), `exactly_one_final_per_segment` (6.3, P11), `groups_subword_tokens_into_words`, `inference_failure_aborts_only_that_segment` (5.6), `worker_coalesces_backlog_before_inference`, real model: `word_timestamps_present` (6.4, `#[ignore]`).

#### Task 8: Sherpa_Backend

**Files:**
- Create: `src-tauri/src/speech/sherpa.rs`
- Test: `src-tauri/src/speech/sherpa.rs` (modul `tests`), `src-tauri/tests/sherpa_real.rs` (`#[ignore]`)

**Interfaces:**
- Consumes: `SpeechEngine`, `EngineConfig` (Task 5).
- Produces: `SherpaBackend::new(&EngineConfig) -> Result<Self, SpeechError>`; `map_token_timestamps(raw: &[RawToken]) -> (Vec<Token>, TimestampQuality)`.

**Tests:** `approximate_quality_when_model_lacks_word_timestamps` (7.4), `exactly_one_final_per_segment` (7.3, P11), real model (`#[ignore]`): `emits_incremental_partials` (7.2). Keputusan model Indonesia mengikuti D12; bila tidak ada model streaming, Task ini mengimplementasikan jalur re-inference dan mencatatnya di `docs/setup-models.md`.

#### Task 9: Benchmark_Harness (`okbench`)

**Files:**
- Create: `src-tauri/src/bin/okbench.rs`, `src-tauri/src/bench/{mod.rs,metrics.rs,report.rs}`
- Create: `tests/fixtures/audio/{clean-id,mixed-id-en}/` (WAV pendek + `.txt` referensi)
- Test: `src-tauri/src/bench/metrics.rs` (modul `tests`)

**Interfaces:**
- Consumes: `create_engine`, `Reconciler`, `Segmenter`, `LatencyProbe`.
- Produces: `normalize(&str) -> String`, `wer(&str, &str) -> f64`, `cer(&str, &str) -> f64`, `percentile(&[f64], f64) -> f64`, `run_benchmark(dir: &Path, engines: &[EngineConfig]) -> BenchReport`, `BenchReport::{to_json, to_table}`. CLI: `okbench --dataset <dir> --whisper <model> --sherpa <model> --out <dir>`.

**Tests:** `normalization_is_idempotent_and_self_wer_is_zero` (P20), `percentile_p50_p95_fixed_example` (8.3), `revisions_per_segment_counted_from_events` (8.4), `missing_reference_is_skipped_and_reported` (8.7), `report_json_round_trips_and_has_machine_and_model_version` (8.6, 15.2), `dataset_contains_mixed_id_en_subset` (8.5, Review Focus 4), `harness_does_not_copy_dataset` (13.5).

### Tahap 3: Animation Engine

#### Task 10: EventHub, SnapshotStore, dan Pipeline headless

**Files:**
- Create: `src-tauri/src/events/{hub.rs,snapshot.rs}`, `src-tauri/src/pipeline.rs`, `src-tauri/src/metrics.rs`
- Test: `src-tauri/tests/pipeline_headless.rs`

**Interfaces:**
- Consumes: `Reconciler`, `WordEvent` (Task 6); `SpeechWorker` (Task 7); `Segmenter` (Task 4); `SubtitlePayload` (Task 0).
- Produces: `EventHub::{publish, subscribe}`, `SnapshotStore::{apply, snapshot}`, `Pipeline::start(opts) -> Result<SessionHandle, AppError>`, `SessionHandle::stop()`, `LatencyProbe`, `fn word_event_to_payload(&WordEvent) -> WordPayload`.

**Tests:** `snapshot_plus_stream_equals_full_stream` (P16), `seq_is_gapless_and_snapshot_seq_matches`, `reset_matches_fresh_instance` (P17), `first_word_latency_uses_injected_clock` (15.3), `fatal_error_stops_session_and_drops_buffers` (14.2). Pipeline diuji dengan `MockEngine` dan sumber audio palsu.

#### Task 11: Animation Engine (TypeScript)

**Files:**
- Create: `src/renderer/engine/{engine.ts,layout.ts,easing.ts,clock.ts,types.ts}`
- Test: `src/renderer/engine/engine.test.ts`, `src/renderer/engine/engine.props.test.ts`

**Interfaces:**
- Consumes: `WordPayload`, `SnapshotWord`, `RenderConfig` (`src/types/subtitle-event.ts`, Task 0).
- Produces: `Clock`, `TextMeasurer`, `RenderWord`, `RenderFrame`, `AnimationEngine::{apply, applySnapshot, tick, reset}` (lihat Components and Interfaces).

**Tests:** `add_enters_over_150ms`, `replace_crossfades_over_100ms_without_moving_neighbours`, `commit_raises_opacity_from_0_7_to_1_0` (10.1 sampai 10.3), `expired_words_removed_and_capped` (P12), `layout_respects_width_and_order` (P13), `engine_deterministic_with_fake_clock` (P14), `unknown_word_id_is_ignored_with_warning` (10.8), `single_word_wider_than_area_gets_own_line`, `applySnapshot_restores_remaining_lifetime` (P16), `engine_never_reads_real_time` (grep test: tidak ada `Date.now` atau `performance.now` di `src/renderer/engine`).

#### Task 12: CaptionView (CSS + Motion) dan preset

**Files:**
- Create: `src/renderer/view/{CaptionView.tsx,CaptionView.meta.json,caption.css}`, `src/hooks/useAnimationLoop.ts`, `src/features/caption/CaptionStage.tsx`, `src/features/presets/presetSchema.ts`
- Test: `src/renderer/view/CaptionView.test.tsx`, `src/features/presets/presetSchema.test.ts`

**Interfaces:**
- Consumes: `AnimationEngine`, `RenderFrame` (Task 11); `SubtitleSource` (didefinisikan di sini).
- Produces: `<CaptionView frame={RenderFrame} />`, `useAnimationLoop(engine) -> RenderFrame`, `<CaptionStage source={SubtitleSource} />`, `parsePreset(json) -> RenderConfig`, `interface SubtitleSource`.

**Tests:** `renders_words_at_frame_positions` (11.3), `body_background_is_transparent` (12.4), `loop_sleeps_when_next_wake_is_null` (10.6 bagian logika), `preset_default_matches_requirements_values` (150, 100, 300, 6000, 0,7, 1,0, 200), `caption_css_uses_tokens_only_and_animates_transform_opacity_only` (D15), `reduced_motion_removes_scale_and_translate_keeps_opacity` (D15). Manual: checklist Verifikasi visual.

### Tahap 4: Floating Overlay

#### Task 13: Floating Overlay

**Files:**
- Create: `src-tauri/src/overlay/{mod.rs,window.rs}`, `src-tauri/src/commands/{mod.rs,session.rs,subscribe.rs}`, `src/renderer/sources/TauriChannelSource.ts`, `src/features/overlay/main.tsx`, `overlay.html` (di root repo agar URL `overlay.html` cocok dengan hasil build)
- Modify: `src-tauri/tauri.conf.json` (`macOSPrivateApi: true`, CSP), `vite.config.ts` (entry `overlay.html`)
- Test: `src-tauri/src/overlay/window.rs` (modul `tests` untuk konfigurasi), `src/renderer/sources/TauriChannelSource.test.ts`

**Interfaces:**
- Consumes: `EventHub::subscribe` (Task 10), `CaptionStage`, `SubtitleSource` (Task 12).
- Produces: `fn overlay_window_config() -> WindowConfig` (transparan, tanpa dekorasi, `always_on_top`, `focus: false`), `show_overlay(&AppHandle)`, `close_overlay(&AppHandle)`, command `subscribe_events`, `TauriChannelSource: SubtitleSource`, parser flag `--no-overlay`.

**Tests:** `overlay_config_flags` (11.1), `no_overlay_flag_skips_window` (11.5), `stop_closes_overlay_and_clears_text` (11.4), `channel_source_delivers_snapshot_first` (P16). Manual: klik menembus overlay dan overlay tidak mengambil fokus (11.2); overlay terlihat di atas aplikasi fullscreen.

### Tahap 5: OBS Browser Source

#### Task 14: Local_Server (Axum + WebSocket)

**Files:**
- Create: `src-tauri/src/server/{mod.rs,ws.rs,assets.rs}`, `src/renderer/sources/WebSocketSource.ts`, `src/renderer/obs/main.tsx`, `obs.html` (di root repo)
- Modify: `vite.config.ts` (entry `obs.html`, `base: "./"`), `src-tauri/src/pipeline.rs` (start server lebih dulu)
- Test: `src-tauri/tests/server.rs`, `src/renderer/sources/WebSocketSource.test.ts`

**Interfaces:**
- Consumes: `EventHub::{publish, subscribe}` (Task 10); `CaptionStage`, `SubtitleSource` (Task 12).
- Produces: `LocalServer::start(port: u16, hub: Arc<EventHub>) -> Result<LocalServer, ServerError>`, `LocalServer::{local_addr, shutdown}`, `ServerError::PortInUse { port: u16 }`, `WebSocketSource: SubtitleSource` (reconnect dengan backoff), halaman `obs.html`.

**Tests:** `binds_loopback_only` (12.2), `serves_obs_page_on_root` (12.1), `port_in_use_reports_port_and_session_not_started` (12.6), `client_joining_mid_sentence_gets_snapshot_first` (12.5, P16), `closing_one_client_does_not_affect_another` (12.7), `rejects_foreign_origin_and_host` (D11), `lagging_client_receives_fresh_snapshot`, `websocket_source_ignores_unknown_event_types` (Aturan protokol 3).

### Tahap 6: Integrasi dan hardening

#### Task 15: Panel kontrol minimal dan alur izin

**Files:**
- Create: `src/features/audio/{ControlPanel.tsx,useSession.ts}`, `src/stores/sessionStore.ts`, `src/components/{Button.tsx,Button.meta.json,Select.tsx,Select.meta.json,StatusPill.tsx,StatusPill.meta.json}`, `src/main.tsx`, `index.html`
- Test: `src/features/audio/ControlPanel.test.tsx`, `src/stores/sessionStore.test.ts`

**Interfaces:**
- Consumes: command `start_session`, `stop_session` (Task 13), `ErrorPayload`.
- Produces: `<ControlPanel />`, `useSession() -> { state, start(opts), stop(), error }`, `sessionStore`.

**Tests:** `start_failure_shows_component_and_hint` (14.1), `restart_after_failure_begins_clean` (14.3), `stop_clears_all_session_state`, `control_panel_has_one_primary_button` (D14 limits), `focus_ring_visible_on_all_controls` (D15). Manual: checklist Verifikasi visual.

#### Task 16: Audit privasi dan error end-to-end

**Files:**
- Create: `src-tauri/tests/privacy.rs`, `src-tauri/tests/errors.rs`, `tests/e2e/session.e2e.ts`, `scripts/check-no-http-client.sh`
- Modify: `docs/permissions.md`, `docs/engineering-targets.md`

**Interfaces:**
- Consumes: `to_payload`, `Pipeline`, `Redacted`.
- Produces: tidak ada API baru; hanya test dan skrip CI.

**Tests:** `no_speech_text_in_any_log_output` (P18), `every_error_has_component_and_hint` (P19, Review Focus 3), `no_files_written_during_session` (13.2), `no_http_client_dependency` (13.1), `session_end_to_end_with_mock_audio` (alur penuh: audio palsu, MockEngine, WebSocket, Animation Engine), `reset_after_stop_matches_fresh_session` (P17), `ci_runs_validate_ui` (D14).

### Tahap 7: P1

#### Task 17: Pemilihan mikrofon

**Files:**
- Modify: `src-tauri/src/audio/microphone.rs`, `src-tauri/src/commands/session.rs`, `src/features/audio/ControlPanel.tsx`
- Test: `src-tauri/src/audio/microphone.rs` (modul `tests`), `src/features/audio/ControlPanel.test.tsx`

**Interfaces:**
- Consumes: `DeviceEnumerator` (Task 2).
- Produces: `DeviceEnumerator::list_inputs() -> Vec<DeviceInfo>`, `MicrophoneSource::with_device(name)`, command `list_input_devices`, flag `--mic`.

**Tests:** `named_device_is_selected` (17.1), `unknown_device_error_names_device_and_lists_available` (17.1).

#### Task 18: Indikator level audio

**Files:**
- Create: `src-tauri/src/audio/level.rs`, `src/components/LevelMeter.tsx`, `src/components/LevelMeter.meta.json`
- Modify: `src-tauri/src/events/schema.rs` (`audio_level`), `docs/event-schema.md`, `src/features/audio/ControlPanel.tsx`
- Test: `src-tauri/src/audio/level.rs` (modul `tests`), `src/components/LevelMeter.test.tsx`

**Interfaces:**
- Consumes: `AudioFrame` (Task 1), `EventHub` (Task 10).
- Produces: `rms_dbfs(&[f32]) -> f32` (silence = -inf dibatasi ke -90), `LevelEmitter` (batas 10 sampai 20 Hz), payload `audio_level`.

**Tests:** `rms_dbfs_known_values` (full-scale sine = -3,01 dBFS), `level_rate_at_least_10hz` (17.2), `audio_level_not_sent_over_websocket`, `meter_uses_text_and_value_not_color_only` (D15).

#### Task 19: config.json hanya-baca

**Files:**
- Create: `src-tauri/src/config.rs`, `docs/config.md`
- Test: `src-tauri/src/config.rs` (modul `tests`)

**Interfaces:**
- Consumes: `AppError` (Task 0).
- Produces: `AppConfig { engine, port, mic }`, `load_config(path) -> (AppConfig, Option<AppError>)`, `merge_cli(AppConfig, CliArgs) -> AppConfig`.

**Tests:** `cli_overrides_file` (17.3), `invalid_file_reports_path_and_key_and_uses_defaults` (17.4), `config_file_is_never_written` (17.5).

## Cakupan Requirements

| Requirement | Task |
|---|---|
| 1 System Audio Capture | 3 |
| 2 Microphone Capture | 2 |
| 3 Audio Normalization | 1 |
| 4 VAD Segmentation | 4 |
| 5 STT Engine Trait | 5, 7, 8 |
| 6 Whisper.cpp Backend | 7 |
| 7 Sherpa-ONNX Backend | 8 |
| 8 Benchmark Bahasa Indonesia | 9 |
| 9 Partial Transcription Reconciliation | 6 |
| 10 Animation Engine | 11, 12 |
| 11 Floating Overlay | 13 |
| 12 OBS Browser Source | 14 |
| 13 Privacy Defaults | 0, 16 |
| 14 Error Handling | 0, 10, 15, 16 |
| 15 Engineering Targets | 0, 9, 10, 16 |
| 16 Design System dan UI Craft | 0, 12, 15, 16 |
| 17 P1 dalam spec ini | 17, 18, 19 |

Prioritas P1 yang dikonfirmasi (pemilihan mikrofon, level audio, `config.json` hanya-baca) dikerjakan pada Task 17 sampai 19 setelah Task 16. P1 lain dari brief ditunda ke spec berikutnya.
