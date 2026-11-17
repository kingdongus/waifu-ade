//! Waifu ADE: one reusable illumination target, within GPUI's Metal backend.
use super::*;
use gpui::{WorldLight, WorldLighting};
use std::{sync::atomic::Ordering::Relaxed, time::Instant};

#[derive(PartialEq)]
#[repr(C)]
struct Uniform {
    ambient: [f32; 4],
    sky_coordinates: [f32; 4],
    sky: [f32; 4],
    viewport: [f32; 2],
    map_size: [f32; 2],
    count: u32,
    pad: [u32; 3],
}

pub(super) struct LightingPass {
    pipeline: Retained<ProtocolObject<dyn MTLRenderPipelineState>>,
    pub texture: Option<Retained<ProtocolObject<dyn MTLTexture>>>,
    baseline: bool,
    last_uniform: Option<Uniform>,
    last_lights: Vec<WorldLight>,
}
impl LightingPass {
    pub fn new(device: &ProtocolObject<dyn MTLDevice>, library: &ProtocolObject<dyn MTLLibrary>) -> Result<Self> {
        Ok(Self {
            pipeline: build_pipeline_state(
                device,
                library,
                "world lighting",
                "world_light_vertex",
                "world_light_fragment",
                MTLPixelFormat::RGBA16Float,
            )?,
            texture: None,
            baseline: false,
            last_uniform: None,
            last_lights: Vec::with_capacity(128),
        })
    }

    pub fn draw(
        &mut self,
        device: &ProtocolObject<dyn MTLDevice>,
        queue: &ProtocolObject<dyn MTLCommandQueue>,
        lighting: Option<&WorldLighting>,
        view: Size<DevicePixels>,
    ) -> Result<()> {
        let start = Instant::now();
        if lighting.is_none() && self.baseline && self.texture.is_some() {
            return Ok(());
        }
        let resolution = lighting.map_or(0., |l| l.resolution.clamp(0.125, 1.));
        let w = ((view.width.0 as f32 * resolution).ceil() as usize).max(1);
        let h = ((view.height.0 as f32 * resolution).ceil() as usize).max(1);
        if self.texture.as_ref().is_none_or(|t| t.width() != w || t.height() != h) {
            let desc = MTLTextureDescriptor::new();
            unsafe {
                desc.setWidth(w);
                desc.setHeight(h);
            }
            desc.setPixelFormat(MTLPixelFormat::RGBA16Float);
            desc.setStorageMode(MTLStorageMode::Private);
            desc.setUsage(MTLTextureUsage::RenderTarget | MTLTextureUsage::ShaderRead);
            self.texture = Some(device.newTextureWithDescriptor(&desc).context("allocating world lightmap")?);
            if let Some(l) = lighting {
                l.stats.texture_allocations.fetch_add(1, Relaxed);
            }
        }
        self.baseline = lighting.is_none();
        let lights = lighting.map_or(&[][..], |l| &l.lights[..l.lights.len().min(128)]);
        let ambient = lighting.map_or([1.; 3], |l| l.ambient);
        let uniform = Uniform {
            ambient: [ambient[0], ambient[1], ambient[2], 1.],
            sky_coordinates: lighting.map_or([0.;4], |l| l.sky_coordinates),
            sky: lighting.map_or([0.;4], |l| l.sky),
            viewport: [view.width.0 as f32, view.height.0 as f32],
            map_size: [w as f32, h as f32],
            count: lights.len() as u32,
            pad: [0; 3],
        };
        if self.last_uniform.as_ref() == Some(&uniform) && self.last_lights == lights {
            if let Some(l) = lighting {
                l.stats.reused_frames.fetch_add(1, Relaxed);
                l.stats.cpu_us.store(start.elapsed().as_micros() as u64, Relaxed);
            }
            return Ok(());
        }
        let command = queue.commandBuffer().context("world lighting command buffer")?;
        let encoder = new_command_encoder_for_texture(
            &command,
            self.texture.as_ref().unwrap(),
            size(DevicePixels(w as i32), DevicePixels(h as i32)),
            Some(MTLClearColor { red: 0., green: 0., blue: 0., alpha: 1. }),
        )?;
        encoder.setRenderPipelineState(&self.pipeline);
        let empty = WorldLight::default();
        // Metal copies these small argument blocks into its command storage.
        // The maximum array is 4 KiB; no writable buffer races with in-flight GPU work.
        unsafe {
            encoder.setVertexBytes_length_atIndex(ptr::NonNull::from(&uniform).cast(), mem::size_of_val(&uniform), 0);
            encoder.setFragmentBytes_length_atIndex(ptr::NonNull::from(&uniform).cast(), mem::size_of_val(&uniform), 0);
            if lights.is_empty() {
                encoder.setVertexBytes_length_atIndex(ptr::NonNull::from(&empty).cast(), mem::size_of_val(&empty), 1);
                encoder.setFragmentBytes_length_atIndex(ptr::NonNull::from(&empty).cast(), mem::size_of_val(&empty), 1);
            } else {
                encoder.setVertexBytes_length_atIndex(ptr::NonNull::from(lights).cast(), mem::size_of_val(lights), 1);
                encoder.setFragmentBytes_length_atIndex(ptr::NonNull::from(lights).cast(), mem::size_of_val(lights), 1);
            }
            // One 32×32 lightmap tile per instance; its vertex shader selects
            // touching lights once, rather than testing all 128 at every pixel.
            // Keep in sync with LIGHT_TILE in shaders.metal.
            encoder.drawPrimitives_vertexStart_vertexCount_instanceCount(
                MTLPrimitiveType::TriangleStrip, 0, 4, w.div_ceil(32) * h.div_ceil(32),
            );
        }
        encoder.endEncoding();
        if let Some(l) = lighting {
            let stats = l.stats.clone();
            let completed = RcBlock::new(move |buffer: ptr::NonNull<ProtocolObject<dyn MTLCommandBuffer>>| {
                // SAFETY: Metal provides its completed buffer, valid for this callback.
                let buffer = unsafe { buffer.as_ref() };
                let us = ((buffer.GPUEndTime() - buffer.GPUStartTime()).max(0.) * 1e6) as u64;
                stats.gpu_us.store(us, Relaxed);
                stats.gpu_total_us.fetch_add(us, Relaxed);
                stats.frames.fetch_add(1, Relaxed);
            });
            unsafe {
                command.addCompletedHandler(RcBlock::as_ptr(&completed));
            }
            l.stats.cpu_us.store(start.elapsed().as_micros() as u64, Relaxed);
        }
        // Same queue as the world pass: the next draw sees this map, without a
        // CPU wait. Metal retains replaced targets until pending commands finish.
        command.commit();
        self.last_uniform = Some(uniform);
        self.last_lights.clear();
        self.last_lights.extend_from_slice(lights);
        Ok(())
    }
}
