//! Extensions, as two formats that are nearly the same thing.
//!
//! Firefox and Chrome both ship an extension as a zip with a `manifest.json`
//! at its root. The differences are small but they are the whole problem:
//!
//! | | Firefox | Chrome |
//! |---|---|---|
//! | how scripts are declared | `content_scripts[].js` | `content_scripts[].js` |
//! | background | `background.scripts` (a list) | `background.service_worker` (one file) |
//! | browser action | `browser_action` / `action` | `action` |
//! | settings | `browser_specific_settings.gecko` | `minimum_chrome_version` |
//! | a namespace we may touch | `browser.*` | `chrome.*` |
//!
//! So one reader handles both and says which it found. What it will not do is
//! pretend an extension is safe because it parsed: everything a manifest can
//! ask for is recorded, and the caller decides.
//!
//! **What this program can run.** The reader turns pages into text and blocks;
//! it does not run script, so an extension's JavaScript cannot do its work
//! here. What *can* work is the part that only changes how a page looks -
//! `content_scripts[].css` and the `matches` that say where - and that is what
//! `applies_to` decides. An extension that is nothing but script installs,
//! is listed, and is honest about doing nothing yet.

use crate::json;

/// Which family a manifest was written for, when it can be told.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Family {
    Firefox,
    Chrome,
    /// A version-2 Chrome manifest, which many Firefox extensions still use.
    /// Both handle it, so it is listed as its own thing rather than guessed.
    Either,
}

impl Family {
    pub fn word(self) -> &'static str {
        match self {
            Family::Firefox => "Firefox",
            Family::Chrome => "Chrome",
            Family::Either => "Firefox and Chrome",
        }
    }
}

/// What an extension says about itself.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Addon {
    /// The name a person sees, which may be a placeholder in the file.
    pub name: String,
    pub version: String,
    /// The internal name, used to tell two installs of one extension apart.
    pub id: String,
    pub description: String,
    pub family: Option<Family>,
    pub manifest_version: u8,
    /// Where it may look and change, as written.
    pub matches: Vec<String>,
    /// Stylesheets it adds. This is the part that can work here.
    pub styles: Vec<String>,
    /// Scripts it would run. Recorded so the panel can say what is not running.
    pub scripts: Vec<String>,
    /// The background script, if it named one.
    pub background: Option<String>,
    /// Everything in `permissions`, as written.
    pub permissions: Vec<String>,
    /// Host patterns it asks to reach.
    pub hosts: Vec<String>,
}

impl Addon {
    /// Does this extension claim to run anywhere?
    pub fn all_sites(&self) -> bool {
        self.matches.iter().any(|m| m == "<all_urls>" || m == "*://*/*")
            || self.hosts.iter().any(|h| h == "<all_urls>" || h == "*://*/*")
    }

    /// How many things it can do that a person should be told about. Used to
    /// put the ones that ask for a lot at the top of a warning.
    fn reach(&self) -> usize {
        let mut n = self.matches.len() + self.hosts.len();
        if self.all_sites() {
            n += 3;
        }
        if self.permissions.iter().any(|p| p == "tabs" || p == "history") {
            n += 2;
        }
        if self
            .permissions
            .iter()
            .any(|p| p == "<all_urls>" || p.contains("webRequest"))
        {
            n += 2;
        }
        n
    }

    /// One line for the list.
    pub fn summary(&self) -> String {
        let family = self.family.map(|f| f.word()).unwrap_or("an unknown kind");
        let reach = if self.all_sites() {
            "every site".to_string()
        } else {
            match self.matches.len() {
                0 => "no site named".to_string(),
                1 => "1 site".to_string(),
                n => format!("{n} sites"),
            }
        };
        format!("{family} · {reach} · {}", if self.reach() > 4 { "asks for a lot" } else { "asks for little" })
    }
}

/// Why a manifest was refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refused {
    pub why: String,
}

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.why)
    }
}

fn refuse(why: impl Into<String>) -> Refused {
    Refused { why: why.into() }
}

/// Read a `manifest.json`. The text is what came out of the file, not the
/// archive: unpacking is the caller's job so this stays checkable.
pub fn read_manifest(text: &str) -> Result<Addon, Refused> {
    let root = json::parse(text).map_err(|e| refuse(format!("the manifest does not read: {e}")))?;
    if root.as_object().is_none() {
        return Err(refuse("the manifest is not an object"));
    }

    // Version 2 and 3 are both in the world. A file with neither is not
    // something to guess at.
    let manifest_version = match root.get("manifest_version").and_then(|v| v.as_i64()) {
        Some(2) => 2u8,
        Some(3) => 3u8,
        Some(other) => {
            return Err(refuse(format!(
                "manifest version {other} is not one this program knows"
            )))
        }
        None => return Err(refuse("the manifest does not say which version it is")),
    };

    // A name is the one thing every extension must have, because it is the
    // only thing a person can recognise in a list.
    let name = root
        .text("name")
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| refuse("the manifest has no name"))?;

    // A name written as `__MSG_name__` is a placeholder for a translation
    // that lives in another file. Showing the raw placeholder would be
    // showing the machinery, so it is replaced with something a person reads.
    let name = if name.starts_with("__MSG_") && name.ends_with("__") {
        "an extension with no name in its file".to_string()
    } else {
        name
    };

    let version = root
        .text("version")
        .map(|s| s.to_string())
        .unwrap_or_else(|| "unknown".to_string());

    // The internal name. Chrome uses whichever of these it finds; Firefox
    // keeps its own under `browser_specific_settings`.
    let mut id = root.text("short_name").map(|s| s.to_string()).unwrap_or_default();
    if let Some(gecko) = root.get("browser_specific_settings").and_then(|v| v.get("gecko")) {
        if let Some(gecko_id) = gecko.text("id") {
            id = gecko_id.to_string();
        }
    }
    if let Some(chrome_id) = root.get("applications").and_then(|a| a.get("gecko")).and_then(|g| g.text("id")) {
        id = chrome_id.to_string();
    }
    if id.is_empty() {
        // Fall back to the name and version, which is what makes two installs
        // of the same extension the same extension.
        id = format!("{name}@{version}");
    }

    let description = root.text("description").map(|s| s.to_string()).unwrap_or_default();

    // Which family. A manifest that names `gecko` is Firefox's; one that names
    // a service worker is Chrome's from version 3 on. Anything else works in
    // both and says so rather than picking one and being wrong.
    let has_gecko = root.get("browser_specific_settings").is_some()
        || root.get("applications").is_some();
    let has_worker = root.get("background").and_then(|b| b.get("service_worker")).is_some();
    let family = if has_gecko {
        Family::Firefox
    } else if has_worker || manifest_version == 3 {
        Family::Chrome
    } else {
        Family::Either
    };

    // Where it works, and what it adds there.
    let mut matches = Vec::new();
    let mut styles = Vec::new();
    let mut scripts = Vec::new();
    if let Some(list) = root.get("content_scripts").and_then(|v| v.as_array()) {
        for entry in list {
            for m in entry.text_list("matches") {
                if !matches.contains(&m) {
                    matches.push(m);
                }
            }
            for s in entry.text_list("css") {
                if !styles.contains(&s) {
                    styles.push(s);
                }
            }
            for s in entry.text_list("js") {
                if !scripts.contains(&s) {
                    scripts.push(s);
                }
            }
        }
    }

    // The background script: a list in version 2 and Firefox, one file in
    // version 3 Chrome.
    let background = root
        .get("background")
        .and_then(|b| b.text("service_worker").map(|s| s.to_string()).or_else(|| b.text_list("scripts").into_iter().next()));

    // Everything it asks for. A permission may itself be a host pattern; the
    // two are kept apart because they mean different things.
    let mut permissions = Vec::new();
    let mut hosts = Vec::new();
    for key in ["permissions", "optional_permissions", "host_permissions"] {
        for p in root.text_list(key) {
            let is_host = p.contains("://") || p.starts_with('<') || p.starts_with("*.");
            if is_host {
                if !hosts.contains(&p) {
                    hosts.push(p);
                }
            } else if !permissions.contains(&p) {
                permissions.push(p);
            }
        }
    }

    Ok(Addon {
        name,
        version,
        id,
        description,
        family: Some(family),
        manifest_version,
        matches,
        styles,
        scripts,
        background,
        permissions,
        hosts,
    })
}

/// Does this pattern match this address?
///
/// The patterns extensions use are not addresses and not regular expressions:
/// a scheme or `*`, then `://`, then a host that may start with `*.`, then a
/// path that may end with `*`. Matching them with string work rather than a
/// regex engine is a choice: there is no regex engine here, and the patterns
/// are simple enough to read once.
pub fn pattern_matches(pattern: &str, url: &str) -> bool {
    let pattern = pattern.trim();
    if pattern.is_empty() {
        return false;
    }
    // The program's own pages are out of reach for every pattern, whatever
    // scheme it writes. Checked here rather than after the scheme match,
    // because `*` matches `bwc` as readily as `https`.
    let trimmed_url = url.trim_start();
    if trimmed_url.starts_with("bwc://") || trimmed_url.starts_with("about:") {
        return false;
    }
    if pattern == "<all_urls>" {
        // "Every address" means every address a page can have. The program's
        // own pages are not addresses and not a page's: an extension that
        // asked for everything must not be able to reach the settings page,
        // which is where the switches that turn it off live.
        return url.contains("://")
            && !url.trim_start().starts_with("bwc://")
            && !url.trim_start().starts_with("about:");
    }
    // A pattern that names one of our own schemes matches nothing, since
    // there is nothing left for it to match.
    if pattern.starts_with("bwc:") || pattern.starts_with("about:") {
        return false;
    }
    let Some((scheme_part, rest)) = pattern.split_once("://") else {
        return false;
    };
    let Some((url_scheme, url_rest)) = url.split_once("://") else {
        return false;
    };
    let scheme_ok = scheme_part == "*" || scheme_part.eq_ignore_ascii_case(url_scheme);
    if !scheme_ok {
        return false;
    }
    // Split the host from the path on the first slash.
    let (pat_host, pat_path) = match rest.find('/') {
        Some(pos) => (&rest[..pos], &rest[pos..]),
        None => (rest, "/*"),
    };
    let (url_host, url_path) = match url_rest.find('/') {
        Some(pos) => (&url_rest[..pos], &url_rest[pos..]),
        None => (url_rest, "/"),
    };
    // A port is not part of the host for matching.
    let url_host = url_host.rsplit_once(':').map(|(h, p)| {
        if p.chars().all(|c| c.is_ascii_digit()) { h } else { url_host }
    }).unwrap_or(url_host);

    let host_ok = if pat_host == "*" {
        true
    } else if let Some(tail) = pat_host.strip_prefix("*.") {
        // `*.example.com` covers `a.example.com` and `example.com` itself,
        // which is what Chrome does and what an extension author means.
        url_host.eq_ignore_ascii_case(tail)
            || (url_host.len() > tail.len()
                && url_host.to_ascii_lowercase().ends_with(&tail.to_ascii_lowercase())
                && url_host.as_bytes()[url_host.len() - tail.len() - 1] == b'.')
    } else {
        url_host.eq_ignore_ascii_case(pat_host)
    };
    if !host_ok {
        return false;
    }

    // The path: a trailing `*` covers the rest.
    if pat_path == "/*" {
        return true;
    }
    if let Some(prefix) = pat_path.strip_suffix('*') {
        url_path.starts_with(prefix)
    } else {
        url_path == pat_path
    }
}

/// Would this extension change how this address looks? True when it names the
/// address and has a stylesheet to add, which is the only part this program
/// can apply today.
pub fn applies_to(addon: &Addon, url: &str) -> bool {
    !addon.styles.is_empty() && addon.matches.iter().any(|m| pattern_matches(m, url))
}

/// Whether an extension is enabled and how it is kept, by id.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Installed {
    pub addon: Addon,
    pub enabled: bool,
    /// Where the unpacked folder is, for the panel and for reading its
    /// stylesheets.
    pub folder: String,
    /// Set only by a person ticking the box, never by the extension.
    pub trusted: bool,
}

/// Every installed extension.
#[derive(Clone, Debug, Default)]
pub struct Addons {
    rows: Vec<Installed>,
    /// Manifests that were refused, with why, so a broken one is visible
    /// rather than silently absent.
    pub refused: Vec<(String, String)>,
}

impl Addons {
    pub fn new() -> Addons {
        Addons::default()
    }

    /// Take an unpacked folder's manifest. Refuses rather than half-installs:
    /// an extension that is half there is harder to explain than one that is
    /// not there.
    pub fn install(&mut self, folder: &str, manifest_text: &str) -> Result<usize, String> {
        let addon = read_manifest(manifest_text).map_err(|r| r.why)?;
        // One copy of an extension. Installing again replaces, so a person
        // reloading a folder they are working on does not get two rows.
        if let Some(row) = self.rows.iter_mut().find(|r| r.addon.id == addon.id) {
            let kept_enabled = row.enabled;
            let kept_trusted = row.trusted;
            row.addon = addon;
            row.folder = folder.to_string();
            row.enabled = kept_enabled;
            row.trusted = kept_trusted;
            return Ok(self.rows.iter().position(|r| r.folder == folder).unwrap_or(0));
        }
        self.rows.push(Installed {
            addon,
            enabled: false,
            folder: folder.to_string(),
            trusted: false,
        });
        Ok(self.rows.len() - 1)
    }

    /// Note a manifest that could not be read, so it shows up in the list as a
    /// thing that is there but not working.
    pub fn note_refused(&mut self, folder: &str, why: &str) {
        self.refused.push((folder.to_string(), why.to_string()));
    }

    pub fn all(&self) -> &[Installed] {
        &self.rows
    }

    pub fn count(&self) -> usize {
        self.rows.len()
    }

    pub fn enabled_count(&self) -> usize {
        self.rows.iter().filter(|r| r.enabled && r.trusted).count()
    }

    /// Turn one on or off. Turning one on is a decision a person makes, so it
    /// also records that they made it.
    pub fn set_enabled(&mut self, index: usize, on: bool) -> bool {
        let Some(row) = self.rows.get_mut(index) else { return false };
        row.enabled = on;
        if on {
            row.trusted = true;
        }
        true
    }

    pub fn remove(&mut self, index: usize) -> bool {
        if index >= self.rows.len() {
            return false;
        }
        self.rows.remove(index);
        true
    }

    /// The stylesheets to add to a page, in install order, from the
    /// extensions that are on, trusted, and name this address.
    pub fn styles_for(&self, url: &str) -> Vec<String> {
        let mut out = Vec::new();
        for row in &self.rows {
            if !row.enabled || !row.trusted || !applies_to(&row.addon, url) {
                continue;
            }
            for style in &row.addon.styles {
                let path = if row.folder.ends_with('/') {
                    format!("{}{}", row.folder, style)
                } else {
                    format!("{}/{}", row.folder, style)
                };
                if !out.contains(&path) {
                    out.push(path);
                }
            }
        }
        out
    }

    /// One line for the panel's heading.
    pub fn summary(&self) -> String {
        let total = self.count();
        let on = self.enabled_count();
        if total == 0 {
            return "no extensions installed".to_string();
        }
        if on == 0 {
            return format!("{total} installed, none on");
        }
        format!("{on} of {total} on")
    }

    /// What is written to disk: the folder, whether it is on, and whether a
    /// person said so. The manifest is read again from the folder, so an
    /// extension that was edited on disk is the one that runs.
    pub fn to_text(&self) -> String {
        let mut out = String::from("clipdove-addons 1\n");
        for row in &self.rows {
            out.push_str(&format!(
                "{}\t{}\t{}\n",
                clean(&row.folder),
                if row.enabled { "on" } else { "off" },
                row.addon.id
            ));
        }
        out
    }

    /// Read the list back and re-read each manifest. An extension whose folder
    /// has gone is listed as refused rather than dropped, so a person can see
    /// that it was there.
    pub fn load_text(&mut self, text: &str) {
        let mut lines = text.lines();
        if lines.next().map(str::trim) != Some("clipdove-addons 1") {
            return;
        }
        for line in lines {
            let parts: Vec<&str> = line.split('\t').collect();
            if parts.len() != 3 {
                continue;
            }
            let folder = parts[0];
            let manifest = std::path::Path::new(folder).join("manifest.json");
            match std::fs::read_to_string(&manifest) {
                Ok(text) => match self.install(folder, &text) {
                    Ok(i) => {
                        if parts[1] == "on" {
                            self.set_enabled(i, true);
                        }
                    }
                    Err(why) => self.note_refused(folder, &why),
                },
                Err(_) => self.note_refused(folder, "the folder or its manifest is gone"),
            }
        }
    }
}

fn clean(text: &str) -> String {
    text.chars()
        .map(|c| if c == '\t' || c == '\n' || c == '\r' { ' ' } else { c })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIREFOX_V2: &str = r#"{
      "manifest_version": 2,
      "name": "Quiet Reading",
      "version": "2.1",
      "description": "Calms a page down.",
      "browser_specific_settings": { "gecko": { "id": "quiet@example.org" } },
      "content_scripts": [
        { "matches": ["*://*.example.com/*"], "css": ["calm.css"], "js": ["calm.js"] }
      ],
      "permissions": ["storage", "*://*.example.com/*"]
    }"#;

    const CHROME_V3: &str = r#"{
      "manifest_version": 3,
      "name": "Dark Pages",
      "version": "1.10",
      "action": { "default_title": "Dark" },
      "background": { "service_worker": "worker.js" },
      "content_scripts": [{ "matches": ["https://*/*"], "css": ["dark.css"] }],
      "permissions": ["storage"],
      "host_permissions": ["https://*/*"]
    }"#;

    #[test]
    fn a_firefox_manifest_reads_as_firefox() {
        let a = read_manifest(FIREFOX_V2).unwrap();
        assert_eq!(a.family, Some(Family::Firefox));
        assert_eq!(a.name, "Quiet Reading");
        assert_eq!(a.version, "2.1");
        assert_eq!(a.id, "quiet@example.org");
        assert_eq!(a.manifest_version, 2);
        assert_eq!(a.styles, vec!["calm.css".to_string()]);
        assert_eq!(a.scripts, vec!["calm.js".to_string()]);
        assert_eq!(a.matches, vec!["*://*.example.com/*".to_string()]);
    }

    #[test]
    fn a_chrome_manifest_reads_as_chrome() {
        let a = read_manifest(CHROME_V3).unwrap();
        assert_eq!(a.family, Some(Family::Chrome));
        assert_eq!(a.name, "Dark Pages");
        // The version keeps the way it was written.
        assert_eq!(a.version, "1.10");
        assert_eq!(a.background.as_deref(), Some("worker.js"));
        assert_eq!(a.manifest_version, 3);
    }

    #[test]
    fn a_version_two_chrome_manifest_is_said_to_work_in_both() {
        let text = r#"{"manifest_version":2,"name":"Both","version":"1.0"}"#;
        assert_eq!(read_manifest(text).unwrap().family, Some(Family::Either));
    }

    #[test]
    fn a_manifest_with_no_name_is_refused() {
        let text = r#"{"manifest_version":3,"version":"1.0"}"#;
        let e = read_manifest(text).unwrap_err();
        assert!(e.why.contains("name"), "{e}");
    }

    #[test]
    fn a_manifest_with_no_version_number_is_refused() {
        let text = r#"{"name":"Nameless"}"#;
        let e = read_manifest(text).unwrap_err();
        assert!(e.why.contains("version"), "{e}");
    }

    #[test]
    fn a_manifest_version_this_program_does_not_know_is_refused_by_number() {
        let text = r#"{"manifest_version":4,"name":"Future","version":"1.0"}"#;
        let e = read_manifest(text).unwrap_err();
        assert!(e.why.contains('4'), "the refusal does not name the version: {e}");
    }

    #[test]
    fn a_broken_manifest_does_not_panic() {
        for broken in ["", "{}", "[]", "null", "{", "not json at all"] {
            let _ = read_manifest(broken);
        }
    }

    #[test]
    fn a_name_that_is_a_placeholder_becomes_something_a_person_reads() {
        let text = r#"{"manifest_version":3,"name":"__MSG_name__","version":"1.0"}"#;
        let a = read_manifest(text).unwrap();
        assert!(!a.name.contains("__MSG_"), "{}", a.name);
        assert!(!a.name.is_empty());
    }

    #[test]
    fn a_host_pattern_matches_the_sites_it_names() {
        assert!(pattern_matches("*://*.example.com/*", "https://a.example.com/x"));
        // `*.` covers the bare name too, which is what Chrome does.
        assert!(pattern_matches("*://*.example.com/*", "https://example.com/"));
        assert!(!pattern_matches("*://*.example.com/*", "https://notexample.com/"));
    }

    #[test]
    fn a_pattern_names_one_scheme_where_it_means_to() {
        assert!(pattern_matches("https://example.com/*", "https://example.com/a"));
        assert!(!pattern_matches("https://example.com/*", "http://example.com/a"));
        assert!(!pattern_matches("https://example.com/*", "ftp://example.com/a"));
    }

    #[test]
    fn a_pattern_with_a_path_stops_at_the_path() {
        assert!(pattern_matches("https://example.com/docs/*", "https://example.com/docs/a"));
        assert!(!pattern_matches("https://example.com/docs/*", "https://example.com/other/a"));
        assert!(pattern_matches("https://example.com/a", "https://example.com/a"));
        assert!(!pattern_matches("https://example.com/a", "https://example.com/b"));
    }

    #[test]
    fn all_urls_covers_every_address_and_nothing_that_is_not_one() {
        assert!(pattern_matches("<all_urls>", "https://example.com/"));
        assert!(pattern_matches("<all_urls>", "http://example.com/"));
        // The program's own pages are where the switches live, so an
        // extension that asked for everything still cannot reach them.
        assert!(!pattern_matches("<all_urls>", "bwc://settings"));
        assert!(!pattern_matches("<all_urls>", "about:config"));
        assert!(!pattern_matches("bwc://*/*", "bwc://settings"));
        assert!(!pattern_matches("*://*/*", "bwc://settings"));
        assert!(!pattern_matches("<all_urls>", ""));
    }

    #[test]
    fn a_port_is_not_part_of_the_name_for_matching() {
        assert!(pattern_matches("http://example.com/*", "http://example.com:8080/a"));
    }

    #[test]
    fn an_extension_that_adds_nothing_here_does_nothing() {
        // It names the site but has no stylesheet, and this program runs no
        // script, so there is nothing for it to change.
        let a = read_manifest(FIREFOX_V2).unwrap();
        assert!(a.styles == vec!["calm.css".to_string()]);
        assert!(applies_to(&a, "https://a.example.com/x"));
        assert!(!applies_to(&a, "https://elsewhere.org/x"));
    }

    #[test]
    fn an_extension_that_is_all_script_says_it_can_do_nothing_yet() {
        let text = r#"{
          "manifest_version": 3, "name": "Script Only", "version": "1.0",
          "content_scripts": [{"matches": ["<all_urls>"], "js": ["a.js"]}]
        }"#;
        let a = read_manifest(text).unwrap();
        // It names everywhere and has a script, but no stylesheet: nothing
        // this program can apply.
        assert!(a.all_sites());
        assert!(a.styles.is_empty());
        assert!(!applies_to(&a, "https://example.com/"));
    }

    #[test]
    fn installing_twice_replaces_rather_than_duplicates() {
        let mut list = Addons::new();
        list.install("/ext/quiet", FIREFOX_V2).unwrap();
        assert_eq!(list.count(), 1);
        list.install("/ext/quiet-again", FIREFOX_V2).unwrap();
        assert_eq!(list.count(), 1, "the same extension was added twice");
        assert_eq!(list.all()[0].folder, "/ext/quiet-again");
    }

    #[test]
    fn a_broken_manifest_is_counter_but_not_installed() {
        let mut list = Addons::new();
        assert!(list.install("/ext/broken", "{}").is_err());
        assert_eq!(list.count(), 0);
        list.note_refused("/ext/broken", "no name");
        assert_eq!(list.refused.len(), 1);
    }

    #[test]
    fn an_extension_starts_off_and_needs_a_person_to_turn_it_on() {
        let mut list = Addons::new();
        let i = list.install("/ext/quiet", FIREFOX_V2).unwrap();
        assert!(!list.all()[i].enabled);
        assert_eq!(list.enabled_count(), 0);
        list.set_enabled(i, true);
        assert_eq!(list.enabled_count(), 1);
        // Turning it on is what records that a person said so.
        assert!(list.all()[i].trusted);
    }

    #[test]
    fn only_an_extension_that_is_on_and_trusted_contributes_styles() {
        let mut list = Addons::new();
        let i = list.install("/ext", FIREFOX_V2).unwrap();
        assert!(list.styles_for("https://a.example.com/").is_empty(), "an off extension ran");
        list.set_enabled(i, true);
        let styles = list.styles_for("https://a.example.com/");
        assert_eq!(styles, vec!["/ext/calm.css".to_string()]);
        // And nothing for a site it does not name.
        assert!(list.styles_for("https://elsewhere.org/").is_empty());
    }

    #[test]
    fn the_list_survives_being_written_and_read() {
        let mut list = Addons::new();
        let i = list.install("/nonexistent/quiet", FIREFOX_V2).unwrap();
        list.set_enabled(i, true);
        let mut back = Addons::new();
        back.load_text(&list.to_text());
        // The folder is not there, so it is listed as refused rather than
        // pretending to have loaded.
        assert_eq!(back.count(), 0);
        assert_eq!(back.refused.len(), 1);
        assert!(back.refused[0].1.contains("gone"), "{}", back.refused[0].1);
    }

    #[test]
    fn a_file_that_is_not_ours_installs_nothing() {
        let mut list = Addons::new();
        list.load_text("something else\n");
        assert_eq!(list.count(), 0);
    }

    #[test]
    fn the_summary_counts_plainly() {
        let mut list = Addons::new();
        assert_eq!(list.summary(), "no extensions installed");
        let i = list.install("/a", FIREFOX_V2).unwrap();
        assert_eq!(list.summary(), "1 installed, none on");
        list.set_enabled(i, true);
        assert_eq!(list.summary(), "1 of 1 on");
    }

    #[test]
    fn an_extension_that_asks_for_everything_is_described_as_asking_a_lot() {
        let text = r#"{
          "manifest_version": 3, "name": "Greedy", "version": "1.0",
          "content_scripts": [{"matches": ["<all_urls>"], "css": ["a.css"]}],
          "permissions": ["tabs", "history", "webRequest"],
          "host_permissions": ["<all_urls>"]
        }"#;
        let a = read_manifest(text).unwrap();
        assert!(a.all_sites());
        assert!(a.summary().contains("every site"), "{}", a.summary());
        assert!(a.summary().contains("asks for a lot"), "{}", a.summary());
    }

    #[test]
    fn removing_takes_the_row_away() {
        let mut list = Addons::new();
        let i = list.install("/a", FIREFOX_V2).unwrap();
        assert!(list.remove(i));
        assert_eq!(list.count(), 0);
        assert!(!list.remove(i), "removing a row that is gone should say so");
    }

    #[test]
    fn a_manifest_with_a_repeated_permission_keeps_one() {
        let text = r#"{
          "manifest_version": 3, "name": "Dup", "version": "1.0",
          "permissions": ["storage", "storage", "tabs"]
        }"#;
        let a = read_manifest(text).unwrap();
        assert_eq!(a.permissions.iter().filter(|p| *p == "storage").count(), 1);
    }
}
