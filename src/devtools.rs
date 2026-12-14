//! A developer panel: the things a person reaches for when a page misbehaves.
//! It keeps the last few requests and what each answered with, lets one of
//! them be read in its plain form, and keeps a small log of what the program
//! did. Nothing here is written to disk.

use crate::net;
use crate::page;
use crate::ui_doc::WordWidths;
use eframe::egui;
use egui::{FontId, RichText, Vec2};

/// How many requests the panel remembers.
const KEEP_REQUESTS: usize = 30;
/// How much of one page's text is kept, so an old request can still be read.
const KEEP_TEXT_BYTES: usize = 65_536;

#[derive(Clone, Debug)]
pub struct FetchRecord {
    pub url: String,
    pub final_url: String,
    pub status: u16,
    pub content_type: String,
    pub charset: String,
    pub bytes: usize,
    pub took_ms: u128,
    pub redirects: usize,
    /// What went wrong, when nothing came back.
    pub error: Option<String>,
    /// The page as it arrived, kept so it can be read again later.
    pub text: Option<String>,
}

impl Default for FetchRecord {
    fn default() -> Self {
        FetchRecord {
            url: String::new(),
            final_url: String::new(),
            status: 0,
            content_type: String::new(),
            charset: String::new(),
            bytes: 0,
            took_ms: 0,
            redirects: 0,
            error: None,
            text: None,
        }
    }
}

impl FetchRecord {
    /// A short word for what came back, the way a browser labels a request.
    pub fn kind(&self) -> &'static str {
        if self.error.is_some() {
            return "failed";
        }
        if self.url.starts_with("bwc://") {
            return "own page";
        }
        "page"
    }

    pub fn label(&self, most: usize) -> String {
        let shown = if self.final_url.is_empty() { &self.url } else { &self.final_url };
        let short = shown.trim_start_matches("https://").trim_start_matches("http://");
        shorten(short, most)
    }
}

#[derive(Clone, Debug)]
pub struct LogLine {
    pub when: String,
    pub level: Level,
    pub text: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    Info,
    Warn,
    Error,
}

/// Everything the developer panel knows. It lives in the running program and
/// is thrown away when the window closes.
#[derive(Default)]
pub struct DevTools {
    pub open: bool,
    /// Requests this run made, newest first.
    pub requests: Vec<FetchRecord>,
    /// Which of them is being looked at; 0 is the newest.
    pub selected: usize,
    pub log: Vec<LogLine>,
    pub show_raw: bool,
    /// What to look for in the page's text.
    pub filter: String,
}

impl DevTools {
    pub fn note(&mut self, level: Level, text: impl Into<String>) {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let secs = now % 86_400;
        let when = format!("{:02}:{:02}:{:02}", secs / 3600, (secs % 3600) / 60, secs % 60);
        self.log.push(LogLine { when, level, text: text.into() });
        // A log that grows without end would eat memory; the newest 300 stay.
        if self.log.len() > 300 {
            self.log.remove(0);
        }
    }

    pub fn clear_log(&mut self) {
        self.log.clear();
    }

    pub fn clear_requests(&mut self) {
        self.requests.clear();
        self.selected = 0;
    }

    /// The request being looked at, if any.
    pub fn chosen(&self) -> Option<&FetchRecord> {
        self.requests.get(self.selected).or_else(|| self.requests.first())
    }

    fn push(&mut self, record: FetchRecord) {
        self.requests.insert(0, record);
        if self.requests.len() > KEEP_REQUESTS {
            self.requests.truncate(KEEP_REQUESTS);
        }
        self.selected = 0;
    }

    /// Remember what one fetch produced, and keep its text for the raw view.
    pub fn record_fetch(&mut self, asked: &str, outcome: &net::FetchOutcome, took_ms: u128) {
        match outcome {
            net::FetchOutcome::Ok { final_url, status, content_type, charset, body, .. } => {
                let level = if (200..300).contains(status) { Level::Info } else { Level::Warn };
                self.note(
                    level,
                    format!(
                        "{} -> {} ({}, {} bytes, {} ms)",
                        asked,
                        final_url,
                        status,
                        body.len(),
                        took_ms
                    ),
                );
                let mut text = net::bytes_to_text(body, charset.as_deref());
                if text.len() > KEEP_TEXT_BYTES {
                    let mut cut = KEEP_TEXT_BYTES;
                    while cut > 0 && !text.is_char_boundary(cut) {
                        cut -= 1;
                    }
                    text.truncate(cut);
                }
                let record = FetchRecord {
                    url: asked.to_string(),
                    final_url: final_url.clone(),
                    status: *status,
                    content_type: content_type.clone(),
                    charset: charset.clone().unwrap_or_default(),
                    bytes: body.len(),
                    took_ms,
                    redirects: if final_url == asked { 0 } else { 1 },
                    error: None,
                    text: Some(text),
                };
                self.push(record);
            }
            net::FetchOutcome::Failed { url, message } => {
                self.note(Level::Error, format!("{url} failed: {message}"));
                self.push(FetchRecord {
                    url: url.clone(),
                    final_url: url.clone(),
                    status: 0,
                    took_ms,
                    error: Some(message.clone()),
                    text: None,
                    ..FetchRecord::default()
                });
            }
        }
    }

    /// A page this program wrote itself, so it shows in the list too.
    pub fn record_own_page(&mut self, url: &str, title: &str, blocks: usize) {
        self.note(Level::Info, format!("{url} ({title}, {blocks} parts, no network)"));
        self.push(FetchRecord {
            url: url.to_string(),
            final_url: url.to_string(),
            status: 0,
            content_type: "this program's own page".to_string(),
            charset: String::new(),
            bytes: 0,
            took_ms: 0,
            redirects: 0,
            error: None,
            text: None,
        });
    }

    /// Ask a page for its plain form: what the reader made of it, one line per
    /// part, so a person can see whether the words came through.
    pub fn outline(store: &crate::storage::Store, url: &str) -> Vec<String> {
        let Some(doc) = page::builtin_page(url, store) else {
            return vec!["Not one of this program's own pages.".to_string()];
        };
        doc.blocks
            .iter()
            .enumerate()
            .map(|(i, b)| format!("{i:>3}  {}", describe(b)))
            .collect()
    }
}

fn describe(block: &crate::model::Block) -> String {
    use crate::model::Block;
    match block {
        Block::Heading(level, spans) => format!("h{level}  {}", text_of(spans)),
        Block::Paragraph(spans) => format!("p     {}", text_of(spans)),
        Block::Item { marker, spans, depth } => {
            format!("li{depth}  {marker} {}", text_of(spans))
        }
        Block::Quote(spans) => format!("quote {}", text_of(spans)),
        Block::Pre(text) => format!("pre   {}", one_line(text)),
        Block::Rule => "rule".to_string(),
        Block::Picture(alt) => format!("image {alt}"),
        Block::Form(form) => format!(
            "form  {} {} field{}",
            form.method.to_ascii_uppercase(),
            form.fields.len(),
            if form.fields.len() == 1 { "" } else { "s" }
        ),
    }
}

fn text_of(spans: &[crate::model::Span]) -> String {
    let joined: String = spans.iter().map(|s| s.text.as_str()).collect();
    one_line(&joined)
}

fn one_line(text: &str) -> String {
    let t: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if t.chars().count() <= 90 {
        t
    } else {
        let cut: String = t.chars().take(88).collect();
        format!("{cut}…")
    }
}

/// Draw the developer panel: the requests this run made, the one being looked
/// at in detail, and a running log of what happened.
pub fn draw(ui: &mut egui::Ui, dev: &mut DevTools, widths: &mut WordWidths, _dark: bool) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(format!("Requests ({})", dev.requests.len())).small().weak());
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.small_button("Clear").on_hover_text("Forget these requests").clicked() {
                dev.clear_requests();
            }
        });
    });

    if dev.requests.is_empty() {
        ui.label(RichText::new("Nothing opened yet in this run.").small());
    } else {
        // The list, newest first. A row shows the address and how it went.
        let mut pick: Option<usize> = None;
        egui::ScrollArea::vertical()
            .id_salt("request-list")
            .max_height(96.0)
            .show(ui, |ui| {
                for (i, r) in dev.requests.iter().enumerate() {
                    let mark = if i == dev.selected { "▸ " } else { "   " };
                    let how = if r.error.is_some() {
                        "failed".to_string()
                    } else if r.status == 0 {
                        "own".to_string()
                    } else {
                        r.status.to_string()
                    };
                    let text = format!("{mark}{}  · {how}", r.label(34));
                    let mut rich = RichText::new(text).small();
                    if r.error.is_some() {
                        rich = rich.color(egui::Color32::from_rgb(0xB0, 0x30, 0x30));
                    }
                    if ui.add(egui::Button::new(rich).frame(i == dev.selected)).clicked() {
                        pick = Some(i);
                    }
                }
            });
        if let Some(i) = pick {
            dev.selected = i;
        }
    }

    ui.add_space(4.0);
    ui.label(RichText::new("What came back").small().weak());
    match dev.chosen() {
        None => {
            ui.label(RichText::new("Choose a request above.").small().weak());
        }
        Some(f) => {
            let f = f.clone();
            grid_row(ui, "asked", &f.url);
            grid_row(ui, "landed on", &f.final_url);
            grid_row(ui, "what it was", f.kind());
            let status = if f.status == 0 { "no answer over the network".to_string() } else { f.status.to_string() };
            grid_row(ui, "status", &status);
            grid_row(ui, "kind", if f.content_type.is_empty() { "-" } else { &f.content_type });
            let charset = if f.charset.is_empty() { "read from the bytes" } else { f.charset.as_str() };
            grid_row(ui, "text encoding", charset);
            grid_row(ui, "size", &format!("{} bytes", f.bytes));
            grid_row(ui, "took", &format!("{} ms", f.took_ms));
            if f.redirects > 0 {
                grid_row(ui, "redirected", "yes, it was sent on");
            }
            if let Some(err) = &f.error {
                grid_row(ui, "couldn't open", err);
            }
        }
    }

    ui.add_space(6.0);
    ui.horizontal(|ui| {
        let label = if dev.show_raw { "Hide page text" } else { "Show page text" };
        if ui.button(label).clicked() {
            dev.show_raw = !dev.show_raw;
        }
        if ui.button("Clear log").clicked() {
            dev.clear_log();
        }
    });

    if dev.show_raw {
        ui.horizontal(|ui| {
            ui.label(RichText::new("Only lines holding").small());
            ui.add_sized(Vec2::new(140.0, 20.0), egui::TextEdit::singleline(&mut dev.filter));
        });
        let text = dev.chosen().and_then(|f| f.text.clone());
        match text {
            None => {
                ui.label(
                    RichText::new("This request has no text to read - only pages fetched over the network do.")
                        .small()
                        .weak(),
                );
            }
            Some(text) => {
                let needle = dev.filter.trim().to_ascii_lowercase();
                let mut shown = 0usize;
                egui::ScrollArea::vertical()
                    .id_salt("raw-text")
                    .max_height((ui.available_height() - 110.0).max(80.0))
                    .show(ui, |ui| {
                        let _ = &widths;
                        for (i, line) in text.lines().enumerate() {
                            if !needle.is_empty() && !line.to_ascii_lowercase().contains(&needle) {
                                continue;
                            }
                            if shown >= 400 {
                                ui.label(RichText::new("… more lines follow").small().weak());
                                break;
                            }
                            shown += 1;
                            ui.label(
                                RichText::new(format!("{:>4} {}", i + 1, one_line(line)))
                                    .font(FontId::monospace(11.0)),
                            );
                        }
                        if shown == 0 {
                            ui.label(RichText::new("No line holds those words.").small().weak());
                        }
                    });
            }
        }
    }

    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.label(RichText::new("What happened").small().weak());
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.small_button("Clear").clicked() {
                dev.clear_log();
            }
        });
    });
    if dev.log.is_empty() {
        ui.label(RichText::new("Nothing yet.").small().weak());
    } else {
        egui::ScrollArea::vertical()
            .id_salt("dev-log")
            .max_height((ui.available_height() - 10.0).max(60.0))
            .stick_to_bottom(true)
            .show(ui, |ui| {
                for line in &dev.log {
                    let colour = match line.level {
                        Level::Info => ui.visuals().weak_text_color(),
                        Level::Warn => egui::Color32::from_rgb(0xB0, 0x7A, 0x00),
                        Level::Error => egui::Color32::from_rgb(0xB0, 0x30, 0x30),
                    };
                    ui.label(
                        RichText::new(format!("{}  {}", line.when, line.text))
                            .small()
                            .color(colour),
                    );
                }
            });
    }
}

fn grid_row(ui: &mut egui::Ui, name: &str, value: &str) {
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new(name).small().weak());
        ui.label(RichText::new(shorten(value, 90)).small());
    });
}

fn shorten(text: &str, most: usize) -> String {
    if text.chars().count() <= most {
        text.to_string()
    } else {
        let cut: String = text.chars().take(most.saturating_sub(1)).collect();
        format!("{cut}…")
    }
}
