//! The preference store, in the shape browsers use.
//!
//! Firefox has `about:config`: a long list of named values that the rest of
//! the program reads, each with a default and a value a person can change.
//! This is the same idea kept to what a reader actually needs, so behaviour
//! can be tuned without rebuilding and can be read back between runs.
//!
//! A preference is a name (dots, lower case, `browser.something.enabled`), a
//! kind (a switch, a number, or a line of text), and a value. Anything that
//! asks for a preference it has never heard of gets the built-in default.

use std::collections::BTreeMap;

/// What kind of value a preference holds. The kind is fixed when the
/// preference is registered, so a number can never be read as text by mistake.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// true or false.
    Switch,
    /// A whole number.
    Number,
    /// A line of text.
    Text,
}

/// One registered preference.
#[derive(Clone, Debug)]
struct Entry {
    kind: Kind,
    default: Value,
}

/// A preference's value.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Switch(bool),
    Number(i64),
    Text(String),
}

impl From<&str> for Value {
    fn from(t: &str) -> Value {
        Value::Text(t.to_string())
    }
}

impl From<String> for Value {
    fn from(t: String) -> Value {
        Value::Text(t)
    }
}

impl From<bool> for Value {
    fn from(b: bool) -> Value {
        Value::Switch(b)
    }
}

impl From<i64> for Value {
    fn from(n: i64) -> Value {
        Value::Number(n)
    }
}

impl Value {
    /// How it is written into the profile file, the way `about:config` shows it.
    pub fn display(&self) -> String {
        self.to_line()
    }

    /// Which kind of value this is.
    pub fn value_kind(&self) -> Kind {
        self.kind()
    }

    pub fn as_switch(&self) -> Option<bool> {
        match self {
            Value::Switch(b) => Some(*b),
            _ => None,
        }
    }
    pub fn as_number(&self) -> Option<i64> {
        match self {
            Value::Number(n) => Some(*n),
            _ => None,
        }
    }
    pub fn as_text(&self) -> Option<&str> {
        match self {
            Value::Text(t) => Some(t),
            _ => None,
        }
    }

    /// How it is written into the profile file.
    fn to_line(&self) -> String {
        match self {
            Value::Switch(b) => b.to_string(),
            Value::Number(n) => n.to_string(),
            Value::Text(t) => t.replace(['\t', '\n', '\r'], " "),
        }
    }

    fn kind(&self) -> Kind {
        match self {
            Value::Switch(_) => Kind::Switch,
            Value::Number(_) => Kind::Number,
            Value::Text(_) => Kind::Text,
        }
    }
}

/// The preferences in force for one profile.
#[derive(Clone, Debug, Default)]
pub struct Prefs {
    entries: BTreeMap<String, Entry>,
    /// Values the person changed, kept apart from the defaults so "reset" is
    /// just dropping an entry.
    chosen: BTreeMap<String, Value>,
}

impl Prefs {
    /// A store with nothing registered yet.
    pub fn new() -> Prefs {
        Prefs::default()
    }

    /// Register a preference and its default. Registering the same name twice
    /// keeps the first default, the way a second `pref()` call in a browser's
    /// defaults file is ignored.
    pub fn register(&mut self, name: &str, default: impl Into<Value>) {
        let default = default.into();
        let name = normalize(name);
        if self.entries.contains_key(&name) {
            return;
        }
        self.entries.insert(name, Entry { kind: default.kind(), default });
    }

    /// All the names that exist, in order. This is what `about:config` lists.
    pub fn names(&self) -> Vec<String> {
        self.entries.keys().cloned().collect()
    }

    pub fn kind_of(&self, name: &str) -> Option<Kind> {
        self.entries.get(&normalize(name)).map(|e| e.kind)
    }

    /// The value in force: what the person chose, or the default.
    pub fn get(&self, name: &str) -> Option<Value> {
        let name = normalize(name);
        if let Some(v) = self.chosen.get(&name) {
            return Some(v.clone());
        }
        self.entries.get(&name).map(|e| e.default.clone())
    }

    /// Change a value. Refused - returning false - if the preference is not
    /// registered, or if the value is the wrong kind for it. Nothing is
    /// changed on a refusal.
    pub fn set(&mut self, name: &str, value: impl Into<Value>) -> bool {
        let value = value.into();
        let name = normalize(name);
        let Some(entry) = self.entries.get(&name) else {
            return false;
        };
        if entry.kind != value.kind() {
            return false;
        }
        self.chosen.insert(name, value);
        true
    }

    /// Read a value with a fallback, so callers do not have to unwrap.
    pub fn switch(&self, name: &str, fallback: bool) -> bool {
        self.get(name).and_then(|v| v.as_switch()).unwrap_or(fallback)
    }

    pub fn number(&self, name: &str, fallback: i64) -> i64 {
        self.get(name).and_then(|v| v.as_number()).unwrap_or(fallback)
    }

    pub fn text(&self, name: &str, fallback: &str) -> String {
        self.get(name).and_then(|v| v.as_text().map(str::to_string)).unwrap_or_else(|| fallback.to_string())
    }

    /// Clamp a number into a range, so a hand-typed 0 or 999999 cannot break
    /// the thing that reads it.
    pub fn number_clamped(&self, name: &str, fallback: i64, low: i64, high: i64) -> i64 {
        self.number(name, fallback).clamp(low, high)
    }

    /// Drop a person's choice, going back to the default.
    pub fn reset(&mut self, name: &str) {
        self.chosen.remove(&normalize(name));
    }

    /// Drop every choice.
    pub fn reset_all(&mut self) {
        self.chosen.clear();
    }

    /// How many preferences the person has changed.
    pub fn changed_count(&self) -> usize {
        self.chosen.len()
    }

    /// Whether a name has been changed from its default.
    pub fn is_changed(&self, name: &str) -> bool {
        self.chosen.contains_key(&normalize(name))
    }

    /// The whole store as lines of `name<TAB>value`, for the profile folder.
    pub fn to_text(&self) -> String {
        let mut out = String::new();
        for (name, value) in &self.chosen {
            out.push_str(name);
            out.push('\t');
            out.push_str(&value.to_line());
            out.push('\n');
        }
        out
    }

    /// Read lines back. A line whose name is unknown, or whose value is not
    /// the kind that name holds, is skipped: a profile written by another
    /// version can never leave a preference in a state the program cannot use.
    pub fn load_text(&mut self, text: &str) -> usize {
        let mut taken = 0;
        for line in text.lines() {
            let Some((name, raw)) = line.split_once('\t') else { continue };
            let name = normalize(name);
            let Some(entry) = self.entries.get(&name) else { continue };
            let value = match entry.kind {
                Kind::Switch => match raw.trim() {
                    "true" => Value::Switch(true),
                    "false" => Value::Switch(false),
                    _ => continue,
                },
                Kind::Number => match raw.trim().parse::<i64>() {
                    Ok(n) => Value::Number(n),
                    Err(_) => continue,
                },
                Kind::Text => Value::Text(raw.to_string()),
            };
            self.chosen.insert(name, value);
            taken += 1;
        }
        taken
    }
}

/// Preference names are compared without caring about case or stray space.
fn normalize(name: &str) -> String {
    name.trim().to_ascii_lowercase()
}

/// The preferences ClipDove ships, with their defaults and the range each
/// number is allowed to take.
///
/// These are the ones the window, the fetcher and the reader actually read.
/// A name is added here when something starts asking for it, so the list never
/// drifts away from the code.
pub fn shipped() -> Prefs {
    let mut p = Prefs::new();

    // --- reading a page -----------------------------------------------
    p.register("browser.reader.text_size", 16);
    p.register("browser.reader.line_height_percent", 150);
    p.register("browser.reader.max_width", 760);
    p.register("browser.reader.justify", false);

    // --- tabs ---------------------------------------------------------
    p.register("browser.address.suggestions", 6);
    p.register("browser.tabs.close_button", true);
    p.register("browser.tabs.min_width", 96);
    p.register("browser.tabs.max_count", 32);
    p.register("browser.tabs.reopen_keeps", 25);

    // --- the network --------------------------------------------------
    p.register("network.timeout_seconds", 20);
    p.register("network.redirects_allowed", 6);
    p.register("network.allow_local_network", false);
    p.register("network.send_language", "en");
    p.register("network.max_page_kb", 3072);

    // --- privacy ------------------------------------------------------
    p.register("privacy.history_enabled", true);
    p.register("privacy.keep_days", 90);
    p.register("privacy.clear_on_exit", false);
    p.register("privacy.block_referrer", true);
    p.register("privacy.block_trackers", true);
    p.register("privacy.sound_starts_blocked", false);
    p.register("privacy.save_passwords", true);
    p.register("privacy.block_popups", true);

    // --- extensions ----------------------------------------------------
    p.register("addons.enabled", true);
    p.register("addons.allow_on_start", false);

    // --- search -------------------------------------------------------
    p.register("browser.search.engine", "DuckDuckGo");
    p.register("browser.search.private_engine", "DuckDuckGo");
    p.register("browser.search.open_in_new_tab", false);

    // --- developer tools ----------------------------------------------
    p.register("devtools.keep_requests", 30);
    p.register("devtools.keep_text_kb", 64);
    p.register("devtools.open_on_start", false);

    // --- the window ---------------------------------------------------
    p.register("browser.ui.density", "normal");
    p.register("browser.ui.show_status_bar", true);
    p.register("browser.ui.animate_loading", true);

    p
}

/// The range each numeric preference is clamped into when it is read.
/// Kept next to `shipped` so adding a number means adding its bounds too.
pub fn bounds(name: &str) -> Option<(i64, i64)> {
    match normalize(name).as_str() {
        "browser.reader.text_size" => Some((10, 40)),
        "browser.reader.line_height_percent" => Some((100, 250)),
        "browser.reader.max_width" => Some((360, 2000)),
        "browser.address.suggestions" => Some((0, 20)),
        "browser.tabs.min_width" => Some((48, 300)),
        "browser.tabs.max_count" => Some((1, 200)),
        "browser.tabs.reopen_keeps" => Some((0, 100)),
        "network.timeout_seconds" => Some((3, 120)),
        "network.redirects_allowed" => Some((0, 20)),
        "network.max_page_kb" => Some((64, 65536)),
        "privacy.keep_days" => Some((1, 3650)),
        "devtools.keep_requests" => Some((1, 500)),
        "devtools.keep_text_kb" => Some((1, 4096)),
        _ => None,
    }
}

/// The range a numeric preference is held inside.
pub struct Bounds;

impl Bounds {
    /// The bounds for a name, when it holds a number.
    pub fn of(name: &str) -> Option<(i64, i64)> {
        bounds(name)
    }
}

/// Read a numeric preference with its bounds applied.
pub fn number_bounded(p: &Prefs, name: &str, fallback: i64) -> i64 {
    match bounds(name) {
        Some((low, high)) => p.number_clamped(name, fallback, low, high),
        None => p.number(name, fallback),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fresh_store_answers_with_its_defaults() {
        let p = shipped();
        assert_eq!(p.switch("browser.reader.justify", true), false);
        assert_eq!(p.number("network.timeout_seconds", 0), 20);
        assert_eq!(p.text("browser.search.engine", ""), "DuckDuckGo");
        assert_eq!(p.changed_count(), 0);
    }

    #[test]
    fn a_change_is_read_back_and_survives_being_written() {
        let mut p = shipped();
        assert!(p.set("network.timeout_seconds", 45));
        assert!(p.set("browser.reader.justify", true));
        assert!(p.set("browser.search.engine", Value::Text("Wikipedia".into())));
        assert_eq!(p.number("network.timeout_seconds", 0), 45);
        assert_eq!(p.changed_count(), 3);

        let saved = p.to_text();
        let mut again = shipped();
        assert_eq!(again.load_text(&saved), 3);
        assert_eq!(again.number("network.timeout_seconds", 0), 45);
        assert_eq!(again.switch("browser.reader.justify", false), true);
        assert_eq!(again.text("browser.search.engine", ""), "Wikipedia");
    }

    #[test]
    fn the_wrong_kind_of_value_is_refused_and_nothing_changes() {
        let mut p = shipped();
        assert!(!p.set("network.timeout_seconds", Value::Text("soon".into())));
        assert!(!p.set("browser.reader.justify", 1));
        assert_eq!(p.number("network.timeout_seconds", 0), 20);
        assert_eq!(p.changed_count(), 0);
    }

    #[test]
    fn an_unknown_name_is_refused_rather_than_invented() {
        let mut p = shipped();
        assert!(!p.set("browser.made.up", true));
        assert_eq!(p.get("browser.made.up"), None);
        assert_eq!(p.switch("browser.made.up", true), true);
    }

    #[test]
    fn a_damaged_profile_line_is_skipped_whole() {
        let mut p = shipped();
        let taken = p.load_text(
            "network.timeout_seconds\t45\n\
             network.timeout_seconds\tnot a number\n\
             browser.reader.justify\tmaybe\n\
             not.registered\t1\n\
             browser.search.engine\tBing\n\
             no tab on this line\n",
        );
        // Only the first, fifth lines are good: the number one is superseded
        // by nothing, the bad ones are dropped, and the last line has no tab.
        assert_eq!(taken, 2);
        assert_eq!(p.number("network.timeout_seconds", 0), 45);
        assert_eq!(p.text("browser.search.engine", ""), "Bing");
        assert!(!p.is_changed("browser.reader.justify"));
    }

    #[test]
    fn resetting_goes_back_to_the_default() {
        let mut p = shipped();
        p.set("network.timeout_seconds", 60);
        assert!(p.is_changed("network.timeout_seconds"));
        p.reset("network.timeout_seconds");
        assert!(!p.is_changed("network.timeout_seconds"));
        assert_eq!(p.number("network.timeout_seconds", 0), 20);
        p.set("browser.reader.justify", true);
        p.reset_all();
        assert_eq!(p.changed_count(), 0);
    }

    #[test]
    fn a_hand_typed_number_is_held_inside_its_range() {
        let mut p = shipped();
        p.set("network.timeout_seconds", 99999);
        assert_eq!(number_bounded(&p, "network.timeout_seconds", 20), 120);
        p.set("network.timeout_seconds", Value::Number(-5));
        assert_eq!(number_bounded(&p, "network.timeout_seconds", 20), 3);
        // A preference that is not a number answers with the fallback, and a
        // name with no stated bounds is passed through rather than clamped.
        assert_eq!(number_bounded(&p, "browser.search.engine", 7), 7);
        assert_eq!(number_bounded(&p, "no.such.pref", 5), 5);
    }

    #[test]
    fn names_are_matched_without_case_or_space() {
        let mut p = shipped();
        assert!(p.set("  NETWORK.Timeout_Seconds ", 30));
        assert_eq!(p.number("network.timeout_seconds", 0), 30);
        assert_eq!(p.kind_of("Network.TIMEOUT_seconds"), Some(Kind::Number));
    }

    #[test]
    fn registering_the_same_name_twice_keeps_the_first_default() {
        let mut p = Prefs::new();
        p.register("a.b", 1);
        p.register("a.b", 2);
        assert_eq!(p.number("a.b", 0), 1);
        assert_eq!(p.names(), vec!["a.b".to_string()]);
    }

    #[test]
    fn every_shipped_number_has_bounds() {
        let p = shipped();
        for name in p.names() {
            if p.kind_of(&name) == Some(Kind::Number) {
                assert!(bounds(&name).is_some(), "{name} has no bounds");
            }
        }
    }
}
