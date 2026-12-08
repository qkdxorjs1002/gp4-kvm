use std::{
    collections::HashMap,
    sync::{Arc, mpsc},
};

use eframe::egui_wgpu::{Renderer, ScreenDescriptor};
use egui::{
    Pos2,
    epaint::{Shape, mutex::RwLock},
};

use super::*;
use crate::capture::tests::{Fixture, Input, device, frame, wait_for};

const SCREEN: [u32; 2] = [900, 630];
const PIXELS_PER_POINT: f32 = 1.5;

#[test]
#[ignore = "requires an offscreen Direct3D 12 adapter"]
fn preserves_rgb32_color_patches_in_fit_and_pixel_views() {
    let colors = [
        [0, 0, 0, 255],
        [16, 16, 16, 255],
        [128, 128, 128, 255],
        [235, 235, 235, 255],
        [255, 255, 255, 255],
        [255, 0, 0, 255],
        [0, 255, 0, 255],
        [0, 0, 255, 255],
        [64, 128, 192, 255],
    ];
    let patch_width = 64;
    let size = [patch_width * colors.len() as u32, 96];
    let mut row = Vec::new();
    for [red, green, blue, _] in colors {
        row.extend([blue, green, red, 0].repeat(patch_width as usize));
    }
    let rgb32 = row.repeat(size[1] as usize);
    let mut rgba = Vec::new();
    crate::video::bgrx_to_rgba(&rgb32, 0, size[0] as i32 * 4, size, &mut rgba).unwrap();

    let ctx = egui::Context::default();
    let (capture, source) = Fixture::new(ctx.clone());
    let mut preview = Preview {
        app: App::with_capture(
            &ctx,
            render_state(),
            capture,
            Settings {
                device_id: Some("alpha".into()),
                device_name: device("alpha").name,
                ..Settings::default()
            },
        ),
        ctx,
        size: SCREEN,
        maximized: false,
    };
    let stream = source.next_open();
    stream
        .input
        .send(Input::Frame(Frame {
            size,
            pixel_aspect: 1.0,
            timestamp_100ns: 1,
            received_at: Instant::now(),
            rgba,
        }))
        .unwrap();
    wait_for("color patch frame", || {
        preview.draw(Vec::new());
        (preview.app.stats.last_timestamp == Some(1)).then_some(())
    });
    let texture = preview.app.texture.as_ref().unwrap().id;

    for view in [View::Fit, View::Pixels] {
        preview.app.settings.view = view;
        for (index, expected) in colors.into_iter().enumerate() {
            let output = preview.draw(Vec::new());
            let bounds = image_bounds(&output, texture);
            let offset = (index as f32 + 0.5) / colors.len() as f32;
            let point = pos2(bounds.left() + offset * bounds.width(), bounds.center().y);
            assert_eq!(
                preview.sample(output, point),
                expected,
                "color patch {index}"
            );
        }
    }
}

#[test]
#[ignore = "requires an offscreen Direct3D 12 adapter"]
fn renders_recovered_frames_and_exits_fullscreen_with_touch() {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let (capture, source) = Fixture::new(ctx.clone());
    let mut preview = Preview {
        app: App::with_capture(
            &ctx,
            render_state(),
            capture,
            Settings {
                device_id: Some("alpha".into()),
                device_name: device("alpha").name,
                view: View::Pixels,
                ..Settings::default()
            },
        ),
        ctx,
        size: SCREEN,
        maximized: false,
    };
    let stream = source.next_open();
    let red = [255, 0, 0, 255];
    stream
        .input
        .send(Input::Frame(frame([67, 35], 1, red)))
        .unwrap();
    let first = wait_for("first preview frame", || {
        let output = preview.draw(Vec::new());
        (preview.app.stats.last_timestamp == Some(1)).then_some(output)
    });
    let first_texture = preview.app.texture.as_ref().unwrap().id;
    let first_bounds = image_bounds(&first, first_texture);
    assert_pixels(first_bounds, first.pixels_per_point, [67, 35]);
    assert_eq!(preview.app.stats.recorded.lock().unwrap().frames, 0);
    assert_eq!(preview.sample(first, first_bounds.center()), red);
    assert_eq!(preview.app.stats.recorded.lock().unwrap().frames, 1);

    stream.input.send(Input::Format([89, 57])).unwrap();
    let stalled = wait_for("stale preview label", || {
        let output = preview.draw(Vec::new());
        label_position(&output, text::LAST_FRAME).map(|_| output)
    });
    assert_eq!(preview.app.snapshot.status, Status::Reconnecting);
    assert_eq!(preview.app.texture.as_ref().unwrap().id, first_texture);
    assert_eq!(
        preview.sample(stalled, first_bounds.center()),
        [127, 0, 0, 255],
        "the last captured frame should be dimmed during recovery",
    );
    assert_eq!(preview.app.stats.recorded.lock().unwrap().frames, 1);

    let green = [0, 255, 0, 255];
    stream
        .input
        .send(Input::Frame(frame([89, 57], 2, green)))
        .unwrap();
    let recovered = wait_for("recovered preview frame", || {
        let output = preview.draw(Vec::new());
        (preview.app.stats.last_timestamp == Some(2)).then_some(output)
    });
    let new_texture = preview.app.texture.as_ref().unwrap().id;
    assert_ne!(new_texture, first_texture);
    assert_eq!(preview.app.snapshot.status, Status::Live);
    assert!(label_position(&recovered, text::LAST_FRAME).is_none());
    let new_bounds = image_bounds(&recovered, new_texture);
    assert_pixels(new_bounds, recovered.pixels_per_point, [89, 57]);
    let fullscreen = label_position(&recovered, text::FULLSCREEN).unwrap();
    let hdmi_tab = label_position(&recovered, text::HDMI_PREVIEW).unwrap();
    assert!((fullscreen.y - hdmi_tab.y).abs() < 3.0);
    assert!(fullscreen.x > label_position(&recovered, text::ZOOM).unwrap().x);
    assert_eq!(preview.sample(recovered, new_bounds.center()), green);
    {
        let timing = preview.app.stats.recorded.lock().unwrap();
        assert_eq!(timing.frames, 2);
        assert!(timing.latency.is_some());
    }

    let entered = preview.tap(fullscreen);
    assert!(fullscreen_command(&entered, true));
    let handle = wait_for("fullscreen controls button", || {
        label_position(&preview.draw(Vec::new()), text::SHOW_CONTROLS)
    });
    preview.tap(handle);
    let exit = wait_for("exit fullscreen button", || {
        label_position(&preview.draw(Vec::new()), text::EXIT_FULLSCREEN)
    });
    let exited = preview.tap(exit);
    assert!(fullscreen_command(&exited, false));
    assert!(!preview.app.fullscreen);

    preview.app.local_input = LocalInput::Detected {
        keyboard: true,
        mouse: true,
    };
    let windowed = preview.draw(Vec::new());
    assert!(label_position(&windowed, text::DIAGNOSTICS).is_none());
    assert!(label_position(&windowed, "내장 입력 연결됨").is_none());
    let keyboard = accessible_center(&windowed, text::TARGET_KEYBOARD_DISCONNECTED, false).unwrap();
    let mouse = accessible_center(&windowed, text::TARGET_MOUSE_DISCONNECTED, false).unwrap();
    let hdmi = accessible_center(&windowed, text::status(Status::Live), false).unwrap();
    assert!(keyboard.x < mouse.x && mouse.x < hdmi.x);
    assert!((keyboard.y - hdmi.y).abs() < 3.0);
    assert!(windowed.shapes.iter().any(|entry| {
        matches!(&entry.shape, Shape::LineSegment { points: [top, bottom], .. }
            if (keyboard.x..mouse.x).contains(&top.x)
                && (top.x - bottom.x).abs() < 0.1
                && top.y < keyboard.y && bottom.y > keyboard.y
                && bottom.y - top.y > 20.0)
    }));
    preview.tap(keyboard);
    preview.tap(mouse);
    assert!(preview.app.panel.is_none());

    preview.size = [1200, 780];
    let docked = preview.draw(Vec::new());
    let connection_button = accessible_center(&docked, text::CONNECTION, true).unwrap();
    preview.tap(connection_button);
    let connection = wait_for("USB input details in the connection sidebar", || {
        let output = preview.draw(Vec::new());
        (label_position(&output, text::TARGET_KEYBOARD_DISCONNECTED).is_some()
            && label_position(&output, text::TARGET_MOUSE_DISCONNECTED).is_some())
        .then_some(output)
    });
    assert_eq!(preview.app.panel, Some(Panel::Connection));
    assert!(label_position(&connection, text::status(Status::Live)).is_none());
    assert!(label_position(&connection, "HDMI 영상").is_none());
    assert!(preview.app.texture.is_some());
    preview.app.local_input = LocalInput::Detected {
        keyboard: false,
        mouse: false,
    };
    let target_connected = preview.draw(Vec::new());
    assert!(accessible_center(&target_connected, text::TARGET_KEYBOARD_CONNECTED, false).is_some());
    assert!(accessible_center(&target_connected, text::TARGET_MOUSE_CONNECTED, false).is_some());
    assert!(label_position(&target_connected, text::TARGET_KEYBOARD_CONNECTED).is_some());
    assert!(label_position(&target_connected, text::TARGET_MOUSE_CONNECTED).is_some());
    let stop =
        label_position(&target_connected, text::STOP).expect("stop visible in the sidebar footer");
    preview.tap(stop);
    preview.key(egui::Key::Escape, egui::Modifiers::NONE);

    let stopped = preview.draw(Vec::new());
    assert!(label_position(&stopped, text::status(Status::Stopped)).is_some());
    assert!(preview.app.texture.is_none());

    preview.app.switch(device("beta"));
    assert_eq!(source.next_open().id, "beta");
    preview.app.settings.view = View::Zoom;
    preview.app.settings.zoom = Some(2.0);
    preview.app.settings.format = Some(Mode {
        format: "RGB32".into(),
        size: [89, 57],
        rate: [60, 1],
    });
    let mut saved = SettingsStorage::default();
    eframe::App::save(&mut preview.app, &mut saved);

    let ctx = egui::Context::default();
    let (capture, source) = Fixture::new(ctx.clone());
    let mut restored = App::with_capture(
        &ctx,
        preview.app.render.clone(),
        capture,
        Settings::load(Some(&saved)),
    );
    assert_eq!(source.next_open().id, "beta");
    assert!(restored.settings.view == View::Zoom);
    assert_eq!(restored.settings.zoom, Some(2.0));
    wait_for("restored output format", || {
        restored.read_capture();
        restored
            .snapshot
            .output
            .as_ref()
            .filter(|mode| mode.size == [89, 57])
            .map(|_| ())
    });
}

#[test]
#[ignore = "requires an offscreen Direct3D 12 adapter"]
fn opens_sidebar_and_runs_quick_commands_at_minimum_window_size() {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let (capture, _source) = Fixture::new(ctx.clone());
    let mut preview = Preview {
        app: App::with_capture(&ctx, render_state(), capture, Settings::default()),
        ctx,
        size: [600, 510],
        maximized: false,
    };
    let unknown = preview.draw(Vec::new());
    assert!(accessible_center(&unknown, text::TARGET_KEYBOARD_UNKNOWN, false).is_some());
    assert!(accessible_center(&unknown, text::TARGET_MOUSE_UNKNOWN, false).is_some());
    preview.app.local_input = LocalInput::Detected {
        keyboard: true,
        mouse: false,
    };
    let start = preview.draw(Vec::new());
    let keyboard = accessible_center(&start, text::TARGET_KEYBOARD_DISCONNECTED, false).unwrap();
    let mouse = accessible_center(&start, text::TARGET_MOUSE_CONNECTED, false).unwrap();
    assert!(keyboard.y > 296.0);
    assert!(keyboard.x < mouse.x && mouse.x < 135.0);
    let choose_device = label_position(&start, text::SELECT_DEVICE).unwrap();
    preview.tap(choose_device);
    let opened = wait_for("connection sidebar with device selector", || {
        let output = preview.draw(Vec::new());
        label_position(&output, text::VIDEO).map(|_| output)
    });
    let title = label_position(&opened, text::CONNECTION).unwrap();
    assert!(title.x < 150.0);
    assert_eq!(preview.app.panel, Some(Panel::Connection));
    assert!(label_position(&opened, text::SEARCH).is_none());
    let nodes = &opened
        .platform_output
        .accesskit_update
        .as_ref()
        .unwrap()
        .nodes;
    let refresh = nodes
        .iter()
        .find(|(_, node)| node.label() == Some(text::SEARCH))
        .and_then(|(_, node)| node.bounds())
        .unwrap();
    let dropdown = nodes
        .iter()
        .find(|(_, node)| node.role() == egui::accesskit::Role::ComboBox)
        .and_then(|(_, node)| node.bounds())
        .unwrap();
    let refresh_y = (refresh.y0 + refresh.y1) / 2.0;
    assert!(refresh.x0 >= dropdown.x1);
    assert!((refresh_y - (dropdown.y0 + dropdown.y1) / 2.0).abs() < 2.0);
    let scans = preview.app.capture.scan_requests();
    preview.tap(pos2(
        ((refresh.x0 + refresh.x1) / 2.0) as f32,
        refresh_y as f32,
    ));
    assert_eq!(preview.app.capture.scan_requests(), scans + 1);

    let ctrl_shift = egui::Modifiers::CTRL | egui::Modifiers::SHIFT;
    preview.key(egui::Key::Escape, egui::Modifiers::NONE);
    assert!(preview.app.panel.is_none());
    preview.key(egui::Key::P, ctrl_shift);
    wait_for("quick command search", || {
        label_position(&preview.draw(Vec::new()), text::SEARCH_COMMAND)
    });
    preview.draw(vec![egui::Event::Text("장치 설정".into())]);
    let filtered = preview.draw(Vec::new());
    assert!(label_position(&filtered, text::CONNECTION).is_some());
    preview.key(egui::Key::Enter, egui::Modifiers::NONE);
    assert_eq!(preview.app.panel, Some(Panel::Connection));
    preview.key(egui::Key::Escape, egui::Modifiers::NONE);

    preview.key(egui::Key::P, ctrl_shift);
    wait_for("quick command search", || {
        label_position(&preview.draw(Vec::new()), text::SEARCH_COMMAND)
    });
    preview.draw(vec![egui::Event::Text("zoom".into())]);
    let filtered = preview.draw(Vec::new());
    assert!(label_position(&filtered, text::ZOOM).is_some());
    assert!(label_position(&filtered, text::OPEN_DIAGNOSTICS).is_none());
    preview.key(egui::Key::Enter, egui::Modifiers::NONE);
    assert!(preview.app.palette.is_none());
    assert!(preview.app.settings.view == View::Zoom);

    preview.draw(Vec::new());
    preview.key(egui::Key::P, ctrl_shift);
    preview.draw(Vec::new());
    preview.draw(vec![egui::Event::Text("진단".into())]);
    let output = preview.draw(Vec::new());
    preview.tap(label_position(&output, text::OPEN_DIAGNOSTICS).unwrap());
    assert!(preview.app.palette.is_none());
    assert_eq!(preview.app.panel, Some(Panel::Diagnostics));
    let copy = wait_for("diagnostics copy", || {
        label_position(&preview.draw(Vec::new()), text::COPY_DIAGNOSTICS)
    });
    let copied = preview.tap(copy);
    assert!(copied.platform_output.commands.iter().any(|command| {
        matches!(command, egui::OutputCommand::CopyText(text) if text.contains("Dx12"))
    }));
}

#[test]
#[ignore = "requires an offscreen Direct3D 12 adapter"]
fn controls_the_borderless_window_at_minimum_size() {
    use egui::ViewportCommand::{BeginResize, Close, Maximized, Minimized, StartDrag};

    let ctx = egui::Context::default();
    let (capture, _source) = Fixture::new(ctx.clone());
    let mut preview = Preview {
        app: App::with_capture(&ctx, render_state(), capture, Settings::default()),
        ctx,
        size: [600, 510],
        maximized: false,
    };
    let output = preview.draw(Vec::new());
    let launcher = label_position(&output, text::COMMANDS).unwrap();
    assert!(launcher.x < 250.0);
    let output = preview.tap(launcher);
    assert!(!has_viewport_command(&output, Maximized(true)));
    assert!(preview.app.palette.is_some());
    preview.key(egui::Key::Escape, egui::Modifiers::NONE);
    preview.draw(Vec::new());

    let minimize = pos2(277.0, 28.0);
    let maximize = pos2(321.0, 28.0);
    let close = pos2(365.0, 28.0);
    assert!(has_viewport_command(
        &preview.tap(minimize),
        Minimized(true)
    ));
    assert!(has_viewport_command(
        &preview.tap(maximize),
        Maximized(true)
    ));
    preview.maximized = true;
    assert!(has_viewport_command(
        &preview.tap(maximize),
        Maximized(false)
    ));
    assert!(has_viewport_command(&preview.tap(close), Close));
    preview.maximized = false;

    let brand = pos2(62.0, 28.0);
    assert!(!has_viewport_command(&preview.tap(brand), Maximized(true)));
    assert!(has_viewport_command(&preview.tap(brand), Maximized(true)));
    let output = preview.pointer(brand, true);
    assert!(!has_viewport_command(&output, StartDrag));
    let target = brand + vec2(26.0, 8.0);
    assert!(has_viewport_command(
        &preview.draw(vec![egui::Event::PointerMoved(target)]),
        StartDrag
    ));
    preview.pointer(target, false);

    let corner = pos2(398.0, 338.0);
    let resize = BeginResize(egui::viewport::ResizeDirection::SouthEast);
    assert!(has_viewport_command(
        &preview.pointer(corner, true),
        resize.clone()
    ));
    preview.pointer(corner, false);
    preview.maximized = true;
    assert!(!has_viewport_command(
        &preview.pointer(corner, true),
        resize
    ));
    preview.pointer(corner, false);

    let enter_fullscreen = pos2(368.0, 80.0);
    assert!(fullscreen_command(&preview.tap(enter_fullscreen), true));
}

#[derive(Default)]
struct SettingsStorage(HashMap<String, String>);

#[test]
fn clears_a_saved_builtin_camera_and_preserves_view_preferences() {
    let mut storage = SettingsStorage::default();
    let mut settings = Settings {
        device_id: Some(r"\\?\usb#vid_1e08&pid_5520&mi_00#test".into()),
        device_name: "Old camera name".into(),
        format: Some(Mode {
            size: [1280, 720],
            rate: [30, 1],
            format: "MJPG".into(),
        }),
        view: View::Zoom,
        zoom: Some(2.0),
        high_contrast: true,
    };
    eframe::set_value(&mut storage, eframe::APP_KEY, &settings);
    let loaded = Settings::load(Some(&storage));
    assert!(selection(&loaded).is_none());
    assert!(loaded.device_name.is_empty());
    assert!(loaded.format.is_none());
    assert!(loaded.view == View::Zoom);
    assert_eq!(loaded.zoom, Some(2.0));
    assert!(loaded.high_contrast);

    settings.device_id = Some(r"\\?\usb#vid_3188&pid_1000&mi_00#test".into());
    settings.device_name = "HDMI Capture".into();
    eframe::set_value(&mut storage, eframe::APP_KEY, &settings);
    let loaded = Settings::load(Some(&storage));
    assert_eq!(loaded.device_id, settings.device_id);
    assert_eq!(loaded.device_name, settings.device_name);
    assert_eq!(loaded.format, settings.format);
}

impl eframe::Storage for SettingsStorage {
    fn get_string(&self, key: &str) -> Option<String> {
        self.0.get(key).cloned()
    }
    fn set_string(&mut self, key: &str, value: String) {
        self.0.insert(key.to_owned(), value);
    }
    fn flush(&mut self) {}
}

struct Preview {
    app: App,
    ctx: egui::Context,
    size: [u32; 2],
    maximized: bool,
}

impl Preview {
    fn draw(&mut self, events: Vec<egui::Event>) -> egui::FullOutput {
        let mut input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(
                Pos2::ZERO,
                vec2(self.size[0] as f32, self.size[1] as f32) / PIXELS_PER_POINT,
            )),
            events,
            ..Default::default()
        };
        let viewport = input.viewports.get_mut(&egui::ViewportId::ROOT).unwrap();
        viewport.native_pixels_per_point = Some(PIXELS_PER_POINT);
        viewport.maximized = Some(self.maximized);
        let output = self.ctx.run(input, |ctx| self.app.draw(ctx));
        let mut renderer = self.app.render.renderer.write();
        for (id, delta) in &output.textures_delta.set {
            renderer.update_texture(&self.app.render.device, &self.app.render.queue, *id, delta);
        }
        output
    }

    fn tap(&mut self, pos: Pos2) -> egui::FullOutput {
        let touch = |phase| egui::Event::Touch {
            device_id: egui::TouchDeviceId(1),
            id: egui::TouchId(1),
            phase,
            pos,
            force: None,
        };
        let button = |pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        self.draw(vec![
            egui::Event::PointerMoved(pos),
            button(true),
            touch(egui::TouchPhase::Start),
        ]);
        self.draw(vec![
            button(false),
            egui::Event::PointerGone,
            touch(egui::TouchPhase::End),
        ])
    }

    fn key(&mut self, key: egui::Key, modifiers: egui::Modifiers) -> egui::FullOutput {
        let event = |pressed| egui::Event::Key {
            key,
            physical_key: Some(key),
            pressed,
            repeat: false,
            modifiers,
        };
        let output = self.draw(vec![event(true)]);
        self.draw(vec![event(false)]);
        output
    }

    fn pointer(&mut self, pos: Pos2, pressed: bool) -> egui::FullOutput {
        self.draw(vec![
            egui::Event::PointerMoved(pos),
            egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            },
        ])
    }

    fn sample(&self, output: egui::FullOutput, point: Pos2) -> [u8; 4] {
        let render = &self.app.render;
        let screen = ScreenDescriptor {
            size_in_pixels: self.size,
            pixels_per_point: output.pixels_per_point,
        };
        let shapes = self.ctx.tessellate(output.shapes, output.pixels_per_point);
        let target = render.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Offscreen preview"),
            size: extent(self.size),
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: render.target_format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let readback = render.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Preview pixel"),
            size: 4,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = render.device.create_command_encoder(&Default::default());
        let mut renderer = render.renderer.write();
        let uploads = renderer.update_buffers(
            &render.device,
            &render.queue,
            &mut encoder,
            &shapes,
            &screen,
        );
        {
            let view = target.create_view(&Default::default());
            let pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            renderer.render(&mut pass.forget_lifetime(), &shapes, &screen);
        }
        let mut source = target.as_image_copy();
        source.origin.x = (point.x * output.pixels_per_point) as u32;
        source.origin.y = (point.y * output.pixels_per_point) as u32;
        encoder.copy_texture_to_buffer(
            source,
            wgpu::TexelCopyBufferInfo {
                buffer: &readback,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: None,
                    rows_per_image: None,
                },
            },
            extent([1, 1]),
        );
        render
            .queue
            .submit(uploads.into_iter().chain([encoder.finish()]));
        for id in output.textures_delta.free {
            renderer.free_texture(&id);
        }
        drop(renderer);

        let (sender, result) = mpsc::channel();
        let bytes = readback.slice(..);
        bytes.map_async(wgpu::MapMode::Read, move |result| {
            sender.send(result).unwrap()
        });
        let _ = render.device.poll(wgpu::Maintain::Wait);
        result
            .recv_timeout(Duration::from_secs(5))
            .unwrap()
            .unwrap();
        bytes.get_mapped_range()[..4].try_into().unwrap()
    }
}

fn render_state() -> RenderState {
    let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
        backends: wgpu::Backends::DX12,
        ..Default::default()
    });
    let adapter = pollster::block_on(instance.request_adapter(&Default::default()))
        .expect("Direct3D 12 adapter");
    let (device, queue) =
        pollster::block_on(adapter.request_device(&Default::default(), None)).unwrap();
    let target_format = wgpu::TextureFormat::Rgba8Unorm;
    let renderer = Arc::new(RwLock::new(Renderer::new(
        &device,
        target_format,
        None,
        1,
        false,
    )));
    RenderState {
        adapter,
        available_adapters: Vec::new(),
        device,
        queue,
        target_format,
        renderer,
    }
}

fn label_position(output: &egui::FullOutput, label: &str) -> Option<Pos2> {
    fn position(shape: &Shape, label: &str) -> Option<Pos2> {
        match shape {
            Shape::Text(text) if text.galley.text() == label => {
                Some(text.visual_bounding_rect().center())
            }
            Shape::Vec(shapes) => shapes.iter().find_map(|shape| position(shape, label)),
            _ => None,
        }
    }
    output
        .shapes
        .iter()
        .find_map(|shape| position(&shape.shape, label))
}

fn accessible_center(output: &egui::FullOutput, label: &str, clickable: bool) -> Option<Pos2> {
    let bounds = output
        .platform_output
        .accesskit_update
        .as_ref()?
        .nodes
        .iter()
        .find(|(_, node)| {
            node.label() == Some(label)
                && node.supports_action(egui::accesskit::Action::Click) == clickable
        })?
        .1
        .bounds()?;
    Some(pos2(
        ((bounds.x0 + bounds.x1) / 2.0) as f32,
        ((bounds.y0 + bounds.y1) / 2.0) as f32,
    ))
}

fn fullscreen_command(output: &egui::FullOutput, fullscreen: bool) -> bool {
    has_viewport_command(output, egui::ViewportCommand::Fullscreen(fullscreen))
}

fn has_viewport_command(output: &egui::FullOutput, command: egui::ViewportCommand) -> bool {
    output.viewport_output[&egui::ViewportId::ROOT]
        .commands
        .contains(&command)
}

fn image_bounds(output: &egui::FullOutput, id: egui::TextureId) -> Rect {
    output
        .shapes
        .iter()
        .find_map(|shape| match &shape.shape {
            Shape::Mesh(mesh) if mesh.texture_id == id => Some(mesh.calc_bounds()),
            _ => None,
        })
        .expect("preview texture must reach egui")
}

fn assert_pixels(rect: Rect, pixels_per_point: f32, [width, height]: [u32; 2]) {
    assert!((rect.width() * pixels_per_point - width as f32).abs() < 0.01);
    assert!((rect.height() * pixels_per_point - height as f32).abs() < 0.01);
    let corner = rect.min.to_vec2() * pixels_per_point;
    assert!((corner - corner.round()).length() < 0.01);
}
