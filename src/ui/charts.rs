use std::collections::VecDeque;

use chrono::{DateTime, Datelike, Days, Local, NaiveDate};
use iced::alignment::{Horizontal, Vertical};
use iced::border::Radius;
use iced::mouse;
use iced::widget::canvas::{
    self, Action, Cache, Canvas, Event, Fill, Frame, Geometry, LineCap, LineDash, LineJoin, Path,
    Stroke, Text, gradient, path, stroke,
};
use iced::widget::text::{Alignment as TextAlignment, Shaping};
use iced::{Color, Element, Length, Point, Rectangle, Renderer, Size, Theme};

use crate::media::format_cq;
use crate::models::{
    AppLanguage, DashboardSummary, HistoryStatus, JobHistoryEntry,
    SchedulerSnapshot,
};
use crate::ui::i18n::{format_decimal, format_size_short, pick};
use crate::ui::theme::{PaletteTokens, STRONG_FONT, UI_FONT};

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
    Days,
    Weeks,
    Months,
    PerVideo,
}

/// Eingesparte Bytes je Tag, Woche oder Monat, ältester Zeitraum zuerst. Der letzte ist der
/// laufende. Zeiträume ohne Videos bleiben als 0 stehen, damit die Zeitachse stimmt.
fn savings_periods(
    history: &[JobHistoryEntry],
    mode: SavingsChartMode,
    today: NaiveDate,
    lang: AppLanguage,
) -> Vec<(String, i64)> {
    let months = |d: NaiveDate| d.year() * 12 + d.month0() as i32;
    let monday = |d: NaiveDate| d - Days::new(u64::from(d.weekday().num_days_from_monday()));
    let count: i32 = if mode == SavingsChartMode::Days { 14 } else { 12 };
    // Wie viele Zeiträume liegt ein Datum zurück?
    let age = |d: NaiveDate| match mode {
        SavingsChartMode::Months => months(today) - months(d),
        SavingsChartMode::Weeks => ((monday(today) - monday(d)).num_days() / 7) as i32,
        SavingsChartMode::Days | SavingsChartMode::PerVideo => (today - d).num_days() as i32,
    };

    let mut periods: Vec<(String, i64)> = (0..count)
        .rev()
        .map(|back| {
            let label = match mode {
                SavingsChartMode::Months => {
                    let month0 = (months(today) - back).rem_euclid(12) as usize;
                    let names = match lang {
                        AppLanguage::De => [
                            "Jan", "Feb", "Mär", "Apr", "Mai", "Jun", "Jul", "Aug", "Sep", "Okt",
                            "Nov", "Dez",
                        ],
                        AppLanguage::En => [
                            "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct",
                            "Nov", "Dec",
                        ],
                    };
                    names[month0].to_string()
                }
                SavingsChartMode::Weeks => {
                    let week = (monday(today) - Days::new(back as u64 * 7)).iso_week().week();
                    format!("{}{week}", pick(lang, "KW ", "W"))
                }
                SavingsChartMode::Days | SavingsChartMode::PerVideo => {
                    let day = today - Days::new(back as u64);
                    match lang {
                        AppLanguage::De => format!("{}.", day.day()),
                        AppLanguage::En => day.day().to_string(),
                    }
                }
            };
            (label, 0)
        })
        .collect();

    for entry in history
        .iter()
        .filter(|h| matches!(h.status, HistoryStatus::Replaced | HistoryStatus::DryRunSaved))
    {
        let Ok(finished) = DateTime::parse_from_rfc3339(&entry.finished_at) else {
            continue;
        };
        let back = age(finished.with_timezone(&Local).date_naive());
        if (0..count).contains(&back) {
            periods[(count - 1 - back) as usize].1 += entry.savings_bytes.max(0);
        }
    }
    periods
}

/// Obergrenze der Achse: höchstens ein Viertel Luft über dem höchsten Balken.
fn tight_ceil(max_val: f32) -> f32 {
    if max_val <= 0.0 {
        return 1.0;
    }
    let base = 10_f32.powf(max_val.log10().floor());
    let frac = max_val / base;
    let step = [1.0, 1.2, 1.6, 2.0, 2.4, 3.2, 4.0, 4.8, 6.0, 8.0, 10.0]
        .into_iter()
        .find(|s| frac <= *s)
        .unwrap_or(10.0);
    step * base
}

/// Wie viele Videos auf welche Weise fertig wurden (seit Installation bzw. Zurücksetzen).
#[derive(Debug, Clone, Copy, Default)]
pub struct OutcomeCounts {
    replaced: u64,
    dry_run: u64,
    skipped: u64,
    failed: u64,
}

impl OutcomeCounts {
    pub fn from_summary(summary: Option<&DashboardSummary>) -> Self {
        summary.map_or_else(Self::default, |s| Self {
            replaced: s.lifetime_replaced_count.max(0) as u64,
            dry_run: s.lifetime_dry_run_count.max(0) as u64,
            skipped: s.lifetime_skipped_count.max(0) as u64,
            failed: s.lifetime_failed_count.max(0) as u64,
        })
    }

    pub fn total(&self) -> u64 {
        self.replaced + self.dry_run + self.skipped + self.failed
    }

    /// Bezeichnung, Anzahl und Farbe. „Testmodus“ steht nur dabei, wenn er benutzt wurde.
    pub fn parts(&self, lang: AppLanguage, tokens: PaletteTokens) -> Vec<(&'static str, u64, Color)> {
        let mut parts = vec![(pick(lang, "Ersetzt", "Replaced"), self.replaced, tokens.accent)];
        if self.dry_run > 0 {
            parts.push((pick(lang, "Testmodus", "Dry run"), self.dry_run, tokens.chart_vram));
        }
        parts.push((
            pick(lang, "Übersprungen", "Skipped"),
            self.skipped,
            tokens.status_warn,
        ));
        parts.push((pick(lang, "Fehler", "Failed"), self.failed, tokens.status_err));
        parts
    }
}

/// Ringdiagramm der Ergebnisse mit der Gesamtzahl in der Mitte.
pub fn outcome_donut<'a, M: 'a>(
    counts: OutcomeCounts,
    lang: AppLanguage,
    tokens: PaletteTokens,
) -> Element<'a, M> {
    Canvas::new(DonutProgram { counts, lang, tokens })
        .width(Length::Fixed(176.0))
        .height(Length::Fixed(176.0))
        .into()
}

struct DonutProgram {
    counts: OutcomeCounts,
    lang: AppLanguage,
    tokens: PaletteTokens,
}

impl<M> canvas::Program<M> for DonutProgram {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry<Renderer>> {
        const THICKNESS: f32 = 18.0;
        let mut frame = Frame::new(renderer, bounds.size());
        let center = frame.center();
        let radius = (bounds.width.min(bounds.height) - THICKNESS) * 0.5 - 1.0;
        let ring = |color: Color| Stroke {
            style: stroke::Style::Solid(color),
            width: THICKNESS,
            ..Stroke::default()
        };
        frame.stroke(&Path::circle(center, radius), ring(self.tokens.surface_subtle));

        let total = self.counts.total();
        if total > 0 {
            let parts: Vec<_> = self
                .counts
                .parts(self.lang, self.tokens)
                .into_iter()
                .filter(|(_, count, _)| *count > 0)
                .collect();
            let gap = if parts.len() > 1 { 0.045 } else { 0.0 };
            // Auch wenige Fehler bleiben als schmaler Strich sichtbar.
            let widths: Vec<f32> = parts
                .iter()
                .map(|(_, count, _)| (*count as f32 / total as f32).max(0.015))
                .collect();
            let full: f32 = widths.iter().sum();
            let mut angle = -std::f32::consts::FRAC_PI_2;
            for ((_, _, color), width) in parts.iter().zip(widths) {
                let sweep = width / full * std::f32::consts::TAU;
                let arc = Path::new(|b| {
                    b.arc(path::Arc {
                        center,
                        radius,
                        start_angle: iced::Radians(angle + gap * 0.5),
                        end_angle: iced::Radians(angle + (sweep - gap * 0.5).max(gap * 0.5 + 0.02)),
                    });
                });
                frame.stroke(&arc, ring(*color));
                angle += sweep;
            }
        }

        frame.fill_text(Text {
            content: format_decimal(total as f64, 0, self.lang),
            position: Point::new(center.x, center.y - 7.0),
            color: self.tokens.text,
            size: 24.0.into(),
            font: STRONG_FONT,
            align_x: TextAlignment::Center,
            align_y: Vertical::Center,
            ..Text::default()
        });
        draw_text_label(
            &mut frame,
            pick(self.lang, "Videos", "videos").to_string(),
            Point::new(center.x, center.y + 14.0),
            self.tokens.text_muted,
            12.0,
            Horizontal::Center,
            Vertical::Center,
        );
        vec![frame.into_geometry()]
    }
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
) {
    frame.fill_text(Text {
        content,
        position,
        max_width: 400.0,
        color,
        size: size.into(),
        line_height: iced::widget::text::LineHeight::default(),
        font: UI_FONT,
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
        let pad_left = 48.0_f32;
        let pad_right = 12.0_f32;
        let pad_top = 12.0_f32;
        let pad_bottom = 24.0_f32;
        let plot_w = (bounds.width - pad_left - pad_right).max(10.0);
        let plot_h = (bounds.height - pad_top - pad_bottom).max(10.0);
        let baseline_y = pad_top + plot_h;

        let samples = self.history.samples();
        let fps_max = tight_ceil(samples.iter().map(|s| s.fps).fold(0.0_f32, f32::max).max(60.0));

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
                    12.0,
                    Horizontal::Right,
                    Vertical::Center,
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
                12.0,
                Horizontal::Left,
                Vertical::Center,
            );
            draw_text_label(
                frame,
                mid_label,
                Point::new(pad_left + plot_w * 0.5, baseline_y + 13.0),
                self.tokens.text_muted,
                12.0,
                Horizontal::Center,
                Vertical::Center,
            );
            draw_text_label(
                frame,
                now_label,
                Point::new(pad_left + plot_w, baseline_y + 13.0),
                self.tokens.text_muted,
                12.0,
                Horizontal::Right,
                Vertical::Center,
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

/// Balkendiagramm der Ersparnis: je Tag, Woche, Monat (in GB) oder je Video (in Prozent).
pub fn savings_chart<'a, M: 'a>(
    history: &'a [JobHistoryEntry],
    mode: SavingsChartMode,
    lang: AppLanguage,
    tokens: PaletteTokens,
) -> Element<'a, M> {
    Canvas::new(SavingsChartProgram {
        history,
        mode,
        lang,
        tokens,
    })
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}

struct SavingsChartProgram<'a> {
    history: &'a [JobHistoryEntry],
    mode: SavingsChartMode,
    lang: AppLanguage,
    tokens: PaletteTokens,
}

/// Ein Balken: Höhe, Beschriftung darunter, Text im Hinweis.
struct SavingsBar {
    value: f32,
    label: String,
    tip: String,
}

impl SavingsChartProgram<'_> {
    const PAD_LEFT: f32 = 48.0;
    const PAD_RIGHT: f32 = 6.0;
    const PAD_TOP: f32 = 34.0;
    const PAD_BOTTOM: f32 = 26.0;

    fn bars(&self) -> Vec<SavingsBar> {
        if self.mode == SavingsChartMode::PerVideo {
            return recent_encoded_entries(self.history)
                .into_iter()
                .map(|entry| {
                    let pct = entry.savings_pct.unwrap_or(0.0);
                    let name: String = entry.file_name.chars().take(28).collect();
                    let cq = entry
                        .determined_cq
                        .map(|c| format!(" · CQ {}", format_cq(c, self.lang)))
                        .unwrap_or_default();
                    SavingsBar {
                        value: pct.clamp(0.0, 100.0) as f32,
                        label: String::new(),
                        tip: format!(
                            "{name} · {}{cq}",
                            match self.lang {
                                AppLanguage::De => format!("{} %", format_decimal(pct, 0, self.lang)),
                                AppLanguage::En => format!("{}%", format_decimal(pct, 0, self.lang)),
                            }
                        ),
                    }
                })
                .collect();
        }
        savings_periods(self.history, self.mode, Local::now().date_naive(), self.lang)
            .into_iter()
            .map(|(label, bytes)| SavingsBar {
                value: (bytes as f64 / 1_073_741_824.0) as f32,
                label,
                tip: format_size_short(bytes, self.lang),
            })
            .collect()
    }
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
        let Event::Mouse(mouse::Event::CursorMoved { .. } | mouse::Event::CursorLeft) = event else {
            return None;
        };
        let count = match self.mode {
            SavingsChartMode::PerVideo => recent_encoded_entries(self.history).len(),
            SavingsChartMode::Days => 14,
            SavingsChartMode::Weeks | SavingsChartMode::Months => 12,
        };
        let plot_w = (bounds.width - Self::PAD_LEFT - Self::PAD_RIGHT).max(1.0);
        let hovered = cursor
            .position_in(bounds)
            .map(|pos| (pos.x - Self::PAD_LEFT) / plot_w)
            .filter(|frac| count > 0 && (0.0..=1.0).contains(frac))
            .map(|frac| ((frac * count as f32) as usize).min(count - 1));
        if hovered == state.hovered_index {
            return None;
        }
        state.hovered_index = hovered;
        Some(Action::request_redraw())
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
        let tokens = self.tokens;
        let plot_w = (bounds.width - Self::PAD_LEFT - Self::PAD_RIGHT).max(10.0);
        let plot_h = (bounds.height - Self::PAD_TOP - Self::PAD_BOTTOM).max(10.0);
        let baseline = Self::PAD_TOP + plot_h;
        let per_video = self.mode == SavingsChartMode::PerVideo;
        let bars = self.bars();
        let highest = bars.iter().map(|b| b.value).fold(0.0, f32::max);

        if highest <= 0.0 {
            draw_text_label(
                &mut frame,
                pick(
                    self.lang,
                    "In diesem Zeitraum gibt es noch keine fertigen Videos",
                    "No finished videos in this period yet",
                )
                .to_string(),
                Point::new(bounds.width * 0.5, bounds.height * 0.5),
                tokens.text_muted,
                13.0,
                Horizontal::Center,
                Vertical::Center,
            );
            return vec![frame.into_geometry()];
        }

        let top = if per_video { 100.0 } else { tight_ceil(highest) };
        let decimals = match top / 4.0 {
            step if step.fract() < 0.01 => 0,
            step if (step * 10.0).fract() < 0.01 || step >= 1.0 => 1,
            _ => 2,
        };
        for step in 0..=4 {
            let frac = step as f32 / 4.0;
            let y = baseline - plot_h * frac;
            frame.stroke(
                &Path::line(Point::new(Self::PAD_LEFT, y), Point::new(Self::PAD_LEFT + plot_w, y)),
                Stroke {
                    style: stroke::Style::Solid(tokens.border),
                    width: 1.0,
                    ..Stroke::default()
                },
            );
            let value = format_decimal(f64::from(top * frac), decimals, self.lang);
            draw_text_label(
                &mut frame,
                match (per_video, step, self.lang) {
                    (true, _, AppLanguage::De) => format!("{value} %"),
                    (true, _, AppLanguage::En) => format!("{value}%"),
                    (false, 4, _) => format!("{value} GB"),
                    (false, _, _) => value,
                },
                Point::new(Self::PAD_LEFT - 8.0, y),
                tokens.text_muted,
                12.0,
                Horizontal::Right,
                Vertical::Center,
            );
        }

        let slot = plot_w / bars.len() as f32;
        let bar_w = (slot * 0.66).clamp(4.0, 40.0);
        // Hervorgehoben ist der Balken unter der Maus, sonst der laufende Zeitraum.
        let marked = state
            .hovered_index
            .filter(|i| *i < bars.len())
            .or((!per_video).then(|| bars.len() - 1));
        for (i, bar) in bars.iter().enumerate() {
            let x = Self::PAD_LEFT + slot * i as f32 + (slot - bar_w) * 0.5;
            let height = plot_h * (bar.value / top).min(1.0);
            let on = marked == Some(i);
            if height >= 0.5 {
                let height = height.max(3.0);
                let radius = 5.0_f32.min(height * 0.5).min(bar_w * 0.5);
                frame.fill(
                    &Path::rounded_rectangle(
                        Point::new(x, baseline - height),
                        Size::new(bar_w, height),
                        Radius {
                            top_left: radius,
                            top_right: radius,
                            bottom_left: 0.0,
                            bottom_right: 0.0,
                        },
                    ),
                    if on { tokens.accent } else { tokens.surface_pressed },
                );
                if !on && height > 14.0 && bar_w > 10.0 {
                    frame.fill(
                        &Path::rounded_rectangle(
                            Point::new(x + bar_w * 0.2, baseline - height + 6.0),
                            Size::new(bar_w * 0.6, 3.0),
                            Radius::from(1.5),
                        ),
                        tokens.accent,
                    );
                }
            }
            if !bar.label.is_empty() {
                draw_text_label(
                    &mut frame,
                    bar.label.clone(),
                    Point::new(x + bar_w * 0.5, baseline + 15.0),
                    if on { tokens.text } else { tokens.text_muted },
                    12.0,
                    Horizontal::Center,
                    Vertical::Center,
                );
            }
        }

        if per_video {
            let mean = bars.iter().map(|b| b.value).sum::<f32>() / bars.len() as f32;
            let y = baseline - plot_h * (mean / top);
            frame.stroke(
                &Path::line(Point::new(Self::PAD_LEFT, y), Point::new(Self::PAD_LEFT + plot_w, y)),
                Stroke {
                    style: stroke::Style::Solid(tokens.text),
                    width: 1.2,
                    line_dash: LineDash {
                        segments: &[5.0, 4.0],
                        offset: 0,
                    },
                    ..Stroke::default()
                },
            );
            let mean = format_decimal(f64::from(mean), 0, self.lang);
            draw_text_label(
                &mut frame,
                match self.lang {
                    AppLanguage::De => format!("Letzte {} Videos, im Schnitt {mean} %", bars.len()),
                    AppLanguage::En => format!("Last {} videos, {mean}% on average", bars.len()),
                },
                Point::new(Self::PAD_LEFT + plot_w * 0.5, baseline + 15.0),
                tokens.text_muted,
                12.0,
                Horizontal::Center,
                Vertical::Center,
            );
        }

        if let Some(bar) = marked.and_then(|i| bars.get(i).map(|b| (i, b))) {
            let (i, bar) = bar;
            let width = (bar.tip.chars().count() as f32 * 6.9 + 20.0).min(plot_w);
            let middle = Self::PAD_LEFT + slot * (i as f32 + 0.5);
            let x = (middle - width * 0.5)
                .clamp(Self::PAD_LEFT, (Self::PAD_LEFT + plot_w - width).max(Self::PAD_LEFT));
            // Über allen Balken bleiben, die der Hinweis berühren würde.
            let highest_below = bars
                .iter()
                .enumerate()
                .filter(|(j, _)| {
                    let left = Self::PAD_LEFT + slot * *j as f32 + (slot - bar_w) * 0.5;
                    left < x + width && left + bar_w > x
                })
                .map(|(_, b)| b.value)
                .fold(bar.value, f32::max);
            let y = (baseline - plot_h * (highest_below / top).min(1.0) - 31.0).max(1.0);
            frame.fill(
                &Path::rounded_rectangle(
                    Point::new(x, y),
                    Size::new(width, 24.0),
                    Radius::from(12.0),
                ),
                tokens.accent,
            );
            draw_text_label(
                &mut frame,
                bar.tip.clone(),
                Point::new(x + width * 0.5, y + 12.0),
                tokens.accent_fg,
                12.0,
                Horizontal::Center,
                Vertical::Center,
            );
        }

        vec![frame.into_geometry()]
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
pub fn mini_gauge<'a, M: 'a>(
    pct: Option<f32>,
    warn_at: f32,
    tokens: PaletteTokens,
) -> Element<'a, M> {
    Canvas::new(MiniGaugeProgram { pct, warn_at, tokens })
        .width(Length::Fill)
        .height(Length::Fixed(6.0))
        .into()
}

struct MiniGaugeProgram {
    pct: Option<f32>,
    /// Ab diesem Wert wird der Balken orange.
    warn_at: f32,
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
                let color = if clamped >= self.warn_at {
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
    fn savings_periods_fill_gaps_and_ignore_old_entries() {
        let entry = |at: &str, gb: i64, status: HistoryStatus| JobHistoryEntry {
            id: at.to_string(),
            source_path: String::new(),
            output_path: None,
            file_name: "a.mkv".to_string(),
            old_size_bytes: gb * 2,
            new_size_bytes: Some(gb),
            savings_bytes: gb,
            savings_pct: Some(50.0),
            determined_cq: None,
            quality_metric: None,
            quality_score: None,
            encoder_profile: None,
            duration_secs: 1.0,
            status,
            error_log: None,
            finished_at: at.to_string(),
        };
        // mittags, damit die Zeitzone den Tag nicht verschiebt
        let history = [
            entry("2027-01-05T11:00:00Z", 5, HistoryStatus::Replaced),
            entry("2027-01-04T11:00:00Z", 3, HistoryStatus::DryRunSaved),
            entry("2027-01-04T11:00:00Z", 99, HistoryStatus::Failed),
            entry("2027-01-03T11:00:00Z", 2, HistoryStatus::Replaced),
            entry("2026-12-30T11:00:00Z", 7, HistoryStatus::Replaced),
            entry("2025-01-05T11:00:00Z", 1000, HistoryStatus::Replaced),
            entry("kaputt", 1000, HistoryStatus::Replaced),
        ];
        let today = NaiveDate::from_ymd_opt(2027, 1, 5).unwrap();
        let of = |mode| savings_periods(&history, mode, today, AppLanguage::De);

        let days = of(SavingsChartMode::Days);
        assert_eq!(days.len(), 14);
        assert_eq!(days[13], ("5.".to_string(), 5));
        assert_eq!(days[12], ("4.".to_string(), 3));
        assert_eq!(days[7], ("30.".to_string(), 7));
        assert_eq!(days[9].1, 0);
        // Woche beginnt am Montag, dem 4. Januar
        let weeks = of(SavingsChartMode::Weeks);
        assert_eq!(weeks[11], ("KW 1".to_string(), 8));
        assert_eq!(weeks[10], ("KW 53".to_string(), 9));
        let months = of(SavingsChartMode::Months);
        assert_eq!(months[11], ("Jan".to_string(), 10));
        assert_eq!(months[10], ("Dez".to_string(), 7));
        assert_eq!(months.iter().map(|m| m.1).sum::<i64>(), 17);
    }

    #[test]
    fn tight_ceil_leaves_little_air() {
        assert_eq!(tight_ceil(0.0), 1.0);
        assert_eq!(tight_ceil(61.8), 80.0);
        assert_eq!(tight_ceil(1210.0), 1600.0);
        for v in 1..2000 {
            let top = tight_ceil(v as f32);
            assert!(top >= v as f32 - 0.01 && top <= v as f32 * 1.4, "{v} -> {top}");
        }
    }

}
