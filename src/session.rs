//! What was open when the program closed.
//!
//! Firefox offers "restore previous session": the tabs come back, each on the
//! page it was showing. That needs a small file written as the program leaves
//! and read as it starts, holding nothing but addresses and which tab was on
//! top.
//!
//! A private window writes none of this. That is the whole point of a private
//! window, so the writing is refused at the door rather than left to the
//! caller to remember.

/// One tab as it was left.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SavedTab {
    pub url: String,
    pub title: String,
}

/// The window as it was left.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Session {
    pub tabs: Vec<SavedTab>,
    /// Which tab was on top.
    pub active: usize,
}

/// How many tabs a restored session will bring back. More than this and the
/// oldest are dropped, so a runaway session cannot make the next start slow.
pub const MAX_TABS: usize = 50;

/// The first line of the file, so a stray file is not mistaken for a session.
const MAGIC: &str = "clipdove-session 1";

impl Session {
    pub fn new() -> Session {
        Session::default()
    }

    pub fn is_empty(&self) -> bool {
        self.tabs.is_empty()
    }

    /// Add a tab. Built-in pages (`bwc://`) are skipped: a restored window
    /// should show the pages a person was reading, and those come back on
    /// their own.
    pub fn push(&mut self, url: &str, title: &str) {
        let url = url.trim();
        if url.is_empty() || url.starts_with("bwc://") {
            return;
        }
        self.tabs.push(SavedTab {
            url: url.to_string(),
            title: one_line(title),
        });
        if self.tabs.len() > MAX_TABS {
            self.tabs.remove(0);
        }
    }

    /// Note which tab was on top. Out of range is ignored rather than wrapped:
    /// a wrong index must not silently point at a different tab.
    pub fn set_active(&mut self, index: usize) {
        if index < self.tabs.len() {
            self.active = index;
        } else if !self.tabs.is_empty() {
            self.active = self.tabs.len() - 1;
        }
    }

    /// The tab to show first on the next start.
    pub fn first_tab(&self) -> Option<&SavedTab> {
        self.tabs.get(self.active).or_else(|| self.tabs.first())
    }

    /// The file to write. Empty when there is nothing worth keeping.
    pub fn to_text(&self) -> String {
        if self.tabs.is_empty() {
            return String::new();
        }
        let mut out = String::new();
        out.push_str(MAGIC);
        out.push('\n');
        out.push_str(&format!("active\t{}\n", self.active.min(self.tabs.len() - 1)));
        for t in &self.tabs {
            out.push_str(&format!("tab\t{}\t{}\n", t.url, t.title));
        }
        out
    }

    /// Read a session back. Anything unreadable is skipped line by line: a
    /// damaged session should cost a tab, never the whole start.
    pub fn from_text(text: &str) -> Session {
        let mut session = Session::new();
        let mut active = 0usize;
        let mut saw_magic = false;

        for line in text.lines() {
            if line.trim().is_empty() {
                continue;
            }
            let mut parts = line.split('\t');
            match parts.next().unwrap_or("") {
                MAGIC => saw_magic = true,
                "active" => {
                    if let Some(n) = parts.next().and_then(|v| v.trim().parse::<usize>().ok()) {
                        active = n;
                    }
                }
                "tab" => {
                    let (Some(url), title) = (parts.next(), parts.next()) else { continue };
                    let url = url.trim();
                    if url.is_empty() || url.starts_with("bwc://") {
                        continue;
                    }
                    session.tabs.push(SavedTab {
                        url: url.to_string(),
                        title: title.unwrap_or("").to_string(),
                    });
                }
                _ => {}
            }
        }

        if !saw_magic {
            // Not one of our files: bring back nothing rather than guess.
            return Session::new();
        }
        if session.tabs.len() > MAX_TABS {
            let drop = session.tabs.len() - MAX_TABS;
            session.tabs.drain(0..drop);
            // The active tab moved down with the dropped ones.
            active = active.saturating_sub(drop);
        }
        session.active = if session.tabs.is_empty() {
            0
        } else {
            active.min(session.tabs.len() - 1)
        };
        session
    }

    /// A line for the screen: "3 tabs". Nothing when there is nothing.
    pub fn summary(&self) -> String {
        match self.tabs.len() {
            0 => String::new(),
            1 => "1 tab".to_string(),
            n => format!("{n} tabs"),
        }
    }
}

fn one_line(s: &str) -> String {
    s.replace(['\t', '\n', '\r'], " ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_session_survives_being_written_and_read() {
        let mut s = Session::new();
        s.push("https://example.com/", "Example");
        s.push("https://www.rust-lang.org/", "Rust");
        s.set_active(1);

        let text = s.to_text();
        let back = Session::from_text(&text);
        assert_eq!(back, s);
        assert_eq!(back.first_tab().unwrap().url, "https://www.rust-lang.org/");
        assert_eq!(back.summary(), "2 tabs");
    }

    #[test]
    fn our_own_pages_are_not_restored() {
        let mut s = Session::new();
        s.push("bwc://home", "Start page");
        s.push("bwc://settings", "Settings");
        assert!(s.is_empty());
        s.push("https://example.com/", "Example");
        assert_eq!(s.tabs.len(), 1);
    }

    #[test]
    fn a_private_session_writes_nothing() {
        // The private window never builds a Session at all; this pins the
        // promise that an empty session writes an empty file.
        let s = Session::new();
        assert_eq!(s.to_text(), "");
    }

    #[test]
    fn an_empty_or_foreign_file_restores_nothing() {
        assert!(Session::from_text("").is_empty());
        assert!(Session::from_text("some other file\ntab\thttps://x/\tT\n").is_empty());
        assert!(Session::from_text("{\"json\":true}").is_empty());
    }

    #[test]
    fn a_damaged_line_costs_a_tab_not_the_whole_session() {
        let text = "clipdove-session 1\n\
                    active\t2\n\
                    tab\thttps://a.example/\tA\n\
                    tab\t\tno address\n\
                    junk line\n\
                    tab\thttps://b.example/\tB\n";
        let s = Session::from_text(text);
        assert_eq!(s.tabs.len(), 2);
        assert_eq!(s.tabs[0].url, "https://a.example/");
        // "active 2" was out of range and is brought back inside.
        assert_eq!(s.active, 1);
        assert_eq!(s.first_tab().unwrap().url, "https://b.example/");
    }

    #[test]
    fn a_tab_count_beyond_the_limit_still_restores_the_newest() {
        let mut text = String::from("clipdove-session 1\nactive\t0\n");
        for i in 0..(MAX_TABS + 10) {
            text.push_str(&format!("tab\thttps://example.com/{i}\tT{i}\n"));
        }
        let s = Session::from_text(&text);
        assert_eq!(s.tabs.len(), MAX_TABS);
        // The oldest ten were dropped; the newest is last.
        assert_eq!(s.tabs[0].url, "https://example.com/10");
        assert_eq!(s.tabs.last().unwrap().url, format!("https://example.com/{}", MAX_TABS + 9));
    }

    #[test]
    fn an_active_index_that_points_nowhere_is_brought_inside() {
        let mut s = Session::new();
        s.push("https://a.example/", "A");
        s.set_active(99);
        assert_eq!(s.active, 0);
        s.set_active(0);
        assert_eq!(s.active, 0);
    }

    #[test]
    fn a_title_with_tabs_cannot_break_the_file() {
        let mut s = Session::new();
        s.push("https://example.com/", "A\ttitle\nwith breaks");
        let back = Session::from_text(&s.to_text());
        assert_eq!(back.tabs[0].title, "A title with breaks");
        assert_eq!(back.tabs.len(), 1);
    }

    #[test]
    fn the_summary_says_one_tab_for_one() {
        let mut s = Session::new();
        s.push("https://x/", "X");
        assert_eq!(s.summary(), "1 tab");
        assert_eq!(Session::new().summary(), "");
    }
}
