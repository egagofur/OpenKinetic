# Implementation Plan: OpenKinetic MVP (PoC)

> **Goal:** Membuktikan Audio Capture, STT, dan Animation Engine di macOS, lalu menampilkan hasilnya lewat Floating Overlay dan OBS Browser Source.
> **Architecture:** Pipeline Rust (audio, VAD, STT, Reconciler, EventHub) mengirim `SubtitleEvent` v1 ke renderer TypeScript (Animation Engine + CaptionView) lewat Tauri Channel dan WebSocket. Detail ada di `design.md`.
> **Tech Stack:** Tauri 2, Rust, CPAL, Silero VAD, Whisper.cpp, Sherpa-ONNX, Axum, React + TypeScript, Vitest, token CSS dua lapis.
> **Spec:** `requirements.md` dan `design.md` di folder ini. Setiap Task menunjuk Task bernomor sama di `design.md` (blok Files, Interfaces, dan nama test ada di sana).

## Aturan eksekusi

- Setiap task memakai siklus TDD: (a) tulis test yang gagal, (b) jalankan dan pastikan gagal karena alasan yang benar, (c) implementasi minimal, (d) jalankan sampai lulus, (e) commit.
- Urutan build: Audio Capture, STT, Animation Engine, Floating Overlay, OBS Browser Source (D4). Jangan memulai tahap berikut sebelum tahap sebelumnya lulus test-nya.
- Setelah setiap edit UI jalankan `npm run validate:ui` dan perbaiki semua pelanggaran (D14). Baca `*.meta.json` sebelum mengubah komponen.
- Versi dan API crate di `design.md` hanyalah kandidat. Task 0 harus memverifikasi dan mencatat versi aktual.
- P1 yang dikonfirmasi (pemilihan mikrofon, level audio, `config.json` hanya-baca) dikerjakan pada Task 17 sampai 19, setelah Task 16 lulus.
- Tooling UI: Tailwind CSS + shadcn/ui di atas `tokens.css`. Komponen shadcn disalin ke `src/components` dan wajib punya `*.meta.json`.
- Model STT disediakan manual (`docs/setup-models.md`); jangan menambah kode jaringan.
- Test bertanda `#[ignore]` atau manual dicatat sebagai "Not verified" bila tidak dijalankan.

## Tasks

- [x] 0. Fondasi: skeleton proyek, skema event, design system
  - [x] 0.1 Tulis test gagal: `schema_round_trip`, `golden_fixtures_parse_in_rust`, `golden_fixtures_parse_in_vitest`, `redacted_never_prints`, `validate_ui_passes_on_skeleton`, `tokens_define_every_semantic_role_in_light_and_dark`
  - [x] 0.2 Buat skeleton Tauri 2 + Vite + React + TS + Tailwind + shadcn/ui (`components.json`, variabel tema dipetakan ke semantic roles); verifikasi dan catat versi crate dan paket yang dipakai
  - [x] 0.3 Implementasi `Redacted<T>`, `AppError`, `to_payload`, tipe `SubtitleEnvelope` dan turunannya, generate `src/types/subtitle-event.ts`
  - [x] 0.4 Buat `tests/fixtures/subtitle-events/*.json`, `presets/default.json` (150, 100, 300, 6000, 0,7, 1,0, 200)
  - [x] 0.5 Buat `src/styles/tokens.css` (primitives, semantic roles, token motion, skala spasi) dan salin `scripts/validate-ui.mjs` dari skill `agent-design-system`; tambah `scripts/validate-ui-extra.mjs` (larang `transition: all`, `ease-in`, hover di luar `@media (hover: hover)`); `AGENTS.md`
  - [x] 0.6 Buat `.github/workflows/ci.yml`, `docs/event-schema.md`, `docs/engineering-targets.md` (8 target berlabel "belum terverifikasi"), `models/README.md`
  - [x] 0.7 Jalankan semua test sampai lulus, commit
  - _Requirements: 13, 14, 15, 16_

- [x] 1. Normalizer dan FrameRing
  - [x] 1.1 Tulis test gagal: `ring_matches_vecdeque_model`, `normalizer_outputs_fixed_frames_for_any_rate_and_channels`, `normalizer_survives_rate_change_mid_stream`, `callback_push_does_not_allocate`
  - [x] 1.2 Implementasi `FrameRing`, `Normalizer`, `AudioFrame` (512 sampel, 16 kHz, mono, float32), `AudioSource`, `AudioError`
  - [x] 1.3 Jalankan sampai lulus, commit
  - _Requirements: 3, 1.4_

- [x] 2. Microphone Capture (CPAL)
  - [x] 2.1 Tulis test gagal dengan `DeviceEnumerator` palsu: `no_input_device_reports_no_input_device`, `permission_denied_names_the_microphone_permission`, `device_lost_stops_session_without_panic`
  - [x] 2.2 Implementasi `MicrophoneSource` dan `DeviceEnumerator`
  - [x] 2.3 Jalankan sampai lulus, commit
  - _Requirements: 2_

- [x] 3. System Audio Capture (Loopback)
  - [x] 3.1 Tulis test gagal: `backend_selection_by_version`, `permission_denied_names_the_missing_permission`
  - [x] 3.2 Implementasi `select_loopback_backend` dan `LoopbackSource` (ScreenCaptureKit untuk macOS 13 sampai 14.1, Process Taps untuk 14.2 ke atas)
  - [x] 3.3 Tambah `NSAudioCaptureUsageDescription` dan `NSMicrophoneUsageDescription` ke `Info.plist`, tulis `docs/permissions.md`
  - [ ] 3.4 Uji manual `#[ignore]` pada build `.app` bertanda tangan ad-hoc: capture 5 detik, `stop()` kurang dari 1 detik
  - [x] 3.5 Jalankan sampai lulus, commit
  - _Requirements: 1_

- [x] 4. VAD (Silero + Segmenter)
  - [x] 4.1 Tulis test gagal: `segmenter_obeys_thresholds_and_durations`, `silence_yields_no_segments`, `preroll_is_at_least_200ms`, `forced_split_conserves_every_frame`, `silero_returns_one_probability_per_512_samples`
  - [x] 4.2 Implementasi `SpeechProbability`, `SileroModel`, `VadConfig`, `SegmentMsg`, `Segmenter` (padding 7 frame, forced split 30 detik tanpa overlap, D13)
  - [x] 4.3 Jalankan sampai lulus, commit
  - _Requirements: 4_

- [x] 5. SpeechEngine, tipe, dan MockEngine
  - [x] 5.1 Tulis test gagal untuk kontrak `SpeechEngine`: `exactly_one_final_per_segment` pada MockEngine (P11)
  - [x] 5.2 Implementasi trait `SpeechEngine`, `EngineConfig`, `Hypothesis`, `Token`, `SegmentId`, `SpeechError`, `MockEngine`, `create_engine`; pindahkan `SegmentId` sementara dari Task 4
  - [x] 5.3 Jalankan sampai lulus, commit
  - _Requirements: 5_

- [x] 6. Reconciler
  - [x] 6.1 Tulis test gagal sesuai daftar Task 6 di `design.md`, termasuk `stable_prefix_never_changes` (Review Focus 1), `late_final_keeps_position_and_isolates_other_segments` (Review Focus 2), `norm_key_preserves_internal_punctuation` (Review Focus 4), dan property test P1 sampai P7
  - [x] 6.2 Implementasi `norm_key`, `ReconcilerConfig`, `WordOp` (Add, Replace, Commit, Remove, D2), `Reconciler::{ingest, abort_segment, reset}`, `DisplayModel`
  - [x] 6.3 Jalankan sampai lulus, commit
  - _Requirements: 9_

- [x] 7. Whisper_Backend dan SpeechWorker
  - [x] 7.1 Tulis test gagal: `partial_scheduled_every_500ms_of_audio`, `exactly_one_final_per_segment`, `groups_subword_tokens_into_words`, `inference_failure_aborts_only_that_segment`, `worker_coalesces_backlog_before_inference`
  - [x] 7.2 Implementasi `WhisperBackend` (`language = "id"`, word timestamps) dan `SpeechWorker`
  - [x] 7.3 Uji model nyata `#[ignore]`: `word_timestamps_present`
  - [x] 7.4 Jalankan sampai lulus, commit
  - _Requirements: 5, 6_

- [x] 8. Sherpa_Backend
  - [x] 8.1 Verifikasi ketersediaan model Sherpa-ONNX Bahasa Indonesia (D12); catat hasilnya di `docs/setup-models.md`
  - [x] 8.2 Tulis test gagal: `approximate_quality_when_model_lacks_word_timestamps`, `exactly_one_final_per_segment`
  - [x] 8.3 Implementasi `SherpaBackend` dan `map_token_timestamps`; jalur re-inference bila tidak ada model streaming
  - [x] 8.4 Uji model nyata `#[ignore]`: `emits_incremental_partials`
  - [x] 8.5 Jalankan sampai lulus, commit
  - _Requirements: 5, 7_

- [x] 9. Benchmark_Harness (`okbench`)
  - [x] 9.1 Tulis test gagal: `normalization_is_idempotent_and_self_wer_is_zero`, `percentile_p50_p95_fixed_example`, `revisions_per_segment_counted_from_events`, `missing_reference_is_skipped_and_reported`, `report_json_round_trips_and_has_machine_and_model_version`, `dataset_contains_mixed_id_en_subset`, `harness_does_not_copy_dataset`
  - [x] 9.2 Implementasi `wer`, `cer`, `percentile`, `run_benchmark`, `BenchReport`, CLI `okbench`
  - [x] 9.3 Siapkan dataset smoke sintetis `clean-id` dan `mixed-id-en` (TTS macOS). Dataset rekaman nyata milik sendiri masih harus dibuat (lihat `docs/benchmarks.md`)
  - [x] 9.4 Jalankan benchmark pada Whisper dan Sherpa (model tiny, dataset sintetis); hasil di `docs/benchmarks.md`. Target di `docs/engineering-targets.md` tetap belum terverifikasi dan engine default belum diputuskan (butuh dataset nyata dan model lebih besar)
  - [x] 9.5 Jalankan sampai lulus, commit
  - _Requirements: 8, 15_

- [x] 10. EventHub, SnapshotStore, dan Pipeline headless
  - [x] 10.1 Tulis test gagal: `snapshot_plus_stream_equals_full_stream`, `seq_is_gapless_and_snapshot_seq_matches`, `reset_matches_fresh_instance`, `first_word_latency_uses_injected_clock`, `fatal_error_stops_session_and_drops_buffers`
  - [x] 10.2 Implementasi `EventHub`, `SnapshotStore`, `Pipeline`, `SessionHandle`, `LatencyProbe`, `word_event_to_payload`
  - [x] 10.3 Jalankan sampai lulus (MockEngine dan audio palsu), commit
  - _Requirements: 9, 13, 14, 15_

- [ ] 11. Animation Engine (TypeScript)
  - [ ] 11.1 Tulis test gagal sesuai daftar Task 11 di `design.md`, termasuk `engine_never_reads_real_time` dan property test P12 sampai P14
  - [ ] 11.2 Implementasi `Clock`, `TextMeasurer`, `layout`, `easing`, `AnimationEngine::{apply, applySnapshot, tick, reset}`
  - [ ] 11.3 Jalankan sampai lulus, commit
  - _Requirements: 10_

- [x] 12. CaptionView (CSS + Motion) dan preset
  - [x] 12.1 Tulis test gagal: `renders_words_at_frame_positions`, `body_background_is_transparent`, `loop_sleeps_when_next_wake_is_null`, `preset_default_matches_requirements_values`, `caption_css_uses_tokens_only_and_animates_transform_opacity_only`, `reduced_motion_removes_scale_and_translate_keeps_opacity`
  - [x] 12.2 Implementasi `CaptionView` (tulis `--ok-opacity` dan `--ok-scale` lewat ref, Motion spring untuk `x`, `y`, `scrollY`), `useAnimationLoop`, `CaptionStage`, `parsePreset`, `CaptionView.meta.json`
  - [x] 12.3 Jalankan `npm run validate:ui`, perbaiki pelanggaran
  - [ ] 12.4 Checklist visual manual (sebagian: render Chromium 940x240 normal dan reduced-motion; belum 375/768/1280, mode gelap, zoom 200%, scrub 10%) (lihat "Verifikasi visual" di `design.md`): lebar 375/768/1280, mode gelap, reduced motion, zoom 200%, scrub 10% kecepatan, picu event berulang
  - [x] 12.5 Jalankan sampai lulus, commit
  - _Requirements: 10, 12.4, 16_

- [x] 13. Floating Overlay
  - [x] 13.1 Tulis test gagal: `overlay_config_flags`, `no_overlay_flag_skips_window`, `stop_closes_overlay_and_clears_text`, `channel_source_delivers_snapshot_first`
  - [x] 13.2 Implementasi `overlay_window_config`, `show_overlay`, `close_overlay`, command `subscribe_events`, `TauriChannelSource`, flag `--no-overlay`; `macOSPrivateApi: true` dan CSP (D7)
  - [ ] 13.3 Uji manual: klik menembus overlay, tidak mengambil fokus, terlihat di atas aplikasi fullscreen (collection behavior NSWindow)
  - [x] 13.4 Jalankan sampai lulus, commit
  - _Requirements: 11_

- [x] 14. Local_Server (Axum + WebSocket)
  - [x] 14.1 Tulis test gagal: `binds_loopback_only`, `serves_obs_page_on_root`, `port_in_use_reports_port_and_session_not_started`, `client_joining_mid_sentence_gets_snapshot_first`, `closing_one_client_does_not_affect_another`, `rejects_foreign_origin_and_host`, `lagging_client_receives_fresh_snapshot`, `websocket_source_ignores_unknown_event_types`
  - [x] 14.2 Implementasi `LocalServer`, `WebSocketSource` (reconnect dengan backoff), halaman `obs.html`; server dimulai lebih dulu di `Pipeline`
  - [ ] 14.3 Uji manual di OBS: Browser Source `http://127.0.0.1:8787/`, latar transparan (belum; diganti uji headless Chromium lewat `cargo run --example obs_demo`, hasil: latar transparan, kata tampil, tanpa error konsol)
  - [x] 14.4 Jalankan sampai lulus, commit
  - _Requirements: 12_

- [x] 15. Panel kontrol minimal dan alur izin
  - [x] 15.1 Tulis test gagal: `start_failure_shows_component_and_hint`, `restart_after_failure_begins_clean`, `stop_clears_all_session_state`, `control_panel_has_one_primary_button`, `focus_ring_visible_on_all_controls`
  - [x] 15.2 Implementasi `Button`, `Select`, `StatusPill` di `src/components/ui/` (masing-masing dengan `*.meta.json`; folder `ui/` dipilih karena validator menganggapnya primitif), `ControlPanel`, `useSession`, `sessionStore`; flag CLI `--source`, `--engine`, `--port`, `--no-overlay` (D6)
  - [x] 15.3 Jalankan `pnpm validate:ui`; render Chromium 420x520 terang dan gelap (dicek). Checklist lengkap Task 12.4 masih terbuka
  - [x] 15.4 Jalankan sampai lulus, commit
  - _Requirements: 14, 16_

- [x] 16. Audit privasi, error end-to-end, dan CI
  - [x] 16.1 Tulis test (Rust: `tests/{privacy,no_files,errors,e2e_session}.rs`; TS: `tests/ci.test.ts`): `no_speech_text_in_any_log_output`, `every_error_has_component_and_hint`, `no_files_written_during_session`, `no_http_client_dependency`, `session_end_to_end_with_mock_audio`, `reset_after_stop_matches_fresh_session`, `ci_runs_validate_ui`
  - [x] 16.2 Tambah `scripts/check-no-http-client.sh` dan `npm run validate:ui` ke CI
  - [x] 16.3 `docs/permissions.md` dan `docs/benchmarks.md` sudah diperbarui; `docs/engineering-targets.md` tetap "belum terverifikasi" untuk semua 8 target karena belum ada ukuran pada data nyata
  - [x] 16.4 Jalankan seluruh suite, commit
  - _Requirements: 13, 14, 15, 16_

- [x] 17. Pemilihan mikrofon (P1)
  - [x] 17.1 Tulis test gagal: `named_device_is_selected`, `unknown_device_error_names_device_and_lists_available`
  - [x] 17.2 Implementasi `list_inputs`, `with_device`, command `list_input_devices`, flag `--mic`, `Select` di `ControlPanel`
  - [x] 17.3 `npm run validate:ui`, jalankan sampai lulus, commit
  - _Requirements: 17.1_

- [x] 18. Indikator level audio (P1)
  - [x] 18.1 Tulis test gagal: `rms_dbfs_known_values`, `level_rate_at_least_10hz`, `audio_level_not_sent_over_websocket`, `meter_uses_text_and_value_not_color_only`
  - [x] 18.2 Tambah payload `audio_level` ke skema (fixture dan `docs/event-schema.md`), implementasi `rms_dbfs`, `LevelEmitter`, `LevelMeter` (+ `*.meta.json`)
  - [x] 18.3 `npm run validate:ui`, jalankan sampai lulus, commit
  - _Requirements: 17.2_

- [x] 19. config.json hanya-baca (P1)
  - [x] 19.1 Tulis test gagal: `cli_overrides_file`, `invalid_file_reports_path_and_key_and_uses_defaults`, `config_file_is_never_written`
  - [x] 19.2 Implementasi `AppConfig`, `load_config`, `merge_cli`; tulis `docs/config.md`
  - [x] 19.3 Jalankan sampai lulus, commit
  - _Requirements: 17.3, 17.4, 17.5_

- [x] 20. Mesin online Web Speech API Chrome (Requirement 18, D21)
  - [x] 20.1 `src-tauri/src/webspeech.rs`: `SpeechInlet` (token per sesi), `WebSpeechSession` (Reconciler, id segmen per koneksi), pemetaan kode error, pembukaan Chrome
  - [x] 20.2 Route `/ws/speech` (token dan Origin wajib), `SessionManager::start_webspeech`, command `webspeech_url` dan `open_webspeech_page`
  - [x] 20.3 Halaman `speech.html`: `WebSpeechBridge` (restart otomatis dengan backoff, segmen unik antar restart), status dan pemberitahuan privasi
  - [x] 20.4 Panel: pilihan "Google via Chrome (online)", pemberitahuan, tombol "Buka di Chrome"
  - [x] 20.5 Test: Rust unit dan integrasi WebSocket nyata, Vitest untuk bridge, halaman, dan panel; uji Chrome nyata untuk koneksi dan restart
  - [ ] 20.6 Uji pengenalan Google dengan suara nyata di Chrome milik pengguna (butuh izin mikrofon Chrome di macOS)
  - _Requirements: 18, 13.1_

## Di luar task aktif (spec berikutnya)

Desktop UI lengkap, style playground, save configuration, Windows WASAPI, dan P1 lain dari brief (OBS Virtual Camera workflow, terjemahan otomatis, deteksi multi-bahasa, export transcript, global shortcut, preset sharing).
