# Design Document

## Overview

The work is mostly build configuration. The Rust code already has `cfg(not(target_os = "macos"))` fallbacks for microphone permission, loopback capture, and overlay window level, so source changes are small. The blockers are two unconditional macOS features in `src-tauri/Cargo.toml` and a CI that only runs on `macos-latest`. A new release workflow produces installers for the three platforms.

Key decisions:

- **Gate `metal` per platform** with a `[target.'cfg(target_os = "macos")'.dependencies]` table. Cargo unifies features across tables, so the base `whisper-rs` entry loses `metal` and the macOS table re-adds it.
- **Keep `macOSPrivateApi` and the `macos-private-api` tauri feature together in the base config.** `tauri-build` checks the plain `[dependencies] tauri` features against the merged config and ignores `cfg` tables, so splitting them breaks the macOS build. The feature is a no-op on Windows and Linux.
- **CPU Whisper on Windows and Linux.** No CUDA or Vulkan in this scope.
- **x86_64 only** for Windows and Linux. macOS stays Apple silicon.
- **Unsigned installers.** Signing and notarization are out of scope.
- **Fixed installer names** so `releases/latest/download/OpenKinetic-<os>-<arch>.<ext>` links work.

## Architecture

```mermaid
flowchart LR
  tag[push tag v*] --> rel[release.yml]
  rel --> m[macos-latest: dmg]
  rel --> w[windows-latest: nsis + msi]
  rel --> l[ubuntu-24.04: AppImage + deb]
  m & w & l --> art[upload-artifact]
  art --> pub[publish job: gh release create]
  push[push / PR] --> ci[ci.yml matrix]
  ci --> m2[macos] & w2[windows] & l2[ubuntu]
```

The publish job depends on all three build jobs (`needs`), so a failed platform produces no release (Requirement 6.5).

## Components and Interfaces

### Cargo manifest (`src-tauri/Cargo.toml`)

```toml
[dependencies]
tauri = { version = "2", features = ["macos-private-api"] }
whisper-rs = "0.16.0"

[target.'cfg(target_os = "macos")'.dependencies]
whisper-rs = { version = "0.16.0", features = ["metal"] }
# existing objc2 / block2 / dispatch2 entries unchanged
```

Speech engines in scope are Whisper.cpp (CPU on Windows and Linux) and Chrome Web Speech (browser side). Sherpa-ONNX was removed from the app and is not part of this work.

### Tauri config

- `tauri.conf.json`: keeps `"macOSPrivateApi": true`; scripts pass explicit per-platform `--bundles`.
- `tauri.windows.conf.json` (new): `bundle.windows.nsis` and `wix` defaults, `webviewInstallMode: downloadBootstrapper` is not used because it makes the installer fetch from the network; use `embedBootstrapper`.
- `tauri.linux.conf.json` (new): `bundle.linux.deb.depends` for `libwebkit2gtk-4.1-0`, `libasound2t64 | libasound2` (Ubuntu 24.04 renamed the package).

The CSP already allows `http://ipc.localhost`, which Windows needs for Tauri IPC.

### Package scripts

```json
"bundle:release": "tauri build --bundles app,dmg --config src-tauri/tauri.release.conf.json",
"bundle:win": "tauri build --bundles nsis,msi",
"bundle:linux": "tauri build --bundles appimage,deb"
```

The existing `bundle:release` keeps `--bundles app` unless the DMG step is already scripted elsewhere; the first task checks how the DMG is produced today and preserves it.

### CI (`.github/workflows/ci.yml`)

The `rust` job becomes a matrix over `macos-latest`, `windows-latest`, `ubuntu-24.04` with `fail-fast: false`. Per-OS setup steps:

- macOS: `brew install cmake`.
- Linux: `apt-get install libwebkit2gtk-4.1-dev libgtk-3-dev libayatana-appindicator3-dev librsvg2-dev libasound2-dev libssl-dev cmake pkg-config build-essential`.
- Windows: `choco install cmake --installargs 'ADD_CMAKE_TO_PATH=System'`; use the preinstalled MSVC toolchain.

`check-no-http-client.sh` is a bash script; on Windows it runs under `shell: bash` (Git Bash). The `web` job stays on one runner (Linux, cheaper).

### Release workflow (`.github/workflows/release.yml`)

Trigger `push: tags: ['v*']`. Matrix build jobs run `pnpm tauri build` with the platform bundle list, then a rename step copies outputs to the fixed names:

| OS | Output |
| --- | --- |
| macOS | `OpenKinetic-macos-arm64.dmg` |
| Windows | `OpenKinetic-windows-x64.exe`, `OpenKinetic-windows-x64.msi` |
| Linux | `OpenKinetic-linux-x64.AppImage`, `OpenKinetic-linux-x64.deb` |

The publish job downloads all artifacts and runs `gh release create` or `gh release upload --clobber`. Permissions: `contents: write` on the publish job only.

### Rust source touch points

- `audio/loopback.rs`: the non-macOS `start` returns `AudioError::Backend` with a message built by `unsupported_platform_label(std::env::consts::OS)`. `error.rs` picks an OS-neutral hint for it.
- `audio/microphone.rs`: no change; non-macOS permission returns `Authorized`.
- Model and config directories: `config.rs` gets pure `data_dir_for` and `config_dir_for` functions per OS, because the paths are needed before the Tauri app exists, so `app_data_dir` is not usable.
- `tests/e2e_session` currently fails to compile on `main` (`SubtitlePayload::StyleChanged` not matched); it must be fixed so `cargo test` passes on all platforms.
- Overlay: `apply_level` already falls back to `set_always_on_top(true)`. On Linux Wayland, always-on-top is compositor-dependent; documented as a known limitation.

## Data Models

No runtime data model changes. The generated ts-rs types are unaffected, except if an error payload type changes, in which case `src/types/generated` is regenerated by `cargo test` and committed.

## Error Handling

- Missing model file: existing error carries the path; verify the message shows the platform-correct directory.
- System audio on Windows and Linux: unsupported-platform error shown in the panel; microphone stays usable.
- Release job failure: no publish job runs, so no partial release.
- Missing Linux system packages or Windows `cmake`: the CI step fails with the build tool's own error; setup steps are explicit to prevent this.

## Testing Strategy

Property-based testing does not fit this feature: the work is build configuration, packaging, and CI, with no new logic over a large input space.

- **Compile and unit tests:** `cargo test` on all three CI runners proves Requirements 1.4 and 5. Existing macOS-only tests stay behind `#[cfg(target_os = "macos")]`.
- **Example tests:** a unit test in `audio/loopback.rs` asserting the non-macOS unsupported-platform message contains the OS name, gated `#[cfg(not(target_os = "macos"))]`.
- **Config checks (smoke):** a Node test or script asserting `tauri.conf.json` has no `macOSPrivateApi` and `tauri.macos.conf.json` has it; Cargo manifest check that `metal` appears only under the macOS target table.
- **Integration:** a manual dry run of `release.yml` through `workflow_dispatch` on a branch, checking artifact names and that the publish job is skipped when one platform is forced to fail.
- **Manual verification:** install each artifact on a clean VM, launch, start microphone capture. Not automatable in CI.
- **Existing gates:** `pnpm typecheck`, `pnpm test`, `pnpm validate:ui` still run; no UI changes are planned.

## Requirement Coverage

| Requirement | Covered by |
| --- | --- |
| 1 | Cargo manifest, Tauri platform configs, CI matrix |
| 2 | `loopback.rs` message, existing `microphone.rs` fallback |
| 3 | Whisper CPU build, bundled native libraries, model path check |
| 4 | Model directory resolver, README |
| 5 | CI matrix |
| 6 | `release.yml` |
| 7 | Package scripts |
| 8 | README and `docs/setup-models.md` |


## Linux runner and glibc

The prebuilt ONNX Runtime that `ort-sys` downloads references glibc 2.38 symbols (`__isoc23_strtol`) and a newer libstdc++, so linking fails on Ubuntu 22.04. Linux builds run on `ubuntu-24.04`. Trade-off: the AppImage and `.deb` require glibc 2.39 or newer (Ubuntu 24.04+).
