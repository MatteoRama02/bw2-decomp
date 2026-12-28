//! Caricamento delle texture DDS compresse direttamente sulla GPU.

use wgpu::util::{DeviceExt, TextureDataOrder};

/// `None` se il formato non è fra quelli gestiti (DXT1, DXT3, DXT5).
pub fn load(device: &wgpu::Device, queue: &wgpu::Queue, dds: &[u8]) -> Option<wgpu::TextureView> {
    let u = |at: usize| Some(u32::from_le_bytes(dds.get(at..at + 4)?.try_into().ok()?));
    let (format, block) = match dds.get(84..88)? {
        b"DXT1" => (wgpu::TextureFormat::Bc1RgbaUnormSrgb, 8),
        b"DXT3" => (wgpu::TextureFormat::Bc2RgbaUnormSrgb, 16),
        b"DXT5" => (wgpu::TextureFormat::Bc3RgbaUnormSrgb, 16),
        _ => return None,
    };
    let (height, width) = (u(12)?, u(16)?);
    let limit = device.limits().max_texture_dimension_2d;
    let valid = |v: u32| v > 0 && v <= limit && v % 4 == 0;
    if !dds.starts_with(b"DDS ")
        || !valid(width)
        || !valid(height)
        || !device
            .features()
            .contains(wgpu::Features::TEXTURE_COMPRESSION_BC)
    {
        return None;
    }
    let size = wgpu::Extent3d {
        width,
        height,
        depth_or_array_layers: 1,
    };
    let mips = u(28)?.clamp(1, size.max_mips(wgpu::TextureDimension::D2));
    let bytes: usize = (0..mips)
        .map(|m| {
            (width >> m).max(1).div_ceil(4) as usize
                * (height >> m).max(1).div_ceil(4) as usize
                * block
        })
        .sum();
    let descriptor = wgpu::TextureDescriptor {
        label: None,
        size,
        mip_level_count: mips,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    };
    let data = dds.get(128..128 + bytes)?;
    Some(
        device
            .create_texture_with_data(queue, &descriptor, TextureDataOrder::LayerMajor, data)
            .create_view(&Default::default()),
    )
}

/// Grigio neutro, per le texture assenti o non gestite.
pub fn fallback(device: &wgpu::Device, queue: &wgpu::Queue) -> wgpu::TextureView {
    let descriptor = wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d {
            width: 1,
            height: 1,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8UnormSrgb,
        usage: wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    };
    device
        .create_texture_with_data(
            queue,
            &descriptor,
            TextureDataOrder::LayerMajor,
            &[150, 145, 135, 255],
        )
        .create_view(&Default::default())
}
