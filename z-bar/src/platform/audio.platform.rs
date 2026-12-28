use windows::core::Result;
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{eMultimedia, eRender, IMMDeviceEnumerator, MMDeviceEnumerator};
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_ALL};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Audio {
    pub level: f32,
    pub muted: bool,
}

pub struct Speaker(IAudioEndpointVolume);

impl Speaker {
    pub fn current() -> Result<Self> {
        // SAFETY: COM is initialised on the calling worker thread.
        unsafe {
            let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let device = all.GetDefaultAudioEndpoint(eRender, eMultimedia)?;
            Ok(Self(device.Activate(CLSCTX_ALL, None)?))
        }
    }

    pub fn read(&self) -> Result<Audio> {
        // SAFETY: the interface is alive as long as `self`.
        unsafe {
            Ok(Audio {
                level: self.0.GetMasterVolumeLevelScalar()?.clamp(0.0, 1.0),
                muted: self.0.GetMute()?.as_bool(),
            })
        }
    }

    pub fn set(&self, level: f32) -> Result<()> {
        // SAFETY: a null context is allowed.
        unsafe {
            self.0
                .SetMasterVolumeLevelScalar(level.clamp(0.0, 1.0), std::ptr::null())?;
            self.0.SetMute(level <= 0.0, std::ptr::null())
        }
    }

    pub fn mute(&self, on: bool) -> Result<()> {
        // SAFETY: a null context is allowed.
        unsafe { self.0.SetMute(on, std::ptr::null()) }
    }
}
