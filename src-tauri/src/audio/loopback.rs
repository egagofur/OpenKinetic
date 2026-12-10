//! System audio capture on macOS (Requirement 1).
//! macOS 14.2+ selects Core Audio Process Taps, macOS 13.0 to 14.1 selects ScreenCaptureKit.
//! Process Taps is not implemented yet: `LoopbackSource` runs ScreenCaptureKit for both (see `docs/permissions.md`).

use std::cmp::Ordering;

use super::{AudioError, AudioSource, DeviceFormat, Permission, RawProducer, SourceKind, SAMPLE_RATE};

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct MacosVersion {
    pub major: u32,
    pub minor: u32,
}

impl MacosVersion {
    pub const fn new(major: u32, minor: u32) -> Self {
        Self { major, minor }
    }

    /// Parses "14.2", "14.2.1" or "15".
    pub fn parse(s: &str) -> Option<Self> {
        let mut it = s.trim().split('.');
        let major = it.next()?.parse().ok()?;
        let minor = it.next().map(|m| m.parse().ok()).unwrap_or(Some(0))?;
        Some(Self { major, minor })
    }

    /// Reads the running macOS version through `sw_vers`.
    pub fn current() -> Option<Self> {
        let out = std::process::Command::new("sw_vers").arg("-productVersion").output().ok()?;
        Self::parse(std::str::from_utf8(&out.stdout).ok()?)
    }
}

impl PartialOrd for MacosVersion {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for MacosVersion {
    fn cmp(&self, other: &Self) -> Ordering {
        (self.major, self.minor).cmp(&(other.major, other.minor))
    }
}

impl std::fmt::Display for MacosVersion {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}.{}", self.major, self.minor)
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum LoopbackBackend {
    ProcessTaps,
    ScreenCaptureKit,
}

pub fn select_loopback_backend(macos: MacosVersion) -> Result<LoopbackBackend, AudioError> {
    if macos >= MacosVersion::new(14, 2) {
        Ok(LoopbackBackend::ProcessTaps)
    } else if macos >= MacosVersion::new(13, 0) {
        Ok(LoopbackBackend::ScreenCaptureKit)
    } else {
        Err(AudioError::Unsupported { macos: macos.to_string() })
    }
}

/// Detail text for system audio requested on a non-macOS platform; `os` is `std::env::consts::OS`.
/// `AudioError::Backend` carries it so the "macOS {version}" prefix of `Unsupported` is not added.
pub fn unsupported_platform_label(os: &str) -> String {
    format!("{}, platform ini {os}", crate::error::SYSTEM_AUDIO_MACOS_ONLY)
}

/// Process Taps needs aggregate-device plumbing that is not written yet.
pub const PROCESS_TAPS_IMPLEMENTED: bool = false;

/// Maps a ScreenCaptureKit failure message to a permission error when TCC refused it.
pub fn map_sck_failure(message: &str) -> AudioError {
    let m = message.to_lowercase();
    if ["permission", "declined", "not authorized", "tcc", "-3801"].iter().any(|k| m.contains(k)) {
        AudioError::PermissionDenied { permission: Permission::ScreenRecording }
    } else {
        AudioError::Backend { source_message: message.to_string() }
    }
}

pub struct LoopbackSource {
    selected: LoopbackBackend,
    #[cfg(target_os = "macos")]
    running: Option<sck::Running>,
}

impl LoopbackSource {
    pub fn new(macos: MacosVersion) -> Result<Self, AudioError> {
        let selected = select_loopback_backend(macos)?;
        Ok(Self {
            selected,
            #[cfg(target_os = "macos")]
            running: None,
        })
    }

    pub fn selected_backend(&self) -> LoopbackBackend {
        self.selected
    }

    /// The backend that actually captures. Differs from `selected_backend` until Process Taps exists.
    pub fn active_backend(&self) -> LoopbackBackend {
        match self.selected {
            LoopbackBackend::ProcessTaps if !PROCESS_TAPS_IMPLEMENTED => LoopbackBackend::ScreenCaptureKit,
            other => other,
        }
    }
}

#[cfg(target_os = "macos")]
mod sck {
    use super::*;
    use std::ffi::c_void;
    use std::ptr::NonNull;
    use std::sync::mpsc;
    use std::time::Duration;

    use block2::RcBlock;
    use dispatch2::DispatchQueue;
    use objc2::rc::Retained;
    use objc2::runtime::ProtocolObject;
    use objc2::{define_class, msg_send, AnyThread, DefinedClass};
    use objc2_core_media::CMSampleBuffer;
    use objc2_foundation::{NSArray, NSError, NSObject, NSObjectProtocol};
    use objc2_screen_capture_kit::{
        SCContentFilter, SCDisplay, SCShareableContent, SCStream, SCStreamConfiguration, SCStreamOutput, SCStreamOutputType,
        SCWindow,
    };

    /// SCStreamErrorUserDeclined: the user (or TCC policy) refused screen/audio recording.
    const USER_DECLINED: isize = -3801;

    pub struct Ivars {
        out: RawProducer,
    }

    define_class!(
        #[unsafe(super(NSObject))]
        #[name = "OKAudioOutput"]
        #[ivars = Ivars]
        pub struct AudioOutput;

        unsafe impl NSObjectProtocol for AudioOutput {}

        unsafe impl SCStreamOutput for AudioOutput {
            #[unsafe(method(stream:didOutputSampleBuffer:ofType:))]
            fn did_output(&self, _stream: &SCStream, sample: &CMSampleBuffer, kind: SCStreamOutputType) {
                if kind != SCStreamOutputType::Audio {
                    return;
                }
                // SAFETY: `sample` is valid for the duration of the callback.
                let Some(block) = (unsafe { sample.data_buffer() }) else { return };
                // SAFETY: plain accessor on a retained CMBlockBuffer.
                let total = unsafe { block.data_length() };
                // The stream is configured for 16 kHz mono float32, so the block holds every sample.
                let mut bytes = [0u8; 4096];
                let mut floats = [0.0f32; 1024];
                let mut offset = 0;
                while offset < total {
                    let n = (total - offset).min(bytes.len()) & !3;
                    if n == 0 {
                        break;
                    }
                    // SAFETY: `bytes` has room for `n` bytes and `offset + n <= total`.
                    let status = unsafe {
                        block.copy_data_bytes(offset, n, NonNull::new_unchecked(bytes.as_mut_ptr().cast::<c_void>()))
                    };
                    if status != 0 {
                        return;
                    }
                    for (i, b) in bytes[..n].chunks_exact(4).enumerate() {
                        floats[i] = f32::from_le_bytes([b[0], b[1], b[2], b[3]]);
                    }
                    self.ivars().out.push_slice(&floats[..n / 4]);
                    offset += n;
                }
            }
        }
    );

    impl AudioOutput {
        fn new(out: RawProducer) -> Retained<Self> {
            let this = Self::alloc().set_ivars(Ivars { out });
            // SAFETY: NSObject's designated initializer.
            unsafe { msg_send![super(this), init] }
        }
    }

    /// Owns the running stream. ScreenCaptureKit objects may be used from any thread; they are only
    /// touched from `start` and `stop`, which the session serializes.
    pub struct Running {
        stream: Retained<SCStream>,
        _output: Retained<AudioOutput>,
        _queue: dispatch2::DispatchRetained<DispatchQueue>,
    }

    // SAFETY: see the struct docs.
    unsafe impl Send for Running {}

    fn describe(err: *mut NSError) -> String {
        if err.is_null() {
            return String::new();
        }
        // SAFETY: non-null NSError pointer passed by ScreenCaptureKit to its completion handler.
        let err = unsafe { &*err };
        let code = err.code();
        if code == USER_DECLINED {
            return "user declined TCC for screen recording (code -3801)".to_string();
        }
        format!("{} (code {code})", err.localizedDescription())
    }

    fn first_display() -> Result<Retained<SCDisplay>, AudioError> {
        let (tx, rx) = mpsc::channel::<Result<Retained<SCShareableContent>, String>>();
        let block = RcBlock::new(move |content: *mut SCShareableContent, err: *mut NSError| {
            let r = if content.is_null() {
                Err(describe(err))
            } else {
                // SAFETY: non-null content pointer is valid for the callback; retain to keep it.
                Ok(unsafe { Retained::retain(content) }.expect("non-null"))
            };
            let _ = tx.send(r);
        });
        // SAFETY: block matches the documented completion handler signature.
        unsafe { SCShareableContent::getShareableContentWithCompletionHandler(&block) };
        // The first call can wait on the macOS permission prompt.
        let content = rx
            .recv_timeout(Duration::from_secs(120))
            .map_err(|_| AudioError::Backend { source_message: "timed out waiting for ScreenCaptureKit".into() })?
            .map_err(|m| map_sck_failure(&m))?;
        // SAFETY: plain accessors.
        let displays = unsafe { content.displays() };
        displays
            .firstObject()
            .ok_or_else(|| AudioError::Backend { source_message: "no display available for ScreenCaptureKit".into() })
    }

    pub fn start(out: RawProducer) -> Result<Running, AudioError> {
        let display = first_display()?;
        // SAFETY: standard ScreenCaptureKit object construction.
        let (stream, output, queue) = unsafe {
            let no_windows: Retained<NSArray<SCWindow>> = NSArray::new();
            let filter = SCContentFilter::initWithDisplay_excludingWindows(SCContentFilter::alloc(), &display, &no_windows);
            let config = SCStreamConfiguration::new();
            config.setWidth(2);
            config.setHeight(2);
            config.setCapturesAudio(true);
            config.setExcludesCurrentProcessAudio(true);
            config.setSampleRate(SAMPLE_RATE as isize);
            config.setChannelCount(1);
            let stream = SCStream::initWithFilter_configuration_delegate(SCStream::alloc(), &filter, &config, None);
            let output = AudioOutput::new(out);
            let queue = DispatchQueue::new("dev.openkinetic.system-audio", None);
            stream
                .addStreamOutput_type_sampleHandlerQueue_error(
                    ProtocolObject::from_ref(&*output),
                    SCStreamOutputType::Audio,
                    Some(&queue),
                )
                .map_err(|e| map_sck_failure(&e.localizedDescription().to_string()))?;
            (stream, output, queue)
        };

        let (tx, rx) = mpsc::channel::<String>();
        let block = RcBlock::new(move |err: *mut NSError| {
            let _ = tx.send(describe(err));
        });
        // SAFETY: block matches the documented completion handler signature.
        unsafe { stream.startCaptureWithCompletionHandler(Some(&block)) };
        let message = rx
            .recv_timeout(Duration::from_secs(120))
            .map_err(|_| AudioError::Backend { source_message: "timed out starting ScreenCaptureKit".into() })?;
        if !message.is_empty() {
            return Err(map_sck_failure(&message));
        }
        Ok(Running { stream, _output: output, _queue: queue })
    }

    pub fn stop(running: Running) {
        let (tx, rx) = mpsc::channel::<()>();
        let block = RcBlock::new(move |_err: *mut NSError| {
            let _ = tx.send(());
        });
        // SAFETY: block matches the documented completion handler signature.
        unsafe { running.stream.stopCaptureWithCompletionHandler(Some(&block)) };
        // Requirement 1.5: release within one second.
        let _ = rx.recv_timeout(Duration::from_millis(900));
    }
}

impl AudioSource for LoopbackSource {
    fn kind(&self) -> SourceKind {
        SourceKind::System
    }

    #[cfg(target_os = "macos")]
    fn start(&mut self, out: RawProducer) -> Result<DeviceFormat, AudioError> {
        self.running = Some(sck::start(out)?);
        Ok(DeviceFormat { sample_rate: SAMPLE_RATE, channels: 1 })
    }

    #[cfg(not(target_os = "macos"))]
    fn start(&mut self, _out: RawProducer) -> Result<DeviceFormat, AudioError> {
        Err(AudioError::Backend { source_message: unsupported_platform_label(std::env::consts::OS) })
    }

    fn stop(&mut self) {
        #[cfg(target_os = "macos")]
        if let Some(running) = self.running.take() {
            sck::stop(running);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backend_selection_by_version() {
        let sel = |a, b| select_loopback_backend(MacosVersion::new(a, b));
        assert_eq!(sel(13, 0), Ok(LoopbackBackend::ScreenCaptureKit));
        assert_eq!(sel(13, 6), Ok(LoopbackBackend::ScreenCaptureKit));
        assert_eq!(sel(14, 1), Ok(LoopbackBackend::ScreenCaptureKit));
        assert_eq!(sel(14, 2), Ok(LoopbackBackend::ProcessTaps));
        assert_eq!(sel(15, 0), Ok(LoopbackBackend::ProcessTaps));
        assert_eq!(sel(26, 0), Ok(LoopbackBackend::ProcessTaps));
        assert_eq!(sel(12, 7), Err(AudioError::Unsupported { macos: "12.7".into() }));
    }

    #[test]
    fn unsupported_macos_cannot_create_a_source() {
        assert!(LoopbackSource::new(MacosVersion::new(12, 0)).is_err());
        let err: crate::error::AppError = LoopbackSource::new(MacosVersion::new(12, 0)).err().unwrap().into();
        assert!(crate::error::to_payload(&err).hint.contains("13"));
    }

    #[test]
    fn version_parsing() {
        assert_eq!(MacosVersion::parse("14.2.1"), Some(MacosVersion::new(14, 2)));
        assert_eq!(MacosVersion::parse("15"), Some(MacosVersion::new(15, 0)));
        assert_eq!(MacosVersion::parse("27.2\n"), Some(MacosVersion::new(27, 2)));
        assert_eq!(MacosVersion::parse("abc"), None);
    }

    #[test]
    fn permission_denied_names_the_missing_permission() {
        for msg in ["The user declined TCCs for application", "Permission denied", "error -3801"] {
            let err = map_sck_failure(msg);
            assert_eq!(err, AudioError::PermissionDenied { permission: Permission::ScreenRecording }, "{msg}");
            assert!(err.to_string().contains("Screen & System Audio Recording"));
        }
        assert!(matches!(map_sck_failure("display unavailable"), AudioError::Backend { .. }));
    }

    #[test]
    fn process_taps_falls_back_until_implemented() {
        let src = LoopbackSource::new(MacosVersion::new(15, 0)).unwrap();
        assert_eq!(src.selected_backend(), LoopbackBackend::ProcessTaps);
        assert_eq!(src.active_backend(), LoopbackBackend::ScreenCaptureKit);
    }

    #[test]
    fn unsupported_platform_label_names_os_and_macos_only() {
        for os in ["windows", "linux"] {
            let label = unsupported_platform_label(os);
            assert!(label.contains(os), "{label}");
            assert!(label.contains(crate::error::SYSTEM_AUDIO_MACOS_ONLY), "{label}");
        }
    }

    #[test]
    fn non_macos_label_gives_microphone_hint_and_macos_detail_keeps_update_hint() {
        use crate::error::{to_payload, AppError};
        let hint = to_payload(&AppError::UnsupportedPlatform { detail: unsupported_platform_label("linux") }).hint;
        assert!(hint.contains("mikrofon"), "{hint}");
        assert!(!hint.contains("Perbarui macOS"), "{hint}");
        let old = to_payload(&AppError::UnsupportedPlatform { detail: "macOS 12.7".into() }).hint;
        assert!(old.contains("Perbarui macOS"), "{old}");
    }

    #[cfg(not(target_os = "macos"))]
    #[test]
    fn start_on_non_macos_reports_macos_only() {
        let mut src = LoopbackSource::new(MacosVersion::new(14, 2)).unwrap();
        let (p, _c) = crate::audio::raw_channel(4);
        let err = src.start(p).unwrap_err();
        let payload = crate::error::to_payload(&crate::error::AppError::from(err));
        assert!(payload.message.contains(crate::error::SYSTEM_AUDIO_MACOS_ONLY), "{}", payload.message);
    }

    #[test]
    #[ignore = "needs Screen & System Audio Recording permission on a signed .app, and audio playing"]
    fn real_capture_for_5_seconds_then_stops_within_1s() {
        let mut src = LoopbackSource::new(MacosVersion::current().expect("version")).expect("source");
        let (p, c) = crate::audio::raw_channel(256);
        src.start(p).expect("start");
        std::thread::sleep(std::time::Duration::from_secs(5));
        let got = std::iter::from_fn(|| c.pop()).count();
        let t = std::time::Instant::now();
        src.stop();
        assert!(t.elapsed() < std::time::Duration::from_secs(1));
        assert!(got > 0, "no audio blocks received");
    }
}
