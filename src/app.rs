use std::{
    fmt::Write as _,
    path::PathBuf,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use eframe::{
    egui::{self, Color32, Rect, Vec2, pos2, vec2},
    egui_wgpu::{
        Callback, CallbackResources, CallbackTrait, RenderState, WgpuSetup, WgpuSetupCreateNew,
    },
};
use serde::{Deserialize, Serialize};

use crate::{
    capture::{Capture, Selection, Snapshot, Status},
    input::{LocalInput, Monitor},
    text,
    video::{Device, Frame, Mode, is_builtin_camera},
};

mod controls;
mod ui;

use ui::{Palette, Panel, apply_style};

#[cfg(test)]
mod tests;

const _: () = assert!(
    wgpu::Instance::enabled_backend_features().contains(wgpu::Backends::DX12),
    "The Windows preview requires wgpu's dx12 feature"
);

pub fn run() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_app_id("gp4-kvm")
            .with_decorations(false)
            .with_resizable(true)
            .with_inner_size([950.0, 630.0])
            .with_min_inner_size([400.0, 340.0]),
        renderer: eframe::Renderer::Wgpu,
        wgpu_options: eframe::egui_wgpu::WgpuConfiguration {
            desired_maximum_frame_latency: Some(1),
            wgpu_setup: WgpuSetup::CreateNew(WgpuSetupCreateNew {
                instance_descriptor: wgpu::InstanceDescriptor {
                    backends: wgpu::Backends::DX12,
                    ..Default::default()
                },
                ..Default::default()
            }),
            ..Default::default()
        },
        ..Default::default()
    };
    eframe::run_native(
        text::TITLE,
        options,
        Box::new(|context| Ok(Box::new(App::new(context)?))),
    )
}

#[derive(Clone, Copy, Default, Deserialize, PartialEq, Eq, Serialize)]
enum View {
    #[default]
    Fit,
    Pixels,
    Zoom,
}

#[derive(Default, Deserialize, Serialize)]
#[serde(default)]
struct Settings {
    device_id: Option<String>,
    device_name: String,
    format: Option<Mode>,
    view: View,
    zoom: Option<f32>,
    high_contrast: bool,
}

impl Settings {
    fn load(storage: Option<&dyn eframe::Storage>) -> Self {
        let mut settings: Self = storage
            .and_then(|storage| eframe::get_value(storage, eframe::APP_KEY))
            .unwrap_or_default();
        if settings.device_id.as_deref().is_some_and(is_builtin_camera) {
            settings.device_id = None;
            settings.device_name.clear();
            settings.format = None;
        }
        settings
    }
}

struct App {
    capture: Capture,
    render: RenderState,
    texture: Option<Texture>,
    settings: Settings,
    snapshot: Snapshot,
    local_input: LocalInput,
    input_monitor: Option<Monitor>,
    fullscreen: bool,
    controls: bool,
    panel: Option<Panel>,
    palette: Option<Palette>,
    pan: Vec2,
    stats: Stats,
}

impl App {
    fn new(
        context: &eframe::CreationContext<'_>,
    ) -> Result<Self, Box<dyn std::error::Error + Send + Sync>> {
        let settings = Settings::load(context.storage);
        let capture = Capture::new(context.egui_ctx.clone())?;
        let render = context
            .wgpu_render_state
            .clone()
            .expect("eframe configured with wgpu");
        let mut app = Self::with_capture(&context.egui_ctx, render, capture, settings);
        app.input_monitor = Monitor::spawn(context.egui_ctx.clone());
        Ok(app)
    }

    fn with_capture(
        ctx: &egui::Context,
        render: RenderState,
        capture: Capture,
        settings: Settings,
    ) -> Self {
        install_fonts(ctx);
        apply_style(ctx, settings.high_contrast);
        let selection = selection(&settings);
        let snapshot = selection.map_or_else(Snapshot::default, |selection| {
            capture.select(Some(selection))
        });
        Self {
            render,
            capture,
            settings,
            texture: None,
            snapshot,
            local_input: LocalInput::Unknown,
            input_monitor: None,
            fullscreen: false,
            controls: false,
            panel: None,
            palette: None,
            pan: Vec2::ZERO,
            stats: Stats::new(),
        }
    }

    fn read_capture(&mut self) {
        let (snapshot, frame) = self.capture.read();
        self.snapshot = snapshot;
        if let Some(frame) = frame {
            let filter = if self.settings.view == View::Fit {
                wgpu::FilterMode::Linear
            } else {
                wgpu::FilterMode::Nearest
            };
            let texture_limit = self.render.device.limits().max_texture_dimension_2d;
            if frame
                .size
                .iter()
                .all(|dimension| *dimension <= texture_limit)
            {
                let texture = match self.texture.as_mut() {
                    Some(texture) if texture.size == frame.size => texture,
                    _ => {
                        self.clear_texture();
                        self.texture
                            .insert(Texture::new(&self.render, frame.size, filter))
                    }
                };
                texture.upload(&self.render, &frame);
                self.stats.uploaded(&frame);
                self.stats.preview_error = None;
            } else {
                self.stats.preview_error = Some(format!(
                    "{} × {} > {texture_limit}",
                    frame.size[0], frame.size[1]
                ));
            }
            self.capture.recycle(frame.rgba);
        }
        self.stats.tick(self.snapshot.received);
    }

    fn clear_texture(&mut self) {
        if let Some(texture) = self.texture.take() {
            self.render.renderer.write().free_texture(&texture.id);
        }
    }

    fn switch(&mut self, device: Device) {
        let different = self
            .settings
            .device_id
            .as_ref()
            .is_none_or(|id| !id.eq_ignore_ascii_case(&device.id));
        self.settings.device_id = Some(device.id);
        self.settings.device_name = device.name;
        if different {
            self.settings.format = None;
            self.settings.view = View::Fit;
            self.settings.zoom = None;
            self.pan = Vec2::ZERO;
        }
        self.start();
    }

    fn start(&mut self) {
        if let Some(selection) = selection(&self.settings) {
            self.clear_texture();
            self.stats = Stats::new();
            self.snapshot = self.capture.select(Some(selection));
        } else {
            self.panel = Some(Panel::Connection);
        }
    }

    fn stop(&mut self) {
        self.snapshot = self.capture.select(None);
        self.clear_texture();
        self.stats = Stats::new();
    }

    fn toggle_fullscreen(&mut self, ctx: &egui::Context) {
        self.panel = None;
        self.fullscreen = !self.fullscreen;
        self.controls = false;
        ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(self.fullscreen));
    }

    fn preview(&mut self, ui: &mut egui::Ui) {
        let (bounds, response) = ui.allocate_exact_size(ui.available_size(), egui::Sense::drag());
        let painter = ui.painter_at(bounds);
        painter.rect_filled(bounds, 0.0, Color32::BLACK);
        let Some(texture) = &mut self.texture else {
            self.empty_preview(ui, bounds);
            return;
        };

        let ppp = ui.ctx().pixels_per_point();
        let native = vec2(texture.size[0] as f32, texture.size[1] as f32);
        let corrected = vec2(native.x * texture.pixel_aspect, native.y);
        let fit = (bounds.width() / corrected.x).min(bounds.height() / corrected.y);
        let size = match self.settings.view {
            View::Fit => corrected * fit,
            View::Pixels => native / ppp,
            View::Zoom => corrected * fit * self.settings.zoom.unwrap_or(1.5).clamp(0.5, 8.0),
        };
        let limit = ((size - bounds.size()) / 2.0).max(Vec2::ZERO);
        self.pan = (self.pan + response.drag_delta()).clamp(-limit, limit);
        let mut image = Rect::from_center_size(bounds.center() + self.pan, size);
        let filter = if self.settings.view == View::Fit {
            wgpu::FilterMode::Linear
        } else {
            if self.settings.view == View::Pixels {
                image = Rect::from_min_size((image.min * ppp).round() / ppp, size);
            }
            wgpu::FilterMode::Nearest
        };
        texture.filter(&self.render, filter);
        painter.image(
            texture.id,
            image,
            Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
            Color32::WHITE,
        );
        let visible_image = image.intersect(bounds);
        self.stats.measure_paint(&painter, visible_image);
        if self.snapshot.status != Status::Live || self.stats.preview_error.is_some() {
            painter.rect_filled(visible_image, 0.0, Color32::from_black_alpha(128));
            let background = Rect::from_min_size(bounds.min + vec2(8.0, 8.0), vec2(145.0, 30.0));
            painter.rect_filled(background, 4.0, Color32::from_black_alpha(220));
            painter.text(
                background.center(),
                egui::Align2::CENTER_CENTER,
                text::LAST_FRAME,
                egui::TextStyle::Body.resolve(ui.style()),
                Color32::WHITE,
            );
        }
    }

    fn diagnostic_summary(&self) -> String {
        let mut report = String::new();
        let adapter = self.render.adapter.get_info();
        let _ = writeln!(report, "{:?} · {}", adapter.backend, adapter.name);
        let _ = writeln!(report, "{}", text::status(self.snapshot.status));
        if !self.settings.device_name.is_empty() {
            let _ = writeln!(report, "{}", self.settings.device_name);
        }
        if let Some(mode) = &self.snapshot.native {
            let _ = writeln!(report, "{} {mode}", text::NATIVE_MODE);
        }
        if let Some(mode) = &self.snapshot.output {
            let _ = writeln!(report, "{} {mode}", text::OUTPUT_MODE);
        }
        let _ = writeln!(
            report,
            "{} {:.1} fps · {} {:.1} fps\n{} {}",
            text::RECEIVED,
            self.stats.input_fps,
            text::SUBMITTED,
            self.stats.preview_fps,
            text::DROPPED,
            self.snapshot.dropped
        );
        if let Some(timestamp) = self.stats.last_timestamp {
            let _ = writeln!(
                report,
                "{} {:.3}초",
                text::CAPTURE_TIMESTAMP,
                timestamp as f64 / 10_000_000.0
            );
        }
        if let Some(delay) = self.stats.render_latency {
            let _ = writeln!(
                report,
                "{} {:.1} ms",
                text::PREVIEW_LATENCY,
                delay.as_secs_f64() * 1000.0
            );
        }
        if let Some(error) = &self.stats.preview_error {
            let _ = writeln!(report, "{} {error}", text::PREVIEW_ERROR);
        }
        if let Some(error) = &self.snapshot.last_error {
            let _ = writeln!(report, "{} {error}", text::CAPTURE_ERROR);
        }
        report
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        self.draw(ctx);
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        eframe::set_value(storage, eframe::APP_KEY, &self.settings);
    }
}

fn selection(settings: &Settings) -> Option<Selection> {
    Some(Selection {
        device: Device {
            id: settings.device_id.clone()?,
            name: settings.device_name.clone(),
        },
        mode: settings.format.clone(),
    })
}

fn install_fonts(ctx: &egui::Context) {
    let fonts_dir = std::env::var_os("WINDIR")
        .map_or_else(|| PathBuf::from("C:\\Windows"), PathBuf::from)
        .join("Fonts");
    if let Ok(data) = std::fs::read(fonts_dir.join("malgun.ttf")) {
        let mut fonts = egui::FontDefinitions::default();
        let family = "Malgun Gothic".to_owned();
        fonts
            .font_data
            .insert(family.clone(), egui::FontData::from_owned(data).into());
        for fallbacks in fonts.families.values_mut() {
            fallbacks.push(family.clone());
        }
        ctx.set_fonts(fonts);
    }
}

struct Texture {
    id: egui::TextureId,
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    size: [u32; 2],
    filtering: wgpu::FilterMode,
    pixel_aspect: f32,
}

impl Texture {
    fn new(render: &RenderState, size: [u32; 2], filtering: wgpu::FilterMode) -> Self {
        let texture = render.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("HDMI capture"),
            size: extent(size),
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            // Media Foundation supplies display-encoded RGB. Decode it when sampling
            // so egui's framebuffer shader does not apply gamma to encoded values.
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let view = texture.create_view(&Default::default());
        let id = render
            .renderer
            .write()
            .register_native_texture(&render.device, &view, filtering);
        Self {
            id,
            texture,
            view,
            size,
            filtering,
            pixel_aspect: 1.0,
        }
    }

    fn filter(&mut self, render: &RenderState, filtering: wgpu::FilterMode) {
        if filtering != self.filtering {
            render
                .renderer
                .write()
                .update_egui_texture_from_wgpu_texture(
                    &render.device,
                    &self.view,
                    filtering,
                    self.id,
                );
            self.filtering = filtering;
        }
    }

    fn upload(&mut self, render: &RenderState, frame: &Frame) {
        self.pixel_aspect = frame.pixel_aspect;
        render.queue.write_texture(
            self.texture.as_image_copy(),
            &frame.rgba,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(frame.size[0] * 4),
                rows_per_image: Some(frame.size[1]),
            },
            extent(frame.size),
        );
    }
}

fn extent([width, height]: [u32; 2]) -> wgpu::Extent3d {
    wgpu::Extent3d {
        width,
        height,
        depth_or_array_layers: 1,
    }
}

struct Stats {
    since: Instant,
    previous_received: u64,
    previous_rendered: u64,
    uploaded: u64,
    input_fps: f64,
    preview_fps: f64,
    last_timestamp: Option<i64>,
    pending_render: Option<(u64, Instant)>,
    recorded: Arc<Mutex<RenderTiming>>,
    render_latency: Option<Duration>,
    preview_error: Option<String>,
}

impl Stats {
    fn new() -> Self {
        Self {
            since: Instant::now(),
            previous_received: 0,
            previous_rendered: 0,
            uploaded: 0,
            input_fps: 0.0,
            preview_fps: 0.0,
            last_timestamp: None,
            pending_render: None,
            recorded: Arc::default(),
            render_latency: None,
            preview_error: None,
        }
    }

    fn uploaded(&mut self, frame: &Frame) {
        self.uploaded += 1;
        self.last_timestamp = Some(frame.timestamp_100ns);
        self.pending_render = Some((self.uploaded, frame.received_at));
    }

    fn measure_paint(&self, painter: &egui::Painter, rect: Rect) {
        if let Some((sequence, received_at)) = self.pending_render
            && rect.is_positive()
        {
            painter.add(Callback::new_paint_callback(
                rect,
                MeasurePreview {
                    sequence,
                    received_at,
                    recorded: Arc::clone(&self.recorded),
                },
            ));
        }
    }

    fn tick(&mut self, received: u64) {
        let now = Instant::now();
        let timing = self.recorded.lock().unwrap();
        if self
            .pending_render
            .is_some_and(|(sequence, _)| sequence <= timing.last_sequence)
        {
            self.pending_render = None;
        }
        self.render_latency = timing.latency;

        let interval = (now - self.since).as_secs_f64();
        if interval >= 1.0 {
            self.input_fps = received.saturating_sub(self.previous_received) as f64 / interval;
            self.preview_fps = (timing.frames - self.previous_rendered) as f64 / interval;
            self.previous_received = received;
            self.previous_rendered = timing.frames;
            self.since = now;
        }
    }
}

#[derive(Default)]
struct RenderTiming {
    last_sequence: u64,
    frames: u64,
    latency: Option<Duration>,
}

struct MeasurePreview {
    sequence: u64,
    received_at: Instant,
    recorded: Arc<Mutex<RenderTiming>>,
}

impl CallbackTrait for MeasurePreview {
    fn paint(
        &self,
        _: egui::PaintCallbackInfo,
        _: &mut wgpu::RenderPass<'static>,
        _: &CallbackResources,
    ) {
        let mut timing = self.recorded.lock().unwrap();
        if timing.last_sequence < self.sequence {
            timing.last_sequence = self.sequence;
            timing.frames += 1;
            timing.latency = Some(self.received_at.elapsed());
        }
    }
}
