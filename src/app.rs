//! The window: a tab strip on top, then the navigation bar, a side panel when
//! asked for, the find bar and the page itself. Everything is drawn by egui,
//! so one program covers Windows, macOS and Linux.

use crate::devtools::{self, DevTools};
use crate::model::Document;
use crate::page::{self, Loader, Tab, SESSION_HISTORY_LIMIT};
use crate::storage::Store;
use crate::ui_doc::{self, DocStyle, ScrollTarget, WordWidths};
use eframe::egui;
use egui::{Color32, FontId, Key, KeyboardShortcut, Modifiers, RichText, Sense, Vec2};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Panel {
    None,
    Menu,
    Bookmarks,
    History,
    Settings,
    Links,
    Tools,
}

/// What one row of the menu does. Keeping it as a value, rather than matching
/// on the row's words, means the wording can change without breaking the row.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum MenuItem {
    NewTab,
    Reopen,
    PrivateHint,
    Kept,
    Visited,
    Find,
    Links,
    Settings,
    Tools,
    About,
    Help,
    Bigger,
    Smaller,
    Nothing,
}

pub struct App {
    pub tabs: Vec<Tab>,
    pub active: usize,
    pub store: Store,
    pub loader: Loader,
    pub next_tab_id: u64,
    pub next_request_id: u64,
    pub private: bool,
    pub focus_address: bool,
    pub panel: Panel,
    pub widths: WordWidths,
    /// Rows drawn so far; the still-picture mode counts these.
    pub frames_drawn: u64,
    pub screenshot: Option<ScreenshotJob>,
    pub status: String,
    pub settings_draft: SettingsDraft,
    pub dev: DevTools,
    /// Pages from tabs that were closed, newest last, so one can be opened again.
    pub closed_tabs: Vec<String>,
    /// Which group of settings is on show.
    pub settings_tab: SettingsTab,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SettingsTab {
    General,
    Search,
    Account,
    Privacy,
}

impl SettingsTab {
    pub fn title(self) -> &'static str {
        match self {
            SettingsTab::General => "Opening",
            SettingsTab::Search => "Searching",
            SettingsTab::Account => "Your account",
            SettingsTab::Privacy => "Privacy",
        }
    }
}

pub struct SettingsDraft {
    pub homepage: String,
    pub search_url: String,
    pub history_limit: String,
    pub match_case_default: bool,
    pub search_in_new_tab: bool,
    pub account_name: String,
}

impl SettingsDraft {
    fn from_store(store: &Store) -> SettingsDraft {
        SettingsDraft {
            homepage: store.settings.homepage.clone(),
            search_url: store.settings.search_url.clone(),
            history_limit: store.settings.history_limit.to_string(),
            match_case_default: store.settings.match_case_default,
            search_in_new_tab: store.settings.new_tab_for_search,
            account_name: store.settings.account_name.clone(),
        }
    }
}

pub struct ScreenshotJob {
    pub path: std::path::PathBuf,
    /// Frames still to draw before the picture is asked for.
    pub frames_left: u32,
    /// Whether the picture has been asked for already.
    pub requested: bool,
    /// Frames waited for the picture after asking.
    pub waited: u32,
}

fn data_dir(private: bool) -> Option<std::path::PathBuf> {
    if private {
        // A private window keeps nothing between runs.
        return None;
    }
    let base = std::env::var_os("APPDATA")
        .map(std::path::PathBuf::from)
        .or_else(|| std::env::var_os("XDG_CONFIG_HOME").map(std::path::PathBuf::from))
        .or_else(|| std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".config")))
        .unwrap_or_else(std::env::temp_dir);
    Some(base.join("ClipDove").join("Profile"))
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, private: bool, start_url: Option<String>, home_override: Option<String>) -> App {
        let mut store = Store::load(data_dir(private));
        if let Some(home) = home_override {
            store.settings.homepage = home;
        }
        let settings_draft = SettingsDraft::from_store(&store);

        let first_url = start_url.unwrap_or_else(|| store.settings.homepage.clone());
        let doc = match page::builtin_page(&first_url, &store) {
            Some(d) => d,
            None => placeholder(&first_url),
        };

        let mut app = App {
            tabs: vec![Tab::blank(1, &first_url, doc)],
            active: 0,
            store,
            loader: Loader::new(),
            next_tab_id: 2,
            next_request_id: 1,
            private,
            focus_address: false,
            panel: Panel::None,
            widths: WordWidths::default(),
            frames_drawn: 0,
            screenshot: None,
            status: String::new(),
            settings_draft,
            dev: DevTools::default(),
            closed_tabs: Vec::new(),
            settings_tab: SettingsTab::General,
        };

        let ctx = &cc.egui_ctx;
        let mut visuals = if private { egui::Visuals::dark() } else { egui::Visuals::light() };
        visuals.widgets.noninteractive.bg_fill = if private {
            Color32::from_rgb(0x24, 0x22, 0x2C)
        } else {
            Color32::from_rgb(0xF6, 0xF6, 0xF8)
        };
        visuals.panel_fill = if private {
            Color32::from_rgb(0x2A, 0x27, 0x33)
        } else {
            Color32::from_rgb(0xEC, 0xEC, 0xF0)
        };
        visuals.window_fill = if private {
            Color32::from_rgb(0x33, 0x30, 0x3D)
        } else {
            Color32::WHITE
        };
        ctx.set_visuals(visuals);

        let mut style = (*ctx.style()).clone();
        style.spacing.item_spacing = Vec2::new(6.0, 4.0);
        style.spacing.button_padding = Vec2::new(8.0, 4.0);
        ctx.set_style(style);

        // A page that isn't one of ours is fetched once the window exists.
        if !app.tabs[0].url.starts_with("bwc://") {
            app.navigate(0, app.tabs[0].url.clone(), false);
        }
        app
    }

    /// Open one of the side panels by name, so a picture can show it.
    pub fn open_panel(&mut self, name: Option<String>) {
        let Some(name) = name else { return };
        match name.as_str() {
            "menu" => self.panel = Panel::Menu,
            "bookmarks" | "kept" => self.panel = Panel::Bookmarks,
            "history" | "visited" => self.panel = Panel::History,
            "settings" => {
                self.panel = Panel::Settings;
                self.settings_tab = SettingsTab::General;
            }
            "account" => {
                self.panel = Panel::Settings;
                self.settings_tab = SettingsTab::Account;
            }
            "privacy" => {
                self.panel = Panel::Settings;
                self.settings_tab = SettingsTab::Privacy;
            }
            "search" => {
                self.panel = Panel::Settings;
                self.settings_tab = SettingsTab::Search;
            }
            "links" => self.panel = Panel::Links,
            "tools" => {
                self.dev.open = true;
                self.panel = Panel::Tools;
            }
            _ => {}
        }
    }

    pub fn active_tab(&self) -> &Tab {
        &self.tabs[self.active]
    }

    pub fn active_tab_mut(&mut self) -> &mut Tab {
        &mut self.tabs[self.active]
    }

    pub fn new_tab(&mut self, url: &str) {
        let doc = match page::builtin_page(url, &self.store) {
            Some(d) => d,
            None => placeholder(url),
        };
        let id = self.next_tab_id;
        self.next_tab_id += 1;
        self.tabs.push(Tab::blank(id, url, doc));
        self.active = self.tabs.len() - 1;
        self.focus_address = true;
        if !url.starts_with("bwc://") {
            let idx = self.active;
            self.navigate(idx, url.to_string(), true);
        }
    }

    pub fn close_tab(&mut self, index: usize) {
        if self.tabs.len() == 1 {
            // The last tab goes back to the opening page instead of closing
            // the window, so the program never vanishes by accident.
            let home = self.store.settings.homepage.clone();
            let doc = page::builtin_page(&home, &self.store).unwrap_or_else(|| placeholder(&home));
            let id = self.tabs[0].id;
            self.tabs[0] = Tab::blank(id, &home, doc);
            self.active = 0;
            return;
        }
        // Keep the page that was closed so it can be opened again.
        let closed = self.tabs[index].url.clone();
        if !closed.is_empty() {
            self.closed_tabs.push(closed);
            if self.closed_tabs.len() > 25 {
                self.closed_tabs.remove(0);
            }
        }
        self.tabs.remove(index);
        if self.active >= self.tabs.len() {
            self.active = self.tabs.len() - 1;
        } else if index < self.active {
            self.active -= 1;
        }
    }

    /// Open the page of the tab that was closed most recently.
    pub fn reopen_closed_tab(&mut self) {
        let Some(url) = self.closed_tabs.pop() else {
            self.status = "No tab has been closed in this run.".to_string();
            return;
        };
        self.new_tab(&url);
        self.status = format!("Opened {} again.", short_url(&url));
    }

    /// Go to an address (or search for words) in the given tab.
    pub fn navigate(&mut self, index: usize, input: String, add_to_history: bool) {
        let raw = input.trim().to_string();
        if raw.is_empty() {
            return;
        }
        // Words to search for can go to a tab of their own, when that is asked
        // for in settings. An address always stays in the tab it was typed in.
        if self.store.settings.new_tab_for_search && !self.looks_like_address(&raw) && self.tabs.len() < 32 {
            let search = self.address_to_url(&raw);
            self.new_tab(&search);
            return;
        }
        let url = self.address_to_url(&raw);

        if let Some(doc) = page::builtin_page(&url, &self.store) {
            let blocks = doc.blocks.len();
            let tab = &mut self.tabs[index];
            tab.arrive(&url, doc);
            let title = self.tabs[index].title.clone();
            self.dev.record_own_page(&url, &title, blocks);
            if add_to_history {
                self.store.add_visit(&url, &title, self.private);
            }
            return;
        }

        let request_id = self.next_request_id;
        self.next_request_id += 1;
        let tab = &mut self.tabs[index];
        tab.url = url.clone();
        tab.editable_url = url.clone();
        tab.loading = true;
        tab.request_id = request_id;
        tab.error = None;
        tab.doc = Document {
            title: "Opening…".to_string(),
            url: url.clone(),
            blocks: vec![crate::model::Block::Paragraph(vec![crate::model::Span::text(format!(
                "Opening {url} …"
            ))])],
            notice: None,
        };
        self.loader.request(self.tabs[index].id, request_id, url);
    }

    /// Whether something typed looks like an address rather than words to
    /// search for. Kept as one rule so every part agrees on it.
    pub fn looks_like_address(&self, input: &str) -> bool {
        let t = input.trim();
        if t.starts_with("bwc://") || t.starts_with("http://") || t.starts_with("https://") || t.starts_with("about:") || t == "bwc" {
            return true;
        }
        !t.contains(char::is_whitespace)
            && t.contains('.')
            && !t.starts_with('.')
            && !t.ends_with('.')
            && t.chars().all(|c| c.is_ascii_alphanumeric() || "-._/:?#%&=~+@".contains(c))
    }

    /// Decide what an address-bar entry means: an address, one of our own
    /// pages, or words to search for.
    pub fn address_to_url(&self, input: &str) -> String {
        let t = input.trim();
        if t.starts_with("bwc://") || t.starts_with("http://") || t.starts_with("https://") {
            return t.to_string();
        }
        if t.starts_with("about:") {
            let rest = t.trim_start_matches("about:");
            return format!("bwc://{}", if rest.is_empty() { "about" } else { rest });
        }
        if t == "bwc" {
            return "bwc://home".to_string();
        }
        if self.looks_like_address(t) {
            let scheme = if t.starts_with("localhost") || t.starts_with("127.0.0.1") {
                "http"
            } else {
                "https"
            };
            return format!("{scheme}://{t}");
        }
        let q = percent_encode(t);
        self.store.settings.search_url.replace("%s", &q)
    }

    fn collect_results(&mut self) {
        for loaded in self.loader.drain() {
            let Some(index) = self.tabs.iter().position(|t| t.id == loaded.tab_id) else { continue };
            if self.tabs[index].request_id != loaded.request_id {
                continue;
            }
            self.dev.record_fetch(&loaded.url, &loaded.outcome, loaded.took_ms);
            match loaded.outcome {
                crate::net::FetchOutcome::Ok { status, content_type, charset, body, final_url } => {
                    let doc = page::document_from_fetch(&final_url, &content_type, charset.as_deref(), &body, status);
                    let tab = &mut self.tabs[index];
                    tab.arrive(&final_url, doc);
                    let title = self.tabs[index].title.clone();
                    self.store.add_visit(&final_url, &title, self.private);
                }
                crate::net::FetchOutcome::Failed { url, message } => {
                    let doc = page::error_page(&url, &message, &url);
                    let tab = &mut self.tabs[index];
                    tab.arrive(&url, doc);
                    tab.error = Some(message.clone());
                    self.dev.note(devtools::Level::Error, format!("couldn't open {url}: {message}"));
                }
            }
        }
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        let ctrl = KeyboardShortcut::new(Modifiers::CTRL, Key::T);
        let ctrl_w = KeyboardShortcut::new(Modifiers::CTRL, Key::W);
        let ctrl_l = KeyboardShortcut::new(Modifiers::CTRL, Key::L);
        let ctrl_r = KeyboardShortcut::new(Modifiers::CTRL, Key::R);
        let ctrl_f = KeyboardShortcut::new(Modifiers::CTRL, Key::F);
        let ctrl_d = KeyboardShortcut::new(Modifiers::CTRL, Key::D);
        let ctrl_h = KeyboardShortcut::new(Modifiers::CTRL, Key::H);
        let ctrl_b = KeyboardShortcut::new(Modifiers::CTRL, Key::B);
        let ctrl_plus = KeyboardShortcut::new(Modifiers::CTRL, Key::Plus);
        let ctrl_minus = KeyboardShortcut::new(Modifiers::CTRL, Key::Minus);
        let ctrl_zero = KeyboardShortcut::new(Modifiers::CTRL, Key::Num0);
        let ctrl_shift_i = KeyboardShortcut::new(Modifiers::CTRL | Modifiers::SHIFT, Key::I);
        let ctrl_shift_t = KeyboardShortcut::new(Modifiers::CTRL | Modifiers::SHIFT, Key::T);
        let alt_left = KeyboardShortcut::new(Modifiers::ALT, Key::ArrowLeft);
        let alt_right = KeyboardShortcut::new(Modifiers::ALT, Key::ArrowRight);

        if ctx.input_mut(|i| i.consume_shortcut(&ctrl)) {
            let home = self.store.settings.homepage.clone();
            self.new_tab(&home);
        }
        if ctx.input_mut(|i| i.consume_shortcut(&ctrl_w)) {
            let a = self.active;
            self.close_tab(a);
        }
        if ctx.input_mut(|i| i.consume_shortcut(&ctrl_shift_t)) {
            self.reopen_closed_tab();
        }
        if ctx.input_mut(|i| i.consume_shortcut(&ctrl_l)) {
            self.focus_address = true;
        }
        if ctx.input_mut(|i| i.consume_shortcut(&ctrl_r)) {
            let url = self.active_tab().url.clone();
            if !url.starts_with("bwc://") {
                let a = self.active;
                self.navigate(a, url, false);
            }
        }
        if ctx.input_mut(|i| i.consume_shortcut(&ctrl_f)) {
            self.active_tab_mut().find.open = true;
        }
        if ctx.input_mut(|i| i.consume_shortcut(&ctrl_d)) {
            let (url, title) = {
                let t = self.active_tab();
                (t.url.clone(), t.title.clone())
            };
            self.store.toggle_bookmark(&url, &title);
        }
        if ctx.input_mut(|i| i.consume_shortcut(&ctrl_h)) {
            self.panel = if self.panel == Panel::History { Panel::None } else { Panel::History };
        }
        if ctx.input_mut(|i| i.consume_shortcut(&ctrl_b)) {
            self.panel = if self.panel == Panel::Bookmarks { Panel::None } else { Panel::Bookmarks };
        }
        if ctx.input_mut(|i| i.consume_shortcut(&alt_left)) {
            self.active_tab_mut().go_back();
        }
        if ctx.input_mut(|i| i.consume_shortcut(&alt_right)) {
            self.active_tab_mut().go_forward();
        }
        if ctx.input_mut(|i| i.consume_shortcut(&ctrl_plus)) {
            self.active_tab_mut().zoom = (self.active_tab().zoom * 1.1).min(2.5);
            self.widths.0.clear();
        }
        if ctx.input_mut(|i| i.consume_shortcut(&ctrl_minus)) {
            self.active_tab_mut().zoom = (self.active_tab().zoom / 1.1).max(0.6);
            self.widths.0.clear();
        }
        if ctx.input_mut(|i| i.consume_shortcut(&ctrl_zero)) {
            self.active_tab_mut().zoom = 1.0;
            self.widths.0.clear();
        }
        if ctx.input_mut(|i| i.consume_shortcut(&ctrl_shift_i))
            || ctx.input(|i| i.key_pressed(Key::F12))
        {
            self.dev.open = !self.dev.open;
            self.panel = if self.dev.open { Panel::Tools } else { Panel::None };
        }
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            if self.active_tab().find.open {
                self.active_tab_mut().find.open = false;
            } else if self.panel != Panel::None {
                self.panel = Panel::None;
            }
        }
    }

    fn tab_strip(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.add_space(2.0);
            let mut close: Option<usize> = None;
            let mut select: Option<usize> = None;
            let count = self.tabs.len();
            let available = ui.available_width() - 84.0;
            let tab_w = (available / (count as f32).max(1.0)).clamp(96.0, 220.0);
            for i in 0..count {
                let is_active = i == self.active;
                let title = {
                    let t = &self.tabs[i];
                    let mut label = if t.loading {
                        format!("◌ {}", short_title(&t.title))
                    } else {
                        short_title(&t.title)
                    };
                    if t.title.is_empty() {
                        label = short_url(&t.url);
                    }
                    label
                };
                let (rect, resp) = ui.allocate_exact_size(Vec2::new(tab_w, 26.0), Sense::click());
                let painter = ui.painter();
                let fill = if is_active {
                    ui.visuals().window_fill
                } else {
                    ui.visuals().panel_fill.gamma_multiply(0.92)
                };
                painter.rect_filled(rect, egui::CornerRadius::same(6), fill);
                if is_active {
                    painter.line_segment(
                        [rect.left_bottom() + Vec2::new(8.0, 0.0), rect.right_bottom() - Vec2::new(8.0, 0.0)],
                        egui::Stroke::new(2.0_f32, ui.visuals().selection.bg_fill),
                    );
                }
                painter.text(
                    rect.left_center() + Vec2::new(10.0, 0.0),
                    egui::Align2::LEFT_CENTER,
                    &title,
                    FontId::proportional(13.0),
                    ui.visuals().strong_text_color(),
                );
                // The little close box on the right of each tab.
                let x_rect = egui::Rect::from_center_size(rect.right_center() - Vec2::new(12.0, 0.0), Vec2::splat(16.0));
                let x_resp = ui.interact(x_rect, ui.id().with(("tabx", i)), Sense::click());
                ui.painter().text(
                    x_rect.center(),
                    egui::Align2::CENTER_CENTER,
                    "×",
                    FontId::proportional(13.0),
                    if x_resp.hovered() { ui.visuals().strong_text_color() } else { ui.visuals().weak_text_color() },
                );
                if x_resp.clicked() {
                    close = Some(i);
                } else if resp.clicked() {
                    select = Some(i);
                }
                if resp.middle_clicked() {
                    close = Some(i);
                }
            }
            if ui.add(egui::Button::new(RichText::new("＋").size(16.0)).min_size(Vec2::new(26.0, 26.0))).clicked() {
                let home = self.store.settings.homepage.clone();
                self.new_tab(&home);
            }
            if let Some(i) = select {
                self.active = i;
            }
            if let Some(i) = close {
                self.close_tab(i);
            }
        });
    }

    fn toolbar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            let can_back = self.active_tab().can_back();
            let can_forward = self.active_tab().can_forward();
            if ui.add_enabled(can_back, egui::Button::new("←")).on_hover_text("Back (Alt+Left)").clicked() {
                self.active_tab_mut().go_back();
            }
            if ui.add_enabled(can_forward, egui::Button::new("→")).on_hover_text("Forward (Alt+Right)").clicked() {
                self.active_tab_mut().go_forward();
            }
            if ui.button("⟳").on_hover_text("Reload (Ctrl+R)").clicked() {
                let url = self.active_tab().url.clone();
                if url.starts_with("bwc://") {
                    if let Some(doc) = page::builtin_page(&url, &self.store) {
                        self.active_tab_mut().arrive(&url, doc);
                    }
                } else {
                    let a = self.active;
                    self.navigate(a, url, false);
                }
            }
            if ui.button("⌂").on_hover_text("Opening page").clicked() {
                let home = self.store.settings.homepage.clone();
                let a = self.active;
                self.navigate(a, home, true);
            }

            let star = if self.store.is_bookmarked(&self.active_tab().url) { "★" } else { "☆" };
            if ui.button(star).on_hover_text("Keep this page (Ctrl+D)").clicked() {
                let (url, title) = {
                    let t = self.active_tab();
                    (t.url.clone(), t.title.clone())
                };
                self.store.toggle_bookmark(&url, &title);
            }

            // The address bar fills whatever space is left.
            let width = (ui.available_width() - 150.0).max(180.0);
            let mut text = self.active_tab().editable_url.clone();
            let response = ui.add_sized(
                Vec2::new(width, 26.0),
                egui::TextEdit::singleline(&mut text)
                    .hint_text("Type an address, or words to search")
                    .font(FontId::proportional(14.0)),
            );
            if response.changed() {
                self.active_tab_mut().editable_url = text.clone();
            }
            if self.focus_address {
                response.request_focus();
                self.focus_address = false;
            }
            if response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                let a = self.active;
                self.navigate(a, text.clone(), true);
            }
            if response.gained_focus() {
                self.tabs[self.active].editable_url = self.tabs[self.active].url.clone();
            }

            if ui.button("Find").on_hover_text("Find words on this page (Ctrl+F)").clicked() {
                let open = self.active_tab().find.open;
                self.active_tab_mut().find.open = !open;
            }
            let tools_label = if self.dev.open { "Tools ●" } else { "Tools" };
            if ui.button(tools_label).on_hover_text("Tools for developers (Ctrl+Shift+I)").clicked() {
                self.dev.open = !self.dev.open;
                self.panel = if self.dev.open { Panel::Tools } else { Panel::None };
            }
            let panel_label = if self.panel == Panel::Menu { "▾ Menu" } else { "▾" };
            if ui.button(panel_label).on_hover_text("Menu").clicked() {
                self.panel = if self.panel == Panel::Menu { Panel::None } else { Panel::Menu };
            }
        });
    }

    fn find_bar(&mut self, ui: &mut egui::Ui) {
        let mut match_case_current = self.active_tab().find.match_case;
        let mut close = false;
        let mut changed = false;
        let needle_before = self.active_tab().find.needle.clone();
        let mut needle = needle_before.clone();
        let (total, current) = (self.active_tab().find.total, self.active_tab().find.current);

        ui.horizontal(|ui| {
            ui.label(RichText::new("Find").small());
            let resp = ui.add_sized(Vec2::new(220.0, 22.0), egui::TextEdit::singleline(&mut needle).hint_text("words on this page"));
            if resp.changed() {
                changed = true;
            }
            if resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                if let Some(t) = self.tabs.get_mut(self.active) {
                    t.find.current = (t.find.current + 1) % t.find.total.max(1);
                    t.jump_to_match();
                }
            }
            if ui.checkbox(&mut match_case_current, "Match case").changed() {
                changed = true;
            }
            let shown = if total == 0 {
                if needle.trim().is_empty() { "—".to_string() } else { "no matches".to_string() }
            } else {
                format!("{} of {}", current + 1, total)
            };
            ui.label(RichText::new(shown).small());
            if ui.button("↑").on_hover_text("Previous match").clicked() {
                if let Some(t) = self.tabs.get_mut(self.active) {
                    if t.find.total > 0 {
                        t.find.current = if t.find.current == 0 { t.find.total - 1 } else { t.find.current - 1 };
                        t.jump_to_match();
                    }
                }
            }
            if ui.button("↓").on_hover_text("Next match").clicked() {
                if let Some(t) = self.tabs.get_mut(self.active) {
                    if t.find.total > 0 {
                        t.find.current = (t.find.current + 1) % t.find.total;
                        t.jump_to_match();
                    }
                }
            }
            if ui.button("✕").on_hover_text("Close").clicked() {
                close = true;
            }
        });

        if let Some(t) = self.tabs.get_mut(self.active) {
            if needle != needle_before || changed {
                t.find.needle = needle;
                t.find.match_case = match_case_current;
                t.refresh_find();
                t.jump_to_match();
            }
            if close {
                t.find.open = false;
            }
        }
    }

    /// The side panel with a heading that says where you are and a ✕ to leave.
    fn side_panel(&mut self, ui: &mut egui::Ui) {
        let title = match self.panel {
            Panel::Menu => "Menu",
            Panel::Bookmarks => "Everything kept",
            Panel::History => "Everything visited",
            Panel::Settings => "Settings",
            Panel::Links => "Links on this page",
            Panel::Tools => "Tools for developers",
            Panel::None => "",
        };
        let mut close = false;
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new(title).size(17.0).strong());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.add(egui::Button::new(RichText::new("✕").size(14.0)).frame(false))
                    .on_hover_text("Close this panel (Esc)")
                    .clicked()
                {
                    close = true;
                }
            });
        });
        ui.add_space(2.0);
        ui.separator();
        ui.add_space(4.0);
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            self.side_panel_body(ui);
        });
        if close {
            self.panel = Panel::None;
            self.dev.open = false;
        }
    }

    /// A small heading with a line under it, so the settings read as groups.
    fn group(&self, ui: &mut egui::Ui, title: &str) {
        ui.add_space(6.0);
        ui.label(RichText::new(title).size(13.0).strong());
        ui.add_space(1.0);
        ui.separator();
        ui.add_space(3.0);
    }

    fn side_panel_body(&mut self, ui: &mut egui::Ui) {
        match self.panel {
            Panel::Menu => {
                let items: [(&str, &str, MenuItem); 16] = [
                    ("New tab", "Ctrl+T", MenuItem::NewTab),
                    ("Open the last closed tab", "Ctrl+Shift+T", MenuItem::Reopen),
                    ("New private window", "its own window", MenuItem::PrivateHint),
                    ("__", "", MenuItem::Nothing),
                    ("Everything kept", "Ctrl+B", MenuItem::Kept),
                    ("Everything visited", "Ctrl+H", MenuItem::Visited),
                    ("Find on this page", "Ctrl+F", MenuItem::Find),
                    ("Links on this page", "", MenuItem::Links),
                    ("__", "", MenuItem::Nothing),
                    ("Settings and account", "", MenuItem::Settings),
                    ("Tools for developers", "Ctrl+Shift+I", MenuItem::Tools),
                    ("What this program is", "", MenuItem::About),
                    ("Keyboard shortcuts", "", MenuItem::Help),
                    ("__", "", MenuItem::Nothing),
                    ("Make the text bigger", "Ctrl+Plus", MenuItem::Bigger),
                    ("Make the text smaller", "Ctrl+Minus", MenuItem::Smaller),
                ];
                for (label, key, what) in items {
                    if label == "__" {
                        ui.add_space(4.0);
                        ui.separator();
                        ui.add_space(2.0);
                        continue;
                    }
                    let button = egui::Button::new(label).min_size(Vec2::new(ui.available_width(), 24.0));
                    // The private window is a separate program, so the row says
                    // so plainly instead of pretending to open one.
                    let clicked = ui.add_enabled(what != MenuItem::PrivateHint, button).clicked();
                    if clicked {
                        match what {
                            MenuItem::NewTab => {
                                let home = self.store.settings.homepage.clone();
                                self.new_tab(&home);
                                self.panel = Panel::None;
                            }
                            MenuItem::Reopen => {
                                self.reopen_closed_tab();
                                self.panel = Panel::None;
                            }
                            MenuItem::Kept => self.panel = Panel::Bookmarks,
                            MenuItem::Visited => self.panel = Panel::History,
                            MenuItem::Find => {
                                self.active_tab_mut().find.open = true;
                                self.panel = Panel::None;
                            }
                            MenuItem::Links => self.panel = Panel::Links,
                            MenuItem::Settings => self.panel = Panel::Settings,
                            MenuItem::Tools => {
                                self.dev.open = true;
                                self.panel = Panel::Tools;
                            }
                            MenuItem::About => {
                                let a = self.active;
                                self.navigate(a, "bwc://about".to_string(), true);
                                self.panel = Panel::None;
                            }
                            MenuItem::Help => {
                                let a = self.active;
                                self.navigate(a, "bwc://help".to_string(), true);
                                self.panel = Panel::None;
                            }
                            MenuItem::Bigger => {
                                self.active_tab_mut().zoom = (self.active_tab().zoom * 1.1).min(2.5);
                                self.panel = Panel::None;
                            }
                            MenuItem::Smaller => {
                                self.active_tab_mut().zoom = (self.active_tab().zoom / 1.1).max(0.6);
                                self.panel = Panel::None;
                            }
                            MenuItem::PrivateHint | MenuItem::Nothing => {}
                        }
                    }
                    if !key.is_empty() {
                        ui.label(RichText::new(format!("   {key}")).small().weak());
                    }
                }
            }
            Panel::Bookmarks => {
                let rows: Vec<_> = self.store.bookmarks.iter().cloned().collect();
                if rows.is_empty() {
                    ui.label("Nothing kept yet.");
                }
                let mut open: Option<String> = None;
                let mut remove: Option<String> = None;
                for b in rows {
                    ui.horizontal(|ui| {
                        if ui.button("✕").on_hover_text("Stop keeping").clicked() {
                            remove = Some(b.url.clone());
                        }
                        let label = if b.title.is_empty() { b.url.clone() } else { b.title.clone() };
                        if ui.link(label).on_hover_text(b.url.clone()).clicked() {
                            open = Some(b.url.clone());
                        }
                    });
                }
                if let Some(url) = remove {
                    self.store.remove_bookmark(&url);
                }
                if let Some(url) = open {
                    let a = self.active;
                    self.navigate(a, url, true);
                }
            }
            Panel::History => {
                if ui.button("Forget everything").clicked() {
                    self.store.clear_history();
                }
                ui.add_space(4.0);
                let rows: Vec<_> = self.store.history.iter().filter(|h| !h.private).take(80).cloned().collect();
                if rows.is_empty() {
                    ui.label("No pages visited yet.");
                }
                let mut open: Option<String> = None;
                for h in rows {
                    let title = if h.title.is_empty() { short_url(&h.url) } else { h.title.clone() };
                    if ui.link(title).on_hover_text(h.url.clone()).clicked() {
                        open = Some(h.url.clone());
                    }
                }
                if let Some(url) = open {
                    let a = self.active;
                    self.navigate(a, url, true);
                }
            }
            Panel::Settings => {
                // A row of category buttons, the way a settings window groups
                // its pages. Only one group is on show at a time.
                ui.horizontal_wrapped(|ui| {
                    for tab in [SettingsTab::General, SettingsTab::Search, SettingsTab::Account, SettingsTab::Privacy] {
                        let on = self.settings_tab == tab;
                        if ui.selectable_label(on, tab.title()).clicked() {
                            self.settings_tab = tab;
                        }
                    }
                });
                ui.add_space(2.0);
                ui.separator();
                ui.add_space(4.0);

                match self.settings_tab {
                    SettingsTab::General => {
                        self.group(ui, "When a new tab opens");
                        ui.label(RichText::new("Opening page").small());
                        ui.add(egui::TextEdit::singleline(&mut self.settings_draft.homepage).desired_width(f32::INFINITY));
                        ui.label(RichText::new("One of bwc://home, bwc://help, bwc://about, or any address.").small().weak());
                        ui.add_space(4.0);
                        ui.label(RichText::new(format!("Pages per tab for Back: {SESSION_HISTORY_LIMIT}")).small());
                        ui.label(RichText::new("A tab remembers this many pages it has shown.").small().weak());
                    }
                    SettingsTab::Search => {
                        self.group(ui, "Where typed words are searched");
                        ui.label(RichText::new("Search address (%s is the words)").small());
                        ui.add(egui::TextEdit::singleline(&mut self.settings_draft.search_url).desired_width(f32::INFINITY));
                        ui.add_space(4.0);
                        ui.checkbox(&mut self.settings_draft.match_case_default, "Find matches case by default");
                        ui.checkbox(&mut self.settings_draft.search_in_new_tab, "Search in a new tab");
                    }
                    SettingsTab::Account => {
                        self.group(ui, "Your account");
                        ui.label(RichText::new(
                            "Just a name for this profile. It stays on this computer; nothing is sent anywhere.",
                        ).small().weak());
                        ui.add_space(3.0);
                        ui.label(RichText::new("Your name").small());
                        ui.add(egui::TextEdit::singleline(&mut self.settings_draft.account_name)
                            .hint_text("for example: Sam")
                            .desired_width(f32::INFINITY));
                        let shown = if self.store.settings.account_name.trim().is_empty() {
                            "no name yet".to_string()
                        } else {
                            self.store.settings.account_name.clone()
                        };
                        ui.label(RichText::new(format!("Saved name: {shown}")).small());
                        if ui.add(egui::Button::new("Save name").min_size(Vec2::new(ui.available_width(), 24.0))).clicked() {
                            self.store.settings.account_name = self.settings_draft.account_name.trim().to_string();
                            self.store.save_settings();
                            self.status = "Your name is saved on this computer.".to_string();
                        }
                        ui.add_space(6.0);
                        self.group(ui, "What an account here does and doesn't do");
                        ui.label(RichText::new(
                            "A real account you could sign in to - one that carries your kept pages to another computer - is not built. That needs a server, a password form over HTTPS, and a record per person.",
                        ).small().weak());
                    }
                    SettingsTab::Privacy => {
                        self.group(ui, "What is remembered");
                        ui.label(RichText::new("Visits remembered").small());
                        ui.add(egui::TextEdit::singleline(&mut self.settings_draft.history_limit).desired_width(90.0));
                        ui.add_space(2.0);
                        if ui.add(egui::Button::new("Forget this profile's visits").min_size(Vec2::new(ui.available_width(), 24.0))).clicked() {
                            self.store.clear_history();
                            self.status = "The list of pages visited is gone.".to_string();
                        }
                        ui.label(RichText::new(format!("Pages visited now: {}", self.store.history.len())).small().weak());
                        ui.add_space(6.0);
                        self.group(ui, "This run");
                        ui.label(RichText::new(format!("Private window: {}", if self.private { "yes" } else { "no" })).small());
                        ui.label(RichText::new(format!("Pages kept: {}", self.store.bookmarks.len())).small());
                        ui.label(RichText::new("A private window keeps nothing on disk at all.").small().weak());
                    }
                }

                ui.add_space(10.0);
                if ui.add(egui::Button::new("Save settings").min_size(Vec2::new(ui.available_width(), 26.0))).clicked() {
                    self.store.settings.homepage = self.settings_draft.homepage.trim().to_string();
                    self.store.settings.search_url = self.settings_draft.search_url.trim().to_string();
                    if let Ok(n) = self.settings_draft.history_limit.trim().parse::<usize>() {
                        self.store.settings.history_limit = n.clamp(10, 100_000);
                    }
                    self.store.settings.match_case_default = self.settings_draft.match_case_default;
                    self.store.settings.new_tab_for_search = self.settings_draft.search_in_new_tab;
                    self.store.settings.account_name = self.settings_draft.account_name.trim().to_string();
                    self.store.save_settings();
                    self.status = "Settings saved.".to_string();
                }
                ui.add_space(4.0);
                ui.label(RichText::new("Uses our own code; its own pages open without the internet.").small().weak());
            }
            Panel::Tools => {
                let dark = ui.visuals().dark_mode;
                devtools::draw(ui, &mut self.dev, &mut self.widths, dark);
            }
            Panel::Links => {
                let links = self.active_tab().doc.links();
                if links.is_empty() {
                    ui.label("This page has no links.");
                }
                let mut open: Option<String> = None;
                for (text, url) in links {
                    if ui.link(short_title(&text)).on_hover_text(url.clone()).clicked() {
                        open = Some(url.clone());
                    }
                }
                if let Some(url) = open {
                    let a = self.active;
                    self.navigate(a, url, true);
                }
            }
            Panel::None => {}
        }
    }

    /// Draw the page area and act on link clicks.
    fn page_area(&mut self, ui: &mut egui::Ui) {
        let dark = ui.visuals().dark_mode;
        let mut style = DocStyle::new(dark);
        let zoom = self.active_tab().zoom;
        style.base_size *= zoom;
        let (needle, match_case, jump_block, wanted) = {
            let t = self.active_tab();
            let needle = if t.find.open { t.find.needle.clone() } else { String::new() };
            let wanted = t.scroll_to;
            let block = if t.find.open && !t.find.needle.trim().is_empty() && t.find.total > 0 {
                t.doc.block_of_match(&t.find.needle, t.find.current, t.find.match_case)
            } else {
                None
            };
            (needle, t.find.match_case, block, wanted)
        };
        let target = jump_block.map(ScrollTarget::Block);

        let mut clicked: Option<String> = None;
        let mut clicked_new: Option<String> = None;
        let mut scroll_area = egui::ScrollArea::vertical().auto_shrink([false, false]);
        // A page the tab has just been told to show starts where it was left.
        if let (Some(ScrollTarget::Block(_)), Some(y)) = (target, wanted) {
            scroll_area = scroll_area.vertical_scroll_offset(y);
        }
        let mut shown_at = 0.0f32;
        let pad_top = 18.0;
        scroll_area.show(ui, |ui| {
            ui.add_space(pad_top);
            let doc = self.active_tab().doc.clone();
            let outcome = ui_doc::draw(ui, &doc, &style, &mut self.widths, &needle, match_case, target);
            if let Some(link) = outcome.clicked_link {
                clicked = Some(link);
            }
            if let Some(link) = outcome.clicked_link_new_tab {
                clicked_new = Some(link);
            }
            ui.add_space(40.0);
            // Where the reading starts now: the top of the area, less whatever
            // has been scrolled away.
            shown_at = (ui.min_rect().top() + pad_top - ui.clip_rect().top()).max(0.0);
        });
        self.tabs[self.active].remember_scroll(shown_at);
        // The tab has now shown this page; the request is used up.
        self.tabs[self.active].scroll_to = None;
        if let Some(link) = clicked_new {
            self.new_tab(&link);
            self.panel = Panel::None;
        }
        if let Some(link) = clicked {
            let a = self.active;
            self.navigate(a, link, true);
        }
    }

    fn status_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            let t = self.active_tab();
            let state = if t.loading {
                format!("Opening {} …", short_url(&t.url))
            } else if let Some(err) = &t.error {
                format!("Couldn't open: {err}")
            } else {
                let count = t.doc.blocks.len();
                let mode = if self.private { "Private window" } else { "Reading" };
                if count == 0 {
                    format!("{mode} · an empty page")
                } else {
                    format!("{mode} · {count} parts")
                }
            };
            ui.label(RichText::new(state).small().weak());
            if !self.status.is_empty() {
                ui.separator();
                ui.label(RichText::new(self.status.clone()).small().weak());
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(RichText::new(short_url(&self.active_tab().url)).small().weak());
            });
        });
    }
}

fn short_title(title: &str) -> String {
    let t = title.trim();
    if t.chars().count() <= 26 {
        t.to_string()
    } else {
        let cut: String = t.chars().take(24).collect();
        format!("{cut}…")
    }
}

fn short_url(url: &str) -> String {
    let u = url.trim_start_matches("https://").trim_start_matches("http://").trim_start_matches("bwc://");
    let u = u.trim_end_matches('/');
    if u.chars().count() <= 44 {
        u.to_string()
    } else {
        let cut: String = u.chars().take(42).collect();
        format!("{cut}…")
    }
}

fn placeholder(url: &str) -> Document {
    Document {
        title: url.to_string(),
        url: url.to_string(),
        blocks: vec![crate::model::Block::Paragraph(vec![crate::model::Span::text(format!(
            "Opening {url} …"
        ))])],
        notice: None,
    }
}

pub fn percent_encode(text: &str) -> String {
    let mut out = String::new();
    for b in text.as_bytes() {
        match *b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => out.push(*b as char),
            b' ' => out.push('+'),
            other => out.push_str(&format!("%{other:02X}")),
        }
    }
    out
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.collect_results();
        self.handle_shortcuts(ctx);

        // A page that is still opening keeps the program asking for repaints,
        // and a still picture needs them too.
        if self.tabs.iter().any(|t| t.loading) || self.screenshot.is_some() {
            ctx.request_repaint();
        }

        egui::TopBottomPanel::top("chrome")
            .frame(
                egui::Frame::NONE
                    .fill(if self.private { Color32::from_rgb(0x2A, 0x27, 0x33) } else { Color32::from_rgb(0xF2, 0xF3, 0xF5) })
                    .inner_margin(egui::Margin::symmetric(8, 6)),
            )
            .show(ctx, |ui| {
                self.tab_strip(ui);
                ui.add_space(4.0);
                self.toolbar(ui);
                if self.active_tab().find.open {
                    ui.add_space(2.0);
                    self.find_bar(ui);
                }
            });

        egui::TopBottomPanel::bottom("status")
            .frame(
                egui::Frame::NONE
                    .fill(if self.private { Color32::from_rgb(0x2A, 0x27, 0x33) } else { Color32::from_rgb(0xF2, 0xF3, 0xF5) })
                    .inner_margin(egui::Margin::symmetric(10, 4)),
            )
            .show(ctx, |ui| {
                self.status_bar(ui);
            });

        if self.panel != Panel::None {
            egui::SidePanel::left("panel").resizable(true).default_width(250.0).show(ctx, |ui| {
                self.side_panel(ui);
            });
        }

        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(if self.private {
                Color32::from_rgb(0x1E, 0x1C, 0x24)
            } else {
                Color32::WHITE
            }))
            .show(ctx, |ui| {
                self.page_area(ui);
            });

        self.frames_drawn += 1;

        // The still-picture mode: draw a while, save the window, then quit.
        if let Some(job) = &mut self.screenshot {
            if job.requested {
                job.waited += 1;
                let picture = ctx.input(|i| {
                    i.events.iter().find_map(|e| match e {
                        egui::Event::Screenshot { image, .. } => Some(std::sync::Arc::clone(image)),
                        _ => None,
                    })
                });
                if let Some(image) = picture {
                    save_picture(&job.path, &image);
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                } else if job.waited > 600 {
                    // Never hang: if the picture never arrives, say so and leave.
                    eprintln!("no picture came back from the window; nothing was saved");
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                } else {
                    ctx.request_repaint();
                }
            } else {
                job.frames_left = job.frames_left.saturating_sub(1);
                if job.frames_left == 0 {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::default()));
                    job.requested = true;
                    println!("saving the window's picture to {}", job.path.display());
                }
                ctx.request_repaint();
            }
        }
    }
}

fn save_picture(path: &std::path::Path, image: &egui::ColorImage) {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            let _ = std::fs::create_dir_all(parent);
        }
    }
    let (w, h) = (image.size[0], image.size[1]);
    let mut buffer: Vec<u8> = Vec::with_capacity((w * h * 4) as usize);
    for pixel in &image.pixels {
        buffer.extend_from_slice(&[pixel.r(), pixel.g(), pixel.b(), pixel.a()]);
    }
    match image::RgbaImage::from_raw(w as u32, h as u32, buffer) {
        Some(rgba) => {
            if let Err(e) = rgba.save(path) {
                eprintln!("couldn't write {}: {e}", path.display());
            }
        }
        None => eprintln!("the window's picture had an unexpected size"),
    }
}
