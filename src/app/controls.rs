use eframe::egui::{
    Color32, CornerRadius, Pos2, Rect, Response, Sense, Stroke, StrokeKind, TextStyle, Ui,
    WidgetInfo, WidgetType, pos2, vec2,
};

#[derive(Clone, Copy)]
pub(super) enum Icon {
    Monitor,
    Device,
    Cable,
    Pulse,
    Settings,
    Search,
    Fullscreen,
    Restore,
    Fit,
    Pixels,
    Zoom,
    Keyboard,
    Mouse,
    Hdmi,
    Refresh,
    Stop,
    Close,
    Minimize,
    Maximize,
    RestoreWindow,
    Tools,
    Copy,
}

impl Icon {
    pub(super) fn paint(self, ui: &Ui, center: Pos2, color: Color32) {
        let painter = ui.painter();
        let at = |x, y| center + vec2(x, y);
        let stroke = Stroke::new(1.5_f32, color);
        let line = |a: (f32, f32), b: (f32, f32)| {
            painter.line_segment([at(a.0, a.1), at(b.0, b.1)], stroke);
        };
        let path = |points: &[(f32, f32)]| {
            for pair in points.windows(2) {
                line(pair[0], pair[1]);
            }
        };
        let rect = |left, top, right, bottom| {
            painter.rect_stroke(
                Rect::from_min_max(at(left, top), at(right, bottom)),
                1.5,
                stroke,
                StrokeKind::Middle,
            );
        };
        match self {
            Self::Monitor => {
                rect(-8.0, -6.0, 8.0, 4.0);
                line((0.0, 4.0), (0.0, 7.0));
                line((-4.0, 7.0), (4.0, 7.0));
            }
            Self::Device => {
                rect(-8.0, -5.0, 3.0, 5.0);
                path(&[(3.0, -2.0), (8.0, -5.0), (8.0, 5.0), (3.0, 2.0)]);
            }
            Self::Cable => {
                rect(-8.0, -7.0, -3.0, -2.0);
                rect(3.0, 2.0, 8.0, 7.0);
                path(&[(-5.5, -2.0), (-5.5, 2.0), (-2.5, 4.5), (3.0, 4.5)]);
                line((-6.0, -7.0), (-6.0, -9.0));
                line((8.0, 4.5), (9.5, 4.5));
            }
            Self::Pulse => {
                path(&[
                    (-9.0, 0.0),
                    (-5.0, 0.0),
                    (-2.0, -6.0),
                    (2.0, 6.0),
                    (5.0, 0.0),
                    (9.0, 0.0),
                ]);
            }
            Self::Settings => {
                for (y, x) in [(-5.0, -3.0), (0.0, 4.0), (5.0, 0.0)] {
                    line((-8.0, y), (8.0, y));
                    painter.circle_filled(at(x, y), 2.2, color);
                }
            }
            Self::Search | Self::Zoom => {
                painter.circle_stroke(at(-2.0, -2.0), 5.0, stroke);
                line((1.6, 1.6), (7.0, 7.0));
                if matches!(self, Self::Zoom) {
                    line((-4.5, -2.0), (0.5, -2.0));
                    line((-2.0, -4.5), (-2.0, 0.5));
                }
            }
            Self::Fullscreen | Self::Restore | Self::Fit => {
                for x in [-1.0, 1.0] {
                    for y in [-1.0, 1.0] {
                        let (outer, inner) = if matches!(self, Self::Restore) {
                            (4.0, 8.0)
                        } else {
                            (8.0, 4.0)
                        };
                        path(&[
                            (inner * x, outer * y),
                            (outer * x, outer * y),
                            (outer * x, inner * y),
                        ]);
                    }
                }
                if matches!(self, Self::Fit) {
                    rect(-4.5, -3.0, 4.5, 3.0);
                }
            }
            Self::Pixels => {
                rect(-7.0, -7.0, 7.0, 7.0);
                line((-7.0, 0.0), (7.0, 0.0));
                line((0.0, -7.0), (0.0, 7.0));
            }
            Self::Keyboard => {
                rect(-9.0, -6.0, 9.0, 6.0);
                for x in [-6.0, -2.0, 2.0, 6.0] {
                    line((x, -3.0), (x + 1.0, -3.0));
                    line((x, 0.0), (x + 1.0, 0.0));
                }
                line((-4.0, 3.0), (4.0, 3.0));
            }
            Self::Mouse => {
                painter.rect_stroke(
                    Rect::from_min_max(at(-6.0, -8.0), at(6.0, 8.0)),
                    5.5,
                    stroke,
                    StrokeKind::Middle,
                );
                line((0.0, -5.0), (0.0, -1.0));
            }
            Self::Hdmi => {
                path(&[
                    (-9.0, -5.0),
                    (9.0, -5.0),
                    (9.0, 0.0),
                    (5.5, 5.0),
                    (-5.5, 5.0),
                    (-9.0, 0.0),
                    (-9.0, -5.0),
                ]);
                for x in [-4.5, -1.5, 1.5, 4.5] {
                    line((x, -1.0), (x, 1.0));
                }
            }
            Self::Refresh => {
                path(&[
                    (-7.0, -1.0),
                    (-5.5, -5.0),
                    (-2.0, -7.0),
                    (2.0, -7.0),
                    (6.0, -4.0),
                ]);
                path(&[(2.0, -3.0), (7.0, -3.0), (7.0, -8.0)]);
                path(&[(7.0, 1.0), (5.5, 5.0), (2.0, 7.0), (-2.0, 7.0), (-6.0, 4.0)]);
                path(&[(-2.0, 3.0), (-7.0, 3.0), (-7.0, 8.0)]);
            }
            Self::Stop => rect(-6.0, -6.0, 6.0, 6.0),
            Self::Close => {
                line((-5.0, -5.0), (5.0, 5.0));
                line((5.0, -5.0), (-5.0, 5.0));
            }
            Self::Minimize => line((-5.0, 2.0), (5.0, 2.0)),
            Self::Maximize => rect(-5.0, -5.0, 5.0, 5.0),
            Self::RestoreWindow => {
                rect(-6.0, -2.0, 2.0, 6.0);
                path(&[
                    (-2.0, -2.0),
                    (-2.0, -6.0),
                    (6.0, -6.0),
                    (6.0, 2.0),
                    (2.0, 2.0),
                ]);
            }
            Self::Tools => {
                rect(-8.0, -6.0, 8.0, 6.0);
                line((-8.0, -2.0), (8.0, -2.0));
                path(&[(-3.0, 0.0), (0.0, 3.0), (3.0, 0.0)]);
            }
            Self::Copy => {
                rect(-3.0, -3.0, 7.0, 7.0);
                path(&[(-6.0, 4.0), (-6.0, -7.0), (4.0, -7.0)]);
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum ButtonStyle {
    Plain,
    Outline,
    Selected,
    Primary,
}

pub(super) const HIT: f32 = 44.0;

pub(super) fn button(ui: &mut Ui, icon: Icon, label: &str, style: ButtonStyle) -> Response {
    control(ui, icon, label, style, None, true)
}

pub(super) fn icon_button(ui: &mut Ui, icon: Icon, label: &str, style: ButtonStyle) -> Response {
    control(ui, icon, label, style, Some(HIT), false).on_hover_text(label)
}

pub(super) fn wide_button(
    ui: &mut Ui,
    icon: Icon,
    label: &str,
    style: ButtonStyle,
    width: f32,
) -> Response {
    control(ui, icon, label, style, Some(width), true)
}

fn control(
    ui: &mut Ui,
    icon: Icon,
    label: &str,
    style: ButtonStyle,
    width: Option<f32>,
    with_label: bool,
) -> Response {
    let galley = with_label.then(|| {
        ui.painter().layout_no_wrap(
            label.to_owned(),
            TextStyle::Button.resolve(ui.style()),
            Color32::PLACEHOLDER,
        )
    });
    let width = width.unwrap_or_else(|| galley.as_ref().map_or(HIT, |text| text.size().x + 46.0));
    let (rect, response) = ui.allocate_exact_size(vec2(width, HIT), Sense::click());
    response.widget_info(|| match style {
        ButtonStyle::Selected => {
            WidgetInfo::selected(WidgetType::SelectableLabel, ui.is_enabled(), true, label)
        }
        _ => WidgetInfo::labeled(WidgetType::Button, ui.is_enabled(), label),
    });
    if ui.is_rect_visible(rect) {
        let visuals = ui.style().interact(&response);
        let primary = style == ButtonStyle::Primary;
        let focused = response.has_focus();
        let background = match style {
            ButtonStyle::Primary if response.hovered() => Color32::WHITE,
            ButtonStyle::Primary => Color32::from_gray(227),
            _ if response.hovered() || response.is_pointer_button_down_on() => visuals.weak_bg_fill,
            ButtonStyle::Selected => Color32::from_gray(48),
            ButtonStyle::Outline => ui.visuals().extreme_bg_color,
            ButtonStyle::Plain => Color32::TRANSPARENT,
        };
        let stroke = if focused {
            Stroke::new(1.0_f32, Color32::WHITE)
        } else if style == ButtonStyle::Outline || style == ButtonStyle::Selected {
            ui.visuals().widgets.noninteractive.bg_stroke
        } else {
            Stroke::NONE
        };
        let foreground = if primary {
            Color32::BLACK
        } else if style != ButtonStyle::Plain || response.hovered() || focused {
            ui.visuals().strong_text_color()
        } else {
            ui.visuals().text_color()
        };
        ui.painter().rect(
            rect.shrink2(vec2(0.5, 3.0)),
            CornerRadius::same(6),
            background,
            stroke,
            StrokeKind::Inside,
        );
        let x = if with_label {
            rect.left() + 19.0
        } else {
            rect.center().x
        };
        icon.paint(ui, pos2(x, rect.center().y), foreground);
        if let Some(galley) = galley {
            ui.painter()
                .with_clip_rect(rect.shrink2(vec2(3.0, 0.0)))
                .galley(
                    pos2(rect.left() + 34.0, rect.center().y - galley.size().y / 2.0),
                    galley,
                    foreground,
                );
        }
    }
    response.on_hover_cursor(eframe::egui::CursorIcon::PointingHand)
}
