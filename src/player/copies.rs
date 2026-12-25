//! The long way to the screens, which works on every computer: each picture is
//! copied into a swap chain that is exactly as big as the video.

use super::color::ColorConverter;
use super::decoder::Canvas;
use super::stage::{Piece, VIDEO_COLORS, create_surface};
use crate::pack::{Header, Part};
use crate::platform::gpu::Gpu;
use crate::platform::log;
use windows::Win32::Foundation::HANDLE;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::core::{Interface, Result};

pub struct Copies {
    /// What the compositor puts on the screens.
    pub piece: Piece,
    context: ID3D11DeviceContext,
    swap_chain: IDXGISwapChain1,
    width: u32,
    /// Only needed when the compositor does not take video pictures as they are.
    converter: Option<ColorConverter>,
}

impl Copies {
    pub fn new(gpu: &Gpu, header: &Header) -> Result<Self> {
        unsafe {
            let link: IDXGIDevice1 = gpu.device.cast()?;
            // One frame in the queue is enough, more would only take memory.
            link.SetMaximumFrameLatency(1)?;
            let factory: IDXGIFactoryMedia = link.GetAdapter()?.GetParent()?;
            let surface = create_surface()?;
            let (swap_chain, converter) = match video_swap_chain(gpu, &factory, surface, header) {
                Ok(swap_chain) => (swap_chain, None),
                Err(error) => {
                    log::line(&format!("the compositor does not take NV12 ({error}), converting colors ourselves"));
                    let format = DXGI_FORMAT_B8G8R8A8_UNORM;
                    let swap_chain = create_swap_chain(gpu, &factory, surface, header, format)?;
                    (swap_chain, Some(ColorConverter::new(gpu, header)?))
                }
            };
            let piece = Piece { surface, part: Part { start: 0, shown: 0..header.height } };
            Ok(Self { piece, context: gpu.context.clone(), swap_chain, width: header.width, converter })
        }
    }

    /// Waits if the driver is not ready for another picture yet.
    pub fn show<'a>(&self, picture: impl Iterator<Item = &'a Canvas>) -> Result<()> {
        let screen: ID3D11Texture2D = unsafe { self.swap_chain.GetBuffer(0)? };
        for canvas in picture {
            match &self.converter {
                None => canvas.copy_to(&screen, &self.context, self.width),
                Some(converter) => converter.convert(canvas, &screen)?,
            }
        }
        unsafe { self.swap_chain.Present(1, DXGI_PRESENT(0)).ok() }
    }
}

/// A swap chain that takes the decoder's pictures without any conversion.
unsafe fn video_swap_chain(
    gpu: &Gpu,
    factory: &IDXGIFactoryMedia,
    surface: HANDLE,
    header: &Header,
) -> Result<IDXGISwapChain1> {
    unsafe {
        let swap_chain = create_swap_chain(gpu, factory, surface, header, DXGI_FORMAT_NV12)?;
        let colors: IDXGISwapChain3 = swap_chain.cast()?;
        colors.SetColorSpace1(VIDEO_COLORS)?;
        Ok(swap_chain)
    }
}

unsafe fn create_swap_chain(
    gpu: &Gpu,
    factory: &IDXGIFactoryMedia,
    surface: HANDLE,
    header: &Header,
    format: DXGI_FORMAT,
) -> Result<IDXGISwapChain1> {
    let is_video = format == DXGI_FORMAT_NV12;
    let description = DXGI_SWAP_CHAIN_DESC1 {
        Width: header.width,
        Height: header.height,
        Format: format,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
        BufferCount: 2,
        Scaling: DXGI_SCALING_STRETCH,
        SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
        AlphaMode: DXGI_ALPHA_MODE_IGNORE,
        Flags: if is_video { DXGI_SWAP_CHAIN_FLAG_YUV_VIDEO.0 as u32 } else { 0 },
        ..Default::default()
    };
    unsafe { factory.CreateSwapChainForCompositionSurfaceHandle(&gpu.device, Some(surface), &description, None) }
}
