//! Drawing a page: words are laid out into rows inside a readable column,
//! styled by kind (heading, body, quote, list row, preformatted), links are
//! clickable and found words are marked. All of it is painted by hand so the
//! window can draw one page exactly the way the reader wants it.

use crate::model::{tokenize, Block, Document, Span};
use egui::{Align2, Color32, CursorIcon, FontFamily, FontId, Rect, Sense, Stroke, Ui, Vec2};
use std::collections::HashMap;

pub struct WordWidths(pub HashMap<(String, u32, bool, bool), f32>);

impl Default for WordWidths {
    fn default() -> Self {
        WordWidths(HashMap::new())
    }
}

pub struct DocStyle {
    pub text: Color32,
    pub dim: Color32,
    pub link: Color32,
    pub accent: Color32,
    pub base_size: f32,
    pub column_width: f32,
    /// Set when an extension asked for a different background. None means the
    /// window's own colour, which is what a page gets by default.
    pub background: Option<Color32>,
}

impl DocStyle {
    pub fn new(dark: bool) -> DocStyle {
        if dark {
            DocStyle {
                text: Color32::from_rgb(0xE6, 0xE6, 0xE9),
                dim: Color32::from_rgb(0x9A, 0x9A, 0xA2),
                link: Color32::from_rgb(0x8A, 0xB4, 0xFF),
                accent: Color32::from_rgb(0x5B, 0x8D, 0xF6),
                base_size: 15.5,
                column_width: 1000.0,
                background: None,
            }
        } else {
            DocStyle {
                text: Color32::from_rgb(0x1B, 0x1B, 0x1F),
                dim: Color32::from_rgb(0x6A, 0x6A, 0x74),
                link: Color32::from_rgb(0x18, 0x4A, 0xC8),
                accent: Color32::from_rgb(0x2C, 0x5C, 0xD6),
                base_size: 15.5,
                column_width: 1000.0,
                background: None,
            }
        }
    }
}

struct Placed {
    text: String,
    x: f32,
    bold: bool,
    size: f32,
    link: Option<String>,
}

struct PlacedRow {
    words: Vec<Placed>,
    y: f32,
    height: f32,
}

pub struct DrawOutcome {
    pub clicked_link: Option<String>,
    /// A link opened with the middle button (or Ctrl held), to go in a new tab.
    pub clicked_link_new_tab: Option<String>,
    pub jumped: bool,
}

struct BlockShape {
    rows: Vec<PlacedRow>,
    height: f32,
    gap_after: f32,
    marker: Option<String>,
    rule: bool,
    quote: bool,
}

fn measure(ui: &Ui, widths: &mut WordWidths, text: &str, size: f32, mono: bool, bold: bool) -> f32 {
    let key = (text.to_string(), (size * 10.0) as u32, mono, bold);
    if let Some(w) = widths.0.get(&key) {
        return *w;
    }
    let font = FontId::new(size, if mono { FontFamily::Monospace } else { FontFamily::Proportional });
    let galley = ui.fonts(|f| f.layout_no_wrap(text.to_string(), font, Color32::WHITE));
    let w = galley.size().x;
    widths.0.insert(key, w);
    w
}

fn layout_spans(
    ui: &Ui,
    widths: &mut WordWidths,
    spans: &[Span],
    size: f32,
    col_w: f32,
    indent: f32,
) -> Vec<PlacedRow> {
    let tokens = tokenize(spans);
    let mut rows: Vec<PlacedRow> = Vec::new();
    let mut cur: Vec<Placed> = Vec::new();
    let mut x = indent;
    let line_h = size * 1.5;

    for tok in tokens {
        let mono = tok.code;
        let w = measure(ui, widths, &tok.text, size, mono, tok.bold);
        let space = if tok.trailing_space {
            measure(ui, widths, " ", size, mono, tok.bold)
        } else {
            0.0
        };
        if x + w > col_w && !cur.is_empty() {
            rows.push(PlacedRow { words: std::mem::take(&mut cur), y: 0.0, height: line_h });
            x = indent;
        }
        cur.push(Placed { text: tok.text.clone(), x, bold: tok.bold, size, link: tok.link.clone() });
        x += w + space;
    }
    if !cur.is_empty() {
        rows.push(PlacedRow { words: cur, y: 0.0, height: line_h });
    }
    if rows.is_empty() {
        rows.push(PlacedRow { words: Vec::new(), y: 0.0, height: line_h });
    }
    let mut y = 0.0;
    for row in rows.iter_mut() {
        row.y = y;
        y += row.height;
    }
    rows
}

fn shape_block(
    ui: &Ui,
    widths: &mut WordWidths,
    block: &Block,
    style: &DocStyle,
    col_w: f32,
) -> BlockShape {
    let base = style.base_size;
    match block {
        Block::Heading(level, spans) => {
            let size = match level {
                1 => 30.0,
                2 => 24.0,
                3 => 20.0,
                4 => 17.5,
                _ => 16.5,
            };
            let mut bold_spans: Vec<Span> = spans.to_vec();
            for s in bold_spans.iter_mut() {
                s.bold = true;
            }
            let rows = layout_spans(ui, widths, &bold_spans, size, col_w, 0.0);
            let height = rows.iter().map(|r| r.height).sum::<f32>();
            BlockShape { rows, height, gap_after: if *level == 1 { 16.0 } else { 12.0 }, marker: None, rule: false, quote: false }
        }
        Block::Paragraph(spans) => {
            let rows = layout_spans(ui, widths, spans, base, col_w, 0.0);
            let height = rows.iter().map(|r| r.height).sum::<f32>();
            BlockShape { rows, height, gap_after: 12.0, marker: None, rule: false, quote: false }
        }
        Block::Quote(spans) => {
            let rows = layout_spans(ui, widths, spans, base, col_w - 22.0, 22.0);
            let height = rows.iter().map(|r| r.height).sum::<f32>();
            BlockShape { rows, height, gap_after: 14.0, marker: None, rule: false, quote: true }
        }
        Block::Item { marker, spans, .. } => {
            let rows = layout_spans(ui, widths, spans, base, col_w, 26.0);
            let height = rows.iter().map(|r| r.height).sum::<f32>();
            BlockShape { rows, height, gap_after: 4.0, marker: Some(marker.clone()), rule: false, quote: false }
        }
        Block::Pre(text) => {
            let size = base - 2.0;
            let line_h = size * 1.5;
            let mut rows = Vec::new();
            for (i, line) in text.lines().enumerate() {
                let w = measure(ui, widths, line, size, true, false);
                rows.push(PlacedRow {
                    words: vec![Placed { text: line.to_string(), x: 8.0, bold: false, size, link: None }],
                    y: i as f32 * line_h,
                    height: line_h,
                });
                let _ = w;
            }
            if rows.is_empty() {
                rows.push(PlacedRow { words: Vec::new(), y: 0.0, height: line_h });
            }
            let height = rows.iter().map(|r| r.height).sum::<f32>();
            BlockShape { rows, height: height + 8.0, gap_after: 14.0, marker: None, rule: false, quote: false }
        }
        Block::Rule => BlockShape { rows: Vec::new(), height: 1.0, gap_after: 16.0, marker: None, rule: true, quote: false },
        Block::Picture(alt) => {
            let spans = vec![Span::italic(format!("[picture: {alt}]"))];
            let rows = layout_spans(ui, widths, &spans, base - 1.5, col_w, 0.0);
            let height = rows.iter().map(|r| r.height).sum::<f32>();
            BlockShape { rows, height, gap_after: 12.0, marker: None, rule: false, quote: false }
        }
        Block::Form(form) => {
            // The form's own shape is only the line of words that introduces
            // it. The fields are drawn as real inputs by the page area, above
            // this, because a text layout cannot hold a thing you type into.
            let what = if form.is_post() {
                "a form, sent as a POST"
            } else {
                "a form, sent in the address"
            };
            let count = form
                .fields
                .iter()
                .filter(|f| !f.name.is_empty() && f.kind != "submit")
                .count();
            let spans = vec![Span::italic(format!(
                "[{what}: {count} field{}]",
                if count == 1 { "" } else { "s" }
            ))];
            let rows = layout_spans(ui, widths, &spans, base - 1.5, col_w, 0.0);
            let height = rows.iter().map(|r| r.height).sum::<f32>();
            BlockShape { rows, height, gap_after: 12.0, marker: None, rule: false, quote: false }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ScrollTarget {
    /// Put the first line of the page at the top.
    Top,
    /// Put the given block at the top.
    Block(usize),
}

pub fn draw(
    ui: &mut Ui,
    doc: &Document,
    style: &DocStyle,
    widths: &mut WordWidths,
    needle: &str,
    match_case: bool,
    target: Option<ScrollTarget>,
) -> DrawOutcome {
    let mut outcome = DrawOutcome { clicked_link: None, clicked_link_new_tab: None, jumped: false };
    let full_w = ui.available_width();
    let col_w = style.column_width.min((full_w - 32.0).max(240.0));
    let pad_left = ((full_w - col_w) * 0.5).max(12.0);

    let needle_cmp = if needle.trim().is_empty() {
        String::new()
    } else if match_case {
        needle.to_string()
    } else {
        needle.to_lowercase()
    };

    let mut jumped = false;

    for (bi, block) in doc.blocks.iter().enumerate() {
        let shape = shape_block(ui, widths, block, style, col_w);
        let total_h = shape.height + shape.gap_after;
        let (rect, _resp) = ui.allocate_exact_size(Vec2::new(full_w, total_h.max(1.0)), Sense::hover());

        // Jumping: to the first block, or to a block a search landed on.
        if !jumped {
            let hit = match target {
                Some(ScrollTarget::Top) if bi == 0 => true,
                Some(ScrollTarget::Block(n)) if bi == n => true,
                _ => false,
            };
            if hit {
                ui.scroll_to_rect(rect, Some(egui::Align::TOP));
                jumped = true;
            }
        }

        let painter = ui.painter();
        let left = rect.left() + pad_left;

        if shape.rule {
            painter.line_segment(
                [
                    egui::pos2(left, rect.top()),
                    egui::pos2(left + col_w, rect.top()),
                ],
                Stroke::new(1.0_f32, style.dim.gamma_multiply(0.5)),
            );
            continue;
        }
        if shape.quote {
            painter.line_segment(
                [egui::pos2(left + 6.0, rect.top()), egui::pos2(left + 6.0, rect.top() + shape.height)],
                Stroke::new(3.0_f32, style.accent.gamma_multiply(0.6)),
            );
        }
        if let Some(marker) = &shape.marker {
            painter.text(
                egui::pos2(left + 2.0, rect.top() + 1.0),
                Align2::LEFT_TOP,
                marker,
                FontId::new(style.base_size, FontFamily::Proportional),
                style.dim,
            );
        }

        for row in &shape.rows {
            for (wi, word) in row.words.iter().enumerate() {
                let pos = egui::pos2(left + word.x, rect.top() + row.y);
                let font = FontId::new(word.size, FontFamily::Proportional);
                let mut color = if word.link.is_some() { style.link } else { style.text };
                let mut highlight = false;
                if !needle_cmp.is_empty() {
                    let hay = if match_case { word.text.clone() } else { word.text.to_lowercase() };
                    if hay.contains(&needle_cmp) {
                        highlight = true;
                    }
                }
                if highlight {
                    let w = measure(ui, widths, &word.text, word.size, false, word.bold);
                    let h = row.height * 0.95;
                    painter.rect_filled(
                        Rect::from_min_size(
                            egui::pos2(pos.x - 1.5, pos.y + 1.0),
                            Vec2::new(w + 3.0, h),
                        ),
                        2.0,
                        Color32::from_rgba_unmultiplied(0xFF, 0xD5, 0x4A, 120),
                    );
                    if !ui.visuals().dark_mode {
                        color = Color32::from_rgb(0x11, 0x11, 0x11);
                    }
                }
                painter.text(pos, Align2::LEFT_TOP, &word.text, font.clone(), color);
                if word.bold {
                    painter.text(pos + Vec2::new(0.75, 0.0), Align2::LEFT_TOP, &word.text, font, color);
                }

                if let Some(href) = &word.link {
                    let w = measure(ui, widths, &word.text, word.size, false, word.bold);
                    let hit = Rect::from_min_size(pos, Vec2::new(w.max(2.0), row.height));
                    let id = ui.id().with(("pg", bi, row.y as i32, wi));
                    let resp = ui.interact(hit, id, Sense::click());
                    if resp.hovered() {
                        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                        painter.line_segment(
                            [egui::pos2(hit.left(), hit.max.y - 1.0), egui::pos2(hit.right(), hit.max.y - 1.0)],
                            Stroke::new(1.0_f32, style.link),
                        );
                        resp.clone().on_hover_text(href.clone());
                    }
                    if resp.clicked() {
                        // Ctrl (or Cmd) held, or the middle button: a new tab.
                        let new_tab = ui.input(|i| i.modifiers.command) || resp.clicked_by(egui::PointerButton::Middle);
                        if new_tab {
                            outcome.clicked_link_new_tab = Some(href.clone());
                        } else {
                            outcome.clicked_link = Some(href.clone());
                        }
                    }
                }
            }
        }
    }

    outcome
}
