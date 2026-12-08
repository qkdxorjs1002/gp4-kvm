use std::{process::Command, time::Duration};

use eframe::egui::{
    self, Align, Align2, Area, Color32, Context, CursorIcon, Frame, Id, Key, Layout, Margin,
    Modifiers, Order, PointerButton, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, TextStyle,
    Ui, UiBuilder, ViewportCommand, pos2, vec2, viewport::ResizeDirection,
};
use windows::Win32::UI::WindowsAndMessaging::{
    SPI_GETCLIENTAREAANIMATION, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
};

use super::{
    App, View,
    controls::{ButtonStyle, HIT, Icon, button, icon_button, wide_button},
};
use crate::{capture::Status, input::LocalInput, text};

const RAIL_WIDTH: f32 = 53.0;
const PANEL_WIDTH: f32 = 254.0;
const DOCK_AT: f32 = 760.0;
const ANIMATION: f32 = 0.16;
const PALETTE_ID: &str = "quick-commands";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Panel {
    Connection,
    Diagnostics,
    Settings,
}

impl Panel {
    fn title(self) -> &'static str {
        match self {
            Self::Connection => text::CONNECTION,
            Self::Diagnostics => text::DIAGNOSTICS,
            Self::Settings => text::SETTINGS,
        }
    }

    fn icon(self) -> Icon {
        match self {
            Self::Connection => Icon::Cable,
            Self::Diagnostics => Icon::Pulse,
            Self::Settings => Icon::Settings,
        }
    }
}

#[derive(Clone, Copy)]
enum Action {
    View(View),
    Fullscreen,
    Open(Panel),
    Retry,
    Stop,
}

impl Action {
    const COMMANDS: [Self; 9] = [
        Self::View(View::Fit),
        Self::Fullscreen,
        Self::Open(Panel::Connection),
        Self::Open(Panel::Diagnostics),
        Self::Open(Panel::Settings),
        Self::View(View::Pixels),
        Self::View(View::Zoom),
        Self::Retry,
        Self::Stop,
    ];

    fn command(self, fullscreen: bool) -> (Icon, &'static str, &'static str) {
        match self {
            Self::View(View::Fit) => (Icon::Fit, text::FIT, "fit"),
            Self::View(View::Pixels) => (Icon::Pixels, text::PIXELS, "pixel"),
            Self::View(View::Zoom) => (Icon::Zoom, text::ZOOM, "zoom"),
            Self::Fullscreen if fullscreen => {
                (Icon::Restore, text::EXIT_FULLSCREEN, "fullscreen esc")
            }
            Self::Fullscreen => (Icon::Fullscreen, text::FULLSCREEN, "fullscreen"),
            Self::Open(Panel::Connection) => (
                Icon::Cable,
                text::CONNECTION,
                "장치 설정 영상 장치 선택 캡처 포맷 device camera connection usb hdmi",
            ),
            Self::Open(Panel::Diagnostics) => (Icon::Pulse, text::OPEN_DIAGNOSTICS, "diagnostics"),
            Self::Open(Panel::Settings) => (Icon::Settings, text::SETTINGS, "settings"),
            Self::Retry => (Icon::Refresh, text::RETRY, "retry reconnect 다시 연결"),
            Self::Stop => (Icon::Stop, text::STOP, "stop"),
        }
    }
}

#[derive(Default)]
pub(super) struct Palette {
    query: String,
    selected: usize,
    initialized: bool,
    previous_focus: Option<Id>,
}

impl App {
    pub(super) fn draw(&mut self, ctx: &Context) {
        self.read_capture();
        if let Some(status) = self
            .input_monitor
            .as_ref()
            .and_then(crate::input::Monitor::latest)
        {
            self.local_input = status;
        }
        if self.stats.preview_error.is_some() || self.panel == Some(Panel::Diagnostics) {
            ctx.request_repaint_after(Duration::from_secs(1));
        }

        if ctx.input_mut(|input| input.consume_key(Modifiers::CTRL | Modifiers::SHIFT, Key::P)) {
            if self.palette.is_some() {
                ctx.memory_mut(|memory| memory.request_focus(Id::new(PALETTE_ID).with("search")));
            } else {
                self.open_palette(ctx);
            }
        }
        if self.palette.is_none() {
            let popup_open = ctx.memory(|memory| memory.any_popup_open());
            if !popup_open
                && ctx.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape))
                && self.panel.take().is_none()
                && self.fullscreen
            {
                self.toggle_fullscreen(ctx);
            }
        }
        let mut workspace = Rect::NOTHING;
        let dock = !self.fullscreen && ctx.screen_rect().width() >= DOCK_AT;
        if !self.fullscreen {
            egui::TopBottomPanel::top("app-header")
                .exact_height(54.0)
                .frame(chrome(
                    ctx,
                    ctx.style().visuals.panel_fill,
                    Margin::symmetric(12, 0),
                ))
                .show(ctx, |ui| self.header(ui));
            egui::TopBottomPanel::bottom("status")
                .exact_height(HIT)
                .frame(chrome(
                    ctx,
                    ctx.style().visuals.panel_fill,
                    Margin::symmetric(10, 0),
                ))
                .show(ctx, |ui| self.status_bar(ui));
            egui::SidePanel::left("activity-rail")
                .exact_width(RAIL_WIDTH)
                .resizable(false)
                .frame(chrome(
                    ctx,
                    ctx.style().visuals.window_fill,
                    Margin::symmetric(4, 4),
                ))
                .show(ctx, |ui| self.rail(ui));
            if dock && let Some(panel) = self.panel {
                egui::SidePanel::left("workspace-sidebar")
                    .exact_width(PANEL_WIDTH)
                    .resizable(false)
                    .frame(chrome(
                        ctx,
                        ctx.style().visuals.window_fill,
                        Margin::symmetric(12, 6),
                    ))
                    .show(ctx, |ui| self.sidebar(ui, panel));
            }
        }
        egui::CentralPanel::default()
            .frame(Frame::NONE.fill(Color32::BLACK))
            .show(ctx, |ui| {
                workspace = ui.max_rect();
                if !self.fullscreen {
                    self.preview_toolbar(ui);
                }
                self.preview(ui);
            });
        if self.fullscreen {
            self.fullscreen_tools(ctx);
        }
        if !dock && let Some(panel) = self.panel {
            self.overlay_sidebar(ctx, workspace, panel);
        }
        if self.palette.is_some() {
            self.command_palette(ctx);
        } else if !self.fullscreen
            && !ctx.input(|input| input.viewport().maximized.unwrap_or(false))
        {
            resize_window(ctx);
        }
    }

    fn open_palette(&mut self, ctx: &Context) {
        self.palette = Some(Palette {
            previous_focus: ctx.memory(|memory| memory.focused()),
            ..Palette::default()
        });
    }

    fn toggle_panel(&mut self, panel: Panel) {
        self.panel = (self.panel != Some(panel)).then_some(panel);
    }

    fn set_view(&mut self, view: View) {
        if self.settings.view != view {
            self.settings.view = view;
            self.pan = egui::Vec2::ZERO;
        }
    }

    fn perform(&mut self, ctx: &Context, action: Action) {
        match action {
            Action::View(view) => self.set_view(view),
            Action::Fullscreen => self.toggle_fullscreen(ctx),
            Action::Open(panel) => self.panel = Some(panel),
            Action::Retry => self.start(),
            Action::Stop => self.stop(),
        }
    }

    fn header(&mut self, ui: &mut Ui) {
        let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 54.0), Sense::hover());
        let maximized = ui.input(|input| input.viewport().maximized.unwrap_or(false));
        let window_buttons =
            Rect::from_min_max(pos2(row.right() - 3.0 * HIT, row.top()), row.right_bottom());
        let brand = ui.visuals().strong_text_color();
        Icon::Monitor.paint(ui, pos2(row.left() + 10.0, row.center().y), brand);
        ui.painter().text(
            pos2(row.left() + 28.0, row.center().y),
            Align2::LEFT_CENTER,
            text::TITLE,
            egui::FontId::proportional(16.0),
            brand,
        );
        let field_left = row.left() + 132.0;
        let field_right = window_buttons.left() - 8.0;
        let palette_width = (row.width() * 0.43)
            .min(390.0)
            .min((field_right - field_left).max(0.0));
        let field = Rect::from_min_size(
            pos2(
                (row.center().x - palette_width / 2.0)
                    .clamp(field_left, (field_right - palette_width).max(field_left)),
                row.center().y - HIT / 2.0,
            ),
            vec2(palette_width, HIT),
        );
        for (area, rect) in [
            (
                "title-brand",
                Rect::from_min_max(row.min, pos2(field.left(), row.bottom())),
            ),
            (
                "title-gap",
                Rect::from_min_max(
                    pos2(field.right(), row.top()),
                    pos2(window_buttons.left(), row.bottom()),
                ),
            ),
        ] {
            let title = ui.interact(rect, ui.id().with(area), Sense::CLICK | Sense::DRAG);
            if title_double_click(&title) {
                ui.ctx()
                    .send_viewport_cmd(ViewportCommand::Maximized(!maximized));
            } else if title.drag_started_by(PointerButton::Primary) {
                ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
            }
        }
        let mut command =
            ui.new_child(UiBuilder::new().id_salt("command-launcher").max_rect(field));
        if wide_button(
            &mut command,
            Icon::Search,
            text::COMMANDS,
            ButtonStyle::Outline,
            field.width(),
        )
        .on_hover_text(text::COMMAND_SHORTCUT)
        .clicked()
        {
            self.open_palette(ui.ctx());
        }
        if field.width() >= 230.0 {
            let shortcut = ui.painter().layout_no_wrap(
                text::COMMAND_SHORTCUT.to_owned(),
                egui::FontId::monospace(11.0),
                ui.visuals().text_color(),
            );
            let keycap = Rect::from_center_size(
                pos2(
                    field.right() - shortcut.size().x / 2.0 - 12.0,
                    field.center().y,
                ),
                shortcut.size() + vec2(10.0, 6.0),
            );
            ui.painter()
                .rect_stroke(keycap, 4.0, line(ui), StrokeKind::Inside);
            ui.painter().galley(
                keycap.center() - shortcut.size() / 2.0,
                shortcut,
                ui.visuals().text_color(),
            );
        }
        let mut controls = ui.new_child(
            UiBuilder::new()
                .id_salt("title-actions")
                .max_rect(window_buttons)
                .layout(Layout::right_to_left(Align::Center)),
        );
        controls.spacing_mut().item_spacing.x = 0.0;
        let (maximize_icon, maximize_label) = if maximized {
            (Icon::RestoreWindow, text::RESTORE_WINDOW)
        } else {
            (Icon::Maximize, text::MAXIMIZE_WINDOW)
        };
        for (icon, label, cmd) in [
            (Icon::Close, text::CLOSE_WINDOW, ViewportCommand::Close),
            (
                maximize_icon,
                maximize_label,
                ViewportCommand::Maximized(!maximized),
            ),
            (
                Icon::Minimize,
                text::MINIMIZE_WINDOW,
                ViewportCommand::Minimized(true),
            ),
        ] {
            if icon_button(&mut controls, icon, label, ButtonStyle::Plain).clicked() {
                ui.ctx().send_viewport_cmd(cmd);
            }
        }
    }

    fn rail(&mut self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing.y = 1.0;
        let bounds = ui.max_rect();
        let home = self.rail_button(ui, Icon::Monitor, text::PREVIEW, self.panel.is_none());
        if home.clicked() {
            self.panel = None;
        }
        for panel in [Panel::Connection, Panel::Diagnostics] {
            if self
                .rail_button(ui, panel.icon(), panel.title(), self.panel == Some(panel))
                .clicked()
            {
                self.toggle_panel(panel);
            }
        }
        let bottom = Rect::from_min_max(
            pos2(bounds.left(), bounds.bottom() - HIT),
            bounds.right_bottom(),
        );
        let mut settings = ui.new_child(UiBuilder::new().id_salt("rail-settings").max_rect(bottom));
        let panel = Panel::Settings;
        if self
            .rail_button(
                &mut settings,
                panel.icon(),
                panel.title(),
                self.panel == Some(panel),
            )
            .clicked()
        {
            self.toggle_panel(panel);
        }
    }

    fn rail_button(&self, ui: &mut Ui, icon: Icon, label: &str, active: bool) -> egui::Response {
        let response = icon_button(ui, icon, label, selected(active));
        if active {
            let mark = Rect::from_center_size(
                pos2(response.rect.left() - 2.5, response.rect.center().y),
                vec2(3.0, 22.0),
            );
            ui.painter()
                .rect_filled(mark, 1.5, ui.visuals().strong_text_color());
        }
        response
    }

    fn preview_toolbar(&mut self, ui: &mut Ui) {
        let visuals = ui.visuals();
        let background = visuals.panel_fill;
        let field = visuals.extreme_bg_color;
        let strong = visuals.strong_text_color();
        let border = line(ui);
        let wide = ui.available_width() >= 510.0;
        let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 51.0), Sense::hover());
        ui.painter().rect_filled(row, 0.0, background);
        let tab = Rect::from_min_size(row.min, vec2(144.0, row.height()));
        ui.painter().rect_filled(tab, 0.0, field);
        ui.painter().line_segment(
            [tab.left_bottom(), tab.right_bottom()],
            Stroke::new(2.0_f32, strong),
        );
        ui.painter()
            .line_segment([row.left_bottom(), row.right_bottom()], border);
        Icon::Monitor.paint(ui, pos2(tab.left() + 20.0, tab.center().y), strong);
        ui.painter().text(
            pos2(tab.left() + 36.0, tab.center().y),
            Align2::LEFT_CENTER,
            text::HDMI_PREVIEW,
            TextStyle::Button.resolve(ui.style()),
            strong,
        );
        let mut views = ui.new_child(
            UiBuilder::new()
                .id_salt("view-options")
                .max_rect(row.shrink2(vec2(8.0, 0.0)))
                .layout(Layout::right_to_left(Align::Center)),
        );
        views.spacing_mut().item_spacing.x = 3.0;
        let fullscreen = if wide {
            button(
                &mut views,
                Icon::Fullscreen,
                text::FULLSCREEN,
                ButtonStyle::Outline,
            )
        } else {
            icon_button(
                &mut views,
                Icon::Fullscreen,
                text::FULLSCREEN,
                ButtonStyle::Outline,
            )
        };
        if fullscreen.clicked() {
            self.toggle_fullscreen(ui.ctx());
        }
        for (view, icon, label, short) in [
            (View::Zoom, Icon::Zoom, text::ZOOM, text::ZOOM),
            (View::Pixels, Icon::Pixels, text::PIXELS, "1:1"),
            (View::Fit, Icon::Fit, text::FIT, text::FIT_SHORT),
        ] {
            let style = selected(self.settings.view == view);
            let control = if wide {
                button(&mut views, icon, short, style).on_hover_text(label)
            } else {
                icon_button(&mut views, icon, label, style)
            };
            if control.clicked() {
                self.set_view(view);
            }
        }
        if self.settings.view == View::Zoom {
            Frame::NONE
                .fill(background)
                .inner_margin(Margin::symmetric(10, 0))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.set_min_width(ui.available_width());
                        ui.label(text::ZOOM);
                        self.zoom_slider(ui);
                    });
                });
        }
    }

    fn zoom_slider(&mut self, ui: &mut Ui) {
        let mut zoom = self.settings.zoom.unwrap_or(1.5).clamp(0.5, 8.0);
        if ui
            .add(
                egui::Slider::new(&mut zoom, 0.5..=8.0)
                    .logarithmic(true)
                    .suffix("×"),
            )
            .changed()
        {
            self.settings.zoom = Some(zoom);
        }
    }

    pub(super) fn empty_preview(&mut self, ui: &mut Ui, bounds: Rect) {
        let status = self.display_status();
        let (description, action) = match status {
            Status::Select => (
                Some(text::CHOOSE_DEVICE),
                Some(Action::Open(Panel::Connection)),
            ),
            Status::Missing | Status::Waiting | Status::Reconnecting => (
                Some(text::HDMI_WIRING),
                Some(Action::Open(Panel::Connection)),
            ),
            Status::Busy => (Some(text::BUSY_HELP), Some(Action::Retry)),
            Status::Denied => (
                Some(text::PRIVACY_HELP),
                Some(Action::Open(Panel::Connection)),
            ),
            Status::Stopped | Status::Failed => (None, Some(Action::Retry)),
            _ => (None, None),
        };
        let width = (bounds.width() - 24.0).clamp(0.0, 440.0);
        let show_icon = bounds.height() >= 164.0;
        let show_help = bounds.height() >= 123.0;
        let center_rect =
            Rect::from_center_size(bounds.center(), vec2(width, bounds.height().min(164.0)));
        let mut empty = ui.new_child(
            UiBuilder::new()
                .id_salt("empty-preview")
                .max_rect(center_rect)
                .layout(Layout::top_down(Align::Center)),
        );
        empty.set_clip_rect(bounds);
        if show_icon {
            let (symbol, _) = empty.allocate_exact_size(vec2(44.0, 42.0), Sense::hover());
            empty
                .painter()
                .rect_stroke(symbol.shrink(1.0), 8.0, line(&empty), StrokeKind::Inside);
            Icon::Monitor.paint(&empty, symbol.center(), empty.visuals().strong_text_color());
        }
        empty.label(RichText::new(text::status(status)).size(19.0).strong());
        if show_help && let Some(description) = description {
            empty.label(RichText::new(description).size(13.0));
        }
        if let Some(action) = action {
            let (icon, label) = if matches!(status, Status::Select | Status::Missing) {
                (Icon::Device, text::SELECT_DEVICE)
            } else {
                let (icon, label, _) = action.command(self.fullscreen);
                (icon, label)
            };
            if button(&mut empty, icon, label, ButtonStyle::Outline).clicked() {
                self.perform(ui.ctx(), action);
            }
        }
    }

    fn display_status(&self) -> Status {
        if self.stats.preview_error.is_some() {
            Status::Failed
        } else {
            self.snapshot.status
        }
    }

    fn target_input_indicators(&self) -> [(Icon, Option<bool>, &'static str); 2] {
        let (keyboard, mouse) = match self.local_input {
            LocalInput::Detected { keyboard, mouse } => (Some(!keyboard), Some(!mouse)),
            LocalInput::Unknown => (None, None),
        };
        [
            (
                Icon::Keyboard,
                keyboard,
                [
                    text::TARGET_KEYBOARD_CONNECTED,
                    text::TARGET_KEYBOARD_DISCONNECTED,
                    text::TARGET_KEYBOARD_UNKNOWN,
                ],
            ),
            (
                Icon::Mouse,
                mouse,
                [
                    text::TARGET_MOUSE_CONNECTED,
                    text::TARGET_MOUSE_DISCONNECTED,
                    text::TARGET_MOUSE_UNKNOWN,
                ],
            ),
        ]
        .map(|(icon, connected, [yes, no, unknown])| {
            let label = match connected {
                Some(true) => yes,
                Some(false) => no,
                None => unknown,
            };
            (icon, connected, label)
        })
    }

    fn status_bar(&self, ui: &mut Ui) {
        let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), HIT), Sense::hover());
        let wide = row.width() >= 555.0;
        let mut signals = ui.new_child(
            UiBuilder::new()
                .id_salt("status-signal")
                .max_rect(row)
                .layout(Layout::left_to_right(Align::Center)),
        );
        signals.set_clip_rect(row.intersect(ui.clip_rect()));
        for (icon, connected, label) in self.target_input_indicators() {
            let marker = status_icon(&mut signals, icon, label, connected == Some(true));
            signal_marker(&signals, marker, connected);
            signals.separator();
        }
        hdmi_indicator(&mut signals, self.display_status());
        if wide
            && let Some(mode) = self
                .snapshot
                .native
                .as_ref()
                .or(self.snapshot.output.as_ref())
        {
            let [width, height] = mode.size;
            let [numerator, denominator] = mode.rate;
            signals.separator();
            if denominator == 0 {
                signals.label(format!("{width} × {height}"));
            } else {
                let hz = f64::from(numerator) / f64::from(denominator);
                let rate = if hz.fract() == 0.0 {
                    format!("{hz:.0}")
                } else {
                    format!("{hz:.2}")
                };
                signals.label(format!("{width} × {height} · {rate} Hz"));
            }
        }
        if row.width() >= 700.0 && self.snapshot.status == Status::Live {
            signals.separator();
            signals.label(format!("{:.0} FPS", self.stats.preview_fps));
        }
    }

    fn overlay_sidebar(&mut self, ctx: &Context, workspace: Rect, panel: Panel) {
        Area::new(Id::new("overlay-sidebar"))
            .order(Order::Foreground)
            .fixed_pos(workspace.min)
            .default_width(PANEL_WIDTH)
            .fade_in(ctx.style().animation_time > 0.0)
            .show(ctx, |ui| {
                chrome(ctx, ui.visuals().window_fill, Margin::symmetric(12, 6))
                    .shadow(ui.visuals().popup_shadow)
                    .show(ui, |ui| {
                        ui.set_width(PANEL_WIDTH - 26.0);
                        ui.set_height((workspace.height() - 14.0).max(0.0));
                        self.sidebar(ui, panel);
                    });
            });
    }

    fn sidebar(&mut self, ui: &mut Ui, panel: Panel) {
        let (heading, _) = ui.allocate_exact_size(vec2(ui.available_width(), HIT), Sense::hover());
        ui.painter().text(
            heading.left_center(),
            Align2::LEFT_CENTER,
            panel.title(),
            TextStyle::Heading.resolve(ui.style()),
            ui.visuals().strong_text_color(),
        );
        let mut close = ui.new_child(
            UiBuilder::new()
                .id_salt("close-sidebar")
                .max_rect(heading)
                .layout(Layout::right_to_left(Align::Center)),
        );
        if icon_button(
            &mut close,
            Icon::Close,
            text::CLOSE_PANEL,
            ButtonStyle::Plain,
        )
        .clicked()
        {
            self.panel = None;
        }
        ui.separator();
        let capture_footer = panel == Panel::Connection && self.settings.device_id.is_some();
        let footer_height = if capture_footer { HIT + 12.0 } else { 0.0 };
        let content_height = (ui.available_height() - footer_height).max(0.0);
        egui::ScrollArea::vertical()
            .id_salt(panel.title())
            .auto_shrink([false, false])
            .max_height(content_height)
            .show(ui, |ui| {
                ui.add_space(3.0);
                match panel {
                    Panel::Connection => self.connection(ui),
                    Panel::Diagnostics => self.diagnostics(ui),
                    Panel::Settings => self.preferences(ui),
                }
            });
        if capture_footer {
            ui.separator();
            self.capture_controls(ui);
        }
    }

    fn devices(&mut self, ui: &mut Ui) {
        ui.label(text::VIDEO);
        let mut selected_device = None;
        let current = if self.settings.device_name.is_empty() {
            text::SELECT_DEVICE
        } else {
            &self.settings.device_name
        };
        ui.horizontal(|ui| {
            let width = (ui.available_width() - HIT - ui.spacing().item_spacing.x).max(0.0);
            ui.allocate_ui_with_layout(vec2(width, HIT), Layout::top_down(Align::Min), |ui| {
                egui::ComboBox::from_id_salt("video-device")
                    .selected_text(current)
                    .truncate()
                    .width(width)
                    .show_ui(ui, |ui| {
                        for device in &self.snapshot.devices {
                            let active = self
                                .settings
                                .device_id
                                .as_ref()
                                .is_some_and(|id| id.eq_ignore_ascii_case(&device.id));
                            if ui
                                .selectable_label(active, &device.name)
                                .on_hover_text(&device.id)
                                .clicked()
                            {
                                selected_device = Some(device.clone());
                            }
                        }
                        if self.snapshot.devices.is_empty() {
                            ui.label(text::NO_DEVICES);
                        }
                    });
            });
            if icon_button(ui, Icon::Refresh, text::SEARCH, ButtonStyle::Outline).clicked() {
                self.capture.scan();
            }
        });
        if let Some(device) = selected_device {
            self.switch(device);
        }
        if self.settings.device_id.is_some() {
            ui.add_space(6.0);
            ui.label(text::FORMATS);
            let previous = self.settings.format.clone();
            let label = previous
                .as_ref()
                .map_or_else(|| text::AUTO.to_owned(), ToString::to_string);
            egui::ComboBox::from_id_salt("video-mode")
                .selected_text(label)
                .truncate()
                .width(ui.available_width())
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.settings.format, None, text::AUTO);
                    for mode in &self.snapshot.modes {
                        ui.selectable_value(
                            &mut self.settings.format,
                            Some(mode.clone()),
                            mode.to_string(),
                        );
                    }
                });
            if previous != self.settings.format {
                self.start();
            }
        }
    }

    fn connection(&mut self, ui: &mut Ui) {
        self.devices(ui);
        match self.snapshot.status {
            Status::Live => {}
            Status::Busy => {
                ui.label(text::BUSY_HELP);
            }
            Status::Denied => {
                ui.label(text::PRIVACY_HELP);
                if ui.button(text::PRIVACY_SETTINGS).clicked() {
                    let _ = Command::new("explorer.exe")
                        .arg("ms-settings:privacy-webcam")
                        .spawn();
                }
            }
            _ => {
                ui.label(text::HDMI_WIRING);
            }
        }
        ui.separator();
        ui.label(RichText::new(text::USB_INPUT).strong());
        if self.local_input == LocalInput::Unknown {
            ui.label(text::INPUT_UNKNOWN);
        } else {
            for (_, _, label) in self.target_input_indicators() {
                ui.label(label);
            }
            ui.label(text::TARGET_INPUT_BASIS);
        }
        ui.label(text::USB_WIRING);
        ui.label(text::INPUT_HELP);
    }

    fn capture_controls(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            let width = (ui.available_width() - ui.spacing().item_spacing.x) / 2.0;
            if wide_button(ui, Icon::Refresh, text::RETRY, ButtonStyle::Primary, width).clicked() {
                self.start();
            }
            if wide_button(ui, Icon::Stop, text::STOP, ButtonStyle::Outline, width).clicked() {
                self.stop();
            }
        });
    }

    fn diagnostics(&self, ui: &mut Ui) {
        let summary = self.diagnostic_summary();
        let events = self
            .snapshot
            .events
            .iter()
            .rev()
            .map(|(elapsed, status, _)| {
                format!("+{:.1}s · {}", elapsed.as_secs_f64(), text::status(*status))
            })
            .collect::<Vec<_>>();
        if button(ui, Icon::Copy, text::COPY_DIAGNOSTICS, ButtonStyle::Outline).clicked() {
            let mut report = summary.clone();
            if !events.is_empty() {
                report.push_str(&events.join("\n"));
            }
            ui.ctx().copy_text(report);
        }
        ui.add_space(5.0);
        ui.label(RichText::new(text::VIDEO_DIAGNOSTICS).strong());
        ui.label(summary);
        ui.separator();
        ui.label(RichText::new(text::CONNECTION_HISTORY).strong());
        if events.is_empty() {
            ui.label(text::NO_CONNECTION_HISTORY);
        }
        for event in events {
            ui.label(event);
        }
    }

    fn preferences(&mut self, ui: &mut Ui) {
        let mut view = self.settings.view;
        ui.label(text::VIEW_MODE);
        let (_, label, _) = Action::View(view).command(self.fullscreen);
        egui::ComboBox::from_id_salt("default-view")
            .selected_text(label)
            .width(ui.available_width())
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut view, View::Fit, text::FIT);
                ui.selectable_value(&mut view, View::Pixels, text::PIXELS);
                ui.selectable_value(&mut view, View::Zoom, text::ZOOM);
            });
        self.set_view(view);
        if ui
            .checkbox(&mut self.settings.high_contrast, text::HIGH_CONTRAST)
            .changed()
        {
            apply_style(ui.ctx(), self.settings.high_contrast);
        }
    }

    fn fullscreen_tools(&mut self, ctx: &Context) {
        Area::new(Id::new("fullscreen-controls"))
            .anchor(Align2::RIGHT_TOP, [-8.0, 8.0])
            .order(Order::Foreground)
            .fade_in(ctx.style().animation_time > 0.0)
            .show(ctx, |ui| {
                Frame::popup(ui.style())
                    .inner_margin(Margin::symmetric(6, 0))
                    .show(ui, |ui| {
                        if self.controls {
                            ui.set_max_width(506.0_f32.min(ctx.screen_rect().width() - 32.0));
                            ui.horizontal_wrapped(|ui| {
                                if button(
                                    ui,
                                    Icon::Restore,
                                    text::EXIT_FULLSCREEN,
                                    ButtonStyle::Outline,
                                )
                                .clicked()
                                {
                                    self.toggle_fullscreen(ctx);
                                }
                                if button(ui, Icon::Fit, text::FIT, ButtonStyle::Plain).clicked() {
                                    self.set_view(View::Fit);
                                }
                                if icon_button(ui, Icon::Refresh, text::RETRY, ButtonStyle::Plain)
                                    .clicked()
                                {
                                    self.start();
                                }
                                if icon_button(ui, Icon::Stop, text::STOP, ButtonStyle::Plain)
                                    .clicked()
                                {
                                    self.stop();
                                }
                                if icon_button(
                                    ui,
                                    Icon::Settings,
                                    text::SETTINGS,
                                    ButtonStyle::Plain,
                                )
                                .clicked()
                                {
                                    self.toggle_panel(Panel::Settings);
                                }
                                if icon_button(ui, Icon::Close, text::CLOSE, ButtonStyle::Plain)
                                    .clicked()
                                {
                                    self.controls = false;
                                }
                            });
                        } else {
                            let handle =
                                button(ui, Icon::Tools, text::SHOW_CONTROLS, ButtonStyle::Outline);
                            let hover = !ctx.input(|input| input.any_touches()) && handle.hovered();
                            if handle.clicked() || hover {
                                self.controls = true;
                            }
                        }
                    });
            });
    }

    fn command_palette(&mut self, ctx: &Context) {
        let Some(palette) = &mut self.palette else {
            return;
        };
        let id = Id::new(PALETTE_ID);
        let search_id = id.with("search");
        let (down, up, enter) = if ctx.memory(|memory| memory.has_focus(search_id)) {
            ctx.input_mut(|input| {
                (
                    input.consume_key(Modifiers::NONE, Key::ArrowDown),
                    input.consume_key(Modifiers::NONE, Key::ArrowUp),
                    input.consume_key(Modifiers::NONE, Key::Enter),
                )
            })
        } else {
            (false, false, false)
        };
        let width = (ctx.screen_rect().width() - 52.0).min(410.0);
        let fullscreen = self.fullscreen;
        let modal = egui::Modal::new(id)
            .area(egui::Modal::default_area(id).fade_in(ctx.style().animation_time > 0.0))
            .frame(Frame::popup(&ctx.style()).inner_margin(12.0))
            .backdrop_color(Color32::from_black_alpha(168))
            .show(ctx, |ui| {
                ui.set_width(width);
                let (heading, _) = ui.allocate_exact_size(vec2(width, HIT), Sense::hover());
                ui.painter().text(
                    heading.left_center(),
                    Align2::LEFT_CENTER,
                    text::COMMANDS,
                    TextStyle::Heading.resolve(ui.style()),
                    ui.visuals().strong_text_color(),
                );
                let mut close = ui.new_child(
                    UiBuilder::new()
                        .id_salt("close-commands")
                        .max_rect(heading)
                        .layout(Layout::right_to_left(Align::Center)),
                );
                let close = icon_button(
                    &mut close,
                    Icon::Close,
                    text::CLOSE_COMMANDS,
                    ButtonStyle::Plain,
                )
                .clicked();
                let search = ui.add_sized(
                    [width, HIT],
                    egui::TextEdit::singleline(&mut palette.query)
                        .id(search_id)
                        .vertical_align(Align::Center)
                        .margin(Margin::symmetric(10, 6))
                        .hint_text(text::SEARCH_COMMAND),
                );
                if !palette.initialized {
                    search.request_focus();
                    palette.initialized = true;
                }
                if search.changed() {
                    palette.selected = 0;
                }
                let query = palette.query.trim().to_lowercase();
                let matches = Action::COMMANDS
                    .into_iter()
                    .filter_map(|action| {
                        let (icon, label, keywords) = action.command(fullscreen);
                        (label.contains(&query) || keywords.contains(&query))
                            .then_some((action, icon, label))
                    })
                    .collect::<Vec<_>>();
                let last = matches.len().saturating_sub(1);
                palette.selected = match (down, up) {
                    (true, false) => (palette.selected + 1).min(last),
                    (false, true) => palette.selected.saturating_sub(1),
                    _ => palette.selected.min(last),
                };
                let mut run = if enter {
                    matches.get(palette.selected).map(|entry| entry.0)
                } else {
                    None
                };
                egui::ScrollArea::vertical()
                    .max_height((ctx.screen_rect().height() - 148.0).clamp(88.0, 326.0))
                    .show(ui, |ui| {
                        let available = ui.available_width();
                        if matches.is_empty() {
                            ui.label(text::NO_COMMANDS);
                        }
                        for (i, (action, icon, label)) in matches.into_iter().enumerate() {
                            let response = wide_button(
                                ui,
                                icon,
                                label,
                                selected(i == palette.selected),
                                available,
                            );
                            if response.clicked() {
                                run = Some(action);
                            }
                            if i == palette.selected && (down || up || search.changed()) {
                                response.scroll_to_me(None);
                            }
                        }
                    });
                (close, run)
            });
        let (close, run) = modal.inner;
        if close || run.is_some() || modal.should_close() {
            let mut palette = self.palette.take().unwrap();
            ctx.memory_mut(|memory| memory.surrender_focus(search_id));
            restore_focus(ctx, palette.previous_focus.take());
            if let Some(action) = run {
                self.perform(ctx, action);
            }
        }
    }
}

fn resize_window(ctx: &Context) {
    let (hover, press) = ctx.input(|input| {
        let pointer = &input.pointer;
        let press = if pointer.primary_pressed() {
            pointer.press_origin()
        } else {
            None
        };
        (pointer.hover_pos(), press)
    });
    let rect = ctx.screen_rect();
    if let Some((_, cursor)) = hover.and_then(|pos| resize_edge(rect, pos)) {
        ctx.set_cursor_icon(cursor);
    }
    if let Some((direction, _)) = press.and_then(|pos| resize_edge(rect, pos)) {
        ctx.send_viewport_cmd(ViewportCommand::BeginResize(direction));
    }
}

fn title_double_click(title: &egui::Response) -> bool {
    let Some(pos) = title
        .clicked_by(PointerButton::Primary)
        .then(|| title.interact_pointer_pos())
        .flatten()
    else {
        return false;
    };
    let ctx = &title.ctx;
    let now = ctx.input(|input| input.time);
    let (delay, distance) = ctx.options(|options| {
        let input = &options.input_options;
        (input.max_double_click_delay, input.max_click_dist)
    });
    // egui counts successive clicks across widgets. Only pair clicks in this title region.
    ctx.data_mut(|data| {
        let previous = data.remove_temp::<(f64, Pos2)>(title.id);
        let double = previous
            .is_some_and(|(time, point)| now - time <= delay && pos.distance(point) <= distance);
        if !double {
            data.insert_temp(title.id, (now, pos));
        }
        double
    })
}

fn resize_edge(rect: Rect, pos: Pos2) -> Option<(ResizeDirection, CursorIcon)> {
    use ResizeDirection::{East, North, NorthEast, NorthWest, South, SouthEast, SouthWest, West};

    if !rect.contains(pos) {
        return None;
    }
    let edge = 6.0;
    let left = pos.x - rect.left() < edge;
    let right = rect.right() - pos.x < edge;
    let top = pos.y - rect.top() < edge;
    let bottom = rect.bottom() - pos.y < edge;
    Some(match (left, right, top, bottom) {
        (true, _, true, _) => (NorthWest, CursorIcon::ResizeNwSe),
        (_, true, true, _) => (NorthEast, CursorIcon::ResizeNeSw),
        (true, _, _, true) => (SouthWest, CursorIcon::ResizeNeSw),
        (_, true, _, true) => (SouthEast, CursorIcon::ResizeNwSe),
        (true, _, _, _) => (West, CursorIcon::ResizeHorizontal),
        (_, true, _, _) => (East, CursorIcon::ResizeHorizontal),
        (_, _, true, _) => (North, CursorIcon::ResizeVertical),
        (_, _, _, true) => (South, CursorIcon::ResizeVertical),
        _ => return None,
    })
}

fn chrome(ctx: &Context, fill: Color32, margin: Margin) -> Frame {
    Frame::NONE
        .fill(fill)
        .inner_margin(margin)
        .stroke(ctx.style().visuals.widgets.noninteractive.bg_stroke)
}

fn line(ui: &Ui) -> Stroke {
    ui.visuals().widgets.noninteractive.bg_stroke
}

fn selected(active: bool) -> ButtonStyle {
    if active {
        ButtonStyle::Selected
    } else {
        ButtonStyle::Plain
    }
}

fn signal_marker(ui: &Ui, center: Pos2, connected: Option<bool>) {
    let fg = ui.visuals().strong_text_color();
    let stroke = Stroke::new(1.3_f32, fg);
    match connected {
        Some(true) => {
            ui.painter().circle_filled(center, 2.4, fg);
        }
        Some(false) => {
            ui.painter()
                .line_segment([center - vec2(2.8, 0.0), center + vec2(2.8, 0.0)], stroke);
        }
        None => {
            ui.painter().circle_stroke(center, 2.4, stroke);
        }
    }
}

fn status_icon(ui: &mut Ui, icon: Icon, label: &str, active: bool) -> Pos2 {
    let (bounds, response) = ui.allocate_exact_size(vec2(29.0, 22.0), Sense::hover());
    let center = bounds.left_center() + vec2(10.0, 0.0);
    let color = if active {
        ui.visuals().strong_text_color()
    } else {
        ui.visuals().text_color()
    };
    icon.paint(ui, center, color);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Image, true, label));
    response.on_hover_text(label);
    center + vec2(13.0, 6.0)
}

fn hdmi_indicator(ui: &mut Ui, status: Status) {
    let center = status_icon(ui, Icon::Hdmi, text::status(status), status == Status::Live);
    match status {
        Status::Live => signal_marker(ui, center, Some(true)),
        Status::Opening | Status::Waiting | Status::Reconnecting => {
            signal_marker(ui, center, None);
        }
        Status::Missing | Status::Busy | Status::Denied | Status::Failed => {
            ui.painter().add(egui::Shape::closed_line(
                vec![
                    center - vec2(0.0, 3.0),
                    center + vec2(3.0, 0.0),
                    center + vec2(0.0, 3.0),
                    center - vec2(3.0, 0.0),
                ],
                Stroke::new(1.3_f32, ui.visuals().strong_text_color()),
            ));
        }
        Status::Select | Status::Stopped => signal_marker(ui, center, Some(false)),
    }
}

fn restore_focus(ctx: &Context, previous: Option<Id>) {
    if let Some(id) = previous {
        ctx.memory_mut(|memory| memory.request_focus(id));
    }
}

pub(super) fn apply_style(ctx: &Context, high_contrast: bool) {
    ctx.set_theme(egui::Theme::Dark);
    let mut visuals = egui::Visuals::dark();
    visuals.window_fill = Color32::from_gray(if high_contrast { 0 } else { 22 });
    visuals.panel_fill = Color32::from_gray(if high_contrast { 0 } else { 16 });
    visuals.extreme_bg_color = Color32::from_gray(if high_contrast { 0 } else { 28 });
    visuals.faint_bg_color = Color32::from_gray(30);
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(
        1.0_f32,
        Color32::from_gray(if high_contrast { 160 } else { 45 }),
    );
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(
        1.0_f32,
        Color32::from_gray(if high_contrast { 255 } else { 179 }),
    );
    visuals.window_stroke = visuals.widgets.noninteractive.bg_stroke;
    visuals.selection.bg_fill = Color32::from_gray(if high_contrast { 110 } else { 60 });
    visuals.selection.stroke = Stroke::new(1.0_f32, Color32::WHITE);
    for (widget, gray) in [
        (&mut visuals.widgets.inactive, 34),
        (&mut visuals.widgets.hovered, 47),
        (&mut visuals.widgets.active, 59),
        (&mut visuals.widgets.open, 43),
    ] {
        widget.bg_fill = Color32::from_gray(gray);
        widget.weak_bg_fill = widget.bg_fill;
        widget.bg_stroke = visuals.widgets.noninteractive.bg_stroke;
        widget.fg_stroke = Stroke::new(1.0_f32, Color32::from_gray(235));
    }
    if high_contrast {
        visuals.override_text_color = Some(Color32::WHITE);
    }
    ctx.set_visuals(visuals);
    ctx.style_mut(|style| {
        style.spacing.interact_size.y = HIT;
        style.spacing.item_spacing = vec2(6.0, 5.0);
        style.visuals.button_frame = true;
        style.animation_time = if client_animations_enabled() {
            ANIMATION
        } else {
            0.0
        };
    });
}

fn client_animations_enabled() -> bool {
    let mut enabled = windows::core::BOOL(1);
    // SPI_GETCLIENTAREAANIMATION writes a BOOL to the supplied pointer.
    let _ = unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some(std::ptr::from_mut(&mut enabled).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    enabled.as_bool()
}
