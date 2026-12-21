use ::windows::core::Interface;
use ::windows::Win32::{
    Media::Audio::{
        eMultimedia, eRender, AudioSessionStateActive, IAudioSessionControl, IAudioSessionControl2,
        IAudioSessionManager2, IMMDeviceEnumerator, ISimpleAudioVolume, MMDeviceEnumerator,
    },
    System::Com::{
        CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED,
    },
};
use std::{sync::mpsc, thread};

pub struct ComScope;

impl ComScope {
    pub fn new() -> Result<Self, String> {
        unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok() }
            .map(|_| Self)
            .map_err(|e| format!("Could not initialize Windows audio: {e}"))
    }
}

impl Drop for ComScope {
    fn drop(&mut self) {
        unsafe {
            CoUninitialize();
        }
    }
}

// A dedicated thread owns all COM interfaces. The recording can end on a different
// thread, e.g. through Escape, a device error or the application shutdown handler.
pub struct DuckGuard {
    stop: mpsc::Sender<()>,
    worker: Option<thread::JoinHandle<()>>,
}

impl DuckGuard {
    pub fn start() -> Result<Self, String> {
        let (ready, result) = mpsc::sync_channel(1);
        let (stop, wait) = mpsc::channel();
        let worker = thread::Builder::new()
            .name("riplet-playback".into())
            .spawn(move || {
                let _com = match ComScope::new() {
                    Ok(com) => com,
                    Err(error) => {
                        let _ = ready.send(Err(error));
                        return;
                    }
                };
                let _levels = match active_output_levels() {
                    Ok(levels) => levels,
                    Err(_) => {
                        let _ = ready.send(Err(
                            "Could not lower other audio. Check your Windows output device."
                                .to_owned(),
                        ));
                        return;
                    }
                };
                let _ = ready.send(Ok(()));
                let _ = wait.recv();
            })
            .map_err(|e| e.to_string())?;
        result
            .recv_timeout(std::time::Duration::from_secs(2))
            .map_err(|_| "Windows audio did not respond.".to_owned())??;
        Ok(Self {
            stop,
            worker: Some(worker),
        })
    }
}

impl Drop for DuckGuard {
    fn drop(&mut self) {
        let _ = self.stop.send(());
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

fn active_output_levels() -> ::windows::core::Result<Vec<Level>> {
    unsafe {
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let output = devices.GetDefaultAudioEndpoint(eRender, eMultimedia)?;
        let mixer: IAudioSessionManager2 = output.Activate(CLSCTX_ALL, None)?;
        let sessions = mixer.GetSessionEnumerator()?;
        let mut levels = Vec::new();
        for index in 0..sessions.GetCount()? {
            // Sessions may close while enumerating.
            if let Ok(Some(level)) = sessions.GetSession(index).and_then(Level::lower) {
                levels.push(level);
            }
        }
        Ok(levels)
    }
}

struct Level {
    volume: ISimpleAudioVolume,
    original: f32,
    lowered: f32,
}

impl Level {
    fn lower(session: IAudioSessionControl) -> ::windows::core::Result<Option<Self>> {
        unsafe {
            let pid = session.cast::<IAudioSessionControl2>()?.GetProcessId()?;
            if pid == 0
                || pid == std::process::id()
                || session.GetState()? != AudioSessionStateActive
            {
                return Ok(None);
            }
            let volume = session.cast::<ISimpleAudioVolume>()?;
            let original = volume.GetMasterVolume()?;
            if original <= 0.0 || volume.GetMute()?.as_bool() {
                return Ok(None);
            }
            let lowered = original * 0.25;
            volume.SetMasterVolume(lowered, std::ptr::null())?;
            Ok(Some(Self {
                volume,
                original,
                lowered,
            }))
        }
    }
}

impl Drop for Level {
    fn drop(&mut self) {
        unsafe {
            // Leave volume adjustments made by the user during recording alone.
            if self
                .volume
                .GetMasterVolume()
                .is_ok_and(|v| (v - self.lowered).abs() < 0.0001)
            {
                let _ = self.volume.SetMasterVolume(self.original, std::ptr::null());
            }
        }
    }
}
