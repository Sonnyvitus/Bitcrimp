use std::time::Duration;

use iced::advanced::widget::{Operation, Tree};
use iced::advanced::{Clipboard, Layout, Shell, Widget, layout, overlay, renderer};
use iced::border::Radius;
use iced::mouse;
use iced::widget::canvas::{self, Canvas, Frame, Geometry, Path};
use iced::widget::{
    Column, Row, Space, button, column, container, mouse_area, pick_list, row,
    scrollable, stack, text, tooltip,
};
use iced::{
    Alignment, Border, Color, Element, Event, Length, Point, Rectangle, Renderer, Size, Theme, Vector,
};

use crate::models::AppLanguage;
use crate::ui::changelog::{APP_CHANGELOG, ChangelogSectionType};
use crate::ui::i18n::{format_decimal, pick};
use crate::ui::icons::{Icon, render_icon};
use crate::ui::theme::{
    CARD_GAP, MONO_FONT, PaletteTokens, RADIUS_CONTROL, STRONG_FONT, TEXT_BODY, TEXT_HEAD,
    TEXT_SMALL, TEXT_TITLE, Tone, badge_style, danger_button_style, divider_style,
    icon_button_style, link_button_style, menu_style, modal_backdrop_style, modal_surface_style, pick_list_style,
    primary_button_style, scrollable_style, secondary_button_style, segment_group_style,
    segment_style, subtle_card_style, tooltip_style,
};
use crate::updater::AvailableUpdate;

/// Kleines `?`-Hilfesymbol mit Tooltip (150 ms Delay, max 280 px Breite).
pub fn help_tip<'a, M: 'a>(tip: impl Into<String>, tokens: PaletteTokens) -> Element<'a, M> {
    let icon = container(render_icon(Icon::HelpCircle, 15.0, tokens.text_muted))
        .padding([2, 3]);
    tooltip_wrap(icon, tip, tokens)
}

/// Wickelt ein beliebiges Element in einen einheitlich gestylten Tooltip.
pub fn tooltip_wrap<'a, M: 'a>(
    content: impl Into<Element<'a, M>>,
    tip: impl Into<String>,
    tokens: PaletteTokens,
) -> Element<'a, M> {
    let tip_text = tip.into();
    if tip_text.is_empty() {
        return content.into();
    }
    tooltip(
        content,
        container(text(tip_text).size(TEXT_BODY).color(tokens.text))
            .max_width(280)
            .padding([8, 10])
            .style(tooltip_style(tokens)),
        tooltip::Position::Top,
    )
    .gap(6.0)
    .delay(Duration::from_millis(150))
    .into()
}

/// Status-Badge im ruhigen Workstation-Stil.
pub fn badge<'a, M: 'a>(
    label: impl Into<String>,
    tone: Tone,
    tokens: PaletteTokens,
) -> Element<'a, M> {
    container(text(label.into()).size(TEXT_SMALL))
        .padding([3, 7])
        .style(badge_style(tokens, tone))
        .into()
}

/// Kleine Angabe neben einer Zahl, ohne Rahmen.
pub fn pill<'a, M: 'a>(label: String, tone: Tone, tokens: PaletteTokens) -> Element<'a, M> {
    let (background, _, color) = tokens.tone_colors(tone);
    container(text(label).size(TEXT_SMALL).color(color))
        .padding([3, 9])
        .style(move |_| container::Style {
            background: Some(background.into()),
            border: iced::border::rounded(10),
            ..Default::default()
        })
        .into()
}

/// Farbpunkt für Legenden und Zustände.
pub fn color_dot<'a, M: 'a>(color: Color) -> Element<'a, M> {
    container(Space::new().width(10).height(10))
        .style(move |_| container::Style {
            background: Some(color.into()),
            border: iced::border::rounded(3),
            ..Default::default()
        })
        .into()
}

/// Knopf mit Symbol und Text in der Standardgröße. Aussehen und Aktion setzt der Aufrufer.
pub fn action_button<'a, M: 'a>(
    icon: Icon,
    label: impl Into<String>,
    color: Color,
) -> button::Button<'a, M> {
    button(
        row![
            render_icon(icon, 15.0, color),
            text(label.into()).size(TEXT_BODY),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    )
    .padding([9, 14])
}

/// Bitcrimp-Zeichen in einem abgerundeten Rahmen.
pub fn logo_mark<'a, M: 'a>(size: f32, tokens: PaletteTokens) -> Element<'a, M> {
    let (jaws, arrows) = crate::ui::icons::logo_layers();
    let layer = |bytes: &'static [u8], color: Color| {
        iced::widget::svg(iced::widget::svg::Handle::from_memory(bytes))
            .width(size)
            .height(size)
            .style(move |_, _| iced::widget::svg::Style { color: Some(color) })
    };
    container(stack![layer(jaws, tokens.text), layer(arrows, tokens.accent)])
        .style(move |_| container::Style {
            background: Some(tokens.surface_subtle.into()),
            border: iced::border::rounded(10).width(1).color(tokens.border),
            ..Default::default()
        })
        .into()
}

/// Kopf einer Seite: Titel, eine Zeile darunter, Knöpfe rechts.
pub fn page_header<'a, M: 'a>(
    title: &'a str,
    subtitle: impl Into<Element<'a, M>>,
    actions: impl Into<Element<'a, M>>,
    tokens: PaletteTokens,
) -> Element<'a, M> {
    row![
        column![
            text(title).size(TEXT_TITLE).font(STRONG_FONT).color(tokens.text),
            subtitle.into(),
        ]
        .spacing(2)
        .width(Length::Fill),
        actions.into(),
    ]
    .spacing(16)
    .align_y(Alignment::Center)
    .into()
}

/// Überschrift einer Karte oder eines Abschnitts.
pub fn heading<'a, M: 'a>(label: impl Into<String>, tokens: PaletteTokens) -> Element<'a, M> {
    text(label.into())
        .size(TEXT_HEAD)
        .font(STRONG_FONT)
        .color(tokens.text)
        .into()
}

/// Normaler gedämpfter Text.
pub fn muted<'a, M: 'a>(label: impl Into<String>, tokens: PaletteTokens) -> Element<'a, M> {
    text(label.into()).size(TEXT_BODY).color(tokens.text_muted).into()
}

/// Umschalter mit zwei oder mehr Möglichkeiten, die gewählte ist gefüllt.
pub fn segments<'a, T: Copy + PartialEq + 'a, M: Clone + 'a>(
    options: Vec<(T, String)>,
    current: T,
    to_msg: impl Fn(T) -> M,
    tokens: PaletteTokens,
) -> Element<'a, M> {
    let mut r = Row::new().spacing(2);
    for (value, label) in options {
        r = r.push(
            button(text(label).size(TEXT_BODY))
                .padding([8, 12])
                .style(segment_style(tokens, value == current))
                .on_press(to_msg(value)),
        );
    }
    container(r).padding(3).style(segment_group_style(tokens)).into()
}

/// Spaltenkopf zum Sortieren. `ascending` ist nur bei der gerade sortierten Spalte gesetzt.
pub fn sort_header<'a, M: Clone + 'a>(
    label: &'a str,
    ascending: Option<bool>,
    on_press: M,
    tokens: PaletteTokens,
) -> Element<'a, M> {
    let color = if ascending.is_some() { tokens.text } else { tokens.text_muted };
    let mut content = row![text(label).size(TEXT_BODY).color(color)]
        .spacing(4)
        .align_y(Alignment::Center);
    if let Some(up) = ascending {
        let icon = if up { Icon::ArrowUp } else { Icon::ArrowDown };
        content = content.push(render_icon(icon, 13.0, tokens.accent));
    }
    button(content)
        .padding(0)
        .style(link_button_style(tokens))
        .on_press(on_press)
        .into()
}

/// Trennlinie zwischen Zeilen.
pub fn divider<'a, M: 'a>(tokens: PaletteTokens) -> Element<'a, M> {
    container(Space::new().width(Length::Fill).height(1))
        .style(divider_style(tokens))
        .into()
}

/// Kleiner Symbol-Knopf mit Erklärung. Ohne `on_press` ist er ausgegraut.
pub fn icon_action<'a, M: Clone + 'a>(
    icon: Icon,
    color: Color,
    tip: impl Into<String>,
    on_press: Option<M>,
    tokens: PaletteTokens,
) -> Element<'a, M> {
    let color = if on_press.is_some() { color } else { color.scale_alpha(0.3) };
    tooltip_wrap(
        button(render_icon(icon, 15.0, color))
            .padding(5)
            .style(icon_button_style(tokens))
            .on_press_maybe(on_press),
        tip,
        tokens,
    )
}

/// Karten nebeneinander, alle so hoch wie die höchste (mindestens `min_height`).
///
/// `Row` kann das nicht: Es misst Karten der Reihe nach und kennt die größte Höhe erst am Ende.
pub fn equal_row<'a, M: 'a>(
    min_height: f32,
    cards: Vec<(Element<'a, M>, u16)>,
) -> Element<'a, M> {
    let (children, portions) = cards.into_iter().unzip();
    Element::new(EqualRow {
        children,
        portions,
        min_height,
    })
}

struct EqualRow<'a, M> {
    children: Vec<Element<'a, M>>,
    portions: Vec<u16>,
    min_height: f32,
}

impl<M> Widget<M, Theme, Renderer> for EqualRow<'_, M> {
    fn children(&self) -> Vec<Tree> {
        self.children.iter().map(Tree::new).collect()
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(&self.children);
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Shrink)
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let total = limits.max().width;
        let sum: f32 = self.portions.iter().map(|p| f32::from(*p)).sum();
        // Wie ein Raster gerechnet, damit Kanten über mehrere Reihen hinweg fluchten.
        let widths: Vec<f32> = self
            .portions
            .iter()
            .map(|p| ((total + CARD_GAP) * f32::from(*p) / sum.max(1.0) - CARD_GAP).max(0.0))
            .collect();

        // Erst die natürliche Höhe jeder Karte messen, dann alle auf die größte bringen.
        let mut height = self.min_height;
        for ((child, state), width) in
            self.children.iter_mut().zip(&mut tree.children).zip(&widths)
        {
            let natural = layout::Limits::with_compression(
                Size::new(*width, 0.0),
                Size::new(*width, f32::INFINITY),
                Size::new(false, true),
            );
            let node = child.as_widget_mut().layout(state, renderer, &natural);
            height = height.max(node.size().height);
        }

        let mut x = 0.0;
        let mut nodes = Vec::with_capacity(self.children.len());
        for ((child, state), width) in
            self.children.iter_mut().zip(&mut tree.children).zip(&widths)
        {
            let size = Size::new(*width, height);
            let node = child
                .as_widget_mut()
                .layout(state, renderer, &layout::Limits::new(size, size));
            nodes.push(node.move_to(Point::new(x, 0.0)));
            x += width + CARD_GAP;
        }
        layout::Node::with_children(Size::new(total, height), nodes)
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        operation.container(None, layout.bounds());
        operation.traverse(&mut |operation| {
            for ((child, state), layout) in
                self.children.iter_mut().zip(&mut tree.children).zip(layout.children())
            {
                child.as_widget_mut().operate(state, layout, renderer, operation);
            }
        });
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, M>,
        viewport: &Rectangle,
    ) {
        for ((child, state), layout) in
            self.children.iter_mut().zip(&mut tree.children).zip(layout.children())
        {
            child
                .as_widget_mut()
                .update(state, event, layout, cursor, renderer, clipboard, shell, viewport);
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        self.children
            .iter()
            .zip(&tree.children)
            .zip(layout.children())
            .map(|((child, state), layout)| {
                child
                    .as_widget()
                    .mouse_interaction(state, layout, cursor, viewport, renderer)
            })
            .max()
            .unwrap_or_default()
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        for ((child, state), layout) in
            self.children.iter().zip(&tree.children).zip(layout.children())
        {
            if layout.bounds().intersects(viewport) {
                child
                    .as_widget()
                    .draw(state, renderer, theme, style, layout, cursor, viewport);
            }
        }
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, M, Theme, Renderer>> {
        overlay::from_children(&mut self.children, tree, layout, renderer, viewport, translation)
    }
}

/// Einheitliche Fortschrittsleiste: exakt bei `Some(pct)` oder animiert bei `None`.
pub fn progress_bar<'a, M: 'a>(
    pct: Option<f32>,
    anim_phase: f32,
    height: f32,
    bar_color: Color,
    track_color: Color,
) -> Element<'a, M> {
    Canvas::new(ProgressBarProgram {
        pct: pct.map(|v| v.clamp(0.0, 100.0)),
        anim_phase,
        bar_color,
        track_color,
    })
    .width(Length::Fill)
    .height(Length::Fixed(height))
    .into()
}

struct ProgressBarProgram {
    pct: Option<f32>,
    anim_phase: f32,
    bar_color: Color,
    track_color: Color,
}

impl<M> canvas::Program<M> for ProgressBarProgram {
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
        let r = h / 2.0;

        frame.fill(
            &Path::rounded_rectangle(Point::ORIGIN, Size::new(w, h), Radius::from(r)),
            self.track_color,
        );

        match self.pct {
            Some(pct) => {
                let fill_w = (w * (pct / 100.0)).clamp(0.0, w);
                if fill_w > 0.5 {
                    frame.fill(
                        &Path::rounded_rectangle(
                            Point::ORIGIN,
                            Size::new(fill_w, h),
                            Radius::from(r),
                        ),
                        self.bar_color,
                    );
                }
            }
            None => {
                // Sanft gleitender Balken (35% Breite)
                let seg_w = (w * 0.35).max(16.0);
                let travel = w + seg_w;
                let x_start = (self.anim_phase.fract() * travel) - seg_w;
                let clipped_start = x_start.max(0.0);
                let clipped_end = (x_start + seg_w).min(w);
                if clipped_end > clipped_start + 0.5 {
                    frame.fill(
                        &Path::rounded_rectangle(
                            Point::new(clipped_start, 0.0),
                            Size::new(clipped_end - clipped_start, h),
                            Radius::from(r),
                        ),
                        self.bar_color,
                    );
                }
            }
        }

        vec![frame.into_geometry()]
    }
}

/// Paginierungsleiste für Warteschlange, Verlauf und Merkliste.
pub fn pagination_bar<'a, M: Clone + 'a>(
    page: usize,
    page_size: usize,
    total_items: usize,
    lang: AppLanguage,
    tokens: PaletteTokens,
    on_page: impl Fn(usize) -> M + 'a,
    on_page_size: impl Fn(usize) -> M + 'a,
) -> Element<'a, M> {
    if total_items == 0 {
        return Space::new().height(0).into();
    }

    let total_pages = total_items.div_ceil(page_size).max(1);
    let safe_page = page.clamp(1, total_pages);
    let start = (safe_page - 1) * page_size + 1;
    let end = (safe_page * page_size).min(total_items);

    let info = match lang {
        AppLanguage::De => format!("{start}–{end} von {total_items}"),
        AppLanguage::En => format!("{start}–{end} of {total_items}"),
    };
    let page_label = match lang {
        AppLanguage::De => format!("Seite {safe_page} von {total_pages}"),
        AppLanguage::En => format!("Page {safe_page} of {total_pages}"),
    };

    let sizes: Vec<usize> = vec![50, 100, 250];
    let size_picker = pick_list(sizes, Some(page_size), on_page_size)
        .text_size(TEXT_BODY)
        .padding([4, 8])
        .style(pick_list_style(tokens))
        .menu_style(menu_style(tokens));

    let nav_btn = |icon: Icon, tip: &'static str, target: usize, enabled: bool| {
        icon_action(icon, tokens.text, tip, enabled.then(|| on_page(target)), tokens)
    };

    container(
        row![
            text(info).size(TEXT_BODY).color(tokens.text_muted),
            Space::new().width(Length::Fill),
            row![
                text(pick(lang, "Pro Seite:", "Per page:")).size(TEXT_BODY).color(tokens.text_muted),
                size_picker,
            ]
            .spacing(6)
            .align_y(Alignment::Center),
            row![
                nav_btn(Icon::ChevronsLeft, pick(lang, "Erste Seite", "First page"), 1, safe_page > 1),
                nav_btn(
                    Icon::ChevronLeft,
                    pick(lang, "Vorherige Seite", "Previous page"),
                    safe_page.saturating_sub(1),
                    safe_page > 1
                ),
                text(page_label).size(TEXT_BODY).color(tokens.text),
                nav_btn(
                    Icon::ChevronRight,
                    pick(lang, "Nächste Seite", "Next page"),
                    (safe_page + 1).min(total_pages),
                    safe_page < total_pages
                ),
                nav_btn(
                    Icon::ChevronsRight,
                    pick(lang, "Letzte Seite", "Last page"),
                    total_pages,
                    safe_page < total_pages
                ),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        ]
        .spacing(14)
        .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .padding([0, 4])
    .into()
}

/// Modal-Grundgerüst mit zentriertem Dialog über halbtransparentem Backdrop.
pub fn modal_overlay<'a, M: Clone + 'a>(
    base: Element<'a, M>,
    dialog: Element<'a, M>,
    max_width: f32,
    on_close: M,
    tokens: PaletteTokens,
) -> Element<'a, M> {
    let backdrop = mouse_area(
        container(Space::new().width(Length::Fill).height(Length::Fill))
            .width(Length::Fill)
            .height(Length::Fill)
            .style(modal_backdrop_style(tokens)),
    )
    .on_press(on_close);

    let panel = mouse_area(
        container(dialog)
            .max_width(max_width)
            .width(Length::Fill)
            .style(modal_surface_style(tokens)),
    );

    let centered = container(panel)
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(24)
        .center_x(Length::Fill)
        .center_y(Length::Fill);

    stack![base, backdrop, centered].into()
}

/// Bestätigungsdialog für destruktive oder kritische Aktionen.
pub fn confirm_dialog_overlay<'a, M: Clone + 'a>(
    base: Element<'a, M>,
    title: impl Into<String>,
    description: impl Into<String>,
    confirm_label: impl Into<String>,
    cancel_label: impl Into<String>,
    destructive: bool,
    on_confirm: M,
    on_cancel: M,
    tokens: PaletteTokens,
) -> Element<'a, M> {
    let confirm_btn = if destructive {
        button(text(confirm_label.into()).size(TEXT_BODY))
            .padding([8, 14])
            .style(danger_button_style(tokens))
            .on_press(on_confirm)
    } else {
        button(text(confirm_label.into()).size(TEXT_BODY))
            .padding([8, 14])
            .style(primary_button_style(tokens))
            .on_press(on_confirm)
    };

    let cancel_btn = button(text(cancel_label.into()).size(TEXT_BODY))
        .padding([8, 14])
        .style(secondary_button_style(tokens))
        .on_press(on_cancel.clone());

    let dialog = column![
        container(
            row![
                render_icon(
                    if destructive {
                        Icon::AlertTriangle
                    } else {
                        Icon::Info
                    },
                    16.0,
                    if destructive {
                        tokens.status_err
                    } else {
                        tokens.accent
                    },
                ),
                text(title.into()).size(TEXT_HEAD).font(STRONG_FONT).color(tokens.text),
                Space::new().width(Length::Fill),
                button(render_icon(Icon::X, 14.0, tokens.text_muted))
                    .padding(4)
                    .style(icon_button_style(tokens))
                    .on_press(on_cancel.clone()),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        )
        .padding([12, 16]),
        container(Space::new().width(Length::Fill).height(1)).style(divider_style(tokens)),
        container(text(description.into()).size(TEXT_BODY).color(tokens.text_muted)).padding([14, 16]),
        container(Space::new().width(Length::Fill).height(1)).style(divider_style(tokens)),
        container(
            row![Space::new().width(Length::Fill), cancel_btn, confirm_btn]
                .spacing(8)
                .align_y(Alignment::Center),
        )
        .padding([10, 16]),
    ];

    modal_overlay(base, dialog.into(), 520.0, on_cancel, tokens)
}

/// Log- & Hinweis-Modal mit Kopieren-Button und scrollbarem Logtext.
pub fn log_modal_overlay<'a, M: Clone + 'a>(
    base: Element<'a, M>,
    title: impl Into<String>,
    subtitle: impl Into<String>,
    log_text: impl Into<String>,
    copied: bool,
    lang: AppLanguage,
    on_copy: M,
    on_close: M,
    tokens: PaletteTokens,
) -> Element<'a, M> {
    let copy_label = if copied {
        pick(lang, "Kopiert", "Copied")
    } else {
        pick(lang, "Kopieren", "Copy")
    };

    let dialog = column![
        container(
            row![
                column![
                    text(title.into()).size(TEXT_HEAD).font(STRONG_FONT).color(tokens.text),
                    text(subtitle.into()).size(TEXT_SMALL).color(tokens.text_muted),
                ]
                .spacing(2)
                .width(Length::Fill),
                button(
                    row![
                        render_icon(
                            if copied { Icon::Check } else { Icon::Copy },
                            13.0,
                            tokens.text,
                        ),
                        text(copy_label).size(TEXT_BODY),
                    ]
                    .spacing(5)
                    .align_y(Alignment::Center),
                )
                .padding([8, 12])
                .style(secondary_button_style(tokens))
                .on_press(on_copy),
                button(render_icon(Icon::X, 14.0, tokens.text_muted))
                    .padding(4)
                    .style(icon_button_style(tokens))
                    .on_press(on_close.clone()),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        )
        .padding([12, 16]),
        container(Space::new().width(Length::Fill).height(1)).style(divider_style(tokens)),
        container(
            scrollable(
                container(
                    text(log_text.into())
                        .size(TEXT_SMALL)
                        .font(MONO_FONT)
                        .color(tokens.text),
                )
                .padding(12)
                .width(Length::Fill)
                .style(subtle_card_style(tokens)),
            )
            .height(Length::Fixed(340.0))
            .style(scrollable_style(tokens)),
        )
        .padding(16),
        container(Space::new().width(Length::Fill).height(1)).style(divider_style(tokens)),
        container(
            row![
                Space::new().width(Length::Fill),
                button(text(pick(lang, "Schließen", "Close")).size(TEXT_BODY))
                    .padding([8, 14])
                    .style(primary_button_style(tokens))
                    .on_press(on_close.clone()),
            ]
            .align_y(Alignment::Center),
        )
        .padding([10, 16]),
    ];

    modal_overlay(base, dialog.into(), 680.0, on_close, tokens)
}

/// Changelog-Modal mit allen Releases + optionalen Release-Notes zu verfügbarem GitHub-Update.
pub fn changelog_modal_overlay<'a, M: Clone + 'a>(
    base: Element<'a, M>,
    current_version: &str,
    pending_update: Option<&'a AvailableUpdate>,
    lang: AppLanguage,
    on_close: M,
    tokens: PaletteTokens,
) -> Element<'a, M> {
    let mut entries = Column::new().spacing(12).width(Length::Fill);

    if let Some(upd) = pending_update {
        let mut box_col = column![
            row![
                badge(
                    format!("{} v{}", pick(lang, "Verfügbar:", "Available:"), upd.version),
                    Tone::Accent,
                    tokens
                ),
                text(upd.pub_date.as_deref().unwrap_or(""))
                    .size(TEXT_SMALL)
                    .color(tokens.text_muted),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        ]
        .spacing(6);

        let notes = upd.notes.trim();
        if !notes.is_empty() {
            box_col = box_col.push(text(notes.to_string()).size(TEXT_BODY).color(tokens.text));
        }

        entries = entries.push(
            container(box_col)
                .width(Length::Fill)
                .padding(12)
                .style(banner_style_proxy(tokens, Tone::Accent)),
        );
    }

    for rel in APP_CHANGELOG {
        let mut header_row = Row::new()
            .spacing(8)
            .align_y(Alignment::Center)
            .push(text(format!("v{}", rel.version)).size(TEXT_HEAD).font(STRONG_FONT).color(tokens.text))
            .push(text(rel.date).size(TEXT_SMALL).color(tokens.text_muted));

        if rel.version == current_version {
            header_row = header_row.push(badge(
                pick(lang, "Installiert", "Installed"),
                Tone::Ok,
                tokens,
            ));
        } else if rel.is_preview {
            header_row = header_row.push(badge(
                pick(lang, "Vorschau (Lokal)", "Preview (Local)"),
                Tone::Warn,
                tokens,
            ));
        }

        let mut rel_col = Column::new()
            .spacing(8)
            .push(header_row)
            .push(text(rel.summary.get(lang)).size(TEXT_BODY).color(tokens.text_muted));

        for sec in rel.sections {
            let (sec_label, sec_tone) = match sec.section_type {
                ChangelogSectionType::Added => (pick(lang, "Neu", "Added"), Tone::Ok),
                ChangelogSectionType::Fixed => (pick(lang, "Behoben", "Fixed"), Tone::Accent),
                ChangelogSectionType::Changed => (pick(lang, "Geändert", "Changed"), Tone::Neutral),
            };
            rel_col = rel_col.push(badge(sec_label, sec_tone, tokens));
            for item in sec.items {
                rel_col = rel_col.push(
                    row![
                        text("•").size(TEXT_BODY).color(tokens.text_muted),
                        text(item.get(lang)).size(TEXT_BODY).color(tokens.text),
                    ]
                    .spacing(6),
                );
            }
        }

        entries = entries.push(
            container(rel_col)
                .width(Length::Fill)
                .padding(12)
                .style(subtle_card_style(tokens)),
        );
    }

    let dialog = column![
        container(
            row![
                row![
                    render_icon(Icon::ScrollText, 16.0, tokens.accent),
                    text(pick(lang, "Was ist neu?", "What's new?"))
                        .size(TEXT_HEAD)
                        .font(STRONG_FONT)
                        .color(tokens.text),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
                Space::new().width(Length::Fill),
                button(render_icon(Icon::X, 14.0, tokens.text_muted))
                    .padding(4)
                    .style(icon_button_style(tokens))
                    .on_press(on_close.clone()),
            ]
            .align_y(Alignment::Center),
        )
        .padding([12, 16]),
        container(Space::new().width(Length::Fill).height(1)).style(divider_style(tokens)),
        container(
            scrollable(container(entries).padding(iced::Padding::ZERO.right(18)))
                .height(Length::Fixed(460.0))
                .style(scrollable_style(tokens)),
        )
        .padding(16),
        container(Space::new().width(Length::Fill).height(1)).style(divider_style(tokens)),
        container(
            row![
                text(format!(
                    "{}: v{current_version}",
                    pick(lang, "Aktuelle Version", "Current Version")
                ))
                .size(TEXT_SMALL)
                .color(tokens.text_muted),
                Space::new().width(Length::Fill),
                button(text(pick(lang, "Schließen", "Close")).size(TEXT_BODY))
                    .padding([8, 14])
                    .style(primary_button_style(tokens))
                    .on_press(on_close.clone()),
            ]
            .align_y(Alignment::Center),
        )
        .padding([10, 16]),
    ];

    modal_overlay(base, dialog.into(), 700.0, on_close, tokens)
}

fn banner_style_proxy(
    tokens: PaletteTokens,
    tone: Tone,
) -> impl Fn(&Theme) -> container::Style {
    move |_| {
        let (bg, border_c, _) = tokens.tone_colors(tone);
        container::Style {
            background: Some(bg.into()),
            border: Border {
                color: border_c,
                width: 1.0,
                radius: Radius::from(RADIUS_CONTROL),
            },
            text_color: Some(tokens.text),
            ..Default::default()
        }
    }
}

/// Hilfsfunktion für Prozentanzeigen in Badges/Tooltips.
pub fn format_pct_label(value: f64, decimals: usize, lang: AppLanguage) -> String {
    let num = format_decimal(value, decimals, lang);
    match lang {
        AppLanguage::De => format!("{num} %"),
        AppLanguage::En => format!("{num}%"),
    }
}

/// Ordner einer Datei für die zweite Zeile in Tabellen (der Dateiname steht schon darüber).
pub fn parent_folder(path: &str) -> String {
    std::path::Path::new(path)
        .parent()
        .map(|p| p.to_string_lossy().trim_end_matches('\\').to_string())
        .filter(|p| !p.is_empty())
        .unwrap_or_else(|| path.to_string())
}

#[cfg(test)]
mod parent_folder_tests {
    use super::parent_folder;

    #[test]
    fn shows_folder_without_file_name() {
        assert_eq!(parent_folder(r"\\NAS\data\media\Film.mkv"), r"\\NAS\data\media");
        assert_eq!(parent_folder(r"C:\Videos\a.mp4"), r"C:\Videos");
        assert_eq!(parent_folder("a.mp4"), "a.mp4");
    }
}
