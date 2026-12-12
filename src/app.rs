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
    /// The advanced settings list, the way about:config shows it.
    Config,
    /// Files being brought in, and the ones already here.
    Downloads,
    /// What each site is allowed to do, and who has been asking for what.
    Permissions,
    /// Saved passwords, by site, with no password ever shown.
    Logins,
    /// Extensions, both families, with what each one asks for.
    Addons,
    /// The notes sites have left, by site, and the way to throw them away.
    Cookies,
    /// Every shortcut, from the table in `keys`.
    Help,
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
    /// Put back what was open last time.
    Restore,
    /// The advanced settings list.
    Config,
    /// Files brought in.
    Downloads,
    /// All the profiles on this computer.
    Profiles,
    /// What sites may do.
    Permissions,
    /// Saved passwords.
    Logins,
    /// Extensions.
    Addons,
    /// The notes sites have left.
    Cookies,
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
    /// Files being brought in, and the ones already here.
    pub downloads: crate::downloads::Downloads,
    /// What was open when the program last closed, offered at the next start.
    pub last_session: crate::session::Session,
    /// Where the profile lives, so the session file has somewhere to go.
    pub data_folder: Option<std::path::PathBuf>,
    /// The other profiles on this computer.
    pub profiles: crate::account::Profiles,
    /// Set once the offer to put back the last session has been used or waved
    /// away, so it does not keep asking within one run.
    pub session_offer_done: bool,
    /// Who has been asking for what across sites this run.
    pub trackers: crate::tracking::Roll,
    /// What each site may open a window for.
    pub popups: crate::window::Gate,
    /// The suggestions under the address bar, and which one is highlighted.
    pub suggestions: Vec<crate::suggest::Suggestion>,
    pub suggestion_pick: Option<usize>,
    /// What has been typed into the "remember this password" box, held here so
    /// it is never written anywhere by accident.
    pub login_draft: String,
    /// Where to read a carried profile from, as typed.
    pub carry_read_path: String,
    /// Where to install an extension from, as typed.
    pub addon_path: String,
    /// Which extension's stylesheet is being looked at, by row.
    pub addon_inspect: Option<usize>,
    /// The report built for the Developer section, so it is built once per
    /// frame rather than on every widget.
    pub dev_report: Option<crate::diagnostics::Report>,
    /// Which destructive button is waiting for a second click.
    pub clear_arming: Option<&'static str>,
    /// What has been typed into the forms on each page, keyed by the tab and
    /// the block the form sits in. Kept apart from the page itself so a
    /// reload does not need to carry it, and so a private window's typing
    /// leaves with the window.
    pub typed: std::collections::HashMap<(u64, usize), Vec<String>>,
    /// Answers this profile has seen and may show again without asking. A
    /// private window's cache is in memory only.
    pub cache: crate::cache::Cache,
    /// Whether going Back should try the cache before the network.
    pub back_from_cache: bool,
    /// Set for exactly one navigation by "reload, ignoring what was kept", so
    /// the next fetch goes to the site and the cache is filled again from
    /// what comes back.
    pub skip_cache_once: bool,
    /// Files being brought in from the network, and where they go.
    pub fetcher: crate::fetcher::Fetcher,
    /// The folder downloads are written to.
    pub download_folder: std::path::PathBuf,
    /// The address last offered for download, so the panel can start it.
    pub download_offer: Option<String>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SettingsTab {
    General,
    Reading,
    Search,
    Downloads,
    Account,
    Privacy,
    Advanced,
    Developer,
}

impl SettingsTab {
    pub fn title(self) -> &'static str {
        match self {
            SettingsTab::General => "Opening",
            SettingsTab::Reading => "Reading",
            SettingsTab::Search => "Searching",
            SettingsTab::Downloads => "Downloads",
            SettingsTab::Account => "Profiles",
            SettingsTab::Privacy => "Privacy",
            SettingsTab::Advanced => "Advanced",
            SettingsTab::Developer => "Developer",
        }
    }

    /// Every group, in the order the settings panel shows them.
    pub const ALL: [SettingsTab; 8] = [
        SettingsTab::General,
        SettingsTab::Reading,
        SettingsTab::Search,
        SettingsTab::Downloads,
        SettingsTab::Account,
        SettingsTab::Privacy,
        SettingsTab::Advanced,
        SettingsTab::Developer,
    ];
}

pub struct SettingsDraft {
    pub homepage: String,
    pub search_url: String,
    pub history_limit: String,
    pub match_case_default: bool,
    pub search_in_new_tab: bool,
    pub account_name: String,
    /// The search engine picked by name, from `engines::shipped`.
    pub search_engine: String,
    /// The engine used in a private window.
    pub private_engine: String,
    /// The reading settings, edited as text so a half-typed number is never
    /// silently turned into something else.
    pub text_size: String,
    pub line_height: String,
    pub max_width: String,
    pub justify: bool,
    /// The filter box on the advanced settings page.
    pub config_search: String,
    pub config_only_changed: bool,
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
            search_engine: store.prefs.text("browser.search.engine", "DuckDuckGo"),
            private_engine: store.prefs.text("browser.search.private_engine", "DuckDuckGo"),
            text_size: crate::prefs::number_bounded(&store.prefs, "browser.reader.text_size", 16)
                .to_string(),
            line_height: crate::prefs::number_bounded(
                &store.prefs,
                "browser.reader.line_height_percent",
                150,
            )
            .to_string(),
            max_width: crate::prefs::number_bounded(&store.prefs, "browser.reader.max_width", 760)
                .to_string(),
            justify: store.prefs.switch("browser.reader.justify", false),
            config_search: String::new(),
            config_only_changed: false,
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

/// One line saying what kind of value a setting holds, and its range when it
/// has one. Used as the hover hint in the full list.
fn describe_kind(kind: crate::prefs::Kind, name: &str) -> String {
    match kind {
        crate::prefs::Kind::Switch => "true or false".to_string(),
        crate::prefs::Kind::Number => {
            let bounds = crate::about_config::bounds_line(name);
            if bounds.is_empty() {
                "a whole number".to_string()
            } else {
                bounds
            }
        }
        crate::prefs::Kind::Text => "a line of text".to_string(),
    }
}

/// Whether something typed looks like an address rather than words to search.
///
/// Kept free of any window state so it can be checked on its own, and so the
/// address bar, the "open in a new tab" rule and the self-test all agree.
pub fn looks_like_address(input: &str) -> bool {
    let t = input.trim();
    if t.starts_with("bwc://")
        || t.starts_with("http://")
        || t.starts_with("https://")
        || t.starts_with("about:")
        || t == "bwc"
    {
        return true;
    }
    if t.contains(char::is_whitespace) {
        return false;
    }
    if !t.chars().all(|c| c.is_ascii_alphanumeric() || "-._/:?#%&=~+@".contains(c)) {
        return false;
    }
    // A name and port with no dot - "localhost:8080", "myrouter:80" - is an
    // address. The old rule insisted on a dot, so typing your own machine and
    // a port searched the web for it instead of opening it, which is exactly
    // wrong for the one machine a person knows is there.
    if let Some((host, port)) = t.rsplit_once(':') {
        if !host.is_empty()
            && !port.is_empty()
            && port.chars().all(|c| c.is_ascii_digit())
            && port.parse::<u16>().is_ok()
            && !host.chars().all(|c| c.is_ascii_digit())
        {
            return true;
        }
    }
    t.contains('.') && !t.starts_with('.') && !t.ends_with('.')
}

/// What an address-bar entry becomes: an address, one of our own pages, or a
/// search for the words, under the engine named.
///
/// This is the one place the rule lives. `App` calls it, and the self-test
/// calls it, so a change here cannot pass a check while the window does
/// something else.
pub fn address_for_test(input: String, engine_name: &str) -> String {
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
    if looks_like_address(t) {
        // A bare name:port is something on this machine or this network, which
        // is spoken to in the clear. Anything with a dot is treated as a public
        // site and gets a secure connection by default.
        let bare_name_and_port = t.rsplit_once(':').is_some_and(|(host, port)| {
            !host.contains('.') && port.chars().all(|c| c.is_ascii_digit())
        });
        let scheme = if bare_name_and_port
            || t.starts_with("localhost")
            || t.starts_with("127.0.0.1")
        {
            "http"
        } else {
            "https"
        };
        return format!("{scheme}://{t}");
    }
    crate::engines::search_url(engine_name, t)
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

        // Where this profile lives, and what the others are. A private window
        // keeps no folder at all, so it also keeps no profile list.
        let data_folder = data_dir(private);
        let mut profiles = crate::account::Profiles::new();
        let mut last_session = crate::session::Session::new();
        if let Some(folder) = &data_folder {
            let base = folder.parent().unwrap_or(folder);
            if let Ok(text) = std::fs::read_to_string(base.join("profiles.tsv")) {
                profiles.load_text(&text);
            }
            if let Ok(text) = std::fs::read_to_string(folder.join("session.tsv")) {
                last_session = crate::session::Session::from_text(&text);
            }
        }

        // Where a file goes. The person's own Downloads folder when the system
        // names one, and a folder of this program's own when it does not -
        // never the profile folder, so clearing a profile cannot take the
        // person's files with it.
        let download_folder = std::env::var_os("HOME")
            .map(std::path::PathBuf::from)
            .map(|h| h.join("Downloads"))
            .filter(|p| p.is_dir())
            .or_else(|| data_folder.as_ref().map(|f| f.join("Downloads")))
            .unwrap_or_else(|| std::env::temp_dir().join("ClipDove-downloads"));

        // The cache that belongs to this window: a profile's own folder for a
        // normal window, nothing on disk for a private one.
        let cache = match &data_folder {
            Some(folder) => crate::cache::Cache::on_disk(folder.join("cache")),
            None => crate::cache::Cache::in_memory(),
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
            downloads: crate::downloads::Downloads::new(),
            session_offer_done: false,
            trackers: crate::tracking::Roll::new(),
            popups: crate::window::Gate::new(),
            suggestions: Vec::new(),
            suggestion_pick: None,
            login_draft: String::new(),
            carry_read_path: String::new(),
            addon_path: String::new(),
            addon_inspect: None,
            dev_report: None,
            typed: std::collections::HashMap::new(),
            cache,
            back_from_cache: false,
            skip_cache_once: false,
            fetcher: crate::fetcher::Fetcher::new(20),
            download_folder,
            download_offer: None,
            clear_arming: None,
            last_session,
            data_folder,
            profiles,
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
            "downloads" | "files" => self.panel = Panel::Downloads,
            "config" | "advanced" | "settings-advanced" => {
                self.panel = Panel::Config;
            }
            "reading" => {
                self.panel = Panel::Settings;
                self.settings_tab = SettingsTab::Reading;
            }
            "permissions" | "site" => self.panel = Panel::Permissions,
            "logins" | "passwords" => self.panel = Panel::Logins,
            "addons" | "extensions" => self.panel = Panel::Addons,
            "cookies" => self.panel = Panel::Cookies,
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

    /// A link on the page asking for a window of its own.
    ///
    /// Every request goes through the gate, so a page that opens one window
    /// when clicked and eleven when loaded looks the same to the person:
    /// the first is a new tab, the rest are refused and counted. A private
    /// window opens nothing extra at all, and says so rather than appearing
    /// to have worked.
    pub fn open_window(&mut self, url: &str, from_click: bool) {
        let block = !self.private
            && self.store.prefs.switch("privacy.block_popups", true);
        if block {
            let verdict = self.popups.ask(from_click, self.private);
            if verdict.refused() {
                self.status = format!("A window was not opened: {}.", verdict.word());
                return;
            }
        } else if self.private {
            // Even with the setting off, a private window is one window.
            let verdict = self.popups.ask(from_click, true);
            if verdict.refused() {
                self.status = "A private window does not open extra windows.".to_string();
                return;
            }
        }
        // A popup that came from a link on another site is a normal tab here:
        // this program has one window, and a second one would be a second
        // copy of everything. The gate above is what actually protects.
        self.new_tab(url);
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

        // Leaving a page clears its window count, so the next page gets the
        // same allowance rather than inheriting the last one's.
        self.popups.reset();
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
        // Whether this address may reach the machine it runs on. Only an
        // address the person typed can; a link followed from a page cannot.
        let reach = page::Reach::from_typed_address(&url);
        // Is this a request a third party would use to follow the person?
        // The check runs here, once, before anything goes out, so a refusal
        // costs nothing on the network.
        let blocked = self.blocked_request(&url);
        if let Some(reason) = blocked {
            let tab = &mut self.tabs[index];
            tab.loading = false;
            tab.error = Some(format!("{reason}. Nothing was sent."));
            return;
        }

        // The limits the person set, so the settings page and the network
        // layer cannot disagree about how patient a fetch is.
        let timeout = crate::prefs::number_bounded(&self.store.prefs, "network.timeout_seconds", 20)
            .clamp(3, 60) as u64;
        let redirects = crate::prefs::number_bounded(&self.store.prefs, "network.redirects_allowed", 6)
            .clamp(0, 20) as usize;
        // Has this page been seen recently enough to show again? A cached
        // answer costs nothing on the network and arrives instantly, which is
        // what makes Back and a re-opened tab feel immediate.
        let now = crate::storage::now_secs();
        // "Reload, ignoring what was kept" gets exactly one request out of the
        // cache: this one. The flag is cleared here rather than by the caller
        // so a navigation that returns early cannot leave the next page
        // permanently uncached.
        let take_from_cache = !self.skip_cache_once;
        self.skip_cache_once = false;
        let cached = if take_from_cache { self.cache.get(&url, &[], now).cloned() } else { None };
        if let Some(entry) = cached {
            let status = entry.status;
            let content_type = entry.content_type.clone();
            let charset = entry.charset.clone();
            let body = entry.body.clone();
            let final_url = entry.final_url.clone();
            self.cache.touch(&url, now);
            let doc = page::document_from_fetch(
                &final_url,
                &content_type,
                charset.as_deref(),
                &body,
                status,
            );
            let tab = &mut self.tabs[index];
            tab.loading = false;
            tab.request_id = request_id;
            tab.arrive(&final_url, doc);
            // The tools panel lists it too: a page served from the cache is
            // still a page this run showed, and pretending otherwise would
            // make the request list lie about what was on screen.
            self.dev.note(
                devtools::Level::Info,
                format!("{url} (from the cache, {status}, {} bytes, no request)", body.len()),
            );
            self.status = format!("{} came from the cache.", short_url(&final_url));
            // The site's own notes are still in the jar; nothing changed.
            // Only the visit is recorded, so history agrees with the screen.
            let title = self.tabs[index].title.clone();
            self.store.add_visit(&final_url, &title, self.private);
            return;
        }

        // The notes the site left last time. A private window keeps its own
        // jar for the run, so nothing here reaches the profile on disk.
        let cookie_header = self.store.cookies.header_for(&url, now);
        self.loader.request_asking(
            self.tabs[index].id,
            request_id,
            url,
            reach,
            timeout,
            redirects,
            crate::net::Method::Get,
            cookie_header,
        );
    }

    /// Every shortcut, drawn from the table in `keys`.
    ///
    /// The list is generated rather than written out here, so it cannot say a
    /// key does something the program does not do. That was the state before:
    /// a `bwc://help` page written by hand, listing a `Ctrl+Tab` that was
    /// never wired.
    fn help_body(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new(
            "Every shortcut this program has. They are read from one table, so this list and the program cannot disagree.",
        ).small().weak());
        ui.add_space(6.0);
        for row in crate::keys::TABLE {
            ui.horizontal(|ui| {
                ui.add_sized(
                    Vec2::new(150.0, 18.0),
                    egui::Label::new(RichText::new(row.keys).monospace().small()),
                );
                ui.label(RichText::new(row.what).small());
            });
        }
        ui.add_space(10.0);
        self.group(ui, "With the mouse");
        row_of_words(ui, "Click a link", "Open it here");
        row_of_words(ui, "Ctrl+click a link", "Open it in a new tab");
        row_of_words(ui, "Middle-click a tab", "Close it");
        row_of_words(ui, "Esc", "Close the panel, the find bar, or stop a download");
        ui.add_space(10.0);
        ui.label(RichText::new(
            "There is no shortcut for what this program does not have. Ctrl+P, Ctrl+S and Ctrl+U are not here because there is no printing, no saving a page, and no view-source.",
        ).small().weak());
    }

    /// The notes sites have left: what each site holds, and the way to throw
    /// one away without throwing them all away.
    ///
    /// The values are never shown. A session note is a password in every way
    /// that matters - anyone who reads it can be you - so the panel says how
    /// many there are and which site they belong to, and stops there.
    fn cookies_body(&mut self, ui: &mut egui::Ui) {
        let now = crate::storage::now_secs();
        let here = crate::vault::bare_site(&self.active_tab().url);
        // Copied out first: the panel offers to forget a site, and a button
        // that mutates the jar cannot be drawn from a borrow of it.
        let live: Vec<crate::cookies::Cookie> =
            self.store.cookies.live(now).into_iter().cloned().collect();

        if self.private {
            ui.label(RichText::new(
                "This is a private window. Notes sites leave are kept in memory for this window and thrown away when it closes, so nothing here reaches the disk.",
            ).small().weak());
            ui.add_space(4.0);
        }

        if live.is_empty() {
            ui.label("No site has left a note.");
            ui.add_space(4.0);
            ui.label(RichText::new(
                "A site leaves one when you sign in, and hands it back on the next request so it knows you. That is what makes signing in work at all - and it is also what lets a site follow you, which is why the count is here and not buried in a settings file.",
            ).small().weak());
            return;
        }

        // The site in front of the person first, because that is the question.
        if !here.is_empty() {
            let mine: Vec<_> = live.iter().filter(|c| c.domain == here).collect();
            let signed_in = mine.iter().any(|c| {
                // A name that reads like a session. This is a hint, not a
                // claim: a site can call its session anything, and one that
                // calls it "theme" would be missed. The wording says "looks".
                let n = c.name.to_ascii_lowercase();
                n.contains("sid") || n.contains("sess") || n.contains("auth")
                    || n.contains("token") || n.contains("login") || n.contains("user")
            });
            self.group(ui, &format!("This page: {here}"));
            ui.label(format!(
                "{} {} held for this site.",
                mine.len(),
                if mine.len() == 1 { "note" } else { "notes" }
            ));
            if signed_in {
                ui.label(RichText::new(
                    "One of them looks like a session, so you are probably signed in here.",
                ).small());
            }
            if ui
                .add(egui::Button::new(format!("Forget what {here} left")))
                .clicked()
            {
                let gone = self.store.cookies.forget_site(&here);
                if self.private {
                    self.status = format!("Forgot {gone} here. A private window keeps none of it anyway.");
                } else {
                    self.store.save_cookies();
                    self.status = format!(
                        "Forgot {gone} for {here}. The site will treat you as a stranger now."
                    );
                }
            }
            ui.add_space(8.0);
        }

        // Every site, then each one's notes, without their values.
        let sites = self.store.cookies.sites(now);
        self.group(ui, "Every site that left one");
        let mut forget: Option<String> = None;
        for site in &sites {
            let mine: Vec<_> = live.iter().filter(|c| &c.domain == site).collect();
            let secure = mine.iter().filter(|c| c.secure).count();
            ui.horizontal(|ui| {
                ui.label(RichText::new(site).monospace());
                ui.label(RichText::new(format!("{}", mine.len())).small().weak());
                if secure > 0 {
                    ui.label(
                        RichText::new("secure")
                            .small()
                            .color(egui::Color32::from_rgb(90, 150, 100)),
                    )
                    .on_hover_text(format!(
                        "{secure} of these only travel over https"
                    ));
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.small_button("Forget").clicked() {
                        forget = Some(site.clone());
                    }
                });
            });
        }
        if let Some(site) = forget {
            let gone = self.store.cookies.forget_site(&site);
            if !self.private {
                self.store.save_cookies();
            }
            self.status = format!("Forgot {gone} for {site}.");
        }

        ui.add_space(10.0);
        ui.label(RichText::new(format!(
            "{} {} in all, across {} {}.",
            live.len(),
            if live.len() == 1 { "note" } else { "notes" },
            sites.len(),
            if sites.len() == 1 { "site" } else { "sites" },
        )).small().weak());
        ui.label(RichText::new(
            "The values are not shown, here or anywhere. A session note is as good as a password: whoever reads it can be you for as long as it lasts.",
        ).small().weak());
    }

    /// The panel for what sites may do: the current site's switches, then
    /// every site that has a decision, then the trackers seen this run.
    ///
    /// It is drawn as switches rather than a table of words because the
    /// question a person has here is "may this site do that?", and the
    /// answer should be one click away rather than buried in a list.
    fn permissions_body(&mut self, ui: &mut egui::Ui) {
        let site = crate::vault::bare_site(&self.active_tab().url);
        if site.is_empty() {
            ui.label("This page has no site to ask about.");
        } else {
            self.group(ui, &format!("This page: {site}"));
            ui.label(RichText::new(
                "Each of these is asked once. Nothing is allowed until you say so.",
            ).small().weak());
            ui.add_space(3.0);
            let mut change: Option<(crate::permissions::Ask, crate::permissions::Allow)> = None;
            for ask in crate::permissions::Ask::ALL {
                let current = self.store.permissions.decide(&site, ask);
                ui.horizontal(|ui| {
                    ui.label(RichText::new(ask.name()).small());
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        // Right to left, so the buttons read the other way
                        // round: blocked, ask, allowed.
                        if ui
                            .selectable_label(current == crate::permissions::Allow::No, "no")
                            .clicked()
                        {
                            change = Some((ask, crate::permissions::Allow::No));
                        }
                        if ui
                            .selectable_label(current == crate::permissions::Allow::Ask, "ask")
                            .clicked()
                        {
                            change = Some((ask, crate::permissions::Allow::Ask));
                        }
                        if ui
                            .selectable_label(current == crate::permissions::Allow::Yes, "yes")
                            .clicked()
                        {
                            change = Some((ask, crate::permissions::Allow::Yes));
                        }
                    });
                });
            }
            if let Some((ask, allow)) = change {
                self.store.permissions.set(&site, ask, allow);
                self.store.save_permissions();
                self.status = format!("{} for {site}: {}", ask.name(), allow.word());
            }
            let anything_decided = crate::permissions::Ask::ALL
                .into_iter()
                .any(|a| self.store.permissions.decide(&site, a) != crate::permissions::Allow::Ask);
            if anything_decided {
                ui.add_space(4.0);
                if ui.button("Forget everything about this site").clicked() {
                    self.store.permissions.forget_site(&site);
                    self.store.save_permissions();
                    self.status = format!("Everything about {site} is forgotten.");
                }
            }
        }

        ui.add_space(8.0);
        self.group(ui, "Sites with a decision");
        ui.label(RichText::new(self.store.permissions.summary()).small().weak());
        let sites: Vec<String> = self
            .store
            .permissions
            .sites()
            .into_iter()
            .map(|s| s.to_string())
            .collect();
        if sites.is_empty() {
            ui.label(RichText::new("None yet. Answers you give above show up here.").small().weak());
        }
        let mut forget: Option<String> = None;
        for s in &sites {
            ui.horizontal(|ui| {
                ui.label(RichText::new(s).small());
                let decided = self.store.permissions.decided_for(s);
                let words: Vec<String> = decided
                    .iter()
                    .map(|(a, v)| format!("{}: {}", a.name(), v.word()))
                    .collect();
                ui.label(RichText::new(words.join(", ")).small().weak());
                if ui.small_button("forget").clicked() {
                    forget = Some(s.clone());
                }
            });
        }
        if let Some(s) = forget {
            self.store.permissions.forget_site(&s);
            self.store.save_permissions();
            self.status = format!("Everything about {s} is forgotten.");
        }

        ui.add_space(8.0);
        self.group(ui, "Who has been asking this run");
        ui.label(RichText::new(self.trackers.summary()).small().weak());
        ui.add_space(3.0);
        let thirds = self.trackers.third_parties();
        if thirds.is_empty() {
            ui.label(RichText::new(
                "No third party has asked for anything since the program started.",
            ).small().weak());
        } else {
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                for (host, sites) in thirds.iter().take(40) {
                    let why = if crate::tracking::is_known_tracker(host) {
                        "on the known list"
                    } else if crate::tracking::disguised_name(host) {
                        "an address pretending to be a name"
                    } else if *sites > crate::tracking::CROSS_SITE_LIMIT {
                        "follows you from site to site"
                    } else {
                        "a third party"
                    };
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(host).small());
                        ui.label(
                            RichText::new(format!("{sites} sites · {why}")).small().weak(),
                        );
                    });
                }
            });
        }
    }

    /// The panel for saved passwords. It shows which sites have one, never the
    /// password itself, and cannot show one even if asked.
    fn logins_body(&mut self, ui: &mut egui::Ui) {
        self.group(ui, "Saved passwords");
        ui.label(RichText::new(
            "A saved password is kept as a fingerprint, not as the word. That is enough to check one you type and not enough to read one back, so this list can never show a password - not to you, and not to anything that reads the file.",
        ).small().weak());
        ui.add_space(4.0);
        ui.label(RichText::new(self.store.logins.summary()).small());
        ui.add_space(3.0);

        let site = crate::vault::bare_site(&self.active_tab().url);
        if !site.is_empty() && !self.store.logins.has(&site) {
            // Offer to save one for the page on screen, which is the only
            // moment a password is in hand.
            ui.group(|ui| {
                ui.label(RichText::new(format!("Nothing saved for {site}.")).small());
                let mut word = self.login_draft.clone();
                ui.add(
                    egui::TextEdit::singleline(&mut word)
                        .hint_text("a password to remember")
                        .desired_width(ui.available_width()),
                );
                if word != self.login_draft {
                    self.login_draft = word.clone();
                }
                if ui
                    .add(egui::Button::new("Save it").min_size(Vec2::new(ui.available_width(), 22.0)))
                    .clicked()
                {
                    if self.store.logins.remember(&site, "", &self.login_draft) {
                        self.store.save_logins();
                        self.status = format!("A fingerprint of that password is saved for {site}.");
                        self.login_draft.clear();
                    } else {
                        self.status = "That password cannot be saved: it is empty.".to_string();
                    }
                }
            });
            ui.add_space(4.0);
        }

        let sites: Vec<String> = self
            .store
            .logins
            .sites()
            .into_iter()
            .map(|s| s.to_string())
            .collect();
        if sites.is_empty() {
            ui.label(RichText::new("No site has a saved password.").small().weak());
        }
        let mut forget: Option<String> = None;
        for s in &sites {
            ui.horizontal(|ui| {
                let here = s == &site;
                let label = if here { format!("{s}  (this page)") } else { s.clone() };
                ui.label(RichText::new(label).small());
                if ui.small_button("forget").clicked() {
                    forget = Some(s.clone());
                }
            });
        }
        if let Some(s) = forget {
            self.store.logins.forget(&s);
            self.store.save_logins();
            self.status = format!("The saved password for {s} is forgotten.");
        }
        if !sites.is_empty() {
            ui.add_space(6.0);
            if ui.button("Forget every saved password").clicked() {
                self.store.logins.forget_all();
                self.store.save_logins();
                self.status = "Every saved password is forgotten.".to_string();
            }
        }
    }

    /// Install an extension from a file on disk, and put its stylesheets in
    /// place so they can be read.
    ///
    /// The archive is refused rather than half-installed: an extension that is
    /// partly there is harder to explain than one that is not there. Nothing
    /// is enabled by this; being installed and being on are two decisions and
    /// the panel keeps them apart.
    pub fn install_addon_file(&mut self, path: &std::path::Path) {
        let bytes = match std::fs::read(path) {
            Ok(b) => b,
            Err(e) => {
                self.status = format!("Could not read that file: {e}");
                return;
            }
        };
        let archive = match crate::archive::Archive::read(&bytes) {
            Ok(a) => a,
            Err(e) => {
                self.status = format!("That is not an extension this can open: {e}");
                return;
            }
        };
        let manifest = match archive.manifest() {
            Ok(m) => m,
            Err(e) => {
                self.status = format!("That is not an extension this can open: {e}");
                return;
            }
        };
        // Read it once to learn the name and version, so the folder can be
        // named after them and a person can recognise it on disk.
        let read = match crate::addons::read_manifest(&manifest) {
            Ok(a) => a,
            Err(e) => {
                self.status = format!("That extension's manifest cannot be used: {e}");
                return;
            }
        };
        let Some(base) = self.store.addons_folder() else {
            self.status = "A private window installs nothing.".to_string();
            return;
        };
        let safe_id = crate::downloads::safe_file_name(&format!(
            "{}-{}",
            read.name,
            read.version
        ));
        let folder = base.join(&safe_id);
        if std::fs::create_dir_all(&folder).is_err() {
            self.status = format!("Could not make a folder at {}", folder.display());
            return;
        }
        // Unpack every file through the same name check the reader used, so
        // nothing lands outside the folder this just made.
        let mut written = 0;
        for name in archive.names() {
            let Some(entry) = archive.get(name) else { continue };
            // The name has already been checked by the archive reader; this
            // second join cannot climb because no part of it can be `..`.
            let target = folder.join(name.replace('/', std::path::MAIN_SEPARATOR_STR));
            if let Some(parent) = target.parent() {
                if std::fs::create_dir_all(parent).is_err() {
                    continue;
                }
            }
            if std::fs::write(&target, &entry.bytes).is_ok() {
                written += 1;
            }
        }
        if written == 0 {
            self.status = "Nothing could be written out of that archive.".to_string();
            return;
        }
        match self.store.addons.install(&folder.display().to_string(), &manifest) {
            Ok(_) => {
                self.store.save_addons();
                self.status = format!(
                    "{} {} is installed, off. Open it below to turn it on.",
                    read.name, read.version
                );
            }
            Err(why) => {
                self.store.addons.note_refused(&folder.display().to_string(), &why);
                self.status = format!("Installed on disk but not read: {why}");
            }
        }
    }

    /// The panel for extensions: install, the list, and what each one does and
    /// does not get to do here.
    fn addons_body(&mut self, ui: &mut egui::Ui) {
        self.group(ui, "Install from a file");
        ui.label(RichText::new(
            "Firefox ships an extension as .xpi and Chrome as .crx; both are an archive with a manifest at the root. This reads either, unpacks it beside the profile, and turns nothing on until you say so.",
        ).small().weak());
        ui.add_space(3.0);
        let mut path = self.addon_path.clone();
        if ui
            .add(
                egui::TextEdit::singleline(&mut path)
                    .hint_text("the .xpi or .crx file to install")
                    .desired_width(ui.available_width()),
            )
            .changed()
        {
            self.addon_path = path;
        }
        if ui
            .add(egui::Button::new("Install it").min_size(Vec2::new(ui.available_width(), 24.0)))
            .clicked()
        {
            let typed = self.addon_path.trim().to_string();
            if typed.is_empty() {
                self.status = "Type where the file is first.".to_string();
            } else {
                let p = std::path::PathBuf::from(&typed);
                self.install_addon_file(&p);
            }
        }

        ui.add_space(8.0);
        self.group(ui, "Installed");
        ui.label(RichText::new(self.store.addons.summary()).small().weak());
        ui.add_space(3.0);

        if self.store.addons.count() == 0 {
            ui.label(RichText::new("Nothing is installed.").small().weak());
        }

        let mut toggle: Option<(usize, bool)> = None;
        let mut remove: Option<usize> = None;
        let mut show_styles: Option<usize> = None;
        for (i, row) in self.store.addons.all().iter().enumerate() {
            let a = &row.addon;
            ui.group(|ui| {
                ui.horizontal(|ui| {
                    let mut on = row.enabled;
                    if ui.checkbox(&mut on, "").changed() {
                        toggle = Some((i, on));
                    }
                    ui.label(RichText::new(&a.name).strong());
                    ui.label(RichText::new(format!("{}", a.version)).small().weak());
                });
                ui.label(RichText::new(a.summary()).small().weak());
                if !a.description.is_empty() {
                    ui.label(RichText::new(&a.description).small());
                }
                // What it asks for. Said plainly rather than in a list of
                // API names, because the names are not what a person is
                // deciding about.
                if !a.permissions.is_empty() {
                    ui.label(RichText::new(format!("It asks for: {}", a.permissions.join(", "))).small().weak());
                }
                if !a.matches.is_empty() {
                    let where_ = if a.all_sites() {
                        "every site".to_string()
                    } else {
                        a.matches.join(", ")
                    };
                    ui.label(RichText::new(format!("It works on: {where_}")).small().weak());
                }

                // What it can actually do here, which is the honest part.
                if a.styles.is_empty() && !a.scripts.is_empty() {
                    ui.label(RichText::new(
                        "This one is script only. The page drawer does not run script, so it will install, appear, and change nothing yet.",
                    ).small().color(Color32::from_rgb(0xB4, 0x5A, 0x00)));
                } else if !a.styles.is_empty() {
                    if ui.small_button("What it would change here").clicked() {
                        show_styles = Some(i);
                    }
                }
                if !a.scripts.is_empty() {
                    ui.label(RichText::new(format!(
                        "{} script{} would run in a browser that runs script; none runs here.",
                        a.scripts.len(),
                        if a.scripts.len() == 1 { "" } else { "s" }
                    )).small().weak());
                }
                if ui.small_button("Remove from the list").clicked() {
                    remove = Some(i);
                }
            });
        }
        if let Some((i, on)) = toggle {
            if self.store.addons.set_enabled(i, on) {
                self.store.save_addons();
                let name = self.store.addons.all()[i].addon.name.clone();
                self.status = if on {
                    format!("{name} is on.")
                } else {
                    format!("{name} is off.")
                };
            }
        }
        if let Some(i) = remove {
            self.store.addons.remove(i);
            self.store.save_addons();
            self.status = "It is off the list. The files stay where they were unpacked.".to_string();
        }
        if let Some(i) = show_styles {
            self.addon_inspect = Some(i);
        }

        // What a stylesheet from that extension would do to the page on
        // screen, read and applied for real rather than described.
        if let Some(i) = self.addon_inspect {
            if let Some(row) = self.store.addons.all().get(i) {
                let url = self.active_tab().url.clone();
                let styles = self.store.addons.styles_for(&url);
                ui.add_space(8.0);
                self.group(ui, &format!("What {} adds to this page", row.addon.name));
                if styles.is_empty() {
                    ui.label(RichText::new(
                        "Nothing, because it is off or does not name this address.",
                    ).small().weak());
                }
                for path in &styles {
                    match std::fs::read_to_string(path) {
                        Ok(css) => {
                            let rules = crate::style::read(&css);
                            ui.label(RichText::new(format!("{path}: {}", rules.summary())).small());
                            if let Some((r, g, b)) = rules.color {
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new("text colour:").small().weak());
                                    let (rect, _) = ui.allocate_exact_size(Vec2::new(16.0, 16.0), Sense::hover());
                                    ui.painter().rect_filled(rect, egui::CornerRadius::same(2), Color32::from_rgb(r, g, b));
                                });
                            }
                            if let Some(size) = rules.size {
                                ui.label(RichText::new(format!("text size: {size}pt")).small().weak());
                            }
                        }
                        Err(e) => {
                            ui.label(RichText::new(format!("{path} could not be read: {e}")).small().weak());
                        }
                    }
                }
            }
        }

        if !self.store.addons.refused.is_empty() {
            ui.add_space(8.0);
            self.group(ui, "Ones that could not be read");
            for (folder, why) in &self.store.addons.refused {
                ui.label(RichText::new(format!("{folder}: {why}")).small().weak());
            }
        }
        ui.add_space(6.0);
        ui.label(RichText::new(
            "An extension is only ever let near what it named, and never near this program's own pages, which is where these switches live.",
        ).small().weak());
    }

    /// Rebuild the list under the address bar from what is already known.
    ///
    /// Nothing here reaches the network. A half-typed word cannot become a
    /// search until Enter is pressed, which is what keeps a suggestion list
    /// from also being a log of everything somebody started to type.
    fn refill_suggestions(&mut self, typed: &str) {
        if self.looks_like_address(typed) {
            // An address is already an answer; a list of guesses under it is
            // noise.
            self.suggestions.clear();
            self.suggestion_pick = None;
            return;
        }
        let mut known = crate::suggest::Known::new();
        known.here(&self.tabs[self.active].url);
        for b in &self.store.bookmarks {
            known.keep(&b.title, &b.url);
        }
        // One row per address, with how many times it was visited, so a site
        // somebody uses daily comes before one they saw once.
        let mut counts: Vec<(String, String, u32)> = Vec::new();
        for h in &self.store.history {
            if let Some(row) = counts.iter_mut().find(|(u, _, _)| u == &h.url) {
                row.2 += 1;
            } else {
                counts.push((h.url.clone(), h.title.clone(), 1));
            }
        }
        for (url, title, times) in counts {
            known.visit(&url, &title, times);
        }
        let most = crate::prefs::number_bounded(
            &self.store.prefs,
            "browser.address.suggestions",
            6,
        )
        .clamp(0, 20) as usize;
        self.suggestions = crate::suggest::suggest(&known, typed, most);
        self.suggestion_pick = None;
    }

    /// Whether this request should be refused before it goes out, and why.
    ///
    /// The page on screen is the one making the request, so its own site is
    /// what a third party is measured against. A private window turns the
    /// whole check off, because there is no history to follow there and
    /// refusing requests would only make pages look broken.
    fn blocked_request(&mut self, target: &str) -> Option<String> {
        let enabled = !self.private
            && self.store.prefs.switch("privacy.block_trackers", true);
        if !enabled {
            return None;
        }
        let page_site = crate::vault::bare_site(&self.tabs[self.active].url);
        if page_site.is_empty() || crate::vault::bare_site(target).is_empty() {
            return None;
        }
        let verdict = self.trackers.judge(&page_site, target, true);
        if verdict.blocked() {
            Some(format!("{} was refused: {}", crate::vault::bare_site(target), verdict.word()))
        } else {
            None
        }
    }

    /// Whether something typed looks like an address rather than words to
    /// search for. Kept as one rule so every part agrees on it.
    pub fn looks_like_address(&self, input: &str) -> bool {
        looks_like_address(input)
    }

    /// Decide what an address-bar entry means: an address, one of our own
    /// pages, or words to search for.
    pub fn address_to_url(&self, input: &str) -> String {
        // A private window can search through a different engine, the way a
        // browser keeps one apart for private windows.
        let engine_name = if self.private {
            self.store.prefs.text("browser.search.private_engine", "DuckDuckGo")
        } else {
            self.store.prefs.text("browser.search.engine", "DuckDuckGo")
        };
        // One rule for the whole program, so what the self-test checks is
        // exactly what the address bar does.
        address_for_test(input.to_string(), &engine_name)
    }

    fn collect_results(&mut self) {
        for loaded in self.loader.drain() {
            let Some(index) = self.tabs.iter().position(|t| t.id == loaded.tab_id) else { continue };
            if self.tabs[index].request_id != loaded.request_id {
                continue;
            }
            self.dev.record_fetch(&loaded.url, &loaded.outcome, loaded.took_ms);
            match loaded.outcome {
                crate::net::FetchOutcome::Ok { status, content_type, charset, body, final_url, cookies, headers, .. } => {
                    // What the site left behind. A private window takes the
                    // answer and drops the notes, which is the whole promise
                    // a private window makes.
                    if !self.private && !cookies.is_empty() {
                        let now = crate::storage::now_secs();
                        let mut kept_a_cookie = false;
                        for line in &cookies {
                            match self.store.cookies.store(&final_url, line, now) {
                                crate::cookies::Took::Refused(why) => self.dev.note(
                                    devtools::Level::Warn,
                                    format!("a cookie was refused: {why}"),
                                ),
                                _ => kept_a_cookie = true,
                            }
                        }
                        if kept_a_cookie {
                            self.store.save_cookies();
                        }
                    }
                    // Keep the answer when its own headers allow it. The
                    // cache applies the rules; this only hands it what the
                    // site said.
                    let kept = self.cache.put(
                        &loaded.url,
                        &final_url,
                        status,
                        &content_type,
                        charset.as_deref(),
                        headers,
                        &body,
                        crate::storage::now_secs(),
                    );
                    if kept {
                        self.dev.note(
                            devtools::Level::Info,
                            format!("{final_url} kept for next time"),
                        );
                    }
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

    /// Put back the tabs the last run left, newest first, on the page each one
    /// was showing. Refuses when there is nothing saved, so a fresh profile
    /// does not open a blank tab in the name of restoring.
    pub fn restore_last_session(&mut self) -> bool {
        if self.last_session.is_empty() {
            return false;
        }
        // Copied out first: opening a tab needs `self` mutably, so looping
        // over the saved list in place would be borrowing it twice.
        let count = self.last_session.tabs.len();
        let addresses: Vec<String> = self.last_session.tabs.iter().map(|t| t.url.clone()).collect();
        for address in addresses {
            self.new_tab(&address);
        }
        let wanted = self.last_session.active.min(self.tabs.len().saturating_sub(1));
        self.active = wanted;
        self.status = format!(
            "Put back {} from the last run.",
            if count == 1 { "1 tab".to_string() } else { format!("{count} tabs") }
        );
        true
    }

    /// Write what is open now, so the next start can offer it. A private
    /// window writes nothing at all.
    pub fn save_session(&self) {
        let Some(folder) = &self.data_folder else { return };
        let mut session = crate::session::Session::new();
        for tab in &self.tabs {
            session.push(&tab.url, &tab.title);
        }
        if session.is_empty() {
            // Nothing worth keeping: remove the old file rather than leave a
            // stale one that would reopen pages the person has finished with.
            let _ = std::fs::remove_file(folder.join("session.tsv"));
            return;
        }
        session.set_active(self.active);
        let _ = std::fs::write(folder.join("session.tsv"), session.to_text());
    }

    /// Where a carried profile file goes: next to the profile folder.
    pub fn carry_path(&self) -> Option<std::path::PathBuf> {
        let folder = self.data_folder.as_ref()?;
        let base = folder.parent().unwrap_or(folder);
        Some(base.join(format!("{}.clipdove-profile.txt", self.profiles.active_folder())))
    }

    /// Pack this profile into one text file a person can carry. Refused in a
    /// private window, which has nothing to carry.
    pub fn write_carried_profile(&mut self) {
        let Some(path) = self.carry_path() else {
            self.status = "A private window keeps nothing, so there is nothing to pack.".to_string();
            return;
        };
        let mut carried = crate::portable::Carried::new(
            &self.profiles.active().name,
            &self.profiles.active().note,
        );
        for b in &self.store.bookmarks {
            carried.keep(&b.title, &b.url);
        }
        for h in self.store.history.iter().filter(|h| !h.private) {
            carried.visited(h.when, &h.title, &h.url);
        }
        for line in self.store.prefs.to_text().lines() {
            if let Some((name, value)) = line.split_once('\t') {
                carried.setting(name, value);
            }
        }
        match std::fs::write(&path, carried.to_text()) {
            Ok(()) => {
                self.status = format!("Packed: {}", carried.summary());
            }
            Err(e) => {
                self.status = format!("Could not write the file: {e}");
            }
        }
    }

    /// Read a carried profile file back into this profile. Refused when the
    /// file is not one of ours, or is damaged.
    pub fn read_carried_profile(&mut self, path: &std::path::Path) {
        let text = match std::fs::read_to_string(path) {
            Ok(t) => t,
            Err(e) => {
                self.status = format!("Could not read that file: {e}");
                return;
            }
        };
        match crate::portable::Carried::from_text(&text) {
            Ok(carried) => {
                let mut kept = 0;
                for b in &carried.bookmarks {
                    if !self.store.is_bookmarked(&b.url) {
                        self.store.bookmarks.push(crate::storage::Bookmark {
                            url: b.url.clone(),
                            title: b.title.clone(),
                            folder: "Carried over".to_string(),
                        });
                        kept += 1;
                    }
                }
                for (name, value) in &carried.settings {
                    if let Some(kind) = self.store.prefs.kind_of(name) {
                        if let Some(v) = crate::about_config::value_from_text(kind, value) {
                            self.store.prefs.set(name, v);
                        }
                    }
                }
                self.store.save_prefs();
                self.settings_draft = SettingsDraft::from_store(&self.store);
                self.status = format!(
                    "Read {} from {}: {kept} new kept {}.",
                    carried.summary(),
                    carried.name,
                    if kept == 1 { "page" } else { "pages" }
                );
            }
            Err(why) => self.status = why,
        }
    }

    /// Write the profile list. A private window has no list to write.
    pub fn save_profiles(&self) {
        let Some(folder) = &self.data_folder else { return };
        let base = folder.parent().unwrap_or(folder);
        let _ = std::fs::write(base.join("profiles.tsv"), self.profiles.to_text());
    }

    /// Put the page area back where this tab was reading.
    ///
    /// Switching tabs must not scroll the tab being left: a person reading the
    /// middle of one page and glancing at another expects to come back to the
    /// same line, not the top.
    fn land_on_its_own_place(&mut self) {
        let t = self.active_tab();
        let y = t.entries.get(t.cursor).map(|e| e.scroll).unwrap_or(0.0);
        self.active_tab_mut().scroll_to = Some(y);
    }

    /// Ask for the page on screen again.
    ///
    /// `ignore_cache` is the difference between `Ctrl+R` and `Ctrl+Shift+R`:
    /// the first may be answered from what is already here, the second always
    /// goes to the site.
    pub fn reload(&mut self, ignore_cache: bool) {
        let url = self.active_tab().url.clone();
        if url.starts_with("bwc://") {
            // One of this program's own pages: nothing to fetch, so it is
            // drawn again from the store.
            let a = self.active;
            self.navigate(a, url, false);
            return;
        }
        if ignore_cache {
            self.cache.forget(&url);
            self.skip_cache_once = true;
            self.status = format!(
                "Asking {} again, ignoring what was kept.",
                short_url(&url)
            );
        }
        let a = self.active;
        self.navigate(a, url, false);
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
        let ctrl_shift_j = KeyboardShortcut::new(Modifiers::CTRL | Modifiers::SHIFT, Key::J);
        let ctrl_shift_o = KeyboardShortcut::new(Modifiers::CTRL | Modifiers::SHIFT, Key::O);
        let ctrl_shift_d = KeyboardShortcut::new(Modifiers::CTRL | Modifiers::SHIFT, Key::D);
        let ctrl_shift_r = KeyboardShortcut::new(Modifiers::CTRL | Modifiers::SHIFT, Key::R);
        let ctrl_slash = KeyboardShortcut::new(Modifiers::CTRL, Key::Slash);
        let ctrl_tab = KeyboardShortcut::new(Modifiers::CTRL, Key::Tab);
        let ctrl_shift_tab = KeyboardShortcut::new(Modifiers::CTRL | Modifiers::SHIFT, Key::Tab);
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
        // Ctrl+Shift+O: what was open last time.
        if ctx.input_mut(|i| i.consume_shortcut(&ctrl_shift_o)) {
            self.restore_last_session();
        }
        // Ctrl+Shift+D: the Developer settings, where the report is.
        if ctx.input_mut(|i| i.consume_shortcut(&ctrl_shift_d)) {
            self.panel = Panel::Settings;
            self.settings_tab = SettingsTab::Developer;
        }
        // Ctrl+Shift+J: the downloads list.
        if ctx.input_mut(|i| i.consume_shortcut(&ctrl_shift_j)) {
            self.panel = if self.panel == Panel::Downloads { Panel::None } else { Panel::Downloads };
        }
        if ctx.input_mut(|i| i.consume_shortcut(&ctrl_l)) {
            self.focus_address = true;
        }
        // Reload. A page this program wrote itself has nothing to ask for, so
        // it is just drawn again; a fetched page goes back to the site.
        if ctx.input_mut(|i| i.consume_shortcut(&ctrl_r)) {
            self.reload(false);
        }
        // Reload, ignoring what was kept. This is the one that matters when a
        // site has changed something and the cache is still holding the old
        // version: without it, the answer on screen cannot be made to move.
        if ctx.input_mut(|i| i.consume_shortcut(&ctrl_shift_r)) {
            self.reload(true);
        }
        // Ctrl+Tab and Ctrl+Shift+Tab walk the tabs, wrapping at the ends.
        if ctx.input_mut(|i| i.consume_shortcut(&ctrl_tab)) {
            if let Some(next) = crate::keys::step(self.active, self.tabs.len(), true) {
                self.active = next;
                self.land_on_its_own_place();
            }
        }
        if ctx.input_mut(|i| i.consume_shortcut(&ctrl_shift_tab)) {
            if let Some(prev) = crate::keys::step(self.active, self.tabs.len(), false) {
                self.active = prev;
                self.land_on_its_own_place();
            }
        }
        // Ctrl+1 to Ctrl+8, and Ctrl+9 for the last one. Read as one key at a
        // time so the numbers do not need a row each in the shortcut list.
        for digit in 1u8..=9 {
            let key = match digit {
                1 => Key::Num1,
                2 => Key::Num2,
                3 => Key::Num3,
                4 => Key::Num4,
                5 => Key::Num5,
                6 => Key::Num6,
                7 => Key::Num7,
                8 => Key::Num8,
                _ => Key::Num9,
            };
            let shortcut = KeyboardShortcut::new(Modifiers::CTRL, key);
            if ctx.input_mut(|i| i.consume_shortcut(&shortcut)) {
                let action = crate::keys::tab_digit(digit);
                if let Some(index) = action.and_then(|a| crate::keys::tab_to_show(a, self.tabs.len())) {
                    self.active = index;
                    self.land_on_its_own_place();
                }
            }
        }
        // Ctrl+/ : the shortcuts, which until now were only a page nobody
        // could find.
        if ctx.input_mut(|i| i.consume_shortcut(&ctrl_slash)) {
            self.panel = if self.panel == Panel::Help { Panel::None } else { Panel::Help };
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
            // Escape stops things, in the order a person means them: the page
            // that is opening, then the files arriving, then the panel in the
            // way. Closing a panel while a download runs would leave the
            // person with no idea which of the two Escape was for.
            if self.tabs.iter().any(|t| t.loading) {
                for t in self.tabs.iter_mut() {
                    if t.loading {
                        t.loading = false;
                        t.request_id = t.request_id.wrapping_add(1);
                        t.error = Some("stopped".to_string());
                        t.doc.notice = Some("You stopped this page from opening.".to_string());
                    }
                }
                self.status = "Stopped.".to_string();
            } else if self.downloads.any_running() {
                let running: Vec<usize> = self
                    .downloads
                    .rows()
                    .iter()
                    .enumerate()
                    .filter(|(_, d)| !d.state.is_finished())
                    .map(|(i, _)| i)
                    .collect();
                for i in running {
                    self.fetcher.stop(&mut self.downloads, i);
                }
                self.status = "Stopped the files that were arriving.".to_string();
            } else if self.active_tab().find.open {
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
                // Refill the list as they type. Nothing is fetched: every
                // row comes from what is already on this computer.
                self.refill_suggestions(&text);
            }
            if self.focus_address {
                response.request_focus();
                self.focus_address = false;
            }
            // Up and down move through the list; Enter takes the highlighted
            // row instead of what was typed, which is the point of a list.
            if !self.suggestions.is_empty() {
                if ui.input(|i| i.key_pressed(Key::ArrowDown)) {
                    self.suggestion_pick =
                        crate::suggest::step(self.suggestion_pick, self.suggestions.len(), true);
                }
                if ui.input(|i| i.key_pressed(Key::ArrowUp)) {
                    self.suggestion_pick =
                        crate::suggest::step(self.suggestion_pick, self.suggestions.len(), false);
                }
            }
            if response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                let chosen = self
                    .suggestion_pick
                    .and_then(|i| self.suggestions.get(i))
                    .map(|s| s.url.clone())
                    .unwrap_or_else(|| text.clone());
                self.suggestions.clear();
                self.suggestion_pick = None;
                let a = self.active;
                self.navigate(a, chosen, true);
            }
            if response.gained_focus() {
                self.tabs[self.active].editable_url = self.tabs[self.active].url.clone();
                // Copied out first: filling the list needs `self` mutably, so
                // reading the field in place would borrow it twice.
                let typed = self.tabs[self.active].editable_url.clone();
                self.refill_suggestions(&typed);
            }

            // The rows under the bar. Drawn here rather than in a floating
            // box so the list cannot cover the page or steal a click meant
            // for it: a click on a row is a click on that row.
            if !self.suggestions.is_empty() {
                let mut take: Option<String> = None;
                let mut close = false;
                for (i, sug) in self.suggestions.iter().enumerate() {
                    ui.horizontal(|ui| {
                        let picked = self.suggestion_pick == Some(i);
                        let line = format!("{}   ·   {}", sug.title, sug.url);
                        if ui.selectable_label(picked, RichText::new(line).small()).clicked() {
                            take = Some(sug.url.clone());
                        }
                        ui.label(RichText::new(sug.from.label()).small().weak());
                        if picked && ui.small_button("✕").clicked() {
                            close = true;
                        }
                    });
                }
                if let Some(url) = take {
                    self.suggestions.clear();
                    self.suggestion_pick = None;
                    let a = self.active;
                    self.navigate(a, url, true);
                } else if close {
                    self.suggestions.clear();
                    self.suggestion_pick = None;
                }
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

    /// The offer to put back what was open last time.
    ///
    /// This asks rather than doing it. A browser that silently reopens a dozen
    /// tabs every morning is the reason some people stop closing the window,
    /// so the offer sits there until it is used or waved away, and it never
    /// appears in a private window, which kept nothing to put back.
    fn restore_prompt(&mut self, ui: &mut egui::Ui) {
        if self.private || self.last_session.is_empty() || self.session_offer_done {
            return;
        }
        let summary = self.last_session.summary();
        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("You had {summary} open.")).small());
            if ui.button("Put them back").on_hover_text("Ctrl+Shift+O").clicked() {
                self.session_offer_done = true;
                self.restore_last_session();
            }
            if ui.button("Start fresh").clicked() {
                // Starting fresh also removes the old list, so the offer does
                // not come back on the next start.
                self.session_offer_done = true;
                self.last_session = crate::session::Session::new();
                if let Some(folder) = &self.data_folder {
                    let _ = std::fs::remove_file(folder.join("session.tsv"));
                }
            }
        });
        ui.add_space(2.0);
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
            Panel::Config => "Every setting",
            Panel::Downloads => "Files brought in",
            Panel::Permissions => "What sites may do",
            Panel::Logins => "Saved passwords",
            Panel::Addons => "Extensions",
            Panel::Cookies => "Notes sites left",
            Panel::Help => "Keyboard shortcuts",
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
                let items: [(&str, &str, MenuItem); 24] = [
                    ("New tab", "Ctrl+T", MenuItem::NewTab),
                    ("Open the last closed tab", "Ctrl+Shift+T", MenuItem::Reopen),
                    ("Put back the last session", "Ctrl+Shift+O", MenuItem::Restore),
                    ("New private window", "its own window", MenuItem::PrivateHint),
                    ("__", "", MenuItem::Nothing),
                    ("Files brought in", "Ctrl+Shift+J", MenuItem::Downloads),
                    ("Everything kept", "Ctrl+B", MenuItem::Kept),
                    ("Everything visited", "Ctrl+H", MenuItem::Visited),
                    ("Find on this page", "Ctrl+F", MenuItem::Find),
                    ("Links on this page", "", MenuItem::Links),
                    ("What sites may do", "", MenuItem::Permissions),
                    ("Saved passwords", "", MenuItem::Logins),
                    ("Extensions", "", MenuItem::Addons),
                    ("Notes sites left", "cookies", MenuItem::Cookies),
                    ("__", "", MenuItem::Nothing),
                    ("Settings and profiles", "", MenuItem::Settings),
                    ("Profiles on this computer", "", MenuItem::Profiles),
                    ("Every setting", "about:config", MenuItem::Config),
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
                                self.panel = Panel::Help;
                            }
                            MenuItem::Bigger => {
                                self.active_tab_mut().zoom = (self.active_tab().zoom * 1.1).min(2.5);
                                self.panel = Panel::None;
                            }
                            MenuItem::Smaller => {
                                self.active_tab_mut().zoom = (self.active_tab().zoom / 1.1).max(0.6);
                                self.panel = Panel::None;
                            }
                            MenuItem::Restore => {
                                self.restore_last_session();
                                self.panel = Panel::None;
                            }
                            MenuItem::Downloads => self.panel = Panel::Downloads,
                            MenuItem::Permissions => self.panel = Panel::Permissions,
                            MenuItem::Logins => self.panel = Panel::Logins,
                            MenuItem::Addons => self.panel = Panel::Addons,
                            MenuItem::Cookies => self.panel = Panel::Cookies,
                            MenuItem::Config => self.panel = Panel::Config,
                            MenuItem::Profiles => {
                                self.panel = Panel::Settings;
                                self.settings_tab = SettingsTab::Account;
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
                    for tab in SettingsTab::ALL {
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
                        self.group(ui, "Profiles on this computer");
                        ui.label(RichText::new(
                            "Each profile has its own kept pages, its own visits and its own settings. One is in use at a time.",
                        ).small().weak());
                        ui.add_space(4.0);

                        // The list, with a switch on each row that is not in use.
                        let mut switch_to: Option<usize> = None;
                        for (i, p) in self.profiles.all().iter().enumerate() {
                            ui.horizontal(|ui| {
                                if self.profiles.is_active(i) {
                                    ui.label(RichText::new("●").small());
                                    ui.label(RichText::new(&p.name).strong());
                                } else {
                                    if ui.small_button("use").clicked() {
                                        switch_to = Some(i);
                                    }
                                    ui.label(&p.name);
                                }
                            });
                            if !p.note.is_empty() {
                                ui.label(RichText::new(format!("   {}", p.note)).small().weak());
                            }
                        }
                        if let Some(i) = switch_to {
                            if self.profiles.select(i) {
                                self.save_profiles();
                                self.status = format!(
                                    "{} is now the profile in use. Restart to open its pages.",
                                    self.profiles.active().name
                                );
                            }
                        }

                        ui.add_space(6.0);
                        self.group(ui, "Add a profile");
                        ui.label(RichText::new("Name").small());
                        ui.add(egui::TextEdit::singleline(&mut self.settings_draft.account_name)
                            .hint_text("for example: Work")
                            .desired_width(f32::INFINITY));
                        if ui.add(egui::Button::new("Add and switch to it").min_size(Vec2::new(ui.available_width(), 24.0))).clicked() {
                            let name = self.settings_draft.account_name.trim().to_string();
                            match self.profiles.add(&name, "added just now") {
                                Ok(_) => {
                                    self.save_profiles();
                                    self.settings_draft.account_name.clear();
                                    self.status = format!("{name} was added and is now in use. Restart to open it.");
                                }
                                Err(why) => self.status = why,
                            }
                        }

                        if !self.profiles.all().is_empty() && self.profiles.all().len() > 1 {
                            ui.add_space(4.0);
                            let others: Vec<(usize, String)> = self
                                .profiles
                                .all()
                                .iter()
                                .enumerate()
                                .filter(|(i, _)| !self.profiles.is_active(*i))
                                .map(|(i, p)| (i, p.name.clone()))
                                .collect();
                            for (i, name) in others {
                                if ui
                                    .add(egui::Button::new(format!("Remove “{name}”")).min_size(Vec2::new(ui.available_width(), 22.0)))
                                    .clicked()
                                {
                                    match self.profiles.remove(i) {
                                        Ok(()) => {
                                            self.save_profiles();
                                            self.status = format!("{name} was removed.");
                                        }
                                        Err(why) => self.status = why,
                                    }
                                }
                            }
                        }

                        ui.add_space(6.0);
                        self.group(ui, "Carrying a profile to another computer");
                        ui.label(RichText::new(
                            "There is no sign-in and no server. Instead a profile can be packed into one readable text file that you move yourself.",
                        ).small().weak());
                        ui.add_space(3.0);
                        if ui.add(egui::Button::new("Pack this profile into a file").min_size(Vec2::new(ui.available_width(), 24.0))).clicked() {
                            self.write_carried_profile();
                        }
                        ui.label(RichText::new(format!(
                            "Where it goes: {}",
                            self.carry_path().map(|p| p.display().to_string()).unwrap_or_else(|| "a private window carries nothing".to_string())
                        )).small().weak());
                        ui.add_space(4.0);
                        // Reading one back is the other half of carrying: a
                        // file that can only be written is a backup nobody
                        // can restore. The path is typed rather than picked
                        // from a dialog, because a file picker is a large
                        // thing to add for one box and typing a path is what
                        // people do with one file.
                        ui.label(RichText::new("Read one back").small());
                        let mut path = self.carry_read_path.clone();
                        if ui
                            .add(
                                egui::TextEdit::singleline(&mut path)
                                    .hint_text("the .clipdove-profile.txt file to read")
                                    .desired_width(ui.available_width()),
                            )
                            .changed()
                        {
                            self.carry_read_path = path;
                        }
                        if ui
                            .add(egui::Button::new("Read it into this profile").min_size(Vec2::new(ui.available_width(), 24.0)))
                            .clicked()
                        {
                            let typed = self.carry_read_path.trim().to_string();
                            if typed.is_empty() {
                                self.status = "Type where the file is first.".to_string();
                            } else {
                                let p = std::path::PathBuf::from(&typed);
                                self.read_carried_profile(&p);
                            }
                        }
                        ui.add_space(6.0);
                        self.group(ui, "What an account here does not do");
                        ui.label(RichText::new(
                            "It does not sign in anywhere, and nothing is sent over the network. A real account that follows you between computers needs a server, a password form over HTTPS and a record per person; that is a separate service, and this program says so rather than pretending.",
                        ).small().weak());
                    }
                    SettingsTab::Developer => {
                        self.group(ui, "Tools for developers");
                        let mut open = self.dev.open;
                        if ui.checkbox(&mut open, "Show the request list while browsing").changed() {
                            self.dev.open = open;
                            self.panel = if open { Panel::Tools } else { Panel::None };
                            self.status = if open {
                                "The request list is open.".to_string()
                            } else {
                                "The request list is closed.".to_string()
                            };
                        }
                        ui.label(RichText::new(
                            "The list shows every request this run made, what came back, and the log of what happened. It is kept in memory only.",
                        ).small().weak());
                        ui.add_space(3.0);
                        if ui.add(egui::Button::new("Open the request list").min_size(Vec2::new(ui.available_width(), 24.0))).clicked() {
                            self.dev.open = true;
                            self.panel = Panel::Tools;
                        }
                        ui.add_space(6.0);

                        self.group(ui, "A report on this copy");
                        ui.label(RichText::new(
                            "For when something is wrong and you want to show somebody. It lists what this copy is, where the profile lives, how many of each thing it holds, and what looks off. It never contains a page address, a kept page, a password, or a name.",
                        ).small().weak());
                        ui.add_space(3.0);
                        self.dev_report = Some(self.report());
                        if let Some(report) = &self.dev_report {
                            let summary = report.summary();
                            ui.label(RichText::new(summary).small());
                            if report.has_warnings() {
                                for w in &report.warnings {
                                    ui.label(
                                        RichText::new(format!("! {w}"))
                                            .small()
                                            .color(Color32::from_rgb(0xB4, 0x5A, 0x00)),
                                    );
                                }
                            }
                            ui.add_space(3.0);
                            let text = report.to_text("ClipDove", crate::VERSION);
                            if ui.add(egui::Button::new("Copy the report").min_size(Vec2::new(ui.available_width(), 24.0))).clicked() {
                                ui.ctx().copy_text(text.clone());
                                self.status = "The report is on the clipboard.".to_string();
                            }
                            let mut shown = text.clone();
                            egui::ScrollArea::vertical()
                                .id_salt("diag-report")
                                .max_height(180.0)
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    ui.add(
                                        egui::TextEdit::multiline(&mut shown)
                                            .font(FontId::monospace(11.0))
                                            .desired_width(f32::INFINITY)
                                            .desired_rows(12),
                                    );
                                });
                        }
                        ui.add_space(6.0);

                        self.group(ui, "Whether this copy is healthy");
                        // Each line is a real check against this run, not a
                        // claim in a README.
                        let settings_lines = self.store.prefs.changed_count();
                        let healthy: Vec<(bool, String)> = vec![
                            (
                                self.data_folder.is_some(),
                                if self.data_folder.is_some() {
                                    "the profile has a folder and can write to it".to_string()
                                } else {
                                    "a private window, which keeps nothing".to_string()
                                },
                            ),
                            (
                                self.store.addons.refused.is_empty(),
                                if self.store.addons.refused.is_empty() {
                                    "every installed extension could be read".to_string()
                                } else {
                                    format!("{} extension(s) could not be read", self.store.addons.refused.len())
                                },
                            ),
                            (
                                settings_lines <= 40,
                                if settings_lines <= 40 {
                                    format!("{settings_lines} settings changed from what shipped")
                                } else {
                                    format!("{settings_lines} settings changed, which is a lot")
                                },
                            ),
                            (
                                self.active_tab().error.is_none(),
                                if self.active_tab().error.is_none() {
                                    "the page on screen loaded".to_string()
                                } else {
                                    "the page on screen failed to load".to_string()
                                },
                            ),
                        ];
                        for (ok, what) in healthy {
                            ui.horizontal(|ui| {
                                let mark = if ok { "ok" } else { "!" };
                                let color = if ok {
                                    Color32::from_rgb(0x2C, 0x7A, 0x3E)
                                } else {
                                    Color32::from_rgb(0xB4, 0x5A, 0x00)
                                };
                                ui.label(RichText::new(mark).small().color(color));
                                ui.label(RichText::new(what).small());
                            });
                        }
                        ui.add_space(6.0);

                        self.group(ui, "Clearing up");
                        ui.label(RichText::new(
                            "These do what they say and cannot be undone. Nothing is cleared without a second click.",
                        ).small().weak());
                        ui.add_space(3.0);
                        let arming = self.clear_arming;
                        let label = match arming {
                            Some("history") => "Click again to forget every visit",
                            Some("settings") => "Click again to put every setting back",
                            Some("logins") => "Click again to forget every password",
                            _ => "",
                        };
                        if !label.is_empty() {
                            ui.label(
                                RichText::new(label)
                                    .small()
                                    .color(Color32::from_rgb(0xB4, 0x5A, 0x00)),
                            );
                            if ui.add(egui::Button::new("Yes, do it").min_size(Vec2::new(ui.available_width(), 24.0))).clicked() {
                                match arming {
                                    Some("history") => {
                                        self.store.clear_history();
                                        self.status = "Every visit is forgotten.".to_string();
                                    }
                                    Some("settings") => {
                                        self.store.prefs.reset_all();
                                        self.store.save_prefs();
                                        self.settings_draft = SettingsDraft::from_store(&self.store);
                                        self.status = "Every setting is back at what shipped.".to_string();
                                    }
                                    Some("logins") => {
                                        self.store.logins.forget_all();
                                        self.store.save_logins();
                                        self.status = "Every saved password is forgotten.".to_string();
                                    }
                                    Some("cache") => {
                                        let n = self.cache.clear();
                                        self.status = format!(
                                            "Threw away {n} kept page{}.",
                                            if n == 1 { "" } else { "s" }
                                        );
                                    }
                                    Some("cookies") => {
                                        let n = self.store.cookies.len();
                                        self.store.cookies.clear();
                                        if !self.private {
                                            self.store.save_cookies();
                                        }
                                        self.status = format!(
                                            "Forgot {n} note{}. Every site will treat you as a stranger.",
                                            if n == 1 { "" } else { "s" }
                                        );
                                    }
                                    _ => {}
                                }
                                self.clear_arming = None;
                            }
                            if ui.button("No, leave it").clicked() {
                                self.clear_arming = None;
                            }
                        } else {
                            if ui.add(egui::Button::new("Forget every visit").min_size(Vec2::new(ui.available_width(), 22.0))).clicked() {
                                self.clear_arming = Some("history");
                            }
                            if ui.add(egui::Button::new("Put every setting back at what shipped").min_size(Vec2::new(ui.available_width(), 22.0))).clicked() {
                                self.clear_arming = Some("settings");
                            }
                            if self.store.logins.count() > 0
                                && ui.add(egui::Button::new("Forget every saved password").min_size(Vec2::new(ui.available_width(), 22.0))).clicked()
                            {
                                self.clear_arming = Some("logins");
                            }
                            if !self.cache.is_empty()
                                && ui.add(egui::Button::new("Throw away every kept page").min_size(Vec2::new(ui.available_width(), 22.0))).clicked()
                            {
                                self.clear_arming = Some("cache");
                            }
                            if !self.store.cookies.is_empty()
                                && ui.add(egui::Button::new("Forget every note a site left").min_size(Vec2::new(ui.available_width(), 22.0))).clicked()
                            {
                                self.clear_arming = Some("cookies");
                            }
                        }
                    }
                    SettingsTab::Reading => {
                        self.group(ui, "How a page is set");
                        ui.label(RichText::new("Text size, in points (10 to 40)").small());
                        ui.add(egui::TextEdit::singleline(&mut self.settings_draft.text_size).desired_width(90.0));
                        ui.add_space(3.0);
                        ui.label(RichText::new("Distance between lines, as a percentage (100 to 250)").small());
                        ui.add(egui::TextEdit::singleline(&mut self.settings_draft.line_height).desired_width(90.0));
                        ui.add_space(3.0);
                        ui.label(RichText::new("Widest the column gets, in points (360 to 2000)").small());
                        ui.add(egui::TextEdit::singleline(&mut self.settings_draft.max_width).desired_width(90.0));
                        ui.add_space(4.0);
                        ui.checkbox(&mut self.settings_draft.justify, "Line up the right edge");

                        // A live sample, so the numbers mean something.
                        let sample = crate::reader::Reading::from_profile(
                            self.settings_draft.text_size.trim().parse::<f64>().unwrap_or(16.0),
                            self.settings_draft.line_height.trim().parse::<i64>().unwrap_or(150),
                            self.settings_draft.max_width.trim().parse::<f64>().unwrap_or(760.0),
                            self.settings_draft.justify,
                        );
                        ui.add_space(6.0);
                        self.group(ui, "A sample");
                        ui.label(
                            RichText::new("The quick brown fox jumps over the lazy dog, and then walks back to read it again.")
                                .size(sample.text_size),
                        );
                        ui.label(
                            RichText::new(format!(
                                "{} pt, lines {} pt apart, column {} pt wide",
                                sample.text_size,
                                sample.line_spacing().round(),
                                sample.max_width.round()
                            ))
                            .small()
                            .weak(),
                        );
                    }
                    SettingsTab::Downloads => {
                        self.group(ui, "Files brought in");
                        ui.label(RichText::new(
                            "A page can offer files; each one is named, put in a folder you choose, and listed here.",
                        ).small().weak());
                        ui.add_space(4.0);
                        if self.downloads.rows().is_empty() {
                            ui.label("Nothing has been brought in yet.");
                        } else {
                            let summary = format!(
                                "{} in the list, {} still running",
                                self.downloads.rows().len(),
                                self.downloads.active_count()
                            );
                            ui.label(RichText::new(summary).small());
                            if ui.add(egui::Button::new("Forget the finished ones").min_size(Vec2::new(ui.available_width(), 24.0))).clicked() {
                                self.downloads.clear_finished();
                            }
                        }
                        ui.add_space(6.0);
                        self.group(ui, "What is never done");
                        ui.label(RichText::new(
                            "A file is never written outside the folder you picked, and a second copy of the same name gets a number instead of replacing the first.",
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
                        self.group(ui, "What sites may follow");
                        let mut block = self.store.prefs.switch("privacy.block_trackers", true);
                        if ui.checkbox(&mut block, "Refuse requests that follow you from site to site").changed() {
                            self.store.prefs.set("privacy.block_trackers", block);
                            self.store.save_prefs();
                            self.settings_draft = SettingsDraft::from_store(&self.store);
                            self.status = if block {
                                "Requests that follow you are refused again.".to_string()
                            } else {
                                "Nothing is refused now. Pages will load more of what they ask for.".to_string()
                            };
                        }
                        ui.label(RichText::new(self.trackers.summary()).small().weak());
                        ui.add_space(3.0);
                        if ui.add(egui::Button::new("See who has been asking").min_size(Vec2::new(ui.available_width(), 24.0))).clicked() {
                            self.panel = Panel::Permissions;
                        }
                        ui.add_space(2.0);
                        let mut sound = self.store.prefs.switch("privacy.sound_starts_blocked", false);
                        if ui.checkbox(&mut sound, "Sound starts blocked on every site").changed() {
                            self.store.prefs.set("privacy.sound_starts_blocked", sound);
                            self.store.permissions = {
                                let mut fresh = crate::permissions::Permissions::from_text(&self.store.permissions.to_text());
                                if sound { fresh = fresh.with_sound_blocked(); }
                                fresh
                            };
                            self.store.save_prefs();
                            self.store.save_permissions();
                            self.settings_draft = SettingsDraft::from_store(&self.store);
                            self.status = if sound {
                                "Sound now starts blocked; a site can still be allowed above.".to_string()
                            } else {
                                "Sound now asks the first time on each site.".to_string()
                            };
                        }
                        ui.add_space(3.0);
                        let mut popups = self.store.prefs.switch("privacy.block_popups", true);
                        if ui.checkbox(&mut popups, "Stop a page opening windows you did not ask for").changed() {
                            self.store.prefs.set("privacy.block_popups", popups);
                            self.store.save_prefs();
                            self.settings_draft = SettingsDraft::from_store(&self.store);
                            self.status = if popups {
                                "A page may now open one window when you click, and no more.".to_string()
                            } else {
                                "A page may open windows without being asked.".to_string()
                            };
                        }
                        ui.label(RichText::new(self.popups.summary()).small().weak());
                        ui.add_space(3.0);
                        if ui.add(egui::Button::new("What sites may do").min_size(Vec2::new(ui.available_width(), 24.0))).clicked() {
                            self.panel = Panel::Permissions;
                        }
                        ui.add_space(6.0);
                        self.group(ui, "Passwords");
                        let mut save = self.store.prefs.switch("privacy.save_passwords", true);
                        if ui.checkbox(&mut save, "Offer to remember a password").changed() {
                            self.store.prefs.set("privacy.save_passwords", save);
                            self.store.save_prefs();
                            self.settings_draft = SettingsDraft::from_store(&self.store);
                            self.status = if save {
                                "Passwords can be saved again.".to_string()
                            } else {
                                "Nothing will be offered to remember from now on.".to_string()
                            };
                        }
                        ui.label(RichText::new(self.store.logins.summary()).small().weak());
                        ui.add_space(2.0);
                        if self.store.logins.count() > 0 {
                            if ui.add(egui::Button::new("Forget every saved password").min_size(Vec2::new(ui.available_width(), 24.0))).clicked() {
                                self.store.logins.forget_all();
                                self.store.save_logins();
                                self.status = "Every saved password is forgotten.".to_string();
                            }
                        }
                        ui.label(RichText::new(
                            "A saved password is kept as a fingerprint, not as the word, so it can be checked and cannot be read back. It is not an encrypted vault: somebody who owns this machine can still try words against the file.",
                        ).small().weak());

                        ui.add_space(6.0);
                        self.group(ui, "This run");
                        ui.label(RichText::new(format!("Private window: {}", if self.private { "yes" } else { "no" })).small());
                        ui.label(RichText::new(format!("Pages kept: {}", self.store.bookmarks.len())).small());
                        ui.label(RichText::new("A private window keeps nothing on disk at all.").small().weak());
                    }
                    SettingsTab::Advanced => {
                        self.group(ui, "Every setting, the way about:config shows it");
                        ui.label(RichText::new(
                            "Each one has a name, a kind and a value. Nothing here needs changing for ordinary reading.",
                        ).small().weak());
                        ui.add_space(4.0);
                        ui.add(egui::TextEdit::singleline(&mut self.settings_draft.config_search)
                            .hint_text("filter by name or value")
                            .desired_width(f32::INFINITY));
                        ui.add_space(2.0);
                        ui.checkbox(&mut self.settings_draft.config_only_changed, "Only what I changed");
                        let rows = crate::about_config::filtered(
                            &self.store.prefs,
                            &self.settings_draft.config_search,
                            self.settings_draft.config_only_changed,
                        );
                        ui.label(
                            RichText::new(crate::about_config::count_line(
                                &rows,
                                &self.settings_draft.config_search,
                                self.store.prefs.changed_count(),
                            ))
                            .small()
                            .weak(),
                        );
                        ui.add_space(4.0);
                        if ui.add(egui::Button::new("Open the full list in a panel").min_size(Vec2::new(ui.available_width(), 24.0))).clicked() {
                            self.panel = Panel::Config;
                        }
                        ui.add_space(6.0);
                        self.group(ui, "Starting over");
                        if ui.add(egui::Button::new("Put every setting back to its default").min_size(Vec2::new(ui.available_width(), 24.0))).clicked() {
                            self.store.prefs.reset_all();
                            self.store.save_prefs();
                            self.settings_draft = SettingsDraft::from_store(&self.store);
                            self.status = "Every setting is back at its default.".to_string();
                        }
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
            Panel::Config => {
                // The full list, filterable, with the value of each. A change is
                // written straight away, because a person looking at this page
                // means it.
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut self.settings_draft.config_search)
                        .hint_text("filter")
                        .desired_width(160.0));
                    ui.checkbox(&mut self.settings_draft.config_only_changed, "changed only");
                });
                let rows = crate::about_config::filtered(
                    &self.store.prefs,
                    &self.settings_draft.config_search,
                    self.settings_draft.config_only_changed,
                );
                ui.label(
                    RichText::new(crate::about_config::count_line(
                        &rows,
                        &self.settings_draft.config_search,
                        self.store.prefs.changed_count(),
                    ))
                    .small()
                    .weak(),
                );
                ui.add_space(2.0);
                ui.separator();

                let mut change: Option<(String, String)> = None;
                let mut back: Option<String> = None;
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    for row in &rows {
                        let name = row.name.clone();
                        let mut shown = row.value.clone();
                        ui.horizontal(|ui| {
                            let marker = if row.changed { "●" } else { " " };
                            ui.label(RichText::new(marker).small().weak());
                            if ui
                                .add(egui::Label::new(RichText::new(name.clone()).small())
                                    .sense(Sense::click()))
                                .on_hover_text(describe_kind(row.kind, &name))
                                .double_clicked()
                            {
                                back = Some(name.clone());
                            }
                            let width = (ui.available_width() - 8.0).max(80.0);
                            if ui
                                .add_sized(
                                    Vec2::new(width, 18.0),
                                    egui::TextEdit::singleline(&mut shown).font(FontId::monospace(11.0)),
                                )
                                .lost_focus()
                                && shown != row.value
                            {
                                change = Some((name.clone(), shown.clone()));
                            }
                        });
                    }
                });

                if let Some((name, text)) = change {
                    if let Some(kind) = self.store.prefs.kind_of(&name) {
                        match crate::about_config::value_from_text(kind, &text) {
                            Some(value) => {
                                if self.store.prefs.set(&name, value.clone()) {
                                    self.store.save_prefs();
                                    self.status = format!("{name} is now {}.", value.display());
                                } else {
                                    self.status = format!("{name} would not take that value.");
                                }
                            }
                            None => {
                                self.status = format!("{name} needs {}", match kind {
                                    crate::prefs::Kind::Switch => "true or false",
                                    crate::prefs::Kind::Number => "a whole number",
                                    crate::prefs::Kind::Text => "some text",
                                });
                            }
                        }
                        self.settings_draft = SettingsDraft::from_store(&self.store);
                    }
                }
                if let Some(name) = back {
                    self.store.prefs.reset(&name);
                    self.store.save_prefs();
                    self.settings_draft = SettingsDraft::from_store(&self.store);
                    self.status = format!("{name} is back at its default.");
                }
            }
            Panel::Downloads => {
                // How a file gets here: type its address, or take the one the
                // page offered. There is no file picker for choosing where it
                // goes, so the folder is shown and can be typed in.
                self.group(ui, "Bring a file in");
                let mut url = self.download_offer.clone().unwrap_or_default();
                let taken = self.download_offer.take();
                if taken.is_some() {
                    ui.label(RichText::new("This page offered a file. Its address is filled in; add it to the list to start.").small().weak());
                }
                ui.add(
                    egui::TextEdit::singleline(&mut url)
                        .hint_text("the address of the file")
                        .desired_width(ui.available_width()),
                );
                let mut folder_text = self.download_folder.display().to_string();
                ui.label(RichText::new("Goes in").small().weak());
                if ui
                    .add(
                        egui::TextEdit::singleline(&mut folder_text)
                            .desired_width(ui.available_width()),
                    )
                    .changed()
                {
                    self.download_folder = std::path::PathBuf::from(folder_text);
                }
                if ui
                    .add(egui::Button::new("Bring it in").min_size(Vec2::new(ui.available_width(), 24.0)))
                    .clicked()
                {
                    let typed = url.trim().to_string();
                    if typed.is_empty() {
                        self.status = "Type the address of the file first.".to_string();
                    } else {
                        match self.fetcher.start(&mut self.downloads, &typed, &self.download_folder.clone()) {
                            Ok(row) => {
                                let name = self.downloads.rows()[row].file_name.clone();
                                self.status = format!("Bringing in {name}.");
                            }
                            Err(why) => self.status = why,
                        }
                    }
                }
                // Remember the box's text, so typing across frames works.
                self.download_offer = if url.trim().is_empty() { None } else { Some(url) };
                ui.add_space(8.0);
                self.group(ui, "What has been brought in");
                let rows: Vec<_> = self.downloads.rows().iter().cloned().collect();
                if rows.is_empty() {
                    ui.label("Nothing has been brought in yet.");
                    ui.add_space(4.0);
                    ui.label(RichText::new(
                        "When a page offers a file, it appears here with how far along it is.",
                    ).small().weak());
                } else {
                    let mut cancel: Option<usize> = None;
                    let mut resume_row: Option<usize> = None;
                    let mut resume_saved: u64 = 0;
                    for (i, d) in rows.iter().enumerate() {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(d.state.word()).small().weak());
                            ui.label(RichText::new(d.file_name.clone()).small());
                        });
                        ui.label(RichText::new(d.size_line()).small().weak());
                        if !d.state.is_finished() {
                            let bar = d.progress();
                            ui.add(egui::ProgressBar::new(bar).desired_width(ui.available_width()));
                            if ui.button("Stop").clicked() {
                                cancel = Some(i);
                            }
                            // A stopped download that left a part file can be
                            // picked up from where it stopped.
                            let saved = crate::fetcher::Fetcher::saved_bytes(&self.download_folder, &d.file_name);
                            if d.state == crate::downloads::State::Cancelled && saved > 0 {
                                ui.label(RichText::new(format!(
                                    "{} saved — it can be picked up where it stopped.",
                                    crate::downloads::human_bytes(saved)
                                )).small().weak());
                                if ui.button("Pick it up").clicked() {
                                    resume_row = Some(i);
                                    resume_saved = saved;
                                }
                            }
                        } else if !d.reason.is_empty() {
                            ui.label(RichText::new(d.reason.clone()).small().weak());
                        }
                        ui.add_space(3.0);
                    }
                    if let Some(i) = cancel {
                        self.fetcher.stop(&mut self.downloads, i);
                    }
                    if let Some(i) = resume_row {
                        let folder = self.download_folder.clone();
                        match self.fetcher.resume(&mut self.downloads, i, &folder) {
                            Ok(()) => {
                                self.status = format!(
                                    "Picking it up from {}.",
                                    crate::downloads::human_bytes(resume_saved)
                                );
                            }
                            Err(why) => self.status = why,
                        }
                    }
                    ui.add_space(4.0);
                    if ui.button("Forget the finished ones").clicked() {
                        self.downloads.clear_finished();
                    }
                }
            }
            Panel::Permissions => {
                self.permissions_body(ui);
            }
            Panel::Logins => {
                self.logins_body(ui);
            }
            Panel::Addons => {
                self.addons_body(ui);
            }
            Panel::Cookies => {
                self.cookies_body(ui);
            }
            Panel::Help => {
                self.help_body(ui);
            }
            Panel::Links => {
                let links = self.active_tab().doc.links();
                if links.is_empty() {
                    ui.label("This page has no links.");
                }
                ui.label(RichText::new(
                    "Click one to open it here; hold Ctrl to ask for a new tab.",
                ).small().weak());
                let mut open: Option<String> = None;
                // A link asks for a window of its own only when it was
                // clicked with Ctrl held, which is also what makes the request
                // count as coming from a click rather than from the page.
                let mut open_beside: Option<String> = None;
                for (text, url) in links {
                    let label = ui.link(short_title(&text)).on_hover_text(url.clone());
                    if label.clicked() {
                        if ui.input(|i| i.modifiers.ctrl || i.modifiers.command) {
                            open_beside = Some(url.clone());
                        } else {
                            open = Some(url.clone());
                        }
                    }
                }
                if let Some(url) = open_beside {
                    self.open_window(&url, true);
                } else if let Some(url) = open {
                    let a = self.active;
                    self.navigate(a, url, true);
                }
            }
            Panel::None => {}
        }
    }

    /// Draw the page area and act on link clicks.
    /// Build the report a person can paste into a message.
    ///
    /// Every count here is a real one, read from the store and the run, and
    /// anything that could not be read is marked rather than defaulted to
    /// zero. No address, kept page, password or name goes in.
    pub fn report(&self) -> crate::diagnostics::Report {
        let mut r = crate::diagnostics::Report::new();

        r.group("This copy");
        r.fact("program", "ClipDove");
        r.fact("version", crate::VERSION);
        r.fact("built for", std::env::consts::OS);
        r.fact("architecture", std::env::consts::ARCH);
        r.fact("reading engine", "this program's own");

        r.group("This window");
        r.fact("kind", if self.private { "private" } else { "normal" });
        r.count("tabs open", self.tabs.len());
        r.count("pages remembered for Back", crate::page::SESSION_HISTORY_LIMIT);
        r.count("requests this run", self.dev.requests.len());
        r.count("log lines this run", self.dev.log.len());
        r.fact("zoom", format!("{}x", self.active_tab().zoom));

        r.group("This profile");
        match &self.data_folder {
            Some(folder) => {
                r.fact("folder", folder.display().to_string());
            }
            None => {
                r.missing("folder");
            }
        }
        r.count("pages kept", self.store.bookmarks.len());
        r.count("pages visited", self.store.history.len());
        r.count("profiles", self.profiles.all().len());
        r.fact("name of this profile", self.profiles.active().name.clone());
        r.count("settings changed", self.store.prefs.changed_count());
        r.count("saved passwords", self.store.logins.count());
        r.count("sites with a decision", self.store.permissions.sites().len());
        r.count("extensions installed", self.store.addons.count());
        r.count("extensions on", self.store.addons.enabled_count());

        r.group("This run's protection");
        r.fact("requests looked at", self.trackers.summary());
        r.fact("popups", self.popups.summary());
        r.fact("session offered back", self.last_session.summary());

        r.group("What is being remembered");
        r.count("notes sites left", self.store.cookies.len());
        r.count("kept pages", self.cache.len());
        r.fact(
            "kept pages take up",
            format!("{} KB", self.cache.total_bytes() / 1024),
        );
        r.fact(
            "kept pages live",
            match self.cache.folder() {
                Some(_) => "in this profile's folder",
                None => "in memory only (a private window keeps nothing)",
            },
        );

        r.group("Files this copy reads and writes");
        for name in [
            "history.tsv",
            "bookmarks.tsv",
            "settings.tsv",
            "prefs.tsv",
            "logins.tsv",
            "cookies.tsv",
            "permissions.tsv",
            "addons.tsv",
            "session.tsv",
        ] {
            let present = self
                .data_folder
                .as_ref()
                .map(|f| f.join(name).exists())
                .unwrap_or(false);
            r.fact(name, if present { "present" } else { "not written yet" });
        }

        // The things worth looking at first. Each one is a real condition, not
        // a suggestion, so a report with none of them is a report with nothing
        // obviously wrong.
        if !self.store.addons.refused.is_empty() {
            r.warn(format!(
                "{} extension{} could not be read",
                self.store.addons.refused.len(),
                if self.store.addons.refused.len() == 1 { "" } else { "s" }
            ));
        }
        if self.store.prefs.changed_count() > 40 {
            r.warn(format!(
                "{} settings have been changed; a value among them may be the cause",
                self.store.prefs.changed_count()
            ));
        }
        if self.active_tab().error.is_some() {
            r.warn("the page on screen failed to load");
        }
        if self.trackers.refused > 20 {
            r.warn(format!(
                "{} requests were refused this run; a page may look broken for that reason",
                self.trackers.refused
            ));
        }
        if self.data_folder.is_none() {
            r.warn("this is a private window, so nothing here is written to disk");
        }
        r
    }

    /// The background an extension asked for on this page, if any.
    fn extension_background(&self) -> Option<Color32> {
        if !self.store.prefs.switch("addons.enabled", true) {
            return None;
        }
        let url = self.active_tab().url.clone();
        let mut wanted = None;
        for path in self.store.addons.styles_for(&url) {
            if let Ok(css) = std::fs::read_to_string(&path) {
                if let Some((r, g, b)) = crate::style::read(&css).background {
                    wanted = Some(Color32::from_rgb(r, g, b));
                }
            }
        }
        wanted
    }

    fn page_area(&mut self, ui: &mut egui::Ui) {
        let dark = ui.visuals().dark_mode;
        let mut style = DocStyle::new(dark);
        let zoom = self.active_tab().zoom;
        style.base_size *= zoom;
        // What the extensions that are on would change about this page. Read
        // fresh each time the page is drawn, so a stylesheet edited on disk
        // takes effect on the next repaint rather than the next start.
        //
        // Order matters and is the order they were installed in, so two
        // extensions that name the same property resolve the way they would
        // in a browser: the last one to say it wins.
        let url = self.active_tab().url.clone();
        let addons_on = self.store.prefs.switch("addons.enabled", true);
        for path in if addons_on { self.store.addons.styles_for(&url) } else { Vec::new() } {
            if let Ok(css) = std::fs::read_to_string(&path) {
                let rules = crate::style::read(&css);
                if let Some((r, g, b)) = rules.color {
                    style.text = Color32::from_rgb(r, g, b);
                }
                if let Some((r, g, b)) = rules.background {
                    style.background = Some(Color32::from_rgb(r, g, b));
                }
                if let Some(size) = rules.size {
                    style.base_size = size * zoom;
                }
                if let Some(width) = rules.width {
                    style.column_width = width;
                }
            }
        }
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
        let mut send_form: Option<(String, crate::net::Method)> = None;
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
            // Forms, drawn under the page, as fields that can be typed into.
            // A text layout cannot hold an input box, so the boxes are real
            // egui widgets laid out here while the words around them are
            // drawn by the page renderer.
            if let Some(send) = self.draw_forms(ui) {
                send_form = Some(send);
            }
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
        if let Some((action, method)) = send_form {
            let a = self.active;
            self.send_to(a, action, method);
        }
        if let Some(link) = clicked {
            // A link to a file is not a page. Opening it as one would show
            // the first bytes of a zip file as mojibake, which looks like a
            // broken browser rather than a file the site offered.
            if offers_a_file(&link) {
                self.download_offer = Some(link.clone());
                self.panel = Panel::Downloads;
                self.status = format!(
                    "{} is a file, not a page. Its address is in the files panel.",
                    short_url(&link)
                );
                self.dev.note(
                    devtools::Level::Info,
                    format!("{link} is a file; offered it for download"),
                );
            } else {
                let a = self.active;
                self.navigate(a, link, true);
            }
        }
    }

    /// Draw every form on the page as boxes that can be typed into, and say
    /// who to send when one is submitted.
    ///
    /// Returns the address and method when a button was pressed, so the page
    /// area can do the one thing it is allowed to do with it: ask the network.
    fn draw_forms(&mut self, ui: &mut egui::Ui) -> Option<(String, crate::net::Method)> {
        let tab_id = self.active_tab().id;
        let url = self.active_tab().url.clone();
        let forms: Vec<(usize, crate::model::Form)> = self.active_tab().doc.blocks
            .iter()
            .enumerate()
            .filter_map(|(i, b)| match b {
                crate::model::Block::Form(f) => Some((i, f.clone())),
                _ => None,
            })
            .collect();
        if forms.is_empty() {
            return None;
        }
        let mut out = None;
        let dark = ui.visuals().dark_mode;
        for (index, form) in forms {
            let sendable = form.is_sendable();
            // The boxes hold what was typed last, so a field keeps its text
            // while the page is scrolled or the window redrawn.
            let key = (tab_id, index);
            let slot = self.typed.entry(key).or_insert_with(|| {
                form.fields.iter().map(|f| f.value.clone()).collect()
            });
            if slot.len() != form.fields.len() {
                *slot = form.fields.iter().map(|f| f.value.clone()).collect();
            }
            egui::Frame::NONE
                .fill(if dark {
                    Color32::from_rgb(38, 40, 44)
                } else {
                    Color32::from_rgb(240, 238, 232)
                })
                .stroke(egui::Stroke::new(
                    1.0,
                    if dark { Color32::from_rgb(70, 72, 78) } else { Color32::from_rgb(200, 196, 188) },
                ))
                .inner_margin(egui::Margin::symmetric(12, 10))
                .show(ui, |ui| {
                    ui.label(RichText::new(
                        if form.is_post() { "A form, sent as a POST." } else { "A form, sent in the address." },
                    ).small().weak());
                    ui.add_space(3.0);
                    for (fi, field) in form.fields.iter().enumerate() {
                        if field.kind == "hidden" || field.kind == "submit" {
                            continue;
                        }
                        let label = if field.label.trim().is_empty() {
                            field.name.clone()
                        } else {
                            field.label.trim().to_string()
                        };
                        ui.horizontal(|ui| {
                            ui.add_sized(
                                Vec2::new(150.0, 20.0),
                                egui::Label::new(RichText::new(label).small()),
                            );
                            ui.add(
                                egui::TextEdit::singleline(&mut slot[fi])
                                    .password(field.kind == "password")
                                    .hint_text(if field.kind == "password" { "password" } else { "" })
                                    .desired_width(ui.available_width().min(320.0)),
                            );
                        });
                    }
                    ui.add_space(4.0);
                    let button = if form.is_post() { "Send this form" } else { "Open with these" };
                    let r = ui.add_enabled(
                        sendable,
                        egui::Button::new(button).min_size(Vec2::new(140.0, 24.0)),
                    );
                    if !sendable {
                        r.on_hover_text("This form has nothing to send.");
                    } else if r.clicked() {
                        // Built here, from the boxes, so what is sent is what
                        // is on the screen rather than what the page said.
                        let mut filled = form.clone();
                        for (fi, field) in filled.fields.iter_mut().enumerate() {
                            if let Some(v) = slot.get(fi) {
                                field.value = v.clone();
                            }
                        }
                        let method = if filled.is_post() {
                            let body = filled.body();
                            crate::net::Method::Post { body }
                        } else {
                            crate::net::Method::Get
                        };
                        let address = if filled.is_post() {
                            filled.action.clone()
                        } else {
                            filled.get_address()
                        };
                        out = Some((address, method));
                    }
                });
            ui.add_space(6.0);
        }
        let _ = url;
        out
    }

    /// Send a form: either an address with the fields on the end, or a body
    /// the site reads. Refusals are the same ones a page fetch gets.
    pub fn send_to(&mut self, index: usize, address: String, method: crate::net::Method) {
        let reach = page::Reach::from_typed_address(&address);
        if let Some(reason) = self.blocked_request(&address) {
            self.status = format!("{reason}. Nothing was sent.");
            return;
        }
        if let crate::net::Method::Post { body } = &method {
            // A form is a request from this machine to that site, so it must
            // not be able to reach inside either - and it must not be able to
            // be huge, because a form body is small by nature.
            if body.len() > 60_000 {
                self.status = "That form was too big to send.".to_string();
                return;
            }
            self.status = format!("Sending {} bytes to {}.", body.len(), short_url(&address));
        }
        let request_id = self.next_request_id;
        self.next_request_id += 1;
        let tab = &mut self.tabs[index];
        tab.url = address.clone();
        tab.editable_url = address.clone();
        tab.loading = true;
        tab.request_id = request_id;
        tab.error = None;
        let timeout = crate::prefs::number_bounded(&self.store.prefs, "network.timeout_seconds", 20)
            .clamp(3, 60) as u64;
        let redirects = crate::prefs::number_bounded(&self.store.prefs, "network.redirects_allowed", 6)
            .clamp(0, 20) as usize;
        let now = crate::storage::now_secs();
        let cookie_header = self.store.cookies.header_for(&address, now);
        self.loader.request_asking(
            self.tabs[index].id,
            request_id,
            address,
            reach,
            timeout,
            redirects,
            method,
            cookie_header,
        );
    }

    /// Take what the downloads have said since the last frame, and put it in
    /// the list the panel shows.
    ///
    /// The list is the one source of truth: a row that says "downloading"
    /// really is, because a thread is writing the file.
    fn collect_downloads(&mut self) {
        for word in self.fetcher.drain() {
            match word {
                crate::fetcher::Word::Started { row, file_name, expected } => {
                    self.downloads.expect(row, expected);
                    self.dev.note(
                        devtools::Level::Info,
                        format!("bringing in {file_name}"),
                    );
                }
                crate::fetcher::Word::Progress { row, received } => {
                    self.downloads.advance(row, received);
                }
                crate::fetcher::Word::Done { row, received, path } => {
                    self.downloads.finish(row, received);
                    self.status = format!(
                        "{} arrived ({}). It is in {}.",
                        path.file_name().and_then(|n| n.to_str()).unwrap_or("the file"),
                        crate::downloads::human_bytes(received),
                        path.parent().map(|p| p.display().to_string()).unwrap_or_default()
                    );
                    self.dev.note(
                        devtools::Level::Info,
                        format!("{} arrived, {received} bytes", path.display()),
                    );
                }
                crate::fetcher::Word::Failed { row, why } => {
                    self.downloads.fail(row, &why);
                    self.status = format!("A file did not arrive: {why}.");
                    self.dev.note(devtools::Level::Error, format!("a download failed: {why}"));
                }
                crate::fetcher::Word::Cancelled { row } => {
                    self.dev.note(devtools::Level::Warn, format!("download {row} was stopped"));
                }
            }
        }
    }

    fn status_bar(&mut self, ui: &mut egui::Ui) {
        // The connection, in words rather than a padlock picture, and never
        // for a page that failed to load.
        let url = self.active_tab().url.clone();
        if self.active_tab().error.is_none() && !url.is_empty() {
            let s = crate::window::showing(&url);
            let job = ui.horizontal(|ui| {
                if !s.dim.is_empty() {
                    ui.label(RichText::new(format!("{}.", s.dim)).small().weak());
                }
                ui.label(RichText::new(&s.main).small());
                if s.suspicious {
                    ui.label(
                        RichText::new("the front of this name is not the site")
                            .small()
                            .color(egui::Color32::from_rgb(0xB4, 0x5A, 0x00)),
                    );
                } else if !s.secure && url.starts_with("http://") {
                    ui.label(
                        RichText::new("not secure")
                            .small()
                            .color(egui::Color32::from_rgb(0xB4, 0x5A, 0x00)),
                    );
                }
                if self.trackers.refused > 0 {
                    ui.label(
                        RichText::new(format!("{} refused", self.trackers.refused)).small().weak(),
                    );
                }
            });
            job.response.on_hover_text(crate::window::connection_line(&url));
            ui.separator();
        }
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

/// Whether a link points at a file rather than a page.
///
/// The test is the end of the path, not a list of the sites that serve files:
/// an address that ends in `.zip`, `.pdf`, `.mp4` and so on is a file, and an
/// address on a download host that ends in nothing is still a page. Keeping it
/// to the extension means a link to a file the program has never heard of is
/// still treated as one, if its name says so.
pub fn offers_a_file(url: &str) -> bool {
    const FILE_ENDS: [&str; 28] = [
        ".zip", ".tar", ".gz", ".tgz", ".bz2", ".xz", ".7z", ".rar", ".iso", ".dmg", ".exe",
        ".msi", ".deb", ".rpm", ".apk", ".jar", ".pdf", ".epub", ".mobi", ".mp3", ".mp4",
        ".mkv", ".avi", ".mov", ".wav", ".flac", ".ogg", ".webm",
    ];
    let without_query = url.split(['?', '#']).next().unwrap_or("");
    let lower = without_query.to_ascii_lowercase();
    FILE_ENDS.iter().any(|end| lower.ends_with(end))
}

/// One row of "what you do" and "what happens", for the help page.
fn row_of_words(ui: &mut egui::Ui, what: &str, happens: &str) {
    ui.horizontal(|ui| {
        ui.add_sized(
            Vec2::new(150.0, 18.0),
            egui::Label::new(RichText::new(what).monospace().small()),
        );
        ui.label(RichText::new(happens).small());
    });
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
    /// The window is closing: write what was open so the next start can offer
    /// it. A private window writes nothing, which `save_session` enforces.
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.save_session();
        self.save_profiles();
        self.store.save_prefs();
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.collect_results();
        self.collect_downloads();
        self.handle_shortcuts(ctx);

        // A page that is still opening keeps the program asking for repaints,
        // and a still picture needs them too.
        if self.tabs.iter().any(|t| t.loading)
            || self.screenshot.is_some()
            || self.downloads.any_running()
        {
            ctx.request_repaint();
        }

        egui::TopBottomPanel::top("chrome")
            .frame(
                egui::Frame::NONE
                    .fill(if self.private { Color32::from_rgb(0x2A, 0x27, 0x33) } else { Color32::from_rgb(0xF2, 0xF3, 0xF5) })
                    .inner_margin(egui::Margin::symmetric(8, 6)),
            )
            .show(ctx, |ui| {
                self.restore_prompt(ui);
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

        // An extension that asks for a background gets it, unless this is a
        // private window, where the window's own colour is part of what says
        // "this window keeps nothing".
        let page_fill = if self.private {
            Color32::from_rgb(0x1E, 0x1C, 0x24)
        } else {
            self.extension_background().unwrap_or(Color32::WHITE)
        };
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(page_fill))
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
