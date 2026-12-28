//! Shared depth-tested GPU renderer for interactive and offscreen views.

use super::UniverseError;
use super::geometry::PreparedFrame;
use std::collections::HashMap;
use std::future::Future;
use std::task::{Context, Poll, Waker};
use wgpu::util::DeviceExt;

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const VERTEX_STRIDE: u64 = 96;
const MAX_VERTICES: usize = 2_000_000;

struct Target {
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    _depth: wgpu::Texture,
    depth_view: wgpu::TextureView,
    width: u32,
    height: u32,
}

/// One renderer and texture cache per GPU device. Color targets are compatible
/// with egui's native texture registration and the native PNG readback path.
pub struct GpuRenderer {
    pipeline: wgpu::RenderPipeline,
    transparent_pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    textures: HashMap<&'static str, wgpu::BindGroup>,
    target: Option<Target>,
}

impl GpuRenderer {
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue) -> Result<Self, UniverseError> {
        let source = crate::textures::load_universe_shader().map_err(texture_error)?;
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("universe surface texture"),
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
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("universe pipeline layout"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let shader = device
            .create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("universe shader"), source: wgpu::ShaderSource::Wgsl(source.into()) });
        let attributes = wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x2, 2 => Float32x4, 3 => Float32x3,
            4 => Float32x3, 5 => Float32x3, 6 => Float32x3, 7 => Float32x2];
        let mut pipeline_descriptor = wgpu::RenderPipelineDescriptor {
            label: Some("universe reverse depth"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vertex_main"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: VERTEX_STRIDE,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &attributes,
                })],
            },
            primitive: wgpu::PrimitiveState { cull_mode: None, ..Default::default() },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::GreaterEqual),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fragment_main"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: FORMAT,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        };
        let pipeline = device.create_render_pipeline(&pipeline_descriptor);
        if let Some(depth) = &mut pipeline_descriptor.depth_stencil {
            depth.depth_write_enabled = Some(false);
        }
        let transparent_pipeline = device.create_render_pipeline(&pipeline_descriptor);
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("universe spherical texture sampler"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        finish_scope(device, scope)?;
        let mut renderer = Self { pipeline, transparent_pipeline, layout, sampler, textures: HashMap::new(), target: None };
        renderer.upload_texture(device, queue, "", 1, 1, &[255, 255, 255, 255])?;
        Ok(renderer)
    }

    fn upload_texture(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        name: &'static str,
        width: u32,
        height: u32,
        pixels: &[u8],
    ) -> Result<(), UniverseError> {
        validate_extent(width, height, device.limits().max_texture_dimension_2d)?;
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some(name),
            size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            // Image RGB is sRGB; decoding before filtering keeps PBR calculations linear.
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        queue.write_texture(
            texture.as_image_copy(),
            pixels,
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(width * 4), rows_per_image: Some(height) },
            texture.size(),
        );
        let view = texture.create_view(&Default::default());
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(name),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&view) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.sampler) },
            ],
        });
        self.textures.insert(name, bind_group);
        Ok(())
    }

    fn ensure_texture(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, name: &'static str) -> Result<(), UniverseError> {
        if self.textures.contains_key(name) {
            return Ok(());
        }
        let image = if name == "milky_way.png" { load_user_galaxy()? } else { crate::textures::load_texture(name).map_err(texture_error)? };
        self.upload_texture(device, queue, name, image.width(), image.height(), image.as_raw())
    }

    pub fn render(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        frame: &PreparedFrame,
        width: u32,
        height: u32,
    ) -> Result<(), UniverseError> {
        validate_extent(width, height, device.limits().max_texture_dimension_2d)?;
        // Empty batches also cost draw calls, independently of the vertex budget.
        if frame.batches.len() > 65_536 {
            return Err(UniverseError::Invalid("scene exceeds draw batch budget".into()));
        }
        let count = frame
            .batches
            .iter()
            .try_fold(0usize, |n, b| n.checked_add(b.vertices.len()))
            .ok_or_else(|| UniverseError::Invalid("vertex count overflow".into()))?;
        if count > MAX_VERTICES || count as u64 * VERTEX_STRIDE > device.limits().max_buffer_size {
            return Err(UniverseError::Invalid("scene exceeds vertex upload budget".into()));
        }
        if frame.batches.iter().any(|b| b.vertices.len() % 3 != 0) {
            return Err(UniverseError::Invalid("draw batches must contain complete triangles".into()));
        }
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        for batch in &frame.batches {
            if let Err(error) = self.ensure_texture(device, queue, batch.texture.unwrap_or("")) {
                finish_scope(device, scope)?;
                return Err(error);
            }
        }
        if !self.target.as_ref().is_some_and(|t| t.width == width && t.height == height) {
            let descriptor = wgpu::TextureDescriptor {
                label: Some("universe color target"),
                size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: FORMAT,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
            };
            let texture = device.create_texture(&descriptor);
            let view = texture.create_view(&Default::default());
            let depth = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("universe reverse depth target"),
                format: wgpu::TextureFormat::Depth32Float,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                ..descriptor
            });
            let depth_view = depth.create_view(&Default::default());
            self.target = Some(Target { texture, view, _depth: depth, depth_view, width, height });
        }
        let mut bytes = Vec::with_capacity(count * VERTEX_STRIDE as usize);
        for batch in &frame.batches {
            for vertex in &batch.vertices {
                for value in vertex
                    .clip
                    .iter()
                    .chain(&vertex.uv)
                    .chain(&vertex.color)
                    .chain(&vertex.direction)
                    .chain(&vertex.normal)
                    .chain(&vertex.sun_direction)
                    .chain(&vertex.view_direction)
                    .chain(&vertex.material)
                {
                    if !value.is_finite() {
                        return Err(UniverseError::Invalid("nonfinite vertex data".into()));
                    }
                    bytes.extend_from_slice(&value.to_le_bytes());
                }
            }
        }
        let buffer = (!bytes.is_empty()).then(|| {
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("universe vertices"),
                contents: &bytes,
                usage: wgpu::BufferUsages::VERTEX,
            })
        });
        let target = self.target.as_ref().ok_or_else(|| UniverseError::Gpu("missing render target".into()))?;
        let mut encoder = device.create_command_encoder(&Default::default());
        {
            let attachments = [Some(wgpu::RenderPassColorAttachment {
                view: &target.view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
            })];
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("universe unified scene"),
                color_attachments: &attachments,
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &target.depth_view,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(0.0), store: wgpu::StoreOp::Discard }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });
            if let Some(buffer) = &buffer {
                pass.set_pipeline(&self.pipeline);
                pass.set_vertex_buffer(0, buffer.slice(..));
                let mut start = 0u32;
                for batch in &frame.batches {
                    pass.set_pipeline(if batch.transparent { &self.transparent_pipeline } else { &self.pipeline });
                    let binding =
                        self.textures.get(batch.texture.unwrap_or("")).ok_or_else(|| UniverseError::Gpu("texture cache entry missing".into()))?;
                    pass.set_bind_group(0, binding, &[]);
                    let end = start + batch.vertices.len() as u32;
                    pass.draw(start..end, 0..1);
                    start = end;
                }
            }
        }
        queue.submit([encoder.finish()]);
        finish_scope(device, scope)
    }

    pub fn view(&self) -> Option<&wgpu::TextureView> {
        self.target.as_ref().map(|t| &t.view)
    }
    pub fn texture(&self) -> Option<&wgpu::Texture> {
        self.target.as_ref().map(|t| &t.texture)
    }
}

fn finish_scope(device: &wgpu::Device, scope: wgpu::ErrorScopeGuard) -> Result<(), UniverseError> {
    let mut result = std::pin::pin!(scope.pop());
    device.poll(wgpu::PollType::Poll).map_err(|e| UniverseError::Gpu(e.to_string()))?;
    // Native validation completes synchronously. WebGPU resolves scopes through
    // its event loop; capturing the error still prevents an uncaught validation panic.
    if let Poll::Ready(Some(error)) = result.as_mut().poll(&mut Context::from_waker(Waker::noop())) {
        return Err(UniverseError::Gpu(error.to_string()));
    }
    Ok(())
}

/// Render the exact interactive scene using an independent headless GPU device.
/// Native only: mapping a buffer requires polling the device, while browser
/// callers should display the renderer's texture through the existing UI.
#[cfg(not(target_arch = "wasm32"))]
pub async fn render_offscreen(
    frame: &PreparedFrame,
    width: u32,
    height: u32,
    path: &std::path::Path,
    orientation: Option<&stkcraft_scenario::OrientationAt>,
    create_new: bool,
) -> Result<(), UniverseError> {
    let result: Result<(), UniverseError> = async {
        validate_extent(width, height, 8192)?;
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions::default())
            .await
            .map_err(|e| UniverseError::Gpu(format!("no offscreen adapter: {e}")))?;
        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor { label: Some("universe offscreen device"), ..Default::default() })
            .await
            .map_err(|e| UniverseError::Gpu(e.to_string()))?;
        let mut renderer = GpuRenderer::new(&device, &queue)?;
        renderer.render(&device, &queue, frame, width, height)?;
        let row = width.checked_mul(4).ok_or_else(|| UniverseError::Invalid("row size overflow".into()))?;
        let padded = row.div_ceil(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT) * wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let size = u64::from(padded) * u64::from(height);
        if size > device.limits().max_buffer_size {
            return Err(UniverseError::Invalid("readback exceeds adapter buffer limit".into()));
        }
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("universe PNG readback"),
            size,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = device.create_command_encoder(&Default::default());
        let texture = renderer.texture().ok_or_else(|| UniverseError::Gpu("offscreen texture missing".into()))?;
        encoder.copy_texture_to_buffer(
            texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(padded), rows_per_image: Some(height) },
            },
            texture.size(),
        );
        let submission = queue.submit([encoder.finish()]);
        let (sender, receiver) = std::sync::mpsc::sync_channel(1);
        buffer.slice(..).map_async(wgpu::MapMode::Read, move |result| {
            let _ = sender.send(result);
        });
        device
            .poll(wgpu::PollType::Wait { submission_index: Some(submission), timeout: Some(std::time::Duration::from_secs(30)) })
            .map_err(|e| UniverseError::Gpu(e.to_string()))?;
        receiver
            .recv_timeout(std::time::Duration::from_secs(1))
            .map_err(|e| UniverseError::Gpu(e.to_string()))?
            .map_err(|e| UniverseError::Gpu(e.to_string()))?;
        let mapped = buffer.slice(..).get_mapped_range().map_err(|e| UniverseError::Gpu(e.to_string()))?;
        let mut pixels = Vec::with_capacity(row as usize * height as usize);
        for bytes in mapped.chunks_exact(padded as usize) {
            let bytes = bytes.get(..row as usize).ok_or_else(|| UniverseError::Gpu("short readback row".into()))?;
            pixels.extend_from_slice(bytes);
        }
        drop(mapped);
        buffer.unmap();
        let mut image = image::RgbaImage::from_raw(width, height, pixels).ok_or_else(|| UniverseError::Gpu("invalid readback dimensions".into()))?;
        for anchor in frame.anchors.iter().filter(|a| a.label_visible) {
            crate::draw_label(
                &mut image,
                &crate::Label { x: anchor.label_x, y: anchor.label_y + 8.0, text: anchor.label.clone(), color: anchor.color },
            );
        }
        for label in &frame.reference_labels {
            crate::draw_label(&mut image, label);
        }
        crate::png_output::save(&image, path, orientation, create_new)?;
        Ok(())
    }
    .await;
    stkcraft_trace::function_result("render::gpu::render_offscreen", || {
        stkcraft_trace::json!({
            "input":{"width_px":width,"height_px":height,"epoch_tai":orientation.map(|o|o.epoch_tai),"create_new":create_new},
            "output":{"written":result.is_ok()},"error":result.is_err()
        })
    });
    result
}

#[cfg(not(target_arch = "wasm32"))]
fn load_user_galaxy() -> Result<image::RgbaImage, UniverseError> {
    if let Some(root) = std::env::var_os("STKCRAFT_ASSETS_DIR") {
        return read_user_image(&std::path::PathBuf::from(root).join("user/milky_way.png"));
    }
    let mut candidates = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("assets/user/milky_way.png"));
            candidates.push(dir.join("../Resources/assets/user/milky_way.png"));
        }
        for dir in exe.ancestors().skip(1).take(6) {
            if dir.join("Cargo.toml").is_file() {
                candidates.push(dir.join("assets/user/milky_way.png"));
            }
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd.join("assets/user/milky_way.png"));
    }
    let path = candidates
        .iter()
        .find(|path| path.is_file())
        .ok_or_else(|| UniverseError::Invalid("user galaxy image unavailable: place it at assets/user/milky_way.png".into()))?;
    read_user_image(path)
}
#[cfg(target_arch = "wasm32")]
fn load_user_galaxy() -> Result<image::RgbaImage, UniverseError> {
    crate::textures::load_web_galaxy().map_err(texture_error)
}

fn texture_error(error: crate::textures::TextureError) -> UniverseError {
    match error {
        #[cfg(target_arch = "wasm32")]
        crate::textures::TextureError::Pending(name) => UniverseError::ResourcePending(name),
        other => UniverseError::Invalid(other.to_string()),
    }
}
#[cfg(not(target_arch = "wasm32"))]
fn read_user_image(path: &std::path::Path) -> Result<image::RgbaImage, UniverseError> {
    use std::io::Read;
    const MAX_BYTES: u64 = 16 * 1024 * 1024;
    let file = std::fs::File::open(path)?;
    if file.metadata()?.len() > MAX_BYTES {
        return Err(UniverseError::Invalid("galaxy texture exceeds 16 MiB".into()));
    }
    let mut bytes = Vec::new();
    file.take(MAX_BYTES + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err(UniverseError::Invalid("galaxy texture exceeds 16 MiB".into()));
    }
    let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(4096);
    limits.max_image_height = Some(4096);
    limits.max_alloc = Some(64 * 1024 * 1024);
    reader.limits(limits);
    Ok(reader.decode()?.to_rgba8())
}

fn validate_extent(width: u32, height: u32, max_dimension: u32) -> Result<(), UniverseError> {
    // Cap color + depth + readback allocations even on adapters allowing huge textures.
    if width == 0 || height == 0 || width > max_dimension || height > max_dimension || u64::from(width) * u64::from(height) > 16_777_216 {
        return Err(UniverseError::Invalid("render target exceeds the nonzero size or pixel budget".into()));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn local_texture_preserves_rgba_and_rejects_oversized_input() {
        let path = std::env::temp_dir().join(format!("stkcraft-local-texture-{}.png", std::process::id()));
        let rgba = image::RgbaImage::from_raw(1, 1, vec![12, 34, 56, 78]).unwrap();
        rgba.save(&path).unwrap();
        assert_eq!(read_user_image(&path).unwrap().get_pixel(0, 0).0, [12, 34, 56, 78]);
        let file = std::fs::File::create(&path).unwrap();
        file.set_len(16 * 1024 * 1024 + 1).unwrap();
        drop(file);
        assert!(read_user_image(&path).unwrap_err().to_string().contains("16 MiB"));
        image::RgbaImage::new(4097, 1).save(&path).unwrap();
        assert!(read_user_image(&path).is_err());
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn rejects_empty_oversized_and_excessive_render_targets() {
        assert!(validate_extent(0, 600, 8192).is_err());
        assert!(validate_extent(800, 0, 8192).is_err());
        assert!(validate_extent(8193, 600, 8192).is_err());
        assert!(validate_extent(8192, 8192, 8192).is_err());
        assert!(validate_extent(1920, 1080, 8192).is_ok());
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    #[ignore = "requires a native GPU adapter"]
    fn offscreen_depth_smoke() {
        use super::super::geometry::{DrawBatch, Vertex};
        let triangle = |depth, color| DrawBatch {
            texture: None,
            transparent: false,
            vertices: [[-1.0, -1.0], [1.0, -1.0], [0.0, 1.0]]
                .into_iter()
                .map(|[x, y]| Vertex { clip: [x, y, depth, 1.0], uv: [0.5, 0.5], color, direction: [1.0, 0.0, 0.0], ..Default::default() })
                .collect(),
        };
        let frame = PreparedFrame {
            batches: vec![triangle(0.1, [1.0, 0.0, 0.0, 1.0]), triangle(0.8, [0.0, 1.0, 0.0, 1.0]), triangle(0.0, [1.0, 1.0, 1.0, -1.0])],
            anchors: Vec::new(),
            reference_labels: Vec::new(),
            notes: Vec::new(),
            notices: Vec::new(),
            camera: None,
            bodies: Vec::new(),
        };
        let path = std::env::temp_dir().join(format!("stkcraft-reverse-depth-{}.png", std::process::id()));
        pollster::block_on(render_offscreen(&frame, 64, 64, &path, None, false)).unwrap();
        let image = image::open(&path).unwrap().to_rgba8();
        assert_eq!(image.get_pixel(32, 32).0, [0, 255, 0, 255]);
        std::fs::remove_file(path).unwrap();
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    #[ignore = "requires a native GPU adapter"]
    fn transparent_geometry_does_not_block_later_transparent_geometry() {
        use super::super::geometry::{DrawBatch, Vertex};
        let triangle = |depth, color, transparent| DrawBatch {
            texture: None,
            transparent,
            vertices: [[-1.0, -1.0], [1.0, -1.0], [0.0, 1.0]]
                .into_iter()
                .map(|[x, y]| Vertex { clip: [x, y, depth, 1.0], uv: [0.5, 0.5], color, ..Default::default() })
                .collect(),
        };
        let frame = PreparedFrame {
            batches: vec![
                triangle(0.1, [1.0, 0.0, 0.0, 1.0], false),
                triangle(0.8, [0.0, 1.0, 0.0, 0.5], true),
                triangle(0.4, [0.0, 0.0, 1.0, 0.5], true),
            ],
            anchors: Vec::new(),
            reference_labels: Vec::new(),
            notes: Vec::new(),
            notices: Vec::new(),
            camera: None,
            bodies: Vec::new(),
        };
        let path = std::env::temp_dir().join(format!("stkcraft-transparent-depth-{}.png", std::process::id()));
        pollster::block_on(render_offscreen(&frame, 64, 64, &path, None, false)).unwrap();
        let pixel = image::open(&path).unwrap().to_rgba8().get_pixel(32, 32).0;
        assert!(pixel[2] > 50, "later transparent geometry was blocked: {pixel:?}");
        std::fs::remove_file(path).unwrap();
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    #[ignore = "requires a native GPU adapter"]
    fn pbr_surface_responds_to_sun_direction() {
        use super::super::geometry::{DrawBatch, Vertex};
        let render = |sun_direction: [f32; 3], path: &std::path::Path| {
            let batch = DrawBatch {
                texture: None,
                transparent: false,
                vertices: [[-1.0, -1.0], [1.0, -1.0], [0.0, 1.0]]
                    .into_iter()
                    .map(|[x, y]| Vertex {
                        clip: [x, y, 0.5, 1.0],
                        uv: [0.5, 0.5],
                        color: [0.5, 0.5, 0.5, 1.0],
                        normal: [0.0, 0.0, 1.0],
                        sun_direction,
                        view_direction: [0.0, 0.0, 1.0],
                        material: [0.82, 1.0],
                        ..Default::default()
                    })
                    .collect(),
            };
            let frame = PreparedFrame {
                batches: vec![batch],
                anchors: Vec::new(),
                reference_labels: Vec::new(),
                notes: Vec::new(),
                notices: Vec::new(),
                camera: None,
                bodies: Vec::new(),
            };
            pollster::block_on(render_offscreen(&frame, 64, 64, path, None, false)).unwrap();
            image::open(path).unwrap().to_rgba8().get_pixel(32, 32).0
        };
        let root = std::env::temp_dir();
        let day_path = root.join(format!("stkcraft-pbr-day-{}.png", std::process::id()));
        let night_path = root.join(format!("stkcraft-pbr-night-{}.png", std::process::id()));
        let day = render([0.0, 0.0, 1.0], &day_path);
        let night = render([0.0, 0.0, -1.0], &night_path);
        assert!(day[0] > night[0].saturating_add(60), "day {day:?}, night {night:?}");
        assert!(night[0] < 80, "unlit surface too bright: {night:?}");
        std::fs::remove_file(day_path).unwrap();
        std::fs::remove_file(night_path).unwrap();
    }
}
