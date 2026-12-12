use std::collections::VecDeque;

use iced::alignment::{Horizontal, Vertical};
use iced::border::Radius;
use iced::mouse;
use iced::widget::canvas::{
    self, Action, Cache, Canvas, Event, Fill, Frame, Geometry, LineCap, LineDash, LineJoin, Path,
    Stroke, Text, gradient, path, stroke,
};
use iced::widget::text::{Alignment as TextAlignment, Shaping};
use iced::{Color, Element, Length, Point, Rectangle, Renderer, Size, Theme};

use crate::models::{
    AppLanguage, AppSettings, DashboardSummary, EncoderBackend, HistoryStatus, JobHistoryEntry,
    QualityMetric, SchedulerSnapshot,
};
use crate::ui::i18n::{format_decimal, format_gb_precise, pick};
use crate::ui::theme::{MONO_FONT, PaletteTokens, UI_FONT};

pub const TELEMETRY_MAX_SAMPLES: usize = 120;

/// Einzelner 1-Sekunden-Messpunkt für die Live-Graphen.
#[derive(Debug, Clone, Copy)]
pub struct TelemetrySample {
    pub fps: f32,
    pub gpu_encode_pct: Option<f32>,
    pub cpu_pct: f32,
    pub vram_pct: Option<f32>,
    pub gpu_temp_c: Option<u32>,
    pub ram_pct: f32,
    pub nas_io_busy: bool,
}

/// Ringpuffer der letzten 120 Sekunden Live-Telemetrie mit gecachter Chart-Geometrie.
pub struct TelemetryHistory {
    samples: VecDeque<TelemetrySample>,
    pub cache: Cache,
}

impl Default for TelemetryHistory {
    fn default() -> Self {
        Self::new()
    }
}

impl TelemetryHistory {
    pub fn new() -> Self {
        Self {
            samples: VecDeque::with_capacity(TELEMETRY_MAX_SAMPLES),
            cache: Cache::new(),
        }
    }

    pub fn push(&mut self, snap: &SchedulerSnapshot) {
        let hw = &snap.hardware;
        let vram_pct = match (hw.vram_used_bytes, hw.vram_total_bytes) {
            (Some(u), Some(t)) if t > 0 => Some(((u as f64 / t as f64) * 100.0) as f32),
            _ => None,
        };
        let ram_pct = if hw.ram_total_bytes > 0 {
            ((hw.ram_used_bytes as f64 / hw.ram_total_bytes as f64) * 100.0) as f32
        } else {
            0.0
        };

        if self.samples.len() >= TELEMETRY_MAX_SAMPLES {
            self.samples.pop_front();
        }
        self.samples.push_back(TelemetrySample {
            fps: snap.total_fps.max(0.0) as f32,
            gpu_encode_pct: hw.gpu_encode_pct.map(|v| v.clamp(0.0, 100.0) as f32),
            cpu_pct: hw.cpu_usage_pct.clamp(0.0, 100.0) as f32,
            vram_pct,
            gpu_temp_c: hw.gpu_temp_c,
            ram_pct: ram_pct.clamp(0.0, 100.0),
            nas_io_busy: snap.nas_io_busy,
        });
        self.cache.clear();
    }

    pub fn samples(&self) -> &VecDeque<TelemetrySample> {
        &self.samples
    }

    pub fn latest(&self) -> Option<&TelemetrySample> {
        self.samples.back()
    }

    pub fn clear_cache(&self) {
        self.cache.clear();
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TelemetryChartMode {
    ThroughputFps,
    HardwarePct,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SavingsChartMode {
    PerVideo,
    OutcomeSplit,
}

/// Berechnet eine ruhige, gut lesbare Obergrenze für die Y-Achse (z. B. 50, 100, 250, 500).
pub fn compute_nice_ceil(max_val: f32, min_floor: f32) -> f32 {
    let raw = max_val.max(min_floor);
    if raw <= 0.0 {
        return min_floor;
    }
    let exp = raw.log10().floor();
    let base = 10_f32.powf(exp);
    let frac = raw / base;
    let nice_frac = if frac <= 1.0 {
        1.0
    } else if frac <= 1.5 {
        1.5
    } else if frac <= 2.0 {
        2.0
    } else if frac <= 3.0 {
        3.0
    } else if frac <= 5.0 {
        5.0
    } else {
        10.0
    };
    (nice_frac * base).max(min_floor)
}

fn eased_area_fill(base_color: Color, top: f32, bottom: f32) -> Fill {
    let grad = gradient::Linear::new(Point::new(0.0, top), Point::new(0.0, bottom))
        .add_stop(0.0, base_color.scale_alpha(0.24))
        .add_stop(0.25, base_color.scale_alpha(0.14))
        .add_stop(0.55, base_color.scale_alpha(0.055))
        .add_stop(0.82, base_color.scale_alpha(0.015))
        .add_stop(1.0, base_color.scale_alpha(0.0));
    Fill {
        style: iced::widget::canvas::Style::Gradient(grad.into()),
        ..Fill::default()
    }
}

fn build_smooth_polyline(points: &[Point]) -> Path {
    Path::new(|b: &mut path::Builder| {
        if points.is_empty() {
            return;
        }
        b.move_to(points[0]);
        if points.len() == 1 {
            return;
        }
        if points.len() == 2 {
            b.line_to(points[1]);
            return;
        }
        for i in 0..points.len() - 1 {
            let p0 = if i == 0 { points[0] } else { points[i - 1] };
            let p1 = points[i];
            let p2 = points[i + 1];
            let p3 = if i + 2 < points.len() {
                points[i + 2]
            } else {
                points[points.len() - 1]
            };

            let c1 = Point::new(
                p1.x + (p2.x - p0.x) / 6.0,
                p1.y + (p2.y - p0.y) / 6.0,
            );
            let c2 = Point::new(
                p2.x - (p3.x - p1.x) / 6.0,
                p2.y - (p3.y - p1.y) / 6.0,
            );
            b.bezier_curve_to(c1, c2, p2);
        }
    })
}

fn build_smooth_area(points: &[Point], baseline_y: f32) -> Path {
    Path::new(|b: &mut path::Builder| {
        if points.len() < 2 {
            return;
        }
        b.move_to(Point::new(points[0].x, baseline_y));
        b.line_to(points[0]);
        for i in 0..points.len() - 1 {
            let p0 = if i == 0 { points[0] } else { points[i - 1] };
            let p1 = points[i];
            let p2 = points[i + 1];
            let p3 = if i + 2 < points.len() {
                points[i + 2]
            } else {
                points[points.len() - 1]
            };
            let c1 = Point::new(
                p1.x + (p2.x - p0.x) / 6.0,
                p1.y + (p2.y - p0.y) / 6.0,
            );
            let c2 = Point::new(
                p2.x - (p3.x - p1.x) / 6.0,
                p2.y - (p3.y - p1.y) / 6.0,
            );
            b.bezier_curve_to(c1, c2, p2);
        }
        b.line_to(Point::new(points[points.len() - 1].x, baseline_y));
        b.close();
    })
}

fn draw_text_label(
    frame: &mut Frame,
    content: String,
    position: Point,
    color: Color,
    size: f32,
    align_x: Horizontal,
    align_y: Vertical,
    mono: bool,
) {
    frame.fill_text(Text {
        content,
        position,
        max_width: 400.0,
        color,
        size: size.into(),
        line_height: iced::widget::text::LineHeight::default(),
        font: if mono { MONO_FONT } else { UI_FONT },
        align_x: TextAlignment::from(align_x),
        align_y,
        shaping: Shaping::Basic,
    });
}

/// Live-Telemetrie-Graph (FPS oder GPU/CPU/VRAM %) mit gecachter Basis und Hover-Crosshair.
pub fn telemetry_chart<'a, M: 'a>(
    history: &'a TelemetryHistory,
    mode: TelemetryChartMode,
    lang: AppLanguage,
    tokens: PaletteTokens,
) -> Element<'a, M> {
    Canvas::new(TelemetryChartProgram {
        history,
        mode,
        lang,
        tokens,
    })
    .width(Length::Fill)
    .height(Length::Fixed(180.0))
    .into()
}

struct TelemetryChartProgram<'a> {
    history: &'a TelemetryHistory,
    mode: TelemetryChartMode,
    lang: AppLanguage,
    tokens: PaletteTokens,
}

#[derive(Default)]
struct ChartHoverState {
    hovered_index: Option<usize>,
}

impl<'a, M> canvas::Program<M> for TelemetryChartProgram<'a> {
    type State = ChartHoverState;

    fn update(
        &self,
        state: &mut Self::State,
        event: &Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<Action<M>> {
        if let Event::Mouse(mouse::Event::CursorMoved { .. } | mouse::Event::CursorLeft) = event {
            let len = self.history.samples().len();
            let next_idx = if len == 0 {
                None
            } else if let Some(pos) = cursor.position_in(bounds) {
                let pad_left = 40.0_f32;
                let pad_right = 12.0_f32;
                let plot_w = (bounds.width - pad_left - pad_right).max(1.0);
                let rel_x = ((pos.x - pad_left) / plot_w).clamp(0.0, 1.0);
                if len == 1 {
                    Some(0)
                } else {
                    let slot = (rel_x * (len - 1) as f32).round() as usize;
                    Some(slot.min(len - 1))
                }
            } else {
                None
            };

            if next_idx != state.hovered_index {
                state.hovered_index = next_idx;
                return Some(Action::request_redraw());
            }
        }
        None
    }

    fn draw(
        &self,
        state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry<Renderer>> {
        let pad_left = 42.0_f32;
        let pad_right = 12.0_f32;
        let pad_top = 12.0_f32;
        let pad_bottom = 24.0_f32;
        let plot_w = (bounds.width - pad_left - pad_right).max(10.0);
        let plot_h = (bounds.height - pad_top - pad_bottom).max(10.0);
        let baseline_y = pad_top + plot_h;

        let samples = self.history.samples();
        let fps_max = compute_nice_ceil(
            samples.iter().map(|s| s.fps).fold(0.0_f32, f32::max) * 1.15,
            60.0,
        );

        let base_geo = self.history.cache.draw(renderer, bounds.size(), |frame| {
            // Horizontale Hilfslinien + Y-Achse
            let grid_stroke = Stroke {
                style: stroke::Style::Solid(self.tokens.border.scale_alpha(0.65)),
                width: 1.0,
                ..Stroke::default()
            };

            for step in 0..=4 {
                let frac = step as f32 / 4.0;
                let y = pad_top + plot_h * (1.0 - frac);
                frame.stroke(
                    &Path::line(Point::new(pad_left, y), Point::new(pad_left + plot_w, y)),
                    grid_stroke,
                );
                let label_val = match self.mode {
                    TelemetryChartMode::ThroughputFps => format!("{}", (fps_max * frac).round() as i32),
                    TelemetryChartMode::HardwarePct => format!("{}%", (100.0 * frac).round() as i32),
                };
                draw_text_label(
                    frame,
                    label_val,
                    Point::new(pad_left - 6.0, y),
                    self.tokens.text_muted,
                    10.5,
                    Horizontal::Right,
                    Vertical::Center,
                    true,
                );
            }

            // Zeitachse (-2m .. Jetzt)
            let left_label = pick(self.lang, "-2 Min", "-2 min").to_string();
            let mid_label = pick(self.lang, "-1 Min", "-1 min").to_string();
            let now_label = pick(self.lang, "Jetzt", "Now").to_string();
            draw_text_label(
                frame,
                left_label,
                Point::new(pad_left, baseline_y + 13.0),
                self.tokens.text_muted,
                10.5,
                Horizontal::Left,
                Vertical::Center,
                false,
            );
            draw_text_label(
                frame,
                mid_label,
                Point::new(pad_left + plot_w * 0.5, baseline_y + 13.0),
                self.tokens.text_muted,
                10.5,
                Horizontal::Center,
                Vertical::Center,
                false,
            );
            draw_text_label(
                frame,
                now_label,
                Point::new(pad_left + plot_w, baseline_y + 13.0),
                self.tokens.text_muted,
                10.5,
                Horizontal::Right,
                Vertical::Center,
                false,
            );

            if samples.is_empty() {
                draw_text_label(
                    frame,
                    pick(
                        self.lang,
                        "Sammle Live-Telemetrie...",
                        "Collecting live telemetry...",
                    )
                    .to_string(),
                    Point::new(pad_left + plot_w * 0.5, pad_top + plot_h * 0.5),
                    self.tokens.text_muted,
                    12.0,
                    Horizontal::Center,
                    Vertical::Center,
                    false,
                );
                return;
            }

            let count = samples.len();
            let x_for = |i: usize| -> f32 {
                if count <= 1 {
                    pad_left + plot_w
                } else {
                    pad_left + (i as f32 / (count - 1) as f32) * plot_w
                }
            };

            match self.mode {
                TelemetryChartMode::ThroughputFps => {
                    let pts: Vec<Point> = samples
                        .iter()
                        .enumerate()
                        .map(|(i, s)| {
                            let ratio = (s.fps / fps_max).clamp(0.0, 1.0);
                            Point::new(x_for(i), pad_top + plot_h * (1.0 - ratio))
                        })
                        .collect();

                    if pts.len() >= 2 {
                        let area = build_smooth_area(&pts, baseline_y);
                        frame.fill(&area, eased_area_fill(self.tokens.accent, pad_top, baseline_y));
                        let line = build_smooth_polyline(&pts);
                        frame.stroke(
                            &line,
                            Stroke {
                                style: stroke::Style::Solid(self.tokens.accent),
                                width: 2.0,
                                line_cap: LineCap::Round,
                                line_join: LineJoin::Round,
                                ..Stroke::default()
                            },
                        );
                    }
                    if let Some(last) = pts.last() {
                        frame.fill(&Path::circle(*last, 3.5), self.tokens.accent);
                    }
                }
                TelemetryChartMode::HardwarePct => {
                    let cpu_pts: Vec<Point> = samples
                        .iter()
                        .enumerate()
                        .map(|(i, s)| {
                            let ratio = (s.cpu_pct / 100.0).clamp(0.0, 1.0);
                            Point::new(x_for(i), pad_top + plot_h * (1.0 - ratio))
                        })
                        .collect();

                    let gpu_pts: Vec<Point> = samples
                        .iter()
                        .enumerate()
                        .filter_map(|(i, s)| {
                            s.gpu_encode_pct.map(|g| {
                                let ratio = (g / 100.0).clamp(0.0, 1.0);
                                Point::new(x_for(i), pad_top + plot_h * (1.0 - ratio))
                            })
                        })
                        .collect();

                    let vram_pts: Vec<Point> = samples
                        .iter()
                        .enumerate()
                        .filter_map(|(i, s)| {
                            s.vram_pct.map(|v| {
                                let ratio = (v / 100.0).clamp(0.0, 1.0);
                                Point::new(x_for(i), pad_top + plot_h * (1.0 - ratio))
                            })
                        })
                        .collect();

                    if cpu_pts.len() >= 2 {
                        frame.fill(
                            &build_smooth_area(&cpu_pts, baseline_y),
                            eased_area_fill(self.tokens.status_warn, pad_top, baseline_y),
                        );
                        frame.stroke(
                            &build_smooth_polyline(&cpu_pts),
                            Stroke {
                                style: stroke::Style::Solid(self.tokens.status_warn),
                                width: 1.75,
                                line_cap: LineCap::Round,
                                line_join: LineJoin::Round,
                                ..Stroke::default()
                            },
                        );
                    }
                    if vram_pts.len() >= 2 {
                        frame.stroke(
                            &build_smooth_polyline(&vram_pts),
                            Stroke {
                                style: stroke::Style::Solid(self.tokens.chart_vram),
                                width: 1.5,
                                line_dash: LineDash {
                                    segments: &[4.0, 3.0],
                                    offset: 0,
                                },
                                ..Stroke::default()
                            },
                        );
                    }
                    if gpu_pts.len() >= 2 {
                        frame.fill(
                            &build_smooth_area(&gpu_pts, baseline_y),
                            eased_area_fill(self.tokens.status_ok, pad_top, baseline_y),
                        );
                        frame.stroke(
                            &build_smooth_polyline(&gpu_pts),
                            Stroke {
                                style: stroke::Style::Solid(self.tokens.status_ok),
                                width: 2.0,
                                line_cap: LineCap::Round,
                                line_join: LineJoin::Round,
                                ..Stroke::default()
                            },
                        );
                    }
                }
            }
        });

        // Leichtgewichtige Hover-Ebene (nur wenn Maus über dem Graph steht)
        if let Some(idx) = state.hovered_index
            && let Some(sample) = samples.get(idx)
        {
            let mut overlay = Frame::new(renderer, bounds.size());
            let count = samples.len();
            let x = if count <= 1 {
                pad_left + plot_w
            } else {
                pad_left + (idx as f32 / (count - 1) as f32) * plot_w
            };
            let secs_ago = count.saturating_sub(1).saturating_sub(idx);

            overlay.stroke(
                &Path::line(Point::new(x, pad_top), Point::new(x, baseline_y)),
                Stroke {
                    style: stroke::Style::Solid(self.tokens.text_muted.scale_alpha(0.55)),
                    width: 1.0,
                    ..Stroke::default()
                },
            );

            let y_marker = match self.mode {
                TelemetryChartMode::ThroughputFps => {
                    pad_top + plot_h * (1.0 - (sample.fps / fps_max).clamp(0.0, 1.0))
                }
                TelemetryChartMode::HardwarePct => {
                    let val = sample.gpu_encode_pct.unwrap_or(sample.cpu_pct);
                    pad_top + plot_h * (1.0 - (val / 100.0).clamp(0.0, 1.0))
                }
            };
            let marker_color = match self.mode {
                TelemetryChartMode::ThroughputFps => self.tokens.accent,
                TelemetryChartMode::HardwarePct => {
                    if sample.gpu_encode_pct.is_some() {
                        self.tokens.status_ok
                    } else {
                        self.tokens.status_warn
                    }
                }
            };
            overlay.fill(&Path::circle(Point::new(x, y_marker), 4.5), marker_color);
            overlay.stroke(
                &Path::circle(Point::new(x, y_marker), 4.5),
                Stroke {
                    style: stroke::Style::Solid(self.tokens.surface),
                    width: 1.5,
                    ..Stroke::default()
                },
            );

            let gpu_txt = sample
                .gpu_encode_pct
                .map(|v| format!("GPU {}%", v.round() as i32))
                .unwrap_or_else(|| "GPU —".to_string());
            let fps_txt = format!("{} FPS", format_decimal(sample.fps as f64, 1, self.lang));
            let cpu_txt = format!("CPU {}%", sample.cpu_pct.round() as i32);
            let time_txt = if secs_ago == 0 {
                pick(self.lang, "Jetzt", "Now").to_string()
            } else {
                format!("-{secs_ago}s")
            };
            let tip_line = match self.mode {
                TelemetryChartMode::ThroughputFps => format!("{time_txt} · {fps_txt} · {gpu_txt}"),
                TelemetryChartMode::HardwarePct => format!("{time_txt} · {gpu_txt} · {cpu_txt}"),
            };

            let box_w = (tip_line.len() as f32 * 6.8 + 16.0).clamp(130.0, 260.0);
            let box_h = 24.0;
            let box_x = if x + box_w + 10.0 > bounds.width {
                (x - box_w - 8.0).max(pad_left)
            } else {
                x + 8.0
            };
            let box_y = pad_top + 4.0;

            let tip_rect = Path::rounded_rectangle(
                Point::new(box_x, box_y),
                Size::new(box_w, box_h),
                Radius::from(4.0),
            );
            overlay.fill(&tip_rect, self.tokens.surface);
            overlay.stroke(
                &tip_rect,
                Stroke {
                    style: stroke::Style::Solid(self.tokens.border_strong),
                    width: 1.0,
                    ..Stroke::default()
                },
            );
            draw_text_label(
                &mut overlay,
                tip_line,
                Point::new(box_x + box_w * 0.5, box_y + box_h * 0.5),
                self.tokens.text,
                11.0,
                Horizontal::Center,
                Vertical::Center,
                true,
            );

            return vec![base_geo, overlay.into_geometry()];
        }

        vec![base_geo]
    }

    fn mouse_interaction(
        &self,
        _state: &Self::State,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        if !self.history.samples().is_empty() && cursor.is_over(bounds) {
            mouse::Interaction::Crosshair
        } else {
            mouse::Interaction::default()
        }
    }
}

/// Speicherersparnis- & Ergebnis-Chart (letzte 24 erfolgreichen Encodes oder Ergebnisverteilung).
pub fn savings_chart<'a, M: 'a>(
    history: &'a [JobHistoryEntry],
    summary: Option<&'a DashboardSummary>,
    mode: SavingsChartMode,
    lang: AppLanguage,
    tokens: PaletteTokens,
) -> Element<'a, M> {
    Canvas::new(SavingsChartProgram {
        history,
        summary,
        mode,
        lang,
        tokens,
    })
    .width(Length::Fill)
    .height(Length::Fixed(180.0))
    .into()
}

struct SavingsChartProgram<'a> {
    history: &'a [JobHistoryEntry],
    summary: Option<&'a DashboardSummary>,
    mode: SavingsChartMode,
    lang: AppLanguage,
    tokens: PaletteTokens,
}

impl<'a, M> canvas::Program<M> for SavingsChartProgram<'a> {
    type State = ChartHoverState;

    fn update(
        &self,
        state: &mut Self::State,
        event: &Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<Action<M>> {
        if self.mode != SavingsChartMode::PerVideo {
            if state.hovered_index.is_some() {
                state.hovered_index = None;
                return Some(Action::request_redraw());
            }
            return None;
        }

        if let Event::Mouse(mouse::Event::CursorMoved { .. } | mouse::Event::CursorLeft) = event {
            let items = recent_encoded_entries(self.history);
            let next_idx = if items.is_empty() {
                None
            } else if let Some(pos) = cursor.position_in(bounds) {
                let pad_left = 40.0_f32;
                let pad_right = 12.0_f32;
                let plot_w = (bounds.width - pad_left - pad_right).max(1.0);
                if pos.x >= pad_left && pos.x <= pad_left + plot_w {
                    let slot = (((pos.x - pad_left) / plot_w) * items.len() as f32).floor() as usize;
                    Some(slot.min(items.len() - 1))
                } else {
                    None
                }
            } else {
                None
            };

            if next_idx != state.hovered_index {
                state.hovered_index = next_idx;
                return Some(Action::request_redraw());
            }
        }
        None
    }

    fn draw(
        &self,
        state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry<Renderer>> {
        let mut frame = Frame::new(renderer, bounds.size());

        match self.mode {
            SavingsChartMode::PerVideo => {
                let items = recent_encoded_entries(self.history);
                let pad_left = 40.0_f32;
                let pad_right = 12.0_f32;
                let pad_top = 14.0_f32;
                let pad_bottom = 24.0_f32;
                let plot_w = (bounds.width - pad_left - pad_right).max(10.0);
                let plot_h = (bounds.height - pad_top - pad_bottom).max(10.0);
                let baseline_y = pad_top + plot_h;

                for step in 0..=4 {
                    let frac = step as f32 / 4.0;
                    let y = pad_top + plot_h * (1.0 - frac);
                    frame.stroke(
                        &Path::line(Point::new(pad_left, y), Point::new(pad_left + plot_w, y)),
                        Stroke {
                            style: stroke::Style::Solid(self.tokens.border.scale_alpha(0.65)),
                            width: 1.0,
                            ..Stroke::default()
                        },
                    );
                    draw_text_label(
                        &mut frame,
                        format!("{}%", (frac * 100.0).round() as i32),
                        Point::new(pad_left - 6.0, y),
                        self.tokens.text_muted,
                        10.5,
                        Horizontal::Right,
                        Vertical::Center,
                        true,
                    );
                }

                if items.is_empty() {
                    draw_text_label(
                        &mut frame,
                        pick(
                            self.lang,
                            "Noch keine abgeschlossenen Encodes",
                            "No finished encodes yet",
                        )
                        .to_string(),
                        Point::new(pad_left + plot_w * 0.5, pad_top + plot_h * 0.5),
                        self.tokens.text_muted,
                        12.0,
                        Horizontal::Center,
                        Vertical::Center,
                        false,
                    );
                    return vec![frame.into_geometry()];
                }

                let n = items.len();
                let slot_w = plot_w / n as f32;
                let bar_w = (slot_w * 0.68).clamp(4.0, 26.0);
                let mut sum_pct = 0.0_f32;

                for (i, entry) in items.iter().enumerate() {
                    let pct = entry.savings_pct.unwrap_or(0.0).clamp(0.0, 100.0) as f32;
                    sum_pct += pct;
                    let bar_h = (plot_h * (pct / 100.0)).max(2.0);
                    let x = pad_left + i as f32 * slot_w + (slot_w - bar_w) * 0.5;
                    let y = baseline_y - bar_h;
                    let is_hovered = state.hovered_index == Some(i);

                    let base_color = if entry.status == HistoryStatus::Replaced {
                        self.tokens.status_ok
                    } else {
                        self.tokens.accent
                    };
                    let color = if is_hovered {
                        base_color
                    } else {
                        base_color.scale_alpha(0.82)
                    };

                    frame.fill(
                        &Path::rounded_rectangle(
                            Point::new(x, y),
                            Size::new(bar_w, bar_h),
                            Radius::from(3.0),
                        ),
                        color,
                    );
                }

                let avg_pct = sum_pct / n as f32;
                let avg_y = pad_top + plot_h * (1.0 - (avg_pct / 100.0).clamp(0.0, 1.0));
                frame.stroke(
                    &Path::line(Point::new(pad_left, avg_y), Point::new(pad_left + plot_w, avg_y)),
                    Stroke {
                        style: stroke::Style::Solid(self.tokens.text_muted),
                        width: 1.2,
                        line_dash: LineDash {
                            segments: &[5.0, 4.0],
                            offset: 0,
                        },
                        ..Stroke::default()
                    },
                );
                draw_text_label(
                    &mut frame,
                    format!(
                        "Ø {}%",
                        format_decimal(avg_pct as f64, 1, self.lang)
                    ),
                    Point::new(pad_left + plot_w - 4.0, (avg_y - 10.0).max(pad_top)),
                    self.tokens.text_muted,
                    10.5,
                    Horizontal::Right,
                    Vertical::Center,
                    true,
                );

                draw_text_label(
                    &mut frame,
                    match self.lang {
                        AppLanguage::De => format!("Letzte {n} erfolgreiche Videos"),
                        AppLanguage::En => format!("Last {n} successful encodes"),
                    },
                    Point::new(pad_left + plot_w * 0.5, baseline_y + 13.0),
                    self.tokens.text_muted,
                    10.5,
                    Horizontal::Center,
                    Vertical::Center,
                    false,
                );

                if let Some(idx) = state.hovered_index
                    && let Some(entry) = items.get(idx)
                {
                    let name: String = entry.file_name.chars().take(28).collect();
                    let pct_str = format_decimal(entry.savings_pct.unwrap_or(0.0), 1, self.lang);
                    let saved_str = format_gb_precise(entry.savings_bytes.max(0), self.lang);
                    let cq_str = entry
                        .determined_cq
                        .map(|c| format!("CQ {c}"))
                        .unwrap_or_else(|| "CQ —".to_string());
                    let tip = format!("{name} · {pct_str}% ({saved_str}) · {cq_str}");

                    let bar_x = pad_left + idx as f32 * slot_w + slot_w * 0.5;
                    let box_w = (tip.len() as f32 * 6.5 + 16.0).clamp(180.0, plot_w);
                    let box_h = 24.0;
                    let box_x = (bar_x - box_w * 0.5).clamp(pad_left, pad_left + plot_w - box_w);
                    let box_y = pad_top + 2.0;

                    let rect = Path::rounded_rectangle(
                        Point::new(box_x, box_y),
                        Size::new(box_w, box_h),
                        Radius::from(4.0),
                    );
                    frame.fill(&rect, self.tokens.surface);
                    frame.stroke(
                        &rect,
                        Stroke {
                            style: stroke::Style::Solid(self.tokens.border_strong),
                            width: 1.0,
                            ..Stroke::default()
                        },
                    );
                    draw_text_label(
                        &mut frame,
                        tip,
                        Point::new(box_x + box_w * 0.5, box_y + box_h * 0.5),
                        self.tokens.text,
                        10.5,
                        Horizontal::Center,
                        Vertical::Center,
                        false,
                    );
                }
            }
            SavingsChartMode::OutcomeSplit => {
                let mut replaced = 0_u64;
                let mut dry_run = 0_u64;
                let mut skipped = self
                    .summary
                    .map(|s| s.skipped_count.max(0) as u64)
                    .unwrap_or(0);
                let mut failed = self
                    .summary
                    .map(|s| s.failed_count.max(0) as u64)
                    .unwrap_or(0);

                for h in self.history {
                    match h.status {
                        HistoryStatus::Replaced => replaced += 1,
                        HistoryStatus::DryRunSaved => dry_run += 1,
                        HistoryStatus::Skipped if self.summary.is_none() => skipped += 1,
                        HistoryStatus::Failed if self.summary.is_none() => failed += 1,
                        _ => {}
                    }
                }
                if let Some(sum) = self.summary {
                    let sum_completed = sum.completed_count.max(0) as u64;
                    if replaced + dry_run < sum_completed {
                        let diff = sum_completed - (replaced + dry_run);
                        if sum.dry_run {
                            dry_run += diff;
                        } else {
                            replaced += diff;
                        }
                    }
                }

                let total = replaced + dry_run + skipped + failed;
                let pad_x = 14.0_f32;
                let w = (bounds.width - pad_x * 2.0).max(20.0);

                if total == 0 {
                    draw_text_label(
                        &mut frame,
                        pick(self.lang, "Noch keine Verlaufsdaten", "No history data yet")
                            .to_string(),
                        Point::new(bounds.width * 0.5, bounds.height * 0.5),
                        self.tokens.text_muted,
                        12.0,
                        Horizontal::Center,
                        Vertical::Center,
                        false,
                    );
                    return vec![frame.into_geometry()];
                }

                let segments = [
                    (
                        pick(self.lang, "Ersetzt", "Replaced"),
                        replaced,
                        self.tokens.status_ok,
                    ),
                    (
                        pick(self.lang, "Testmodus", "Dry-Run"),
                        dry_run,
                        self.tokens.accent,
                    ),
                    (
                        pick(self.lang, "Übersprungen", "Skipped"),
                        skipped,
                        self.tokens.status_warn,
                    ),
                    (
                        pick(self.lang, "Fehler", "Failed"),
                        failed,
                        self.tokens.status_err,
                    ),
                ];

                // Segmented Outcome Bar
                let bar_y = 26.0_f32;
                let bar_h = 22.0_f32;
                frame.fill(
                    &Path::rounded_rectangle(
                        Point::new(pad_x, bar_y),
                        Size::new(w, bar_h),
                        Radius::from(4.0),
                    ),
                    self.tokens.surface_subtle,
                );

                let mut cur_x = pad_x;
                for (_, count, color) in segments {
                    if count == 0 {
                        continue;
                    }
                    let seg_w = ((count as f32 / total as f32) * w).max(3.0);
                    let clamped_w = seg_w.min(pad_x + w - cur_x);
                    if clamped_w > 0.5 {
                        frame.fill(
                            &Path::rectangle(Point::new(cur_x, bar_y), Size::new(clamped_w, bar_h)),
                            color,
                        );
                        cur_x += clamped_w;
                    }
                }

                // Detail-Zeilen darunter
                let mut row_y = 70.0_f32;
                for (label, count, color) in segments {
                    let pct = (count as f64 / total as f64) * 100.0;
                    frame.fill(
                        &Path::rounded_rectangle(
                            Point::new(pad_x, row_y - 5.0),
                            Size::new(10.0, 10.0),
                            Radius::from(2.0),
                        ),
                        color,
                    );
                    draw_text_label(
                        &mut frame,
                        label.to_string(),
                        Point::new(pad_x + 18.0, row_y),
                        self.tokens.text,
                        12.0,
                        Horizontal::Left,
                        Vertical::Center,
                        false,
                    );
                    draw_text_label(
                        &mut frame,
                        format!(
                            "{count} ({}%)",
                            format_decimal(pct, 1, self.lang)
                        ),
                        Point::new(pad_x + w, row_y),
                        self.tokens.text_muted,
                        11.5,
                        Horizontal::Right,
                        Vertical::Center,
                        true,
                    );
                    row_y += 24.0;
                }
            }
        }

        vec![frame.into_geometry()]
    }

    fn mouse_interaction(
        &self,
        _state: &Self::State,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        if self.mode == SavingsChartMode::PerVideo
            && !recent_encoded_entries(self.history).is_empty()
            && cursor.is_over(bounds)
        {
            mouse::Interaction::Pointer
        } else {
            mouse::Interaction::default()
        }
    }
}

fn recent_encoded_entries(history: &[JobHistoryEntry]) -> Vec<&JobHistoryEntry> {
    let mut list: Vec<&JobHistoryEntry> = history
        .iter()
        .filter(|h| matches!(h.status, HistoryStatus::Replaced | HistoryStatus::DryRunSaved))
        .take(24)
        .collect();
    // `history` ist absteigend sortiert → für Zeitverlauf links→rechts umdrehen
    list.reverse();
    list
}

/// Kompakter 3.5px Auslastungsbalken unter jedem Hardware-Sensor.
pub fn mini_gauge<'a, M: 'a>(pct: Option<f32>, tokens: PaletteTokens) -> Element<'a, M> {
    Canvas::new(MiniGaugeProgram { pct, tokens })
        .width(Length::Fill)
        .height(Length::Fixed(4.0))
        .into()
}

struct MiniGaugeProgram {
    pct: Option<f32>,
    tokens: PaletteTokens,
}

impl<M> canvas::Program<M> for MiniGaugeProgram {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry<Renderer>> {
        let mut frame = Frame::new(renderer, bounds.size());
        let w = bounds.width.max(1.0);
        let h = bounds.height.max(1.0);
        let r = h * 0.5;

        frame.fill(
            &Path::rounded_rectangle(Point::ORIGIN, Size::new(w, h), Radius::from(r)),
            self.tokens.surface_subtle,
        );

        if let Some(val) = self.pct {
            let clamped = val.clamp(0.0, 100.0);
            let fill_w = (w * (clamped / 100.0)).max(if clamped > 0.0 { 2.0 } else { 0.0 });
            if fill_w > 0.5 {
                let color = if clamped >= 92.0 {
                    self.tokens.status_err
                } else if clamped >= 80.0 {
                    self.tokens.status_warn
                } else {
                    self.tokens.accent
                };
                frame.fill(
                    &Path::rounded_rectangle(Point::ORIGIN, Size::new(fill_w, h), Radius::from(r)),
                    color,
                );
            }
        }

        vec![frame.into_geometry()]
    }
}

/// Vektor-Flussdiagramm der 6-Schritte-Pipeline für „Ablauf & Logik“.
pub fn pipeline_flow_chart<'a, M: 'a>(
    settings: &'a AppSettings,
    lang: AppLanguage,
    tokens: PaletteTokens,
) -> Element<'a, M> {
    Canvas::new(PipelineFlowProgram {
        settings,
        lang,
        tokens,
    })
    .width(Length::Fill)
    .height(Length::Fixed(158.0))
    .into()
}

struct PipelineFlowProgram<'a> {
    settings: &'a AppSettings,
    lang: AppLanguage,
    tokens: PaletteTokens,
}

impl<'a, M> canvas::Program<M> for PipelineFlowProgram<'a> {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry<Renderer>> {
        let mut frame = Frame::new(renderer, bounds.size());
        let w = bounds.width.max(300.0);
        let pad_x = 12.0_f32;
        let gap = 18.0_f32;
        let steps = 6_usize;
        let box_w = ((w - pad_x * 2.0 - gap * (steps as f32 - 1.0)) / steps as f32).max(60.0);
        let box_h = 66.0_f32;
        let top_y = 14.0_f32;

        let metric_lbl = match self.settings.quality_metric {
            QualityMetric::Vmaf => format!(
                "VMAF ≥ {}",
                format_decimal(self.settings.vmaf_target, 1, self.lang)
            ),
            QualityMetric::Xpsnr => format!(
                "XPSNR ≥ {}",
                format_decimal(self.settings.xpsnr_target, 1, self.lang)
            ),
        };
        let backend_lbl = match self.settings.encoder_backend {
            EncoderBackend::Auto => pick(lang_of(self.lang), "Auto GPU", "Auto GPU"),
            EncoderBackend::Nvenc => "NVENC",
            EncoderBackend::Qsv => "Intel QSV",
            EncoderBackend::Amf => "AMD AMF",
            EncoderBackend::Cpu => "CPU",
        };
        let codec_sub = format!(
            "{} · {}",
            self.settings.video_codec.as_str().to_uppercase(),
            backend_lbl
        );
        let deliver_sub = if self.settings.dry_run {
            pick(self.lang, "Dry-Run (.mkv/.mp4)", "Dry-Run output")
        } else {
            pick(self.lang, "Byte-Check & Replace", "Byte-Check & Replace")
        };

        let nodes = [
            (
                pick(self.lang, "1. Schnell-Scan", "1. Fast Scan"),
                pick(self.lang, "ffprobe JIT", "ffprobe JIT").to_string(),
                self.tokens.surface_subtle,
                self.tokens.border_strong,
            ),
            (
                pick(self.lang, "2. Halbbilder", "2. Interlace"),
                "idet / bwdif".to_string(),
                self.tokens.surface_subtle,
                self.tokens.border_strong,
            ),
            (
                pick(self.lang, "3. Vorladen", "3. Staging"),
                pick(self.lang, "RAM / SSD", "RAM / SSD").to_string(),
                self.tokens.surface_subtle,
                self.tokens.border_strong,
            ),
            (
                pick(self.lang, "4. Qualität", "4. Quality"),
                metric_lbl,
                self.tokens.accent_soft,
                self.tokens.accent,
            ),
            (
                pick(self.lang, "5. Transcode", "5. Encode"),
                codec_sub,
                self.tokens.accent_soft,
                self.tokens.accent,
            ),
            (
                pick(self.lang, "6. Prüfung", "6. Verify"),
                deliver_sub.to_string(),
                self.tokens.status_ok_bg,
                self.tokens.status_ok,
            ),
        ];

        for (i, (title, sub, bg, border_c)) in nodes.iter().enumerate() {
            let x = pad_x + i as f32 * (box_w + gap);
            let rect = Path::rounded_rectangle(
                Point::new(x, top_y),
                Size::new(box_w, box_h),
                Radius::from(6.0),
            );
            frame.fill(&rect, *bg);
            frame.stroke(
                &rect,
                Stroke {
                    style: stroke::Style::Solid(*border_c),
                    width: 1.2,
                    ..Stroke::default()
                },
            );

            draw_text_label(
                &mut frame,
                (*title).to_string(),
                Point::new(x + box_w * 0.5, top_y + 23.0),
                self.tokens.text,
                11.5,
                Horizontal::Center,
                Vertical::Center,
                false,
            );
            draw_text_label(
                &mut frame,
                sub.clone(),
                Point::new(x + box_w * 0.5, top_y + 44.0),
                self.tokens.text_muted,
                10.5,
                Horizontal::Center,
                Vertical::Center,
                true,
            );

            // Pfeil zum nächsten Schritt
            if i + 1 < steps {
                let ax1 = x + box_w + 2.0;
                let ax2 = x + box_w + gap - 3.0;
                let ay = top_y + box_h * 0.5;
                frame.stroke(
                    &Path::line(Point::new(ax1, ay), Point::new(ax2, ay)),
                    Stroke {
                        style: stroke::Style::Solid(self.tokens.text_muted),
                        width: 1.5,
                        ..Stroke::default()
                    },
                );
                let head = Path::new(|b| {
                    b.move_to(Point::new(ax2 - 4.0, ay - 3.5));
                    b.line_to(Point::new(ax2, ay));
                    b.line_to(Point::new(ax2 - 4.0, ay + 3.5));
                });
                frame.stroke(
                    &head,
                    Stroke {
                        style: stroke::Style::Solid(self.tokens.text_muted),
                        width: 1.5,
                        ..Stroke::default()
                    },
                );
            }
        }

        // Skip-Abzweig von Schritt 4 ("4. Qualität") nach unten zur Merkliste
        let step4_cx = pad_x + 3.0 * (box_w + gap) + box_w * 0.5;
        let skip_y = top_y + box_h + 26.0;
        frame.stroke(
            &Path::line(
                Point::new(step4_cx, top_y + box_h),
                Point::new(step4_cx, skip_y),
            ),
            Stroke {
                style: stroke::Style::Solid(self.tokens.status_warn),
                width: 1.3,
                line_dash: LineDash {
                    segments: &[4.0, 3.0],
                    offset: 0,
                },
                ..Stroke::default()
            },
        );
        let skip_w = 270.0_f32.min(w - pad_x * 2.0);
        let skip_x = (step4_cx - skip_w * 0.5).clamp(pad_x, w - pad_x - skip_w);
        let skip_rect = Path::rounded_rectangle(
            Point::new(skip_x, skip_y),
            Size::new(skip_w, 34.0),
            Radius::from(5.0),
        );
        frame.fill(&skip_rect, self.tokens.status_warn_bg);
        frame.stroke(
            &skip_rect,
            Stroke {
                style: stroke::Style::Solid(self.tokens.status_warn),
                width: 1.1,
                ..Stroke::default()
            },
        );
        draw_text_label(
            &mut frame,
            format!(
                "{} (< {}%)",
                pick(
                    self.lang,
                    "Ersparnis zu gering → Merkliste (Original bleibt)",
                    "Low savings → Skip List (Original untouched)"
                ),
                format_decimal(self.settings.min_savings_percent, 0, self.lang)
            ),
            Point::new(skip_x + skip_w * 0.5, skip_y + 17.0),
            self.tokens.status_warn,
            11.0,
            Horizontal::Center,
            Vertical::Center,
            false,
        );

        vec![frame.into_geometry()]
    }
}

fn lang_of(lang: AppLanguage) -> AppLanguage {
    lang
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{HardwareSnapshot, SchedulerState};

    #[test]
    fn telemetry_history_caps_at_max_samples() {
        let mut hist = TelemetryHistory::new();
        for i in 0..(TELEMETRY_MAX_SAMPLES + 25) {
            hist.push(&SchedulerSnapshot {
                state: SchedulerState::Running,
                session_elapsed_secs: i as u64,
                session_completed_count: 0,
                total_fps: i as f64,
                files_per_hour: 0.0,
                estimated_remaining_secs: None,
                active_workers: vec![],
                hardware: HardwareSnapshot::default(),
                nas_io_busy: false,
                pause_reason: None,
            });
        }
        assert_eq!(hist.samples().len(), TELEMETRY_MAX_SAMPLES);
        assert_eq!(hist.latest().unwrap().fps as usize, TELEMETRY_MAX_SAMPLES + 24);
    }

    #[test]
    fn compute_nice_ceil_produces_clean_axis_steps() {
        assert_eq!(compute_nice_ceil(0.0, 60.0), 100.0);
        assert_eq!(compute_nice_ceil(110.0, 60.0), 150.0);
        assert_eq!(compute_nice_ceil(180.0, 60.0), 200.0);
        assert_eq!(compute_nice_ceil(420.0, 60.0), 500.0);
    }
}
