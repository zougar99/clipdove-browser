//! Places kept between runs: history, bookmarks and settings. They live in
//! the program's own data folder, and a private window never writes them.

use crate::prefs::{self, Prefs};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
pub struct HistoryRow {
    pub url: String,
    pub title: String,
    pub when: u64,
    /// A visit in a private window is kept in memory only and marked so.
    pub private: bool,
}

#[derive(Clone, Debug)]
pub struct Bookmark {
    pub url: String,
    pub title: String,
    pub folder: String,
}

#[derive(Clone, Debug)]
pub struct Settings {
    /// The site a brand-new tab opens.
    pub homepage: String,
    pub search_url: String,
    /// How many visits the history keeps.
    pub history_limit: usize,
    pub match_case_default: bool,
    /// Open links typed in a new tab instead of the current one.
    pub new_tab_for_search: bool,
    /// The name this profile is labelled with. It stays on this computer.
    pub account_name: String,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            homepage: "bwc://home".to_string(),
            search_url: "https://duckduckgo.com/html/?q=%s".to_string(),
            history_limit: 5000,
            match_case_default: false,
            new_tab_for_search: false,
            account_name: String::new(),
        }
    }
}

#[derive(Default)]
pub struct Store {
    pub history: Vec<HistoryRow>,
    pub bookmarks: Vec<Bookmark>,
    pub settings: Settings,
    /// The advanced settings, in the shape a browser keeps them. Written next
    /// to the rest of the profile and read back on the next run.
    pub prefs: Prefs,
    /// Saved passwords, kept as fingerprints so the words are not in the file.
    pub logins: crate::vault::Logins,
    /// What each site is allowed to do, decided once and remembered.
    pub permissions: crate::permissions::Permissions,
    /// Installed extensions, read again from their folders on every start so
    /// an edited extension is the one that runs.
    pub addons: crate::addons::Addons,
    /// The notes sites have left, handed back on the next request so a site
    /// can remember a person between two pages.
    pub cookies: crate::cookies::Jar,
    dir: Option<PathBuf>,
}

impl Store {
    /// The folder this profile lives in, when it keeps one. A private window
    /// has none, which is how it writes nothing.
    pub fn folder(&self) -> Option<&Path> {
        self.dir.as_deref()
    }
}

pub fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

impl Store {
    pub fn load(dir: Option<PathBuf>) -> Store {
        let mut store = Store { dir, ..Default::default() };
        store.prefs = prefs::shipped();
        if let Some(dir) = store.dir.clone() {
            std::fs::create_dir_all(&dir).ok();
            store.history = read_history(&dir.join("history.tsv"));
            store.bookmarks = read_bookmarks(&dir.join("bookmarks.tsv"));
            store.settings = read_settings(&dir.join("settings.tsv"));
            if let Ok(text) = std::fs::read_to_string(dir.join("prefs.tsv")) {
                store.prefs.load_text(&text);
            }
            if let Ok(text) = std::fs::read_to_string(dir.join("logins.tsv")) {
                store.logins = crate::vault::Logins::from_text(&text);
            }
            if let Ok(text) = std::fs::read_to_string(dir.join("permissions.tsv")) {
                store.permissions = crate::permissions::Permissions::from_text(&text);
            }
            if let Ok(text) = std::fs::read_to_string(dir.join("addons.tsv")) {
                store.addons.load_text(&text);
            }
            if let Ok(text) = std::fs::read_to_string(dir.join("cookies.tsv")) {
                store.cookies = crate::cookies::Jar::from_text(&text, now_secs());
            }
        }
        if store.bookmarks.is_empty() {
            store.bookmarks = default_bookmarks();
        }
        store
    }

    /// Record a visit. Private visits stay in this run's list only.
    pub fn add_visit(&mut self, url: &str, title: &str, private: bool) {
        // The program's own pages are not places you visited. The old code
        // said this in a comment and then recorded them anyway, because the
        // branch was empty; now it actually returns.
        if url.starts_with("bwc://") && !url.contains("reader") {
            return;
        }
        self.history.insert(
            0,
            HistoryRow { url: url.to_string(), title: title.to_string(), when: now_secs(), private },
        );
        let limit = self.settings.history_limit.max(10);
        if self.history.len() > limit {
            self.history.truncate(limit);
        }
        self.save_history();
    }

    pub fn clear_history(&mut self) {
        self.history.clear();
        self.save_history();
    }

    pub fn forget_between(&mut self, from: u64, to: u64) {
        self.history.retain(|h| h.when < from || h.when > to);
        self.save_history();
    }

    pub fn toggle_bookmark(&mut self, url: &str, title: &str) -> bool {
        if let Some(pos) = self.bookmarks.iter().position(|b| b.url == url) {
            self.bookmarks.remove(pos);
            self.save_bookmarks();
            false
        } else {
            self.bookmarks.push(Bookmark {
                url: url.to_string(),
                title: title.to_string(),
                folder: "Bookmarks".to_string(),
            });
            self.save_bookmarks();
            true
        }
    }

    pub fn is_bookmarked(&self, url: &str) -> bool {
        self.bookmarks.iter().any(|b| b.url == url)
    }

    pub fn remove_bookmark(&mut self, url: &str) {
        self.bookmarks.retain(|b| b.url != url);
        self.save_bookmarks();
    }

    /// Write the advanced settings. A private window has no folder, so this
    /// does nothing at all for it.
    /// Write the saved passwords. Private windows have no folder, so they
    /// write nothing and keep what they had in memory only.
    pub fn save_logins(&self) {
        let Some(dir) = &self.dir else { return };
        let _ = std::fs::write(dir.join("logins.tsv"), self.logins.to_text());
    }

    /// Write what each site is allowed to do.
    pub fn save_permissions(&self) {
        let Some(dir) = &self.dir else { return };
        let _ = std::fs::write(dir.join("permissions.tsv"), self.permissions.to_text());
    }

    /// Write the extension list. The manifests themselves are read from the
    /// folders, so an extension that was edited is picked up next start.
    /// Write the cookie jar, dropping what has already expired so the file
    /// does not grow with notes nobody will read again.
    pub fn save_cookies(&self) {
        let Some(dir) = &self.dir else { return };
        let mut jar = self.cookies.clone();
        jar.sweep(now_secs());
        let _ = std::fs::write(dir.join("cookies.tsv"), jar.to_text());
    }

    pub fn save_addons(&self) {
        let Some(dir) = &self.dir else { return };
        let _ = std::fs::write(dir.join("addons.tsv"), self.addons.to_text());
    }

    /// Where an extension folder is unpacked, beside the profile so a person
    /// can find it.
    pub fn addons_folder(&self) -> Option<std::path::PathBuf> {
        let dir = self.dir.as_ref()?;
        let folder = dir.parent().unwrap_or(dir).join("Addons");
        Some(folder)
    }

    pub fn save_prefs(&self) {
        let Some(dir) = &self.dir else { return };
        let _ = std::fs::write(dir.join("prefs.tsv"), self.prefs.to_text());
    }

    pub fn save_settings(&self) {
        let Some(dir) = &self.dir else { return };
        let s = &self.settings;
        let text = format!(
            "homepage\t{}\nsearch_url\t{}\nhistory_limit\t{}\nmatch_case_default\t{}\nnew_tab_for_search\t{}\naccount_name\t{}\n",
            clean(&s.homepage), clean(&s.search_url), s.history_limit, s.match_case_default, s.new_tab_for_search, clean(&s.account_name)
        );
        let _ = std::fs::write(dir.join("settings.tsv"), text);
    }

    fn save_history(&self) {
        let Some(dir) = &self.dir else { return };
        let mut text = String::new();
        for h in self.history.iter().filter(|h| !h.private) {
            text.push_str(&format!("{}\t{}\t{}\n", h.when, clean(&h.url), clean(&h.title)));
        }
        let _ = std::fs::write(dir.join("history.tsv"), text);
    }

    fn save_bookmarks(&self) {
        let Some(dir) = &self.dir else { return };
        let mut text = String::new();
        for b in &self.bookmarks {
            text.push_str(&format!("{}\t{}\t{}\n", clean(&b.folder), clean(&b.url), clean(&b.title)));
        }
        let _ = std::fs::write(dir.join("bookmarks.tsv"), text);
    }
}

fn clean(s: &str) -> String {
    s.replace(['\t', '\n', '\r'], " ")
}

fn read_history(path: &Path) -> Vec<HistoryRow> {
    let Ok(text) = std::fs::read_to_string(path) else { return Vec::new() };
    text.lines()
        .filter_map(|line| {
            let mut parts = line.splitn(3, '\t');
            let when = parts.next()?.parse::<u64>().ok()?;
            let url = parts.next()?.to_string();
            let title = parts.next().unwrap_or("").to_string();
            Some(HistoryRow { url, title, when, private: false })
        })
        .collect()
}

fn read_bookmarks(path: &Path) -> Vec<Bookmark> {
    let Ok(text) = std::fs::read_to_string(path) else { return Vec::new() };
    text.lines()
        .filter_map(|line| {
            let mut parts = line.splitn(3, '\t');
            let folder = parts.next()?.to_string();
            let url = parts.next()?.to_string();
            let title = parts.next().unwrap_or("").to_string();
            Some(Bookmark { url, title, folder })
        })
        .collect()
}

fn read_settings(path: &Path) -> Settings {
    let mut settings = Settings::default();
    let Ok(text) = std::fs::read_to_string(path) else { return settings };
    let mut map: BTreeMap<String, String> = BTreeMap::new();
    for line in text.lines() {
        if let Some((k, v)) = line.split_once('\t') {
            map.insert(k.to_string(), v.to_string());
        }
    }
    if let Some(v) = map.get("homepage") {
        settings.homepage = v.clone();
    }
    if let Some(v) = map.get("search_url") {
        settings.search_url = v.clone();
    }
    if let Some(v) = map.get("history_limit").and_then(|v| v.parse().ok()) {
        settings.history_limit = v;
    }
    if let Some(v) = map.get("match_case_default").and_then(|v| v.parse().ok()) {
        settings.match_case_default = v;
    }
    if let Some(v) = map.get("new_tab_for_search").and_then(|v| v.parse().ok()) {
        settings.new_tab_for_search = v;
    }
    if let Some(v) = map.get("account_name") {
        settings.account_name = v.clone();
    }
    settings
}

fn default_bookmarks() -> Vec<Bookmark> {
    vec![
        Bookmark {
            url: "bwc://home".to_string(),
            title: "Start page".to_string(),
            folder: "Bookmarks".to_string(),
        },
        Bookmark {
            url: "bwc://about".to_string(),
            title: "What this program is".to_string(),
            folder: "Bookmarks".to_string(),
        },
        Bookmark {
            url: "bwc://help".to_string(),
            title: "Keyboard shortcuts".to_string(),
            folder: "Bookmarks".to_string(),
        },
    ]
}
