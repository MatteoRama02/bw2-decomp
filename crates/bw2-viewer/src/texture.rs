//! Caricamento delle texture DDS compresse direttamente sulla GPU.

use wgpu::util::{DeviceExt, TextureDataOrder};

/// Come gli shader leggono la texture di un oggetto.
pub struct Textures {
    pub layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    /// Al posto di quelle assenti.
    pub missing: wgpu::BindGroup,
}

impl Textures {
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue) -> Self {
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::FilterMode::Linear,
            anisotropy_clamp: 8,
            ..Default::default()
        });
        let missing = group(device, &layout, &sampler, &fallback(device, queue));
        Self {
            layout,
            sampler,
            missing,
        }
    }

    pub fn bind(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        dds: &[u8],
    ) -> Option<wgpu::BindGroup> {
        let view = load(device, queue, dds)?;
        Some(group(device, &self.layout, &self.sampler, &view))
    }

    /// Lega una texture già pronta.
    pub fn group(&self, device: &wgpu::Device, view: &wgpu::TextureView) -> wgpu::BindGroup {
        group(device, &self.layout, &self.sampler, view)
    }

    pub fn bind_or_missing(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        dds: Option<&[u8]>,
    ) -> wgpu::BindGroup {
        dds.and_then(|d| self.bind(device, queue, d))
            .unwrap_or_else(|| self.missing.clone())
    }
}

fn group(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    sampler: &wgpu::Sampler,
    view: &wgpu::TextureView,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(view),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
        ],
    })
}

/// `None` se il formato non è fra quelli gestiti (DXT1, DXT3, DXT5 e quattro byte per punto).
pub fn load(device: &wgpu::Device, queue: &wgpu::Queue, dds: &[u8]) -> Option<wgpu::TextureView> {
    let u = |at: usize| Some(u32::from_le_bytes(dds.get(at..at + 4)?.try_into().ok()?));
    // Senza compressione i riquadri sono di un punto solo.
    let plain = dds.get(84..88)? == [0; 4] && u(88)? == 32;
    let (format, block) = match dds.get(84..88)? {
        _ if plain => (wgpu::TextureFormat::Bgra8UnormSrgb, 4),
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
        || !plain
            && !device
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
    let side = if plain { 1 } else { 4 };
    let bytes: usize = (0..mips)
        .map(|m| {
            (width >> m).max(1).div_ceil(side) as usize
                * (height >> m).max(1).div_ceil(side) as usize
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
