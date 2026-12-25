//! Finding the graphics cards and opening a Direct3D device on one of them.

use super::geometry::{Rect, Size};
use windows::Win32::Foundation::HMODULE;
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_UNKNOWN;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_NV12;
use windows::Win32::Graphics::Dxgi::*;
use windows::core::{Error, GUID, Interface, Result};

/// A graphics card and the screens that are plugged into it.
pub struct Adapter {
    adapter: IDXGIAdapter1,
    pub name: String,
    pub is_nvidia: bool,
    pub screens: Vec<Rect>,
}

pub struct Gpu {
    pub device: ID3D11Device,
    pub context: ID3D11DeviceContext,
    is_nvidia: bool,
}

/// All real graphics cards, the one that needs the least power first. On a
/// computer with two, that is the one inside the processor.
pub fn adapters() -> Result<Vec<Adapter>> {
    let mut adapters = Vec::new();
    unsafe {
        let factory: IDXGIFactory6 = CreateDXGIFactory1()?;
        while let Ok(adapter) = factory
            .EnumAdapterByGpuPreference::<IDXGIAdapter1>(adapters.len() as u32, DXGI_GPU_PREFERENCE_MINIMUM_POWER)
        {
            let description = adapter.GetDesc1()?;
            let length = description.Description.iter().position(|&c| c == 0).unwrap_or(0);
            let mut screens = Vec::new();
            while let Ok(output) = adapter.EnumOutputs(screens.len() as u32) {
                screens.push(output.GetDesc()?.DesktopCoordinates.into());
            }
            adapters.push(Adapter {
                adapter,
                name: String::from_utf16_lossy(&description.Description[..length]),
                is_nvidia: description.VendorId == 0x10DE,
                screens,
            });
        }
    }
    Ok(adapters)
}

impl Adapter {
    pub fn open(&self) -> Result<Gpu> {
        self.open_with(D3D11_CREATE_DEVICE_FLAG(0))
    }

    /// For somebody who wants a few pictures per second and nothing else. The
    /// driver does its work in our own thread instead of starting others. For
    /// so little work the others cost more than they help.
    pub fn open_quietly(&self) -> Result<Gpu> {
        self.open_with(D3D11_CREATE_DEVICE_PREVENT_INTERNAL_THREADING_OPTIMIZATIONS)
    }

    fn open_with(&self, wishes: D3D11_CREATE_DEVICE_FLAG) -> Result<Gpu> {
        let (mut device, mut context) = (None, None);
        unsafe {
            D3D11CreateDevice(
                &self.adapter,
                D3D_DRIVER_TYPE_UNKNOWN,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_VIDEO_SUPPORT | wishes,
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            )?;
        }
        let (Some(device), Some(context)) = (device, context) else { return Err(Error::empty()) };
        Ok(Gpu { device, context, is_nvidia: self.is_nvidia })
    }
}

impl Gpu {
    /// Media Foundation uses the device from several threads.
    pub fn allow_many_threads(&self) -> Result<()> {
        let lock: ID3D11Multithread = self.device.cast()?;
        unsafe { _ = lock.SetMultithreadProtected(true) };
        Ok(())
    }

    /// True if the card says that it plays such videos. `profile` is one of
    /// `D3D11_DECODER_PROFILE_*`.
    pub fn has_profile(&self, profile: GUID) -> bool {
        let device: Result<ID3D11VideoDevice> = self.device.cast();
        device.is_ok_and(|device| unsafe {
            let mut profiles = 0..device.GetVideoDecoderProfileCount();
            profiles.any(|index| device.GetVideoDecoderProfile(index).is_ok_and(|known| known == profile))
        })
    }

    /// How the video block of the card wants to be spoken to for pictures of
    /// this size.
    pub fn video_decoder(
        &self,
        profile: GUID,
        coded: Size,
    ) -> Result<(D3D11_VIDEO_DECODER_DESC, D3D11_VIDEO_DECODER_CONFIG)> {
        // Cards offer several ways of describing slices. The pack uses the short
        // one, where the hardware reads the slice headers itself. It has another
        // number in every codec.
        let short_slices = if profile == D3D11_DECODER_PROFILE_H264_VLD_NOFGT { 2 } else { 1 };
        let device: ID3D11VideoDevice = self.device.cast()?;
        let description = D3D11_VIDEO_DECODER_DESC {
            Guid: profile,
            SampleWidth: coded.width,
            SampleHeight: coded.height,
            OutputFormat: DXGI_FORMAT_NV12,
        };
        unsafe {
            for index in 0..device.GetVideoDecoderConfigCount(&description)? {
                let mut config = D3D11_VIDEO_DECODER_CONFIG::default();
                device.GetVideoDecoderConfig(&description, index, &mut config)?;
                if config.ConfigBitstreamRaw == short_slices {
                    return Ok((description, config));
                }
            }
        }
        Err(Error::new(DXGI_ERROR_UNSUPPORTED, "no video decoder with short slices"))
    }

    /// True if every picture may be a texture of its own. Otherwise they have to
    /// lie in one texture, on top of each other.
    pub fn takes_separate_pictures(&self, config: &D3D11_VIDEO_DECODER_CONFIG) -> bool {
        /// What the bit means is in the DXVA specification.
        const SEPARATE_PICTURES: u16 = 1 << 14;
        // NVIDIA's driver only says it for HEVC, but it is just as true for
        // H.264: the pictures are the same, bit by bit.
        config.ConfigDecoderSpecific & SEPARATE_PICTURES != 0 || self.is_nvidia
    }
}
