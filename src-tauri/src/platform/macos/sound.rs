//! Lowers what is playing while the microphone is on. macOS has no volume per app, so this
//! turns down the output and turns it up again afterwards.
use std::ffi::c_void;
use std::ptr::{null, NonNull};

use objc2_core_audio::{
    AudioObjectGetPropertyData, AudioObjectPropertyAddress, AudioObjectSetPropertyData,
};

const fn code(name: &[u8; 4]) -> u32 {
    u32::from_be_bytes(*name)
}

const SYSTEM: u32 = 1;
const DEFAULT_OUTPUT: u32 = code(b"dOut");
const MAIN_VOLUME: u32 = code(b"vmvc");
const EVERYWHERE: u32 = code(b"glob");
const OUTPUT: u32 = code(b"outp");

fn address(selector: u32, scope: u32) -> AudioObjectPropertyAddress {
    AudioObjectPropertyAddress {
        mSelector: selector,
        mScope: scope,
        mElement: 0,
    }
}

fn read<T: Default>(object: u32, mut address: AudioObjectPropertyAddress) -> Option<T> {
    let mut value = T::default();
    let mut size = size_of::<T>() as u32;
    // SAFETY: `size` is the size of `value`, and both live until the call returns.
    let status = unsafe {
        AudioObjectGetPropertyData(
            object,
            NonNull::from(&mut address),
            0,
            null(),
            NonNull::from(&mut size),
            NonNull::from(&mut value).cast::<c_void>(),
        )
    };
    (status == 0).then_some(value)
}

fn volume(device: u32) -> Option<f32> {
    read(device, address(MAIN_VOLUME, OUTPUT))
}

fn set_volume(device: u32, mut value: f32) -> bool {
    let mut address = address(MAIN_VOLUME, OUTPUT);
    // SAFETY: the size belongs to `value`, which lives until the call returns.
    unsafe {
        AudioObjectSetPropertyData(
            device,
            NonNull::from(&mut address),
            0,
            null(),
            size_of::<f32>() as u32,
            NonNull::from(&mut value).cast::<c_void>(),
        ) == 0
    }
}

struct Level {
    device: u32,
    original: f32,
    lowered: f32,
}

pub struct DuckGuard(Option<Level>);

impl DuckGuard {
    /// Some outputs, such as many screens, have no volume. The dictation starts anyway.
    pub fn start() -> Result<Self, String> {
        let lower = || {
            let device = read::<u32>(SYSTEM, address(DEFAULT_OUTPUT, EVERYWHERE))?;
            let original = volume(device).filter(|level| *level > 0.0)?;
            if !set_volume(device, original * 0.25) {
                return None;
            }
            // Devices round to their own steps, so ask what it became.
            Some(Level {
                device,
                original,
                lowered: volume(device).unwrap_or(original * 0.25),
            })
        };
        Ok(Self(lower()))
    }
}

impl Drop for DuckGuard {
    fn drop(&mut self) {
        if let Some(level) = &self.0 {
            // Leave a volume alone that the user changed during the recording.
            if volume(level.device).is_some_and(|now| (now - level.lowered).abs() < 0.01) {
                set_volume(level.device, level.original);
            }
        }
    }
}
