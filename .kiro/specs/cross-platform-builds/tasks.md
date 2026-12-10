# Implementation Plan: Cross-Platform Builds

## Tasks

- [x] 1. Confirm current build facts
  - [x] 1.1 Check how the macOS DMG is produced today and keep that path intact
    - Read `package.json` scripts, `tauri.release.conf.json`, and any local DMG step
    - _Requirements: 7.1_
  - [x] 1.2 Find how the model directory is resolved and whether any path is hard-coded to macOS
    - _Requirements: 4.1_

- [x] 2. Platform-gate Cargo features and Tauri config
  - [x] 2.1 Keep `metal` on `whisper-rs` under `[target.'cfg(target_os = "macos")'.dependencies]` only, and keep `macos-private-api` on the base `tauri` dependency
    - _Requirements: 1.1, 1.2_
  - [x] 2.2 Keep `macOSPrivateApi` in `tauri.conf.json` consistent with the `tauri` feature (revert the split)
    - _Requirements: 1.3_
  - [x] 2.3 Add `tauri.windows.conf.json` (embedded WebView2 bootstrapper) and `tauri.linux.conf.json` (deb dependencies)
    - _Requirements: 3.2_
  - [x] 2.4 Write a config smoke test asserting `metal` appears only in the macOS target table and `macOSPrivateApi` and the `macos-private-api` feature stay paired
    - _Requirements: 1.1, 1.2, 1.3_
  - [x] 2.5 Fix `tests/e2e_session` so it compiles (`SubtitlePayload::StyleChanged` not covered) and `cargo test` passes on main
    - _Requirements: 1.4_

- [x] 3. Make non-macOS behavior explicit in Rust
  - [x] 3.1 Include the OS name in the non-macOS `Unsupported` loopback error
    - _Requirements: 2.3_
  - [x] 3.2 Add a `#[cfg(not(target_os = "macos"))]` unit test for that message
    - _Requirements: 2.3_
  - [x] 3.3 Fix the model directory resolver to use the Tauri app data directory on every platform, and make the missing-model error show the path
    - _Requirements: 3.3, 4.1_
  - [x] 3.4 Regenerate and commit `src/types/generated` if an error variant changed
    - _Requirements: 2.3_

- [x] 4. Checkpoint: macOS still builds and passes
  - Run `cargo test`, `pnpm typecheck`, `pnpm test`, `pnpm validate:ui` on macOS; ask the user if anything fails

- [x] 5. Extend CI to three platforms
  - [x] 5.1 Convert the `rust` job to an OS matrix with `fail-fast: false`
    - _Requirements: 5.1, 5.5_
  - [x] 5.2 Add Linux apt packages and Windows `cmake` setup steps
    - _Requirements: 5.2, 5.3_
  - [x] 5.3 Run the no-network and generated-types checks under `bash` on every platform
    - _Requirements: 5.4_

- [x] 6. Add the release workflow and scripts
  - [x] 6.1 Add `bundle:win` and `bundle:linux` scripts to `package.json`
    - _Requirements: 7.2, 7.3_
  - [x] 6.2 Create `.github/workflows/release.yml` with a per-OS build matrix and fixed artifact names
    - _Requirements: 6.1, 6.2, 6.3, 6.6_
  - [x] 6.3 Add a publish job that needs all builds and attaches installers to the release
    - _Requirements: 6.4, 6.5_

- [x] 7. Update documentation
  - [x] 7.1 Update README download links, per-OS install notes, unsigned warnings, and mic-only note for Windows and Linux
    - _Requirements: 8.1, 8.2, 8.4_
  - [x] 7.2 Add per-OS build prerequisites to README
    - _Requirements: 8.3_
  - [x] 7.3 List the model directory for each OS in README and `docs/setup-models.md`
    - _Requirements: 4.2_

- [-] 8. Final checkpoint: push a branch and confirm the three-platform CI matrix is green
  - Ensure all tests pass, ask the user if questions arise

## Task Dependency Graph

```json
{
  "waves": [
    { "id": 0, "tasks": ["1.1", "1.2"] },
    { "id": 1, "tasks": ["2.1", "2.2", "2.3", "3.1", "3.3"] },
    { "id": 2, "tasks": ["2.4", "2.5", "3.2", "3.4"] },
    { "id": 3, "tasks": ["4"] },
    { "id": 4, "tasks": ["5.1", "6.1"] },
    { "id": 5, "tasks": ["5.2", "5.3", "6.2"] },
    { "id": 6, "tasks": ["6.3", "7.1", "7.2", "7.3"] },
    { "id": 7, "tasks": ["8"] }
  ]
}
```
