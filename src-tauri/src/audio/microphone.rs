//! Microphone capture through CPAL (Requirement 2). Hardware access sits behind `DeviceEnumerator`
//! so error paths are testable without a microphone.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::Arc;
use std::thread::JoinHandle;

use super::{AudioError, AudioSource, DeviceFormat, Permission, RawProducer, SourceKind};

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum MicAuth {
    Authorized,
    NotDetermined,
    Denied,
}

pub trait MicPermission: Send {
    fn status(&self) -> MicAuth;
}

/// Reads the real macOS TCC state for the microphone.
pub struct SystemMicPermission;

impl MicPermission for SystemMicPermission {
    #[cfg(target_os = "macos")]
    fn status(&self) -> MicAuth {
        use objc2_av_foundation::{AVAuthorizationStatus, AVCaptureDevice, AVMediaTypeAudio};
        // SAFETY: AVMediaTypeAudio is a valid media type constant for this call.
        let status = unsafe {
            match AVMediaTypeAudio {
                Some(t) => AVCaptureDevice::authorizationStatusForMediaType(t),
                None => return MicAuth::NotDetermined,
            }
        };
        match status {
            AVAuthorizationStatus::Authorized => MicAuth::Authorized,
            AVAuthorizationStatus::NotDetermined => MicAuth::NotDetermined,
            _ => MicAuth::Denied,
        }
    }

    #[cfg(not(target_os = "macos"))]
    fn status(&self) -> MicAuth {
        MicAuth::Authorized
    }
}

/// Keeps a stream alive. Dropping it stops capture.
pub struct StreamGuard(Option<Box<dyn FnOnce() + Send>>);

impl StreamGuard {
    pub fn new(on_stop: impl FnOnce() + Send + 'static) -> Self {
        Self(Some(Box::new(on_stop)))
    }
}

impl Drop for StreamGuard {
    fn drop(&mut self) {
        if let Some(stop) = self.0.take() {
            stop();
        }
    }
}

pub trait InputDevice: Send {
    fn format(&self) -> DeviceFormat;
    /// Starts delivering interleaved f32 samples to `out`. Sets `lost` if the device disappears.
    fn open(&self, out: RawProducer, lost: Arc<AtomicBool>) -> Result<StreamGuard, AudioError>;
}

/// One input device as shown in the picker.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct DeviceInfo {
    pub name: String,
    pub is_default: bool,
}

pub trait DeviceEnumerator: Send {
    fn default_input(&self) -> Result<Box<dyn InputDevice>, AudioError>;
    fn list_inputs(&self) -> Vec<DeviceInfo>;
    /// Exact name match. Fails with `DeviceNotFound` listing what exists (Requirement 17.1).
    fn input_named(&self, name: &str) -> Result<Box<dyn InputDevice>, AudioError>;
}

pub struct MicrophoneSource {
    enumerator: Box<dyn DeviceEnumerator>,
    permission: Box<dyn MicPermission>,
    guard: Option<StreamGuard>,
    lost: Arc<AtomicBool>,
    lost_reported: bool,
    device: Option<String>,
}

impl MicrophoneSource {
    pub fn new(enumerator: impl DeviceEnumerator + 'static) -> Self {
        Self::with_permission(enumerator, SystemMicPermission)
    }

    pub fn with_permission(enumerator: impl DeviceEnumerator + 'static, permission: impl MicPermission + 'static) -> Self {
        Self {
            enumerator: Box::new(enumerator),
            permission: Box::new(permission),
            guard: None,
            lost: Arc::new(AtomicBool::new(false)),
            lost_reported: false,
            device: None,
        }
    }

    /// Capture from the named device instead of the system default.
    pub fn with_device(mut self, name: impl Into<String>) -> Self {
        self.device = Some(name.into());
        self
    }
}

impl AudioSource for MicrophoneSource {
    fn kind(&self) -> SourceKind {
        SourceKind::Mic
    }

    fn start(&mut self, out: RawProducer) -> Result<DeviceFormat, AudioError> {
        if self.permission.status() == MicAuth::Denied {
            return Err(AudioError::PermissionDenied { permission: Permission::Microphone });
        }
        let device = match &self.device {
            Some(name) => self.enumerator.input_named(name)?,
            None => self.enumerator.default_input()?,
        };
        let format = device.format();
        self.lost.store(false, Ordering::SeqCst);
        self.lost_reported = false;
        self.guard = Some(device.open(out, self.lost.clone())?);
        Ok(format)
    }

    fn stop(&mut self) {
        self.guard = None;
    }

    fn poll_error(&mut self) -> Option<AudioError> {
        if self.lost.load(Ordering::SeqCst) && !self.lost_reported {
            self.lost_reported = true;
            return Some(AudioError::DeviceLost);
        }
        None
    }
}

/// Real hardware through CPAL.
pub struct CpalEnumerator;

struct CpalInput {
    device: cpal::Device,
    format: DeviceFormat,
}

/// Input devices on the default host, with the system default marked.
pub fn list_input_devices() -> Vec<DeviceInfo> {
    CpalEnumerator.list_inputs()
}

fn device_name(d: &cpal::Device) -> Option<String> {
    use cpal::traits::DeviceTrait;
    d.description().ok().map(|x| x.name().to_string())
}

impl CpalEnumerator {
    fn open(device: cpal::Device) -> Result<Box<dyn InputDevice>, AudioError> {
        use cpal::traits::DeviceTrait;
        let cfg = device.default_input_config().map_err(|e| match e {
            cpal::DefaultStreamConfigError::DeviceNotAvailable => AudioError::NoInputDevice,
            other => AudioError::Backend { source_message: other.to_string() },
        })?;
        let format = DeviceFormat { sample_rate: cfg.sample_rate(), channels: cfg.channels() };
        Ok(Box::new(CpalInput { device, format }))
    }
}

impl DeviceEnumerator for CpalEnumerator {
    fn list_inputs(&self) -> Vec<DeviceInfo> {
        use cpal::traits::{DeviceTrait, HostTrait};
        let host = cpal::default_host();
        let default = host.default_input_device().and_then(|d| device_name(&d));
        let mut v: Vec<DeviceInfo> = host
            .input_devices()
            .map(|it| {
                it.filter(|d| d.default_input_config().is_ok())
                    .filter_map(|d| device_name(&d))
                    .map(|name| DeviceInfo { is_default: default.as_deref() == Some(name.as_str()), name })
                    .collect()
            })
            .unwrap_or_default();
        v.dedup_by(|a, b| a.name == b.name);
        v
    }

    fn input_named(&self, name: &str) -> Result<Box<dyn InputDevice>, AudioError> {
        use cpal::traits::HostTrait;
        let host = cpal::default_host();
        if let Ok(it) = host.input_devices() {
            for d in it {
                if device_name(&d).as_deref() == Some(name) {
                    return Self::open(d);
                }
            }
        }
        Err(AudioError::DeviceNotFound { name: name.to_string(), available: self.list_inputs().into_iter().map(|d| d.name).collect() })
    }

    fn default_input(&self) -> Result<Box<dyn InputDevice>, AudioError> {
        use cpal::traits::{DeviceTrait, HostTrait};
        let device = cpal::default_host().default_input_device().ok_or(AudioError::NoInputDevice)?;
        let cfg = device.default_input_config().map_err(|e| match e {
            cpal::DefaultStreamConfigError::DeviceNotAvailable => AudioError::NoInputDevice,
            other => AudioError::Backend { source_message: other.to_string() },
        })?;
        let format = DeviceFormat { sample_rate: cfg.sample_rate(), channels: cfg.channels() };
        Ok(Box::new(CpalInput { device, format }))
    }
}

impl InputDevice for CpalInput {
    fn format(&self) -> DeviceFormat {
        self.format
    }

    fn open(&self, out: RawProducer, lost: Arc<AtomicBool>) -> Result<StreamGuard, AudioError> {
        use cpal::traits::{DeviceTrait, StreamTrait};
        // cpal::Stream is not Send on macOS, so one thread builds it, owns it, and drops it on stop.
        let device = self.device.clone();
        let (ready_tx, ready_rx) = mpsc::channel::<Result<(), AudioError>>();
        let (stop_tx, stop_rx) = mpsc::channel::<()>();
        let handle: JoinHandle<()> = std::thread::Builder::new()
            .name("openkinetic-mic".into())
            .spawn(move || {
                let built = (|| {
                    let cfg = device
                        .default_input_config()
                        .map_err(|e| AudioError::Backend { source_message: e.to_string() })?;
                    let lost_cb = lost.clone();
                    let stream = device
                        .build_input_stream(
                            &cfg.config(),
                            move |data: &[f32], _| out.push_slice(data),
                            move |err| {
                                if matches!(err, cpal::StreamError::DeviceNotAvailable | cpal::StreamError::StreamInvalidated) {
                                    lost_cb.store(true, Ordering::SeqCst);
                                }
                            },
                            None,
                        )
                        .map_err(|e| match e {
                            cpal::BuildStreamError::DeviceNotAvailable => AudioError::NoInputDevice,
                            other => AudioError::Backend { source_message: other.to_string() },
                        })?;
                    stream.play().map_err(|e| AudioError::Backend { source_message: e.to_string() })?;
                    Ok::<_, AudioError>(stream)
                })();
                match built {
                    Ok(stream) => {
                        let _ = ready_tx.send(Ok(()));
                        let _ = stop_rx.recv();
                        drop(stream);
                    }
                    Err(e) => {
                        let _ = ready_tx.send(Err(e));
                    }
                }
            })
            .map_err(|e| AudioError::Backend { source_message: e.to_string() })?;
        match ready_rx.recv() {
            Ok(Ok(())) => Ok(StreamGuard::new(move || {
                let _ = stop_tx.send(());
                let _ = handle.join();
            })),
            Ok(Err(e)) => {
                let _ = handle.join();
                Err(e)
            }
            Err(_) => Err(AudioError::Backend { source_message: "microphone thread exited early".into() }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::raw_channel;
    use std::sync::atomic::AtomicUsize;
    use std::sync::Mutex;

    struct Shared {
        opened: AtomicUsize,
        closed: AtomicUsize,
        lost: Mutex<Option<Arc<AtomicBool>>>,
        out: Mutex<Option<RawProducer>>,
        picked: Mutex<Option<String>>,
    }

    struct FakeDevice(Arc<Shared>);
    impl InputDevice for FakeDevice {
        fn format(&self) -> DeviceFormat {
            DeviceFormat { sample_rate: 48_000, channels: 1 }
        }
        fn open(&self, out: RawProducer, lost: Arc<AtomicBool>) -> Result<StreamGuard, AudioError> {
            self.0.opened.fetch_add(1, Ordering::SeqCst);
            *self.0.lost.lock().unwrap() = Some(lost);
            *self.0.out.lock().unwrap() = Some(out);
            let s = self.0.clone();
            Ok(StreamGuard::new(move || {
                s.closed.fetch_add(1, Ordering::SeqCst);
            }))
        }
    }

    struct FakeEnum(Arc<Shared>, bool);
    impl DeviceEnumerator for FakeEnum {
        fn default_input(&self) -> Result<Box<dyn InputDevice>, AudioError> {
            if self.1 {
                Ok(Box::new(FakeDevice(self.0.clone())))
            } else {
                Err(AudioError::NoInputDevice)
            }
        }
        fn list_inputs(&self) -> Vec<DeviceInfo> {
            vec![DeviceInfo { name: "Wireless microphone".into(), is_default: true }, DeviceInfo { name: "MacBook Pro Microphone".into(), is_default: false }]
        }
        fn input_named(&self, name: &str) -> Result<Box<dyn InputDevice>, AudioError> {
            self.0.picked.lock().unwrap().replace(name.to_string());
            if self.list_inputs().iter().any(|d| d.name == name) {
                Ok(Box::new(FakeDevice(self.0.clone())))
            } else {
                Err(AudioError::DeviceNotFound { name: name.into(), available: self.list_inputs().into_iter().map(|d| d.name).collect() })
            }
        }
    }

    struct Perm(MicAuth);
    impl MicPermission for Perm {
        fn status(&self) -> MicAuth {
            self.0
        }
    }

    fn shared() -> Arc<Shared> {
        Arc::new(Shared { opened: AtomicUsize::new(0), closed: AtomicUsize::new(0), lost: Mutex::new(None), out: Mutex::new(None), picked: Mutex::new(None) })
    }

    #[test]
    fn no_input_device_reports_no_input_device() {
        let mut src = MicrophoneSource::with_permission(FakeEnum(shared(), false), Perm(MicAuth::Authorized));
        let (p, _c) = raw_channel(4);
        assert_eq!(src.start(p), Err(AudioError::NoInputDevice));
    }

    #[test]
    fn permission_denied_names_the_microphone_permission() {
        let s = shared();
        let mut src = MicrophoneSource::with_permission(FakeEnum(s.clone(), true), Perm(MicAuth::Denied));
        let (p, _c) = raw_channel(4);
        let err = src.start(p).unwrap_err();
        assert_eq!(err, AudioError::PermissionDenied { permission: Permission::Microphone });
        assert!(err.to_string().contains("Microphone"));
        assert_eq!(s.opened.load(Ordering::SeqCst), 0, "device must not open without permission");
        let app: crate::error::AppError = err.into();
        assert!(crate::error::to_payload(&app).hint.contains("Microphone"));
    }

    #[test]
    fn undetermined_permission_still_starts_so_macos_can_prompt() {
        let mut src = MicrophoneSource::with_permission(FakeEnum(shared(), true), Perm(MicAuth::NotDetermined));
        let (p, _c) = raw_channel(4);
        assert!(src.start(p).is_ok());
    }

    #[test]
    fn samples_reach_the_raw_consumer() {
        let s = shared();
        let mut src = MicrophoneSource::with_permission(FakeEnum(s.clone(), true), Perm(MicAuth::Authorized));
        let (p, c) = raw_channel(4);
        let fmt = src.start(p).unwrap();
        assert_eq!(fmt, DeviceFormat { sample_rate: 48_000, channels: 1 });
        s.out.lock().unwrap().as_ref().unwrap().push_slice(&[0.1, 0.2, 0.3]);
        let block = c.pop().unwrap();
        assert_eq!(&block.samples[..block.len], &[0.1, 0.2, 0.3]);
    }

    #[test]
    fn named_device_is_selected() {
        let s = shared();
        let mut src = MicrophoneSource::with_permission(FakeEnum(s.clone(), true), Perm(MicAuth::Authorized)).with_device("MacBook Pro Microphone");
        let (p, _c) = raw_channel(4);
        src.start(p).unwrap();
        assert_eq!(s.picked.lock().unwrap().as_deref(), Some("MacBook Pro Microphone"));
        let s2 = shared();
        let mut default = MicrophoneSource::with_permission(FakeEnum(s2.clone(), true), Perm(MicAuth::Authorized));
        let (p, _c) = raw_channel(4);
        default.start(p).unwrap();
        assert!(s2.picked.lock().unwrap().is_none(), "no name means the system default");
    }

    #[test]
    fn unknown_device_error_names_device_and_lists_available() {
        let mut src = MicrophoneSource::with_permission(FakeEnum(shared(), true), Perm(MicAuth::Authorized)).with_device("Hollyland");
        let (p, _c) = raw_channel(4);
        let err = src.start(p).unwrap_err();
        assert!(matches!(&err, AudioError::DeviceNotFound { name, available } if name == "Hollyland" && available.len() == 2));
        let payload = crate::error::to_payload(&crate::error::AppError::from(err));
        assert_eq!((payload.component.as_str(), payload.code.as_str()), ("audio", "InputDeviceNotFound"));
        assert!(payload.message.contains("Hollyland"));
        assert!(payload.hint.contains("Wireless microphone") && payload.hint.contains("MacBook Pro Microphone"));
    }

    #[test]
    #[ignore = "needs an audio input device"]
    fn real_device_list_marks_exactly_one_default() {
        let list = list_input_devices();
        assert!(!list.is_empty());
        assert_eq!(list.iter().filter(|d| d.is_default).count(), 1, "{list:?}");
    }

    #[test]
    fn device_lost_stops_session_without_panic() {
        let s = shared();
        let mut src = MicrophoneSource::with_permission(FakeEnum(s.clone(), true), Perm(MicAuth::Authorized));
        let (p, _c) = raw_channel(4);
        src.start(p).unwrap();
        assert_eq!(src.poll_error(), None);
        s.lost.lock().unwrap().as_ref().unwrap().store(true, Ordering::SeqCst);
        assert_eq!(src.poll_error(), Some(AudioError::DeviceLost));
        assert_eq!(src.poll_error(), None, "reported once");
        src.stop();
        src.stop();
        assert_eq!(s.closed.load(Ordering::SeqCst), 1, "stream released exactly once");
    }

    #[test]
    #[ignore = "needs a real microphone and granted permission"]
    fn real_default_mic_opens_and_stops_quickly() {
        let mut src = MicrophoneSource::new(CpalEnumerator);
        let (p, c) = raw_channel(64);
        let fmt = src.start(p).expect("start");
        std::thread::sleep(std::time::Duration::from_millis(500));
        assert!(fmt.sample_rate > 0 && c.pop().is_some());
        let t = std::time::Instant::now();
        src.stop();
        assert!(t.elapsed() < std::time::Duration::from_secs(1));
    }
}
