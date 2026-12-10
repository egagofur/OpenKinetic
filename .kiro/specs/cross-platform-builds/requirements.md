# Requirements Document

## Introduction

OpenKinetic currently ships only as a macOS Apple silicon DMG. This feature adds Windows and Linux installers built from the `main` branch. Scope is packaging and compilation: the app must compile, pass its tests, and bundle on all three operating systems, with microphone capture as the audio input on Windows and Linux. System audio capture (loopback) stays macOS-only and reports "unsupported" elsewhere.

## Glossary

- **Build_System**: The Cargo manifest (`src-tauri/Cargo.toml`), Tauri configuration files, and package scripts that compile and bundle OpenKinetic.
- **CI_Workflow**: The GitHub Actions workflow `.github/workflows/ci.yml`.
- **Release_Workflow**: A GitHub Actions workflow that builds installers and attaches them to a GitHub release.
- **Installer**: A distributable artifact: `.dmg` (macOS), `.msi` or NSIS `.exe` (Windows), `.AppImage` or `.deb` (Linux).
- **Target_Platform**: One of macOS (Apple silicon), Windows (x86_64), Linux (x86_64).
- **Speech_Engine**: The Whisper.cpp offline recognition code in `src-tauri/src/speech`. Chrome Web Speech runs in the browser and needs no native build work.
- **Audio_Layer**: The code in `src-tauri/src/audio` that captures microphone and system audio.
- **Model_Directory**: The per-user directory where the user places STT models manually.
- **README**: The project `README.md` and `docs/setup-models.md`.

## Requirements

### Requirement 1: Platform-gated native dependencies

**User Story:** As a developer, I want macOS-only dependencies confined to macOS, so that the app compiles on Windows and Linux.

#### Acceptance Criteria

1. WHERE the Target_Platform is macOS, THE Build_System SHALL enable the `metal` feature of `whisper-rs`.
2. WHERE the Target_Platform is Windows or Linux, THE Build_System SHALL compile without the `metal` feature of `whisper-rs`.
3. THE Build_System SHALL keep `macOSPrivateApi` in `tauri.conf.json` and the `macos-private-api` feature on the `tauri` dependency together, because `tauri-build` rejects a mismatch and ignores `cfg` target tables. The feature has no effect on Windows and Linux.
4. WHEN `cargo test` runs on Windows or Linux, THE Build_System SHALL complete with the same test set passing as on macOS, except tests gated to macOS.

### Requirement 2: Microphone capture on Windows and Linux

**User Story:** As a Windows or Linux user, I want live captions from my microphone, so that the app is usable on my system.

#### Acceptance Criteria

1. WHILE running on Windows or Linux, THE Audio_Layer SHALL capture the default input device through `cpal`.
2. WHILE running on Windows or Linux, THE Audio_Layer SHALL report the microphone permission as authorized without calling macOS APIs.
3. IF system audio capture is requested on Windows or Linux, THEN THE Audio_Layer SHALL return an unsupported-platform error that names the platform.
4. WHEN the panel receives the unsupported-platform error, THE Audio_Layer SHALL leave microphone capture available.

### Requirement 3: Offline speech engines on all platforms

**User Story:** As a user, I want offline recognition on every platform, so that captions work without network access.

#### Acceptance Criteria

1. WHERE the Target_Platform is Windows or Linux, THE Speech_Engine SHALL run Whisper.cpp inference on the CPU.
2. THE Installer SHALL contain every native shared library the Speech_Engine needs at runtime for its Target_Platform.
3. IF a required model file is missing from the Model_Directory, THEN THE Speech_Engine SHALL report a model-not-found error that includes the expected path.

### Requirement 4: Model directory per platform

**User Story:** As a user, I want to know where to put model files on my operating system, so that offline mode works.

#### Acceptance Criteria

1. THE Speech_Engine SHALL resolve the Model_Directory to the same per-user app data directory Tauri uses for identifier `dev.openkinetic.desktop` on the running platform (macOS `~/Library/Application Support`, Windows `%APPDATA%`, Linux `$XDG_DATA_HOME` or `~/.local/share`).
2. THE README SHALL list the Model_Directory path for macOS, Windows, and Linux.

### Requirement 5: Continuous integration on three platforms

**User Story:** As a maintainer, I want every push verified on macOS, Windows, and Linux, so that platform regressions are caught before release.

#### Acceptance Criteria

1. WHEN a push or pull request occurs, THE CI_Workflow SHALL run the Rust job on macOS, Windows, and Linux runners.
2. WHEN the CI_Workflow runs on Linux, THE CI_Workflow SHALL install the system packages required by Tauri and `cmake` before building.
3. WHEN the CI_Workflow runs on Windows, THE CI_Workflow SHALL provide `cmake` before building.
4. THE CI_Workflow SHALL run the no-outbound-network check and the generated-types check on every platform that supports them.
5. IF any platform job fails, THEN THE CI_Workflow SHALL report the workflow as failed.

### Requirement 6: Release installers

**User Story:** As a maintainer, I want one release run to produce installers for all platforms, so that users can download them from the GitHub release.

#### Acceptance Criteria

1. WHEN a tag matching `v*` is pushed, THE Release_Workflow SHALL build Installers for macOS, Windows, and Linux.
2. THE Release_Workflow SHALL produce a `.dmg` for macOS, an NSIS `.exe` and a `.msi` for Windows, and an `.AppImage` and a `.deb` for Linux.
3. THE Release_Workflow SHALL name each Installer `OpenKinetic-<os>-<arch>.<ext>` without a version component, so that `releases/latest/download` links stay stable.
4. WHEN all platform builds succeed, THE Release_Workflow SHALL attach every Installer to the GitHub release for the tag.
5. IF a platform build fails, THEN THE Release_Workflow SHALL not publish a partial release.
6. THE Release_Workflow SHALL run on the `main` branch history and SHALL NOT upload any model files.

### Requirement 7: Local build commands

**User Story:** As a contributor, I want a package script per platform, so that I can build an installer locally.

#### Acceptance Criteria

1. THE Build_System SHALL provide `pnpm bundle:release` for macOS that keeps its current output.
2. THE Build_System SHALL provide a script that builds the Windows Installers and a script that builds the Linux Installers.
3. WHEN a platform script runs on its own platform, THE Build_System SHALL write Installers under `src-tauri/target/release/bundle`.

### Requirement 8: Documentation

**User Story:** As a user, I want install instructions for my operating system, so that I can run OpenKinetic.

#### Acceptance Criteria

1. THE README SHALL provide download links for macOS, Windows, and Linux Installers.
2. THE README SHALL state that system audio capture is macOS-only and that Windows and Linux use the microphone.
3. THE README SHALL list build prerequisites for each Target_Platform.
4. THE README SHALL state that Windows and Linux Installers are unsigned and describe the expected OS warning.


## Note: Linux baseline

Linux Installers are built on Ubuntu 24.04 and require glibc 2.39 or newer, because the prebuilt ONNX Runtime does not link on older glibc.
