//! What a site is allowed to do, kept per site.
//!
//! A page can ask for things a page should not get by default: to know where
//! the machine is, to use the camera, to show a notification, to play sound
//! without being asked. Firefox asks the first time and remembers the answer;
//! so does this.
//!
//! The important part is the default. Everything here starts at *ask*, which
//! means nothing is granted until a person says so and nothing is refused
//! either - a refusal that came from a default is as confusing as a grant that
//! did. The one exception is sound, which the settings file can start at
//! "blocked" for people who open many tabs.

use crate::vault::bare_site;
use std::collections::BTreeMap;

/// The kinds of thing a page can ask for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Ask {
    Location,
    Camera,
    Microphone,
    Notifications,
    Sound,
    /// Keeping data between visits, which people usually want to stop.
    Storage,
}

impl Ask {
    pub const ALL: [Ask; 6] = [
        Ask::Location,
        Ask::Camera,
        Ask::Microphone,
        Ask::Notifications,
        Ask::Sound,
        Ask::Storage,
    ];

    /// The name this kind is stored and shown under.
    pub fn name(self) -> &'static str {
        match self {
            Ask::Location => "know where you are",
            Ask::Camera => "use the camera",
            Ask::Microphone => "use the microphone",
            Ask::Notifications => "show notifications",
            Ask::Sound => "play sound",
            Ask::Storage => "keep data between visits",
        }
    }

    /// The short word used in the saved file, so the file stays readable and
    /// does not change when the wording above does.
    pub fn key(self) -> &'static str {
        match self {
            Ask::Location => "location",
            Ask::Camera => "camera",
            Ask::Microphone => "microphone",
            Ask::Notifications => "notifications",
            Ask::Sound => "sound",
            Ask::Storage => "storage",
        }
    }

    pub fn from_key(key: &str) -> Option<Ask> {
        Ask::ALL.into_iter().find(|a| a.key() == key)
    }
}

/// What was decided about one kind for one site.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Allow {
    /// Not decided yet. Nothing has happened either way.
    Ask,
    Yes,
    No,
}

impl Allow {
    pub fn word(self) -> &'static str {
        match self {
            Allow::Ask => "ask",
            Allow::Yes => "allowed",
            Allow::No => "blocked",
        }
    }

    fn key(self) -> &'static str {
        match self {
            Allow::Ask => "ask",
            Allow::Yes => "yes",
            Allow::No => "no",
        }
    }

    fn from_key(key: &str) -> Option<Allow> {
        match key {
            "ask" => Some(Allow::Ask),
            "yes" => Some(Allow::Yes),
            "no" => Some(Allow::No),
            _ => None,
        }
    }
}

/// Every decision, by site and kind.
#[derive(Clone, Debug)]
pub struct Permissions {
    rows: BTreeMap<String, BTreeMap<Ask, Allow>>,
    /// The answer sound starts at, which the settings file can change.
    sound_default: Allow,
    /// How many times a question was dodged because there was nothing to ask
    /// with. Kept so the panel can say so rather than pretending.
    pub unanswered: usize,
}

impl Permissions {
    pub fn new() -> Permissions {
        Permissions { rows: BTreeMap::new(), sound_default: Allow::Ask, unanswered: 0 }
    }

    /// Start sound at blocked, as a person with many tabs usually wants.
    pub fn with_sound_blocked(mut self) -> Permissions {
        self.sound_default = Allow::No;
        self
    }

    /// What has been decided for a site and kind.
    pub fn decide(&self, site: &str, ask: Ask) -> Allow {
        if let Some(row) = self.rows.get(&bare_site(site)) {
            if let Some(v) = row.get(&ask) {
                return *v;
            }
        }
        if ask == Ask::Sound {
            return self.sound_default;
        }
        Allow::Ask
    }

    /// Whether the site may do it right now, without asking.
    pub fn allowed(&self, site: &str, ask: Ask) -> bool {
        self.decide(site, ask) == Allow::Yes
    }

    /// Whether the site is refused, so there is no point asking again.
    pub fn refused(&self, site: &str, ask: Ask) -> bool {
        self.decide(site, ask) == Allow::No
    }

    /// Whether the person still needs to be asked.
    pub fn needs_asking(&self, site: &str, ask: Ask) -> bool {
        self.decide(site, ask) == Allow::Ask
    }

    /// Record an answer.
    pub fn set(&mut self, site: &str, ask: Ask, allow: Allow) {
        let site = bare_site(site);
        if site.is_empty() {
            self.unanswered += 1;
            return;
        }
        if allow == Allow::Ask {
            // Going back to "ask" is the same as forgetting the decision.
            if let Some(row) = self.rows.get_mut(&site) {
                row.remove(&ask);
                if row.is_empty() {
                    self.rows.remove(&site);
                }
            }
            return;
        }
        self.rows.entry(site).or_default().insert(ask, allow);
    }

    /// How many kinds have a decision for this site. Used to know whether the
    /// site is worth listing at all.
    fn decided_count(&self, site: &str) -> usize {
        self.rows.get(site).map(|r| r.len()).unwrap_or(0)
    }

    /// Every site with at least one decision, in name order.
    pub fn sites(&self) -> Vec<&str> {
        self.rows
            .iter()
            .filter(|(_, row)| !row.is_empty())
            .map(|(s, _)| s.as_str())
            .collect()
    }

    /// Forget everything about one site, as "forget this site" does.
    pub fn forget_site(&mut self, site: &str) -> bool {
        self.rows.remove(&bare_site(site)).is_some()
    }

    /// Forget everything about every site.
    pub fn forget_all(&mut self) {
        self.rows.clear();
    }

    /// One line for the settings page.
    pub fn summary(&self) -> String {
        let n = self.sites().len();
        match n {
            0 => "no site has been decided about yet".to_string(),
            1 => "decisions for 1 site".to_string(),
            n => format!("decisions for {n} sites"),
        }
    }

    /// Write every decision as text, one line per site and kind.
    pub fn to_text(&self) -> String {
        let mut out = String::from("clipdove-permissions 1\n");
        if self.sound_default != Allow::Ask {
            out.push_str(&format!("*default\tsound\t{}\n", self.sound_default.key()));
        }
        for (site, row) in &self.rows {
            for (ask, allow) in row {
                out.push_str(&format!(
                    "{}\t{}\t{}\n",
                    clean(site),
                    ask.key(),
                    allow.key()
                ));
            }
        }
        out
    }

    /// Read decisions back. A line that makes no sense is skipped whole.
    pub fn from_text(text: &str) -> Permissions {
        let mut p = Permissions::new();
        let mut lines = text.lines();
        if lines.next().map(str::trim) != Some("clipdove-permissions 1") {
            return p;
        }
        for line in lines {
            let parts: Vec<&str> = line.split('\t').collect();
            if parts.len() != 3 {
                continue;
            }
            let Some(ask) = Ask::from_key(parts[1]) else { continue };
            let Some(allow) = Allow::from_key(parts[2]) else { continue };
            if parts[0] == "*default" {
                if ask == Ask::Sound {
                    p.sound_default = allow;
                }
                continue;
            }
            if parts[0].is_empty() {
                continue;
            }
            p.rows.entry(parts[0].to_string()).or_default().insert(ask, allow);
        }
        p
    }

    /// The kinds with a decision for a site, so a row can be drawn per kind.
    pub fn decided_for(&self, site: &str) -> Vec<(Ask, Allow)> {
        let site = bare_site(site);
        let mut out = Vec::new();
        for ask in Ask::ALL {
            let d = self.decide(&site, ask);
            if d != Allow::Ask {
                out.push((ask, d));
            }
        }
        out
    }

    /// How many decisions exist in total, for the panel's heading.
    pub fn decision_count(&self) -> usize {
        self.rows
            .keys()
            .map(|s| self.decided_count(s))
            .sum()
    }
}

impl Default for Permissions {
    fn default() -> Self {
        Permissions::new()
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

    #[test]
    fn nothing_is_granted_or_refused_until_it_is_asked() {
        let p = Permissions::new();
        for ask in Ask::ALL {
            assert_eq!(p.decide("example.com", ask), Allow::Ask);
            assert!(!p.allowed("example.com", ask));
            assert!(!p.refused("example.com", ask));
            assert!(p.needs_asking("example.com", ask));
        }
    }

    #[test]
    fn an_answer_is_remembered_for_that_site_and_kind_only() {
        let mut p = Permissions::new();
        p.set("example.com", Ask::Camera, Allow::Yes);
        assert!(p.allowed("example.com", Ask::Camera));
        // A different kind is untouched.
        assert!(p.needs_asking("example.com", Ask::Microphone));
        // A different site is untouched.
        assert!(p.needs_asking("other.example", Ask::Camera));
    }

    #[test]
    fn the_www_prefix_and_the_path_do_not_make_a_different_site() {
        let mut p = Permissions::new();
        p.set("https://www.example.com/a/b", Ask::Notifications, Allow::No);
        assert!(p.refused("example.com", Ask::Notifications));
        assert!(p.refused("https://example.com/other", Ask::Notifications));
    }

    #[test]
    fn going_back_to_ask_forgets_the_answer() {
        let mut p = Permissions::new();
        p.set("example.com", Ask::Location, Allow::Yes);
        assert_eq!(p.decision_count(), 1);
        p.set("example.com", Ask::Location, Allow::Ask);
        assert_eq!(p.decide("example.com", Ask::Location), Allow::Ask);
        assert_eq!(p.decision_count(), 0, "the decision was kept after being forgotten");
        // With nothing left, the site is no longer listed.
        assert!(p.sites().is_empty());
    }

    #[test]
    fn sound_can_start_blocked_and_a_person_can_still_allow_it() {
        let mut p = Permissions::new().with_sound_blocked();
        assert!(p.refused("example.com", Ask::Sound));
        // Other kinds are still "ask", so nothing was blocked by accident.
        assert!(p.needs_asking("example.com", Ask::Camera));
        p.set("example.com", Ask::Sound, Allow::Yes);
        assert!(p.allowed("example.com", Ask::Sound));
    }

    #[test]
    fn a_site_with_no_name_is_not_recorded() {
        let mut p = Permissions::new();
        p.set("", Ask::Camera, Allow::Yes);
        p.set("   ", Ask::Camera, Allow::Yes);
        assert_eq!(p.sites().len(), 0);
        assert_eq!(p.unanswered, 2);
    }

    #[test]
    fn the_decisions_survive_being_written_and_read() {
        let mut p = Permissions::new().with_sound_blocked();
        p.set("example.com", Ask::Camera, Allow::Yes);
        p.set("example.com", Ask::Location, Allow::No);
        p.set("other.example", Ask::Notifications, Allow::Yes);
        let back = Permissions::from_text(&p.to_text());
        assert!(back.allowed("example.com", Ask::Camera));
        assert!(back.refused("example.com", Ask::Location));
        assert!(back.allowed("other.example", Ask::Notifications));
        // The sound default travels too.
        assert!(back.refused("third.example", Ask::Sound));
    }

    #[test]
    fn a_file_that_is_not_ours_decides_nothing() {
        assert_eq!(Permissions::from_text("something else\n").sites().len(), 0);
        assert_eq!(Permissions::from_text("").sites().len(), 0);
    }

    #[test]
    fn a_damaged_line_costs_one_decision_not_the_list() {
        let mut p = Permissions::new();
        p.set("example.com", Ask::Camera, Allow::Yes);
        let damaged = format!("{}nonsense\tline\n", p.to_text());
        let back = Permissions::from_text(&damaged);
        assert!(back.allowed("example.com", Ask::Camera));
    }

    #[test]
    fn forgetting_works_one_site_at_a_time_or_all_at_once() {
        let mut p = Permissions::new();
        p.set("a.example", Ask::Camera, Allow::Yes);
        p.set("b.example", Ask::Camera, Allow::Yes);
        assert!(p.forget_site("a.example"));
        assert!(!p.forget_site("a.example"));
        assert_eq!(p.sites().len(), 1);
        p.forget_all();
        assert_eq!(p.sites().len(), 0);
    }

    #[test]
    fn the_kinds_are_named_readably_and_stored_short() {
        assert_eq!(Ask::Location.name(), "know where you are");
        assert_eq!(Ask::Location.key(), "location");
        assert_eq!(Ask::from_key("location"), Some(Ask::Location));
        assert_eq!(Ask::from_key("not a kind"), None);
        // Every kind has a name and a key that round-trips.
        for ask in Ask::ALL {
            assert!(!ask.name().is_empty());
            assert_eq!(Ask::from_key(ask.key()), Some(ask));
        }
    }

    #[test]
    fn the_rows_for_a_site_name_the_kinds_that_were_decided() {
        let mut p = Permissions::new();
        p.set("example.com", Ask::Camera, Allow::Yes);
        p.set("example.com", Ask::Storage, Allow::No);
        let rows = p.decided_for("example.com");
        assert_eq!(rows.len(), 2);
        assert!(rows.iter().any(|(a, v)| *a == Ask::Camera && *v == Allow::Yes));
        assert!(rows.iter().any(|(a, v)| *a == Ask::Storage && *v == Allow::No));
    }

    #[test]
    fn a_tab_in_a_site_name_cannot_break_the_file() {
        let mut p = Permissions::new();
        p.set("exa\tmple.com", Ask::Camera, Allow::Yes);
        let back = Permissions::from_text(&p.to_text());
        assert_eq!(back.decision_count(), 1, "a tab in the name broke the file");
    }

    #[test]
    fn the_summary_counts_plainly() {
        let mut p = Permissions::new();
        assert_eq!(p.summary(), "no site has been decided about yet");
        p.set("a.example", Ask::Camera, Allow::Yes);
        assert_eq!(p.summary(), "decisions for 1 site");
        p.set("b.example", Ask::Camera, Allow::No);
        assert_eq!(p.summary(), "decisions for 2 sites");
    }
}
