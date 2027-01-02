//! Zero-copy `wgpu` DX12 + `DirectComposition` + 2-Pass 4× SSAA WGSL 3D SDF renderer.
//!
//! Multi-window architecture (Milestone 1 · Stage 1B):
//! - `CatRenderer` compiles the Pass 1 SDF & Pass 2 Resolve pipelines **EXACTLY ONCE** per process
//!   and owns the shared `Instance` / `Adapter` / `Device` / `Queue`.
//! - `CatSurface` owns per-window zero-copy `Surface`, `SurfaceConfiguration`, 2× SSAA intermediate
//!   texture, Pass 2 bind group, and `CatUniforms` buffer.
//! - Primary and partner cat windows each hold their own `CatSurface` -> zero cross-frame
//!   corruption, zero extra PSO compilation, zero staging readback, zero GDI blit!
//!
//! Offscreen path (`render_offscreen_rgba`):
//! - Used strictly by `--smoke-test` and `--dump-views`.

pub mod cat_bed_baker;
pub mod cpu_fallback;
pub mod uniforms;

use core::ffi::c_void;
use core::fmt;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use glam::Vec2;

use cat_core::CatRig3D;
pub use cat_bed_baker::{night_bucket, scale_bucket, CatBedCacheKey};
pub use cpu_fallback::{CpuFallbackRenderer, PixelFormat};
pub use uniforms::{CatUniforms, RenderExtraFx};
pub use wgpu::TextureFormat;

const SDF_SHADER_WGSL: &str = include_str!("shaders/cat_sdf.wgsl");
const RESOLVE_SHADER_WGSL: &str = include_str!("shaders/resolve_ssaa.wgsl");
/// Escalate repeated `SurfaceError::Other` failures to `DeviceLost` so callers can rebuild cleanly.
const MAX_CONSECUTIVE_OTHER_SURFACE_ERRS: u32 = 3;

#[derive(Debug)]
pub enum RenderError {
    SurfaceCreate(String),
    NoAdapter,
    DeviceCreate(String),
    /// Swapchain lost/outdated and needs reconfiguration (device itself may still be healthy).
    SurfaceLost(String),
    /// GPU device was lost, ran out of memory, failed `poll`, or hit repeated fatal errors;
    /// caller should recreate `CatRenderer` (or fall back to `CpuFallbackRenderer`).
    DeviceLost(String),
    /// Frame acquire timed out (`SurfaceError::Timeout`); caller MUST NOT treat this as success
    /// nor immediately tear down the device.
    Timeout,
    /// Secondary surface does not support the renderer's compiled `resolve_format`.
    IncompatibleFormat {
        expected: wgpu::TextureFormat,
        supported: Vec<wgpu::TextureFormat>,
    },
    SurfaceAcquire(String),
    MapFailed(String),
}

impl RenderError {
    #[inline]
    pub fn is_timeout(&self) -> bool {
        matches!(self, RenderError::Timeout)
    }

    #[inline]
    pub fn is_surface_lost(&self) -> bool {
        matches!(self, RenderError::SurfaceLost(_))
    }

    #[inline]
    pub fn is_device_lost(&self) -> bool {
        matches!(self, RenderError::DeviceLost(_))
    }

    #[inline]
    pub fn is_incompatible_format(&self) -> bool {
        matches!(self, RenderError::IncompatibleFormat { .. })
    }

    /// True when the renderer/device itself must be recreated (or downgraded to CPU fallback).
    #[inline]
    pub fn requires_renderer_rebuild(&self) -> bool {
        matches!(
            self,
            RenderError::DeviceLost(_) | RenderError::NoAdapter | RenderError::DeviceCreate(_)
        )
    }
}

impl fmt::Display for RenderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RenderError::SurfaceCreate(s) => write!(f, "surface create error: {s}"),
            RenderError::NoAdapter => write!(f, "no DX12 GPU adapter available"),
            RenderError::DeviceCreate(s) => write!(f, "device create error: {s}"),
            RenderError::SurfaceLost(s) => write!(f, "surface lost/outdated: {s}"),
            RenderError::DeviceLost(s) => write!(f, "GPU device lost: {s}"),
            RenderError::Timeout => write!(f, "surface frame acquire timed out"),
            RenderError::IncompatibleFormat {
                expected,
                supported,
            } => write!(
                f,
                "surface format incompatible: expected {expected:?}, supported {supported:?}"
            ),
            RenderError::SurfaceAcquire(s) => write!(f, "surface acquire error: {s}"),
            RenderError::MapFailed(s) => write!(f, "offscreen map failed: {s}"),
        }
    }
}

impl std::error::Error for RenderError {}

/// Per-window zero-copy DirectComposition swapchain & 2× SSAA resources sharing one `CatRenderer`.
pub struct CatSurface {
    surface: wgpu::Surface<'static>,
    surface_config: wgpu::SurfaceConfiguration,
    uniform_buf: wgpu::Buffer,
    sdf_bind_group: wgpu::BindGroup,
    ssaa_tex: wgpu::Texture,
    ssaa_view: wgpu::TextureView,
    resolve_bg: wgpu::BindGroup,
    ssaa_size: (u32, u32),
    consecutive_other_errs: u32,
}

/// Configures a `wgpu::Surface` inside a `Validation` error scope so DX12 validation
/// failures (e.g. invalid visual / too-large extent / GPU wait timeout) are returned as a
/// structured `RenderError` instead of silently leaving the surface unconfigured and panicking
/// on the next `get_current_texture()`.
fn configure_surface_checked(
    device: &wgpu::Device,
    surface: &wgpu::Surface<'_>,
    config: &wgpu::SurfaceConfiguration,
    is_initial: bool,
) -> Result<(), RenderError> {
    device.push_error_scope(wgpu::ErrorFilter::Validation);
    surface.configure(device, config);
    if let Some(err) = pollster::block_on(device.pop_error_scope()) {
        let msg = format!("surface configure validation error: {err}");
        return Err(if is_initial {
            RenderError::SurfaceCreate(msg)
        } else {
            RenderError::SurfaceLost(msg)
        });
    }
    Ok(())
}

impl CatSurface {
    pub fn size(&self) -> (u32, u32) {
        (self.surface_config.width, self.surface_config.height)
    }

    pub fn format(&self) -> wgpu::TextureFormat {
        self.surface_config.format
    }

    pub fn resize(
        &mut self,
        renderer: &CatRenderer,
        width: u32,
        height: u32,
    ) -> Result<(), RenderError> {
        renderer.check_device_health()?;
        let w = width.max(1);
        let h = height.max(1);
        if self.surface_config.width != w || self.surface_config.height != h {
            let mut next_config = self.surface_config.clone();
            next_config.width = w;
            next_config.height = h;
            configure_surface_checked(&renderer.device, &self.surface, &next_config, false)?;
            renderer.check_device_health()?;
            self.surface_config = next_config;
        }
        if self.ssaa_size != (w, h) {
            let (tex, view, bg) =
                CatRenderer::create_ssaa_target(&renderer.device, &renderer.resolve_bgl, w, h);
            self.ssaa_tex = tex;
            self.ssaa_view = view;
            self.resolve_bg = bg;
            self.ssaa_size = (w, h);
        }
        Ok(())
    }

    /// Explicitly reconfigures this surface's swapchain after a `RenderError::SurfaceLost`
    /// or monitor/display change, validating both device health and format compatibility.
    pub fn reconfigure(&mut self, renderer: &CatRenderer) -> Result<(), RenderError> {
        renderer.check_device_health()?;
        let caps = self.surface.get_capabilities(&renderer.adapter);
        if !caps.formats.contains(&renderer.resolve_format) {
            return Err(RenderError::IncompatibleFormat {
                expected: renderer.resolve_format,
                supported: caps.formats,
            });
        }
        let mut next_config = self.surface_config.clone();
        next_config.format = renderer.resolve_format;
        configure_surface_checked(&renderer.device, &self.surface, &next_config, false)?;
        renderer.check_device_health()?;
        self.surface_config = next_config;
        Ok(())
    }

    fn record_other_surface_error(&mut self, renderer: &CatRenderer, context: &str) -> RenderError {
        if let Err(dev_err) = renderer.check_device_health() {
            return dev_err;
        }
        self.consecutive_other_errs = self.consecutive_other_errs.saturating_add(1);
        if self.consecutive_other_errs >= MAX_CONSECUTIVE_OTHER_SURFACE_ERRS {
            let msg = format!(
                "{context} (escalated after {} consecutive errors)",
                self.consecutive_other_errs
            );
            renderer.mark_device_lost(&msg);
            RenderError::DeviceLost(msg)
        } else {
            RenderError::SurfaceLost(format!(
                "{context} (attempt {}/{})",
                self.consecutive_other_errs, MAX_CONSECUTIVE_OTHER_SURFACE_ERRS
            ))
        }
    }

    /// Zero-copy present straight to this window's DirectComposition visual swapchain with default
    /// zero extra effects (backward-compatible wrapper around [`Self::render_frame_with_fx`]).
    ///
    /// Returns `Ok(true)` if the swapchain was reconfigured (`Lost`/`Outdated`) so the caller
    /// should immediately call `window.commit_dcomp()`.
    pub fn render_frame(
        &mut self,
        renderer: &CatRenderer,
        rig: &CatRig3D,
        center: Vec2,
        scale: f32,
        time_secs: f32,
    ) -> Result<bool, RenderError> {
        self.render_frame_with_fx(
            renderer,
            rig,
            center,
            scale,
            time_secs,
            RenderExtraFx::default(),
        )
    }

    /// Zero-copy present with optional [`RenderExtraFx`] (`show_bones`, `angel_halo`, `paper_boom`,
    /// `paper_flutter`) and structured GPU/Surface error classification.
    ///
    /// - Returns `Ok(true)` when the swapchain was transparently reconfigured (`commit_dcomp()` needed).
    /// - Returns `Err(RenderError::Timeout)` on `SurfaceError::Timeout` (do NOT reset error streak as
    ///   success and do NOT tear down the device immediately).
    /// - Returns `Err(RenderError::SurfaceLost(_))` when swapchain reconfiguration is required.
    /// - Returns `Err(RenderError::DeviceLost(_))` when the GPU device must be recreated or downgraded
    ///   to [`CpuFallbackRenderer`].
    pub fn render_frame_with_fx(
        &mut self,
        renderer: &CatRenderer,
        rig: &CatRig3D,
        center: Vec2,
        scale: f32,
        time_secs: f32,
        extra_fx: RenderExtraFx,
    ) -> Result<bool, RenderError> {
        renderer.check_device_health()?;

        let mut reconfigured = false;
        let frame = match self.surface.get_current_texture() {
            Ok(f) => f,
            Err(wgpu::SurfaceError::Timeout) => return Err(RenderError::Timeout),
            Err(wgpu::SurfaceError::OutOfMemory) => {
                let msg = "surface acquire out of memory".to_string();
                renderer.mark_device_lost(&msg);
                return Err(RenderError::DeviceLost(msg));
            }
            Err(wgpu::SurfaceError::Lost | wgpu::SurfaceError::Outdated) => {
                self.reconfigure(renderer)?;
                reconfigured = true;
                match self.surface.get_current_texture() {
                    Ok(f) => f,
                    Err(wgpu::SurfaceError::Timeout) => return Err(RenderError::Timeout),
                    Err(wgpu::SurfaceError::OutOfMemory) => {
                        let msg = "surface out of memory after reconfigure".to_string();
                        renderer.mark_device_lost(&msg);
                        return Err(RenderError::DeviceLost(msg));
                    }
                    Err(wgpu::SurfaceError::Lost | wgpu::SurfaceError::Outdated) => {
                        renderer.check_device_health()?;
                        return Err(RenderError::SurfaceLost(
                            "surface remained lost/outdated after reconfigure".to_string(),
                        ));
                    }
                    Err(wgpu::SurfaceError::Other) => {
                        return Err(self.record_other_surface_error(
                            renderer,
                            "surface acquire returned Other after reconfigure",
                        ));
                    }
                }
            }
            Err(wgpu::SurfaceError::Other) => {
                return Err(self.record_other_surface_error(
                    renderer,
                    "surface acquire returned Other",
                ));
            }
        };

        let uniforms = CatUniforms::from_rig_with_fx(
            rig,
            self.surface_config.width,
            self.surface_config.height,
            center,
            scale,
            time_secs,
            extra_fx,
        );
        renderer
            .queue
            .write_buffer(&self.uniform_buf, 0, bytemuck::bytes_of(&uniforms));

        let view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder =
            renderer
                .device
                .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("CatSDF-Present-Encoder"),
                });

        renderer.encode_two_pass(
            &mut encoder,
            &self.sdf_bind_group,
            &self.ssaa_view,
            &self.resolve_bg,
            &view,
        );

        renderer.queue.submit(core::iter::once(encoder.finish()));
        frame.present();
        self.consecutive_other_errs = 0;

        // Non-blocking poll surfaces asynchronous TDR/device-lost callbacks without stalling high-Hz VSync.
        renderer.check_device_health()?;
        Ok(reconfigured)
    }
}

struct CoreGpu {
    device: wgpu::Device,
    queue: wgpu::Queue,
    sdf_bgl: wgpu::BindGroupLayout,
    sdf_pipeline: wgpu::RenderPipeline,
    resolve_bgl: wgpu::BindGroupLayout,
    resolve_pipeline: wgpu::RenderPipeline,
    device_lost: Arc<AtomicBool>,
    device_lost_reason: Arc<Mutex<Option<String>>>,
}

/// Shared DX12 GPU pipeline owner. Compiles WGSL shaders & PSOs **ONCE** across all cat windows.
pub struct CatRenderer {
    instance: wgpu::Instance,
    adapter: wgpu::Adapter,
    device: wgpu::Device,
    queue: wgpu::Queue,
    sdf_bgl: wgpu::BindGroupLayout,
    sdf_pipeline: wgpu::RenderPipeline,
    resolve_bgl: wgpu::BindGroupLayout,
    resolve_pipeline: wgpu::RenderPipeline,
    resolve_format: wgpu::TextureFormat,
    adapter_name: String,
    device_lost: Arc<AtomicBool>,
    device_lost_reason: Arc<Mutex<Option<String>>>,
}

impl CatRenderer {
    fn make_instance() -> wgpu::Instance {
        let mut dx12 = wgpu::Dx12BackendOptions::from_env_or_default();
        dx12.presentation_system = wgpu::wgt::Dx12SwapchainKind::DxgiFromVisual;
        wgpu::Instance::new(&wgpu::InstanceDescriptor {
            backends: wgpu::Backends::DX12,
            flags: wgpu::InstanceFlags::default(),
            memory_budget_thresholds: wgpu::MemoryBudgetThresholds::default(),
            backend_options: wgpu::BackendOptions {
                dx12,
                ..Default::default()
            },
        })
    }

    fn init_core(
        adapter: &wgpu::Adapter,
        resolve_format: wgpu::TextureFormat,
    ) -> Result<CoreGpu, RenderError> {
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("CatCursor2-DX12-Device"),
            required_features: wgpu::Features::empty(),
            required_limits: wgpu::Limits::default(),
            experimental_features: wgpu::ExperimentalFeatures::default(),
            memory_hints: wgpu::MemoryHints::Performance,
            trace: wgpu::Trace::Off,
        }))
        .map_err(|e| RenderError::DeviceCreate(e.to_string()))?;

        let device_lost = Arc::new(AtomicBool::new(false));
        let device_lost_reason: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));

        {
            let lost_flag = Arc::clone(&device_lost);
            let lost_reason = Arc::clone(&device_lost_reason);
            device.set_device_lost_callback(move |reason, message| {
                lost_flag.store(true, Ordering::Release);
                if let Ok(mut guard) = lost_reason.lock() {
                    *guard = Some(format!("device lost ({reason:?}): {message}"));
                }
            });
        }
        {
            let lost_flag = Arc::clone(&device_lost);
            let lost_reason = Arc::clone(&device_lost_reason);
            device.on_uncaptured_error(Arc::new(move |err: wgpu::Error| match err {
                wgpu::Error::OutOfMemory { .. } | wgpu::Error::Internal { .. } => {
                    lost_flag.store(true, Ordering::Release);
                    if let Ok(mut guard) = lost_reason.lock() {
                        *guard = Some(format!("uncaptured GPU error: {err}"));
                    }
                }
                wgpu::Error::Validation { .. } => {
                    eprintln!("[cat-render] wgpu validation error: {err}");
                }
            }));
        }

        // Pass 1: SDF raymarch shader (compiled ONCE for Rgba8Unorm 2× target!)
        let sdf_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("cat_sdf.wgsl"),
            source: wgpu::ShaderSource::Wgsl(SDF_SHADER_WGSL.into()),
        });

        let sdf_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("CatUniforms-BGL"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: core::num::NonZeroU64::new(
                        core::mem::size_of::<CatUniforms>() as u64,
                    ),
                },
                count: None,
            }],
        });

        let sdf_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("CatSDF-Layout"),
            bind_group_layouts: &[&sdf_bgl],
            push_constant_ranges: &[],
        });

        let sdf_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("CatSDF-Pass1-2x"),
            layout: Some(&sdf_layout),
            vertex: wgpu::VertexState {
                module: &sdf_shader,
                entry_point: Some("vs_main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[],
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &sdf_shader,
                entry_point: Some("fs_main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: wgpu::TextureFormat::Rgba8Unorm,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview: None,
            cache: None,
        });

        // Pass 2: Tiny 2×2 box resolve shader (compiled ONLY for the needed output format!)
        let resolve_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("resolve_ssaa.wgsl"),
            source: wgpu::ShaderSource::Wgsl(RESOLVE_SHADER_WGSL.into()),
        });

        let resolve_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Resolve-BGL"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: false },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            }],
        });

        let resolve_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Resolve-Layout"),
            bind_group_layouts: &[&resolve_bgl],
            push_constant_ranges: &[],
        });

        let resolve_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("CatSDF-Pass2-Resolve"),
            layout: Some(&resolve_layout),
            vertex: wgpu::VertexState {
                module: &resolve_shader,
                entry_point: Some("vs_main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[],
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &resolve_shader,
                entry_point: Some("fs_resolve"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: resolve_format,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview: None,
            cache: None,
        });

        Ok(CoreGpu {
            device,
            queue,
            sdf_bgl,
            sdf_pipeline,
            resolve_bgl,
            resolve_pipeline,
            device_lost,
            device_lost_reason,
        })
    }

    fn create_uniform_binding(&self) -> (wgpu::Buffer, wgpu::BindGroup) {
        let uniform_buf = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("CatUniforms-Buffer"),
            size: core::mem::size_of::<CatUniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bg = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("CatUniforms-BG"),
            layout: &self.sdf_bgl,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform_buf.as_entire_binding(),
            }],
        });
        (uniform_buf, bg)
    }

    fn create_ssaa_target(
        device: &wgpu::Device,
        resolve_bgl: &wgpu::BindGroupLayout,
        logical_w: u32,
        logical_h: u32,
    ) -> (wgpu::Texture, wgpu::TextureView, wgpu::BindGroup) {
        let tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("CatSDF-SSAA-2x"),
            size: wgpu::Extent3d {
                width: (logical_w.max(1)) * 2,
                height: (logical_h.max(1)) * 2,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
        let bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Resolve-BG"),
            layout: resolve_bgl,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&view),
            }],
        });
        (tex, view, bg)
    }

    fn configure_surface_internal(
        &self,
        surface: wgpu::Surface<'static>,
        width: u32,
        height: u32,
    ) -> Result<CatSurface, RenderError> {
        self.check_device_health()?;
        let caps = surface.get_capabilities(&self.adapter);
        if !caps.formats.contains(&self.resolve_format) {
            return Err(RenderError::IncompatibleFormat {
                expected: self.resolve_format,
                supported: caps.formats,
            });
        }
        let format = self.resolve_format;
        let alpha_mode = if caps
            .alpha_modes
            .contains(&wgpu::CompositeAlphaMode::PreMultiplied)
        {
            wgpu::CompositeAlphaMode::PreMultiplied
        } else {
            caps.alpha_modes
                .first()
                .copied()
                .unwrap_or(wgpu::CompositeAlphaMode::PreMultiplied)
        };
        let w = width.max(1);
        let h = height.max(1);
        let cfg = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            width: w,
            height: h,
            present_mode: wgpu::PresentMode::Fifo, // Native VSync (144Hz/240Hz+)
            desired_maximum_frame_latency: 2,
            alpha_mode,
            view_formats: vec![],
        };
        configure_surface_checked(&self.device, &surface, &cfg, true)?;
        self.check_device_health()?;

        let (uniform_buf, sdf_bind_group) = self.create_uniform_binding();
        let (ssaa_tex, ssaa_view, resolve_bg) =
            Self::create_ssaa_target(&self.device, &self.resolve_bgl, w, h);

        Ok(CatSurface {
            surface,
            surface_config: cfg,
            uniform_buf,
            sdf_bind_group,
            ssaa_tex,
            ssaa_view,
            resolve_bg,
            ssaa_size: (w, h),
            consecutive_other_errs: 0,
        })
    }

    /// Create the shared DX12 renderer calibrated against the first `IDCompositionVisual`,
    /// returning both the shared renderer and the first window's `CatSurface`.
    ///
    /// # Safety
    /// `visual_ptr` must be a valid non-null `IDCompositionVisual*` whose lifetime outlives the returned `CatSurface`.
    pub unsafe fn new_for_visuals(
        visual_ptr: *mut c_void,
        width: u32,
        height: u32,
    ) -> Result<(Self, CatSurface), RenderError> {
        if visual_ptr.is_null() {
            return Err(RenderError::SurfaceCreate("null visual_ptr".into()));
        }
        let instance = Self::make_instance();
        let first_surface = instance
            .create_surface_unsafe(wgpu::SurfaceTargetUnsafe::CompositionVisual(visual_ptr))
            .map_err(|e| RenderError::SurfaceCreate(e.to_string()))?;

        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::LowPower,
            compatible_surface: Some(&first_surface),
            force_fallback_adapter: false,
        }))
        .map_err(|_| RenderError::NoAdapter)?;

        let adapter_name = adapter.get_info().name;
        let caps = first_surface.get_capabilities(&adapter);
        let resolve_format = if caps.formats.contains(&wgpu::TextureFormat::Bgra8Unorm) {
            wgpu::TextureFormat::Bgra8Unorm
        } else if let Some(&first_fmt) = caps.formats.first() {
            first_fmt
        } else {
            return Err(RenderError::IncompatibleFormat {
                expected: wgpu::TextureFormat::Bgra8Unorm,
                supported: caps.formats,
            });
        };

        let core = Self::init_core(&adapter, resolve_format)?;

        let renderer = Self {
            instance,
            adapter,
            device: core.device,
            queue: core.queue,
            sdf_bgl: core.sdf_bgl,
            sdf_pipeline: core.sdf_pipeline,
            resolve_bgl: core.resolve_bgl,
            resolve_pipeline: core.resolve_pipeline,
            resolve_format,
            adapter_name,
            device_lost: core.device_lost,
            device_lost_reason: core.device_lost_reason,
        };
        let cat_surface = renderer.configure_surface_internal(first_surface, width, height)?;
        Ok((renderer, cat_surface))
    }

    /// Recreates a fresh `CatRenderer` and primary `CatSurface` after `RenderError::DeviceLost`
    /// (e.g. GPU driver TDR / adapter reset / display topology change).
    ///
    /// # Safety
    /// Same safety contract as [`Self::new_for_visuals`].
    pub unsafe fn recreate_for_visuals(
        visual_ptr: *mut c_void,
        width: u32,
        height: u32,
    ) -> Result<(Self, CatSurface), RenderError> {
        if visual_ptr.is_null() {
            return Err(RenderError::SurfaceCreate("null visual_ptr".into()));
        }
        Self::new_for_visuals(visual_ptr, width, height)
    }

    /// Create an additional independent `CatSurface` sharing the already-compiled PSOs (0 extra FXC compile!).
    /// Strictly validates that the surface supports `self.resolve_format`; returns
    /// `Err(RenderError::IncompatibleFormat { .. })` instead of silently falling back to a mismatching format.
    ///
    /// # Safety
    /// `visual_ptr` must be a valid non-null `IDCompositionVisual*` whose lifetime outlives the returned `CatSurface`.
    pub unsafe fn create_surface_for_visual(
        &self,
        visual_ptr: *mut c_void,
        width: u32,
        height: u32,
    ) -> Result<CatSurface, RenderError> {
        if visual_ptr.is_null() {
            return Err(RenderError::SurfaceCreate("null visual_ptr".into()));
        }
        self.check_device_health()?;
        let surface = self
            .instance
            .create_surface_unsafe(wgpu::SurfaceTargetUnsafe::CompositionVisual(visual_ptr))
            .map_err(|e| RenderError::SurfaceCreate(e.to_string()))?;
        self.configure_surface_internal(surface, width, height)
    }

    /// Create a headless DX12 renderer strictly for `--smoke-test` / `--dump-views`.
    pub fn new_headless() -> Result<Self, RenderError> {
        Self::new_headless_with_format(wgpu::TextureFormat::Rgba8Unorm)
    }

    /// Create a headless DX12 renderer with an explicit resolve format (e.g. `Bgra8Unorm` to mirror DirectComposition).
    pub fn new_headless_with_format(resolve_format: wgpu::TextureFormat) -> Result<Self, RenderError> {
        let instance = Self::make_instance();
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::LowPower,
            compatible_surface: None,
            force_fallback_adapter: false,
        }))
        .map_err(|_| RenderError::NoAdapter)?;

        let adapter_name = adapter.get_info().name;
        let core = Self::init_core(&adapter, resolve_format)?;

        Ok(Self {
            instance,
            adapter,
            device: core.device,
            queue: core.queue,
            sdf_bgl: core.sdf_bgl,
            sdf_pipeline: core.sdf_pipeline,
            resolve_bgl: core.resolve_bgl,
            resolve_pipeline: core.resolve_pipeline,
            resolve_format,
            adapter_name,
            device_lost: core.device_lost,
            device_lost_reason: core.device_lost_reason,
        })
    }

    pub fn resolve_format(&self) -> wgpu::TextureFormat {
        self.resolve_format
    }

    pub fn adapter_name(&self) -> &str {
        &self.adapter_name
    }

    /// Returns `true` if the underlying DX12 device has reported loss, OOM, or a fatal internal/poll error.
    #[inline]
    pub fn is_device_lost(&self) -> bool {
        self.device_lost.load(Ordering::Acquire)
    }

    /// Human-readable reason captured when the device transitioned to lost, if any.
    pub fn device_lost_reason(&self) -> Option<String> {
        self.device_lost_reason.lock().ok().and_then(|g| g.clone())
    }

    fn mark_device_lost(&self, reason: &str) {
        self.device_lost.store(true, Ordering::Release);
        if let Ok(mut guard) = self.device_lost_reason.lock() {
            if guard.is_none() {
                *guard = Some(reason.to_string());
            }
        }
    }

    /// Non-blocking health check (`PollType::Poll`) that surfaces asynchronous TDR/device-lost
    /// events immediately without stalling high-refresh presentation.
    pub fn check_device_health(&self) -> Result<(), RenderError> {
        if self.is_device_lost() {
            return Err(RenderError::DeviceLost(
                self.device_lost_reason()
                    .unwrap_or_else(|| "device previously marked lost".to_string()),
            ));
        }
        if let Err(e) = self.device.poll(wgpu::PollType::Poll) {
            let msg = format!("device poll failed: {e:?}");
            self.mark_device_lost(&msg);
            return Err(RenderError::DeviceLost(msg));
        }
        if self.is_device_lost() {
            return Err(RenderError::DeviceLost(
                self.device_lost_reason()
                    .unwrap_or_else(|| "device lost callback fired during poll".to_string()),
            ));
        }
        Ok(())
    }

    fn encode_two_pass(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        sdf_bind_group: &wgpu::BindGroup,
        ssaa_view: &wgpu::TextureView,
        resolve_bg: &wgpu::BindGroup,
        dst_view: &wgpu::TextureView,
    ) {
        // Pass 1: 1-sample SDF raymarch into 2× resolution intermediate
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("CatSDF-Pass1"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: ssaa_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_pipeline(&self.sdf_pipeline);
            pass.set_bind_group(0, sdf_bind_group, &[]);
            pass.draw(0..3, 0..1);
        }

        // Pass 2: 2×2 box downsample straight into destination (Swapchain or smoke-test target)
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("CatSDF-Pass2-Resolve"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: dst_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_pipeline(&self.resolve_pipeline);
            pass.set_bind_group(0, resolve_bg, &[]);
            pass.draw(0..3, 0..1);
        }
    }

    /// Offscreen RGBA8 readback strictly for `--smoke-test` / `--dump-views` (backward-compatible
    /// wrapper with zero extra effects).
    pub fn render_offscreen_rgba(
        &self,
        rig: &CatRig3D,
        width: u32,
        height: u32,
        center: Vec2,
        scale: f32,
        time_secs: f32,
    ) -> Result<Vec<u8>, RenderError> {
        self.render_offscreen_rgba_with_fx(
            rig,
            width,
            height,
            center,
            scale,
            time_secs,
            RenderExtraFx::default(),
        )
    }

    /// Offscreen RGBA8 readback with explicit [`RenderExtraFx`] overlays (`show_bones`, `angel_halo`,
    /// `paper_boom`, `paper_flutter`).
    #[allow(clippy::too_many_arguments)]
    pub fn render_offscreen_rgba_with_fx(
        &self,
        rig: &CatRig3D,
        width: u32,
        height: u32,
        center: Vec2,
        scale: f32,
        time_secs: f32,
        extra_fx: RenderExtraFx,
    ) -> Result<Vec<u8>, RenderError> {
        self.check_device_health()?;
        let w = width.max(1);
        let h = height.max(1);
        let (uniform_buf, sdf_bind_group) = self.create_uniform_binding();
        let uniforms = CatUniforms::from_rig_with_fx(rig, w, h, center, scale, time_secs, extra_fx);
        self.queue
            .write_buffer(&uniform_buf, 0, bytemuck::bytes_of(&uniforms));

        let (_ssaa_tex, ssaa_view, resolve_bg) =
            Self::create_ssaa_target(&self.device, &self.resolve_bgl, w, h);

        let dst_tex = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("SmokeTest-Offscreen"),
            size: wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: self.resolve_format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let dst_view = dst_tex.create_view(&wgpu::TextureViewDescriptor::default());

        let unpadded_bpr = w * 4;
        let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let padded_bpr = unpadded_bpr.div_ceil(align) * align;
        let read_buf = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("SmokeTest-Readback"),
            size: (padded_bpr * h) as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("SmokeTest-Encoder"),
            });
        self.encode_two_pass(&mut encoder, &sdf_bind_group, &ssaa_view, &resolve_bg, &dst_view);

        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &dst_tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &read_buf,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded_bpr),
                    rows_per_image: Some(h),
                },
            },
            wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
        );
        self.queue.submit(core::iter::once(encoder.finish()));

        let slice = read_buf.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |res| {
            let _ = tx.send(res);
        });
        if let Err(e) = self.device.poll(wgpu::PollType::Wait {
            submission_index: None,
            timeout: Some(Duration::from_secs(10)),
        }) {
            let msg = format!("offscreen device poll failed: {e:?}");
            self.mark_device_lost(&msg);
            return Err(RenderError::DeviceLost(msg));
        }
        rx.recv_timeout(Duration::from_secs(10))
            .map_err(|e| RenderError::MapFailed(format!("readback timed out: {e}")))?
            .map_err(|e| RenderError::MapFailed(e.to_string()))?;

        let data = slice.get_mapped_range();
        let mut out = vec![0u8; (unpadded_bpr * h) as usize];
        let swap_rb = matches!(
            self.resolve_format,
            wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Bgra8UnormSrgb
        );
        for row in 0..h as usize {
            let src_start = row * padded_bpr as usize;
            let dst_start = row * unpadded_bpr as usize;
            let dst_row = &mut out[dst_start..dst_start + unpadded_bpr as usize];
            dst_row.copy_from_slice(&data[src_start..src_start + unpadded_bpr as usize]);
            if swap_rb {
                for px in dst_row.chunks_exact_mut(4) {
                    px.swap(0, 2);
                }
            }
        }
        drop(data);
        read_buf.unmap();
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn null_visual_ptr_returns_surface_create_error_without_panic() {
        let res_new = unsafe { CatRenderer::new_for_visuals(core::ptr::null_mut(), 128, 128) };
        assert!(matches!(res_new, Err(RenderError::SurfaceCreate(_))));

        let res_recreate =
            unsafe { CatRenderer::recreate_for_visuals(core::ptr::null_mut(), 128, 128) };
        assert!(matches!(res_recreate, Err(RenderError::SurfaceCreate(_))));

        if let Ok(renderer) = CatRenderer::new_headless() {
            let res_surf =
                unsafe { renderer.create_surface_for_visual(core::ptr::null_mut(), 128, 128) };
            assert!(matches!(res_surf, Err(RenderError::SurfaceCreate(_))));
        }
    }
}
