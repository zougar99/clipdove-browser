//! Tabs and the pages they hold. A tab keeps a session history - the list of
//! pages visited in that tab - so Back and Forward move through what was
//! actually seen, without going to the network again.

use crate::htmltext;
use crate::model::{Block, Document, Span};
use crate::net::{self, FetchOutcome};
use crate::storage::Store;
use std::sync::mpsc::{channel, Receiver, Sender};

/// How many pages one tab remembers for Back/Forward. The original keeps this
/// in its own preference (sessionhistory.max_entries); 50 is the usual value.
pub const SESSION_HISTORY_LIMIT: usize = 50;

#[derive(Clone)]
pub struct SessionEntry {
    pub url: String,
    pub title: String,
    pub doc: Document,
    /// How far down the page was, so Back returns to the same place.
    pub scroll: f32,
}

pub struct FindState {
    pub open: bool,
    pub needle: String,
    pub match_case: bool,
    pub current: usize,
    pub total: usize,
}

impl Default for FindState {
    fn default() -> Self {
        FindState { open: false, needle: String::new(), match_case: false, current: 0, total: 0 }
    }
}

pub struct Tab {
    pub id: u64,
    pub url: String,
    pub title: String,
    pub doc: Document,
    pub entries: Vec<SessionEntry>,
    pub cursor: usize,
    pub loading: bool,
    /// Set while a fetch is in flight, so a slow page never blocks drawing.
    pub request_id: u64,
    pub scroll_to: Option<f32>,
    pub find: FindState,
    pub editable_url: String,
    pub status: String,
    pub error: Option<String>,
    /// Text size for this tab, as a multiple of the normal reading size.
    pub zoom: f32,
}

impl Tab {
    pub fn blank(id: u64, url: &str, doc: Document) -> Tab {
        Tab {
            id,
            url: url.to_string(),
            title: doc.title.clone(),
            entries: vec![SessionEntry { url: url.to_string(), title: doc.title.clone(), doc: doc.clone(), scroll: 0.0 }],
            doc,
            cursor: 0,
            loading: false,
            request_id: 0,
            scroll_to: None,
            find: FindState::default(),
            editable_url: url.to_string(),
            status: String::new(),
            error: None,
            zoom: 1.0,
        }
    }

    pub fn can_back(&self) -> bool {
        self.cursor > 0
    }
    pub fn can_forward(&self) -> bool {
        self.cursor + 1 < self.entries.len()
    }

    pub fn go_back(&mut self) {
        if self.can_back() {
            self.cursor -= 1;
            self.restore_entry();
        }
    }

    pub fn go_forward(&mut self) {
        if self.can_forward() {
            self.cursor += 1;
            self.restore_entry();
        }
    }

    fn restore_entry(&mut self) {
        if let Some(e) = self.entries.get(self.cursor).cloned() {
            self.url = e.url.clone();
            self.title = e.title;
            self.doc = e.doc;
            self.editable_url = self.url.clone();
            self.scroll_to = Some(e.scroll);
            self.find.total = self.doc.count_matches(&self.find.needle, self.find.match_case);
            self.find.current = 0;
        }
    }

    /// Adopt a freshly loaded page, adding it to the session history.
    pub fn arrive(&mut self, url: &str, doc: Document) {
        self.arrive_at(url, doc, 0.0)
    }

    /// Adopt a page, remembering how far down it was first shown.
    pub fn arrive_at(&mut self, url: &str, doc: Document, scroll: f32) {
        self.url = url.to_string();
        self.title = doc.title.clone();
        self.doc = doc;
        self.editable_url = url.to_string();
        self.loading = false;
        self.error = None;
        self.scroll_to = Some(scroll);

        // Drop anything ahead of the cursor, then add this page.
        self.entries.truncate(self.cursor + 1);
        self.entries.push(SessionEntry {
            url: self.url.clone(),
            title: self.title.clone(),
            doc: self.doc.clone(),
            scroll,
        });
        if self.entries.len() > SESSION_HISTORY_LIMIT {
            self.entries.remove(0);
        }
        self.cursor = self.entries.len() - 1;

        self.find.total = self.doc.count_matches(&self.find.needle, self.find.match_case);
        self.find.current = 0;
    }

    /// Note how far down the page is now, so Back can come back to it.
    pub fn remember_scroll(&mut self, scroll: f32) {
        if let Some(entry) = self.entries.get_mut(self.cursor) {
            entry.scroll = scroll.max(0.0);
        }
    }

    pub fn refresh_find(&mut self) {
        self.find.total = self.doc.count_matches(&self.find.needle, self.find.match_case);
        if self.find.total == 0 {
            self.find.current = 0;
        } else if self.find.current >= self.find.total {
            self.find.current = self.find.total - 1;
        }
    }

    /// Scroll to the current match, if there is one.
    pub fn jump_to_match(&mut self) {
        if self.find.total == 0 {
            return;
        }
        if let Some(block) = self.doc.block_of_match(&self.find.needle, self.find.current, self.find.match_case) {
            // Aim the view roughly at the block; blocks are laid out top-down
            // with a fairly even rhythm, so an estimate from the block index
            // gets close and keeps the scroll simple.
            let approx = (block as f32) * 34.0;
            self.scroll_to = Some(approx);
        }
    }
}

pub struct Loader {
    tx: Sender<Loaded>,
    rx: Receiver<Loaded>,
}

pub struct Loaded {
    pub tab_id: u64,
    pub request_id: u64,
    pub url: String,
    pub outcome: FetchOutcome,
    pub took_ms: u128,
}

/// Whether this address may reach the machine and the network it runs on.
///
/// A page never gets to: the only way in is a person typing the address. This
/// is the decision the app makes before asking the loader for anything, and it
/// is passed down rather than guessed at lower layers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reach {
    /// A public site: anything that resolves inside is refused.
    Public,
    /// A machine the person named themselves.
    Local,
}

impl Reach {
    /// Decide from what was typed: `true` when the address is plainly this
    /// machine or this network, which is the only case a person means it.
    pub fn from_typed_address(url: &str) -> Reach {
        if crate::safety::is_local(url) {
            Reach::Local
        } else {
            Reach::Public
        }
    }
}

impl Loader {
    pub fn new() -> Loader {
        let (tx, rx) = channel();
        Loader { tx, rx }
    }

    /// Ask for one address. The work happens on its own thread so the window
    /// keeps drawing; the answer is collected by `drain`.
    ///
    /// The timeout and the redirect limit come from the person's settings, so
    /// changing them in the settings page changes what actually happens.
    pub fn request(
        &self,
        tab_id: u64,
        request_id: u64,
        url: String,
        reach: Reach,
        timeout_secs: u64,
        redirects_allowed: usize,
    ) {
        self.request_asking(
            tab_id,
            request_id,
            url,
            reach,
            timeout_secs,
            redirects_allowed,
            net::Method::Get,
            None,
        );
    }

    /// Ask for an address with a method and the person's cookie header.
    ///
    /// The header is built here, on the window's thread, and handed over as a
    /// finished string: a worker that reached into the jar could read it while
    /// the window was writing to it.
    pub fn request_asking(
        &self,
        tab_id: u64,
        request_id: u64,
        url: String,
        reach: Reach,
        timeout_secs: u64,
        redirects_allowed: usize,
        method: net::Method,
        cookie_header: Option<String>,
    ) {
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let started = std::time::Instant::now();
            let request = net::Ask {
                method,
                cookie_header,
                timeout_secs,
                allow_local: reach == Reach::Local,
                redirects_allowed,
            };
            let outcome = net::ask(&url, &request);
            let took_ms = started.elapsed().as_millis();
            let _ = tx.send(Loaded { tab_id, request_id, url, outcome, took_ms });
        });
    }

    pub fn drain(&self) -> Vec<Loaded> {
        self.rx.try_iter().collect()
    }
}

/// Build the page for an address that starts with bwc:// (the program's own
/// pages, the way a browser has its own internal pages).
pub fn builtin_page(url: &str, store: &Store) -> Option<Document> {
    let path = url.trim_start_matches("bwc://").trim_end_matches('/').to_ascii_lowercase();
    let path = path.split(['?', '#']).next().unwrap_or("").to_string();
    match path.as_str() {
        "" | "home" | "newtab" => Some(home_page(store)),
        "about" => Some(about_page()),
        "help" | "shortcuts" => Some(help_page()),
        "bookmarks" => Some(bookmarks_page(store)),
        "history" => Some(history_page(store)),
        "settings" | "preferences" => Some(settings_page(store)),
        "blank" => Some(Document {
            title: "Blank page".to_string(),
            url: url.to_string(),
            blocks: Vec::new(),
            notice: None,
        }),
        _ => Some(error_page(url, "That internal page doesn't exist.", url)),
    }
}

fn home_page(store: &Store) -> Document {
    let mut blocks: Vec<Block> = Vec::new();
    blocks.push(Block::Heading(1, vec![Span::text("ClipDove")]));
    blocks.push(Block::Paragraph(vec![Span::text(
        "Type an address in the bar above, or pick a page below. Type words instead of an address to search.",
    )]));

    blocks.push(Block::Heading(2, vec![Span::text("Kept pages")]));
    if store.bookmarks.is_empty() {
        blocks.push(Block::Paragraph(vec![Span::text("Nothing kept yet. The star in the bar keeps a page.")]));
    } else {
        for b in store.bookmarks.iter().take(8) {
            blocks.push(Block::Item {
                marker: "•".to_string(),
                spans: vec![Span::link(b.title.clone(), b.url.clone())],
                depth: 0,
            });
        }
    }

    blocks.push(Block::Heading(2, vec![Span::text("Recently visited")]));
    let recent: Vec<_> = store.history.iter().filter(|h| !h.private).take(6).collect();
    if recent.is_empty() {
        blocks.push(Block::Paragraph(vec![Span::text("No pages visited yet in this profile.")]));
    } else {
        for h in recent {
            let title = if h.title.is_empty() { h.url.clone() } else { h.title.clone() };
            blocks.push(Block::Item {
                marker: "•".to_string(),
                spans: vec![Span::link(title, h.url.clone())],
                depth: 0,
            });
        }
    }

    blocks.push(Block::Heading(2, vec![Span::text("This program's own pages")]));
    for (label, url) in [
        ("What this program is", "bwc://about"),
        ("Keyboard shortcuts", "bwc://help"),
        ("Everything kept", "bwc://bookmarks"),
        ("Everything visited", "bwc://history"),
        ("Settings", "bwc://settings"),
    ] {
        blocks.push(Block::Item {
            marker: "•".to_string(),
            spans: vec![Span::link(label, url)],
            depth: 0,
        });
    }

    Document { title: "Start page".to_string(), url: "bwc://home".to_string(), blocks, notice: None }
}

fn about_page() -> Document {
    let blocks = vec![
        Block::Heading(1, vec![Span::text("What this program is")]),
        Block::Paragraph(vec![Span::text(
            "This is a small browser built from scratch for one person: tabs, an address bar, pages, history, kept pages, finding words on a page, and a private window.",
        )]),
        Block::Heading(2, vec![Span::text("What it does")]),
        Block::Item {
            marker: "1.".to_string(),
            spans: vec![Span::text(
                "Opens real sites and shows their words, headings, lists, links and quotes as readable text.",
            )],
            depth: 0,
        },
        Block::Item {
            marker: "2.".to_string(),
            spans: vec![Span::text(
                "Keeps what you visit and what you star, in your own profile folder, between runs.",
            )],
            depth: 0,
        },
        Block::Item {
            marker: "3.".to_string(),
            spans: vec![Span::text("Remembers each tab's pages, so Back and Forward are instant.")],
            depth: 0,
        },
        Block::Item {
            marker: "4.".to_string(),
            spans: vec![Span::text("Opens a private window that writes nothing to disk.")],
            depth: 0,
        },
        Block::Heading(2, vec![Span::text("What it doesn't do yet")]),
        Block::Paragraph(vec![Span::text(
            "It doesn't run a site's scripts, draw its layout, play video, or sign you in to anything with a form. Pages are shown as text, so buttons inside a page mostly won't work.",
        )]),
        Block::Heading(2, vec![Span::text("Where its pieces live")]),
        Block::Paragraph(vec![Span::text(
            "The window, the tab strip and the page reader are our own code; the network part speaks plain HTTP and TLS directly.",
        )]),
        Block::Paragraph(vec![Span::text("Address: bwc://about")]),
    ];
    Document { title: "What this program is".to_string(), url: "bwc://about".to_string(), blocks, notice: None }
}

fn help_page() -> Document {
    let mut blocks = vec![Block::Heading(1, vec![Span::text("Keyboard shortcuts")])];
    for (keys, what) in [
        ("Ctrl+T", "a new tab"),
        ("Ctrl+Shift+T", "open the last closed tab again"),
        ("Ctrl+W", "close this tab"),
        ("Ctrl+L", "jump to the address bar"),
        ("Ctrl+R  or  F5", "reload this page"),
        ("Ctrl+F", "find words on this page"),
        ("Ctrl+D", "keep this page, or stop keeping it"),
        ("Ctrl+H", "everything visited"),
        ("Ctrl+B", "everything kept"),
        ("Alt+Left  /  Alt+Right", "back and forward"),
        ("Ctrl+Plus  /  Ctrl+Minus  /  Ctrl+0", "bigger, smaller, normal text"),
        ("Ctrl+Shift+I  or  F12", "tools for developers"),
        ("Esc", "close the find bar or a side panel"),
    ] {
        blocks.push(Block::Item {
            marker: "•".to_string(),
            spans: vec![Span::bold(format!("{keys}  ")), Span::text(format!("- {what}"))],
            depth: 0,
        });
    }
    blocks.push(Block::Rule);
    blocks.push(Block::Paragraph(vec![Span::text(
        "In the address bar, pressing Enter opens what you typed. If what you typed has no dots and isn't an address, it's sent to your search engine.",
    )]));
    blocks.push(Block::Paragraph(vec![Span::text(
        "A link opens in a new tab with Ctrl+click or a middle-click.",
    )]));
    Document { title: "Keyboard shortcuts".to_string(), url: "bwc://help".to_string(), blocks, notice: None }
}

fn bookmarks_page(store: &Store) -> Document {
    let mut blocks = vec![Block::Heading(1, vec![Span::text("Everything kept")])];
    if store.bookmarks.is_empty() {
        blocks.push(Block::Paragraph(vec![Span::text("Nothing kept yet.")]));
    } else {
        let mut folders: Vec<String> = Vec::new();
        for b in &store.bookmarks {
            if !folders.contains(&b.folder) {
                folders.push(b.folder.clone());
            }
        }
        for folder in folders {
            blocks.push(Block::Heading(2, vec![Span::text(folder.clone())]));
            for b in store.bookmarks.iter().filter(|b| b.folder == folder) {
                blocks.push(Block::Item {
                    marker: "•".to_string(),
                    spans: vec![Span::link(b.title.clone(), b.url.clone())],
                    depth: 0,
                });
            }
        }
    }
    Document { title: "Everything kept".to_string(), url: "bwc://bookmarks".to_string(), blocks, notice: None }
}

fn history_page(store: &Store) -> Document {
    let mut blocks = vec![Block::Heading(1, vec![Span::text("Everything visited")])];
    let rows: Vec<_> = store.history.iter().filter(|h| !h.private).take(200).collect();
    if rows.is_empty() {
        blocks.push(Block::Paragraph(vec![Span::text("No pages visited yet.")]));
    } else {
        blocks.push(Block::Paragraph(vec![Span::text(format!(
            "{} visits, newest first.",
            rows.len()
        ))]));
        for h in rows {
            let title = if h.title.is_empty() { h.url.clone() } else { h.title.clone() };
            blocks.push(Block::Item {
                marker: "•".to_string(),
                spans: vec![Span::link(title, h.url.clone()), Span::text(format!("  — {}", h.url))],
                depth: 0,
            });
        }
    }
    Document { title: "Everything visited".to_string(), url: "bwc://history".to_string(), blocks, notice: None }
}

fn settings_page(store: &Store) -> Document {
    let s = &store.settings;
    let blocks = vec![
        Block::Heading(1, vec![Span::text("Settings")]),
        Block::Paragraph(vec![Span::text("These are kept with your profile and used on the next run.")]),
        Block::Heading(2, vec![Span::text("Pages")]),
        Block::Item {
            marker: "•".to_string(),
            spans: vec![Span::bold("Opening page: "), Span::text(s.homepage.clone())],
            depth: 0,
        },
        Block::Item {
            marker: "•".to_string(),
            spans: vec![Span::bold("Search address: "), Span::text(s.search_url.clone())],
            depth: 0,
        },
        Block::Heading(2, vec![Span::text("Kept visits")]),
        Block::Item {
            marker: "•".to_string(),
            spans: vec![Span::bold("Visits remembered: "), Span::text(s.history_limit.to_string())],
            depth: 0,
        },
        Block::Item {
            marker: "•".to_string(),
            spans: vec![Span::bold("Pages per tab for Back: "), Span::text(SESSION_HISTORY_LIMIT.to_string())],
            depth: 0,
        },
        Block::Paragraph(vec![Span::text(
            "Change these from the settings panel in the window; this page shows what is in force.",
        )]),
    ];
    Document { title: "Settings".to_string(), url: "bwc://settings".to_string(), blocks, notice: None }
}

pub fn error_page(url: &str, why: &str, for_url: &str) -> Document {
    let blocks = vec![
        Block::Heading(1, vec![Span::text("This page didn't open")]),
        Block::Paragraph(vec![Span::text(why.to_string())]),
        Block::Paragraph(vec![Span::bold("Address: "), Span::text(url.to_string())]),
        Block::Rule,
        Block::Paragraph(vec![Span::text(
            "Check the address, or try again - sites are sometimes just slow or unreachable from here.",
        )]),
        Block::Paragraph(vec![Span::link("Back to the start page", "bwc://home")]),
    ];
    Document {
        title: "This page didn't open".to_string(),
        url: for_url.to_string(),
        blocks,
        notice: Some(why.to_string()),
    }
}

/// Turn a fetched answer into a document.
pub fn document_from_fetch(url: &str, content_type: &str, charset: Option<&str>, body: &[u8], status: u16) -> Document {
    let text = net::bytes_to_text(body, charset);
    if content_type.starts_with("text/html") || content_type.starts_with("application/xhtml") || content_type.contains("html") {
        let fallback = url.to_string();
        let parsed = htmltext::parse(&text, url, &fallback);
        let mut doc = parsed.doc;
        if !(200..300).contains(&status) {
            doc.notice = Some(format!("The site answered with status {status}."));
        }
        doc
    } else if content_type.starts_with("text/plain") {
        Document {
            title: url.to_string(),
            url: url.to_string(),
            blocks: vec![Block::Pre(text.trim_end().to_string())],
            notice: None,
        }
    } else {
        let kind = if content_type.is_empty() { "an unknown kind of file".to_string() } else { content_type.to_string() };
        Document {
            title: url.to_string(),
            url: url.to_string(),
            blocks: vec![
                Block::Heading(1, vec![Span::text("Not a page")]),
                Block::Paragraph(vec![Span::text(format!(
                    "This address answered with {kind}, which this program doesn't show. It shows pages written in HTML and plain text."
                ))]),
                Block::Paragraph(vec![Span::text(url.to_string())]),
            ],
            notice: None,
        }
    }
}
