//! Carrying a profile to another computer.
//!
//! Firefox sends your kept pages to a server so they follow you around. That
//! needs an account and a service. This does the part that needs neither: it
//! packs a profile's kept pages, its visits and its settings into one text
//! file, and reads one back. The person moves the file themselves - a memory
//! stick, a message to themselves, whatever they like - so nothing leaves the
//! machine unless they carry it.
//!
//! The format is deliberately dull and readable, because a file a person will
//! hand to themselves should be something they can open and look at:
//!
//! ```text
//! clipdove-profile 1
//! name<TAB>Work
//! note<TAB>for the office
//! bookmark<TAB>Title<TAB>https://example.com/
//! visit<TAB>1700000000<TAB>Title<TAB>https://example.com/
//! setting<TAB>browser.search.engine<TAB>Wikipedia
//! end
//! ```
//!
//! A file that is not one of ours, or that is damaged, is refused whole rather
//! than half-read into a profile.

/// What a profile carries when it travels.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Carried {
    pub name: String,
    pub note: String,
    /// Kept pages, in the order they were kept.
    pub bookmarks: Vec<CarriedBookmark>,
    /// Visits, newest first.
    pub visits: Vec<CarriedVisit>,
    /// Preferences the person changed.
    pub settings: Vec<(String, String)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CarriedBookmark {
    pub title: String,
    pub url: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CarriedVisit {
    pub when: u64,
    pub title: String,
    pub url: String,
}

/// The first line of every file this module writes.
pub const MAGIC: &str = "clipdove-profile 1";
/// The last line, so a file cut short is noticed instead of half-read.
pub const END: &str = "end";

/// How many visits a carried profile may hold. A profile with more is packed
/// down to the newest ones so the file stays something a person can hold.
pub const MAX_VISITS: usize = 5000;

impl Carried {
    pub fn new(name: &str, note: &str) -> Carried {
        Carried {
            name: name.to_string(),
            note: note.to_string(),
            ..Default::default()
        }
    }

    /// Add a kept page. The same address is kept once: a profile that travels
    /// with the same page twice is a profile that looks broken on arrival.
    pub fn keep(&mut self, title: &str, url: &str) -> bool {
        if url.trim().is_empty() {
            return false;
        }
        if self.bookmarks.iter().any(|b| b.url == url) {
            return false;
        }
        self.bookmarks.push(CarriedBookmark {
            title: one_line(title),
            url: one_line(url),
        });
        true
    }

    /// Add a visit, dropping the oldest when the list is full.
    pub fn visited(&mut self, when: u64, title: &str, url: &str) {
        if url.trim().is_empty() {
            return;
        }
        self.visits.push(CarriedVisit {
            when,
            title: one_line(title),
            url: one_line(url),
        });
        if self.visits.len() > MAX_VISITS {
            // The newest are the ones worth carrying, and the list is written
            // newest first. Sorting by time before cutting means it does not
            // matter what order the caller added them in.
            self.visits.sort_by(|a, b| b.when.cmp(&a.when));
            self.visits.truncate(MAX_VISITS);
        }
    }

    /// Add a changed preference.
    pub fn setting(&mut self, name: &str, value: &str) {
        let name = name.trim();
        if name.is_empty() {
            return;
        }
        self.settings.push((name.to_string(), one_line(value)));
    }

    /// The file a person carries.
    pub fn to_text(&self) -> String {
        let mut out = String::new();
        out.push_str(MAGIC);
        out.push('\n');
        out.push_str(&format!("name\t{}\n", one_line(&self.name)));
        if !self.note.trim().is_empty() {
            out.push_str(&format!("note\t{}\n", one_line(&self.note)));
        }
        for b in &self.bookmarks {
            out.push_str(&format!("bookmark\t{}\t{}\n", b.title, b.url));
        }
        for v in &self.visits {
            out.push_str(&format!("visit\t{}\t{}\t{}\n", v.when, v.title, v.url));
        }
        for (name, value) in &self.settings {
            out.push_str(&format!("setting\t{}\t{}\n", name, value));
        }
        out.push_str(END);
        out.push('\n');
        out
    }

    /// Read a file back. Refused whole if the first line is not ours, if the
    /// last line is missing, or if any line cannot be read.
    pub fn from_text(text: &str) -> Result<Carried, String> {
        let text = text.trim_end_matches(['\n', '\r']);
        let mut lines = text.lines();

        match lines.next() {
            Some(first) if first.trim() == MAGIC => {}
            Some(_) => {
                return Err(
                    "This file was not written by ClipDove's profile carry, so it was not read."
                        .to_string(),
                )
            }
            None => return Err("The file is empty.".to_string()),
        }

        let mut carried = Carried::default();
        let mut saw_end = false;

        for (number, line) in lines.enumerate() {
            if line.trim() == END {
                saw_end = true;
                break;
            }
            if line.trim().is_empty() {
                continue;
            }
            let mut parts = line.split('\t');
            let kind = parts.next().unwrap_or("");
            let read = match kind {
                "name" => {
                    carried.name = parts.next().unwrap_or("").to_string();
                    true
                }
                "note" => {
                    carried.note = parts.next().unwrap_or("").to_string();
                    true
                }
                "bookmark" => {
                    let (Some(title), Some(url)) = (parts.next(), parts.next()) else {
                        return Err(where_bad(number, "a kept page needs a title and an address"));
                    };
                    carried.bookmarks.push(CarriedBookmark {
                        title: title.to_string(),
                        url: url.to_string(),
                    });
                    true
                }
                "visit" => {
                    let (Some(when), Some(title), Some(url)) =
                        (parts.next(), parts.next(), parts.next())
                    else {
                        return Err(where_bad(number, "a visit needs a time, a title and an address"));
                    };
                    let Ok(when) = when.trim().parse::<u64>() else {
                        return Err(where_bad(number, "a visit's time is not a number"));
                    };
                    carried.visits.push(CarriedVisit {
                        when,
                        title: title.to_string(),
                        url: url.to_string(),
                    });
                    true
                }
                "setting" => {
                    let (Some(name), Some(value)) = (parts.next(), parts.next()) else {
                        return Err(where_bad(number, "a setting needs a name and a value"));
                    };
                    carried.settings.push((name.to_string(), value.to_string()));
                    true
                }
                _ => return Err(where_bad(number, "a line this program does not know")),
            };
            if !read {
                return Err(where_bad(number, "a line that could not be read"));
            }
        }

        if !saw_end {
            return Err(
                "The file stops before its end, so it was probably cut short. Nothing was read."
                    .to_string(),
            );
        }
        if carried.name.trim().is_empty() {
            return Err("The file does not say what the profile is called.".to_string());
        }
        carried.visits.sort_by(|a, b| b.when.cmp(&a.when));
        if carried.visits.len() > MAX_VISITS {
            carried.visits.truncate(MAX_VISITS);
        }
        Ok(carried)
    }

    /// A one-line summary for the screen: what is in the file.
    pub fn summary(&self) -> String {
        format!(
            "{} kept {}, {} {}, {} changed {}",
            self.bookmarks.len(),
            plural(self.bookmarks.len(), "page", "pages"),
            self.visits.len(),
            plural(self.visits.len(), "visit", "visits"),
            self.settings.len(),
            plural(self.settings.len(), "setting", "settings"),
        )
    }
}

fn plural(n: usize, one: &str, many: &str) -> &'static str {
    // Kept simple: the words are 'static so they can be handed straight to the
    // screen without an allocation.
    if n == 1 {
        match one {
            "page" => "page",
            "visit" => "visit",
            _ => "setting",
        }
    } else {
        match many {
            "pages" => "pages",
            "visits" => "visits",
            _ => "settings",
        }
    }
}

fn where_bad(number: usize, what: &str) -> String {
    format!("Line {} of the file: {what}. Nothing was read.", number + 2)
}

fn one_line(s: &str) -> String {
    s.replace(['\t', '\n', '\r'], " ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Carried {
        let mut c = Carried::new("Work", "for the office");
        c.keep("Example", "https://example.com/");
        c.keep("Rust", "https://www.rust-lang.org/");
        c.visited(1_700_000_000, "Example", "https://example.com/");
        c.setting("browser.search.engine", "Wikipedia");
        c
    }

    #[test]
    fn a_profile_survives_the_round_trip() {
        let c = sample();
        let text = c.to_text();
        let back = Carried::from_text(&text).expect("should read back");
        assert_eq!(back, c);
        assert_eq!(back.name, "Work");
        assert_eq!(back.bookmarks.len(), 2);
        assert_eq!(back.visits[0].when, 1_700_000_000);
        assert_eq!(back.settings[0], ("browser.search.engine".to_string(), "Wikipedia".to_string()));
    }

    #[test]
    fn the_file_is_readable_by_a_person() {
        let text = sample().to_text();
        assert!(text.starts_with("clipdove-profile 1\n"));
        assert!(text.trim_end().ends_with("end"));
        assert!(text.contains("bookmark\tExample\thttps://example.com/"));
        assert!(text.contains("setting\tbrowser.search.engine\tWikipedia"));
    }

    #[test]
    fn a_file_that_is_not_ours_is_refused_whole() {
        assert!(Carried::from_text("{\"some\":\"json\"}\nend\n").is_err());
        assert!(Carried::from_text("").is_err());
        assert!(Carried::from_text("random text").is_err());
    }

    #[test]
    fn a_file_cut_short_is_refused_rather_than_half_read() {
        let full = sample().to_text();
        let cut = full.replace("end\n", "");
        let err = Carried::from_text(&cut).unwrap_err();
        assert!(err.contains("cut short"), "got: {err}");
    }

    #[test]
    fn a_damaged_line_stops_the_whole_read_and_says_where() {
        let bad = "clipdove-profile 1\nname\tWork\nbookmark\tonly a title\nend\n";
        let err = Carried::from_text(bad).unwrap_err();
        assert!(err.contains("Line 3"), "got: {err}");

        let bad_time = "clipdove-profile 1\nname\tW\nvisit\tsoon\tT\thttps://x/\nend\n";
        assert!(Carried::from_text(bad_time).unwrap_err().contains("not a number"));

        let unknown = "clipdove-profile 1\nname\tW\npassword\thunter2\nend\n";
        assert!(Carried::from_text(unknown).unwrap_err().contains("does not know"));
    }

    #[test]
    fn a_profile_without_a_name_is_refused() {
        assert!(Carried::from_text("clipdove-profile 1\nbookmark\tT\thttps://x/\nend\n").is_err());
        assert!(Carried::from_text("clipdove-profile 1\nname\t   \nend\n").is_err());
    }

    #[test]
    fn the_same_page_is_kept_once() {
        let mut c = Carried::new("P", "");
        assert!(c.keep("Example", "https://example.com/"));
        assert!(!c.keep("Example again", "https://example.com/"));
        assert_eq!(c.bookmarks.len(), 1);
        assert!(!c.keep("Empty", "   "));
    }

    #[test]
    fn tabs_and_newlines_in_a_title_cannot_break_the_file() {
        let mut c = Carried::new("P", "");
        c.keep("A\ttitle\nwith breaks", "https://example.com/");
        let back = Carried::from_text(&c.to_text()).unwrap();
        assert_eq!(back.bookmarks[0].title, "A title with breaks");
    }

    #[test]
    fn a_visit_list_is_capped_so_the_file_stays_holdable() {
        let mut c = Carried::new("P", "");
        for i in 0..(MAX_VISITS + 25) {
            c.visited(i as u64, "T", &format!("https://example.com/{i}"));
        }
        assert_eq!(c.visits.len(), MAX_VISITS);
        // Newest first, so the first entry is the highest time and the oldest
        // visits (times 0..=24) have been dropped.
        assert_eq!(c.visits[0].when, (MAX_VISITS + 24) as u64);
        assert_eq!(c.visits.last().unwrap().when, 25);
        assert!(!c.visits.iter().any(|v| v.when < 25));
    }

    #[test]
    fn the_summary_reads_as_english() {
        let c = sample();
        assert_eq!(c.summary(), "2 kept pages, 1 visit, 1 changed setting");
        let one = {
            let mut c = Carried::new("P", "");
            c.keep("Only", "https://x/");
            c
        };
        assert_eq!(one.summary(), "1 kept page, 0 visits, 0 changed settings");
    }
}
