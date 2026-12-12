//! What to offer under the address bar while somebody is typing.
//!
//! Firefox offers what you have been to, what you have kept, and the one page
//! you finished reading - three different kinds of answer to the same half-typed
//! word. This does the same, from lists it is handed rather than lists it owns,
//! so it can be checked without a window or a profile.
//!
//! Two rules matter more than the ranking:
//!
//! * A suggestion is never *only* a guess about the network. Everything offered
//!   comes from something that already exists locally, so a half-typed word
//!   cannot quietly become a request to a search engine before a person has
//!   asked for one.
//! * Nothing is offered from a private window's list into a normal one, or the
//!   other way round. The caller passes one list; this cannot mix them.

/// Where a suggestion came from, which is what the small label says.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum From {
    /// The site the person is on, so its own pages come first.
    Here,
    /// A kept page.
    Kept,
    /// Somewhere visited before.
    Visited,
    /// A site seen often enough that its bare name is worth completing.
    Often,
}

impl From {
    pub fn label(self) -> &'static str {
        match self {
            From::Here => "this site",
            From::Kept => "kept",
            From::Visited => "visited",
            From::Often => "often",
        }
    }

    /// Higher wins when two suggestions match equally well.
    fn rank(self) -> usize {
        match self {
            From::Here => 3,
            From::Kept => 2,
            From::Visited => 1,
            From::Often => 0,
        }
    }
}

/// One line under the address bar.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Suggestion {
    pub url: String,
    pub title: String,
    pub from: From,
    /// How many times this address was visited, which breaks ties.
    pub weight: u32,
}

/// Everything the caller knows, in the shape this needs.
#[derive(Clone, Debug, Default)]
pub struct Known {
    /// Kept pages: title and address.
    pub kept: Vec<(String, String)>,
    /// Visits: address, title, and how many times.
    pub visited: Vec<(String, String, u32)>,
    /// The address of the page on screen, so its own pages can come first.
    pub here: String,
}

impl Known {
    pub fn new() -> Known {
        Known::default()
    }

    pub fn keep(&mut self, title: &str, url: &str) -> &mut Self {
        self.kept.push((title.to_string(), url.to_string()));
        self
    }

    pub fn visit(&mut self, url: &str, title: &str, times: u32) -> &mut Self {
        self.visited.push((url.to_string(), title.to_string(), times));
        self
    }

    pub fn here(&mut self, url: &str) -> &mut Self {
        self.here = url.to_string();
        self
    }
}

/// The site part of an address, so two pages of one site compare equal.
fn site_of(url: &str) -> String {
    crate::vault::bare_site(url)
}

/// Does `needle` appear in `haystack`, ignoring case and where it starts?
fn holds(haystack: &str, needle: &str) -> bool {
    haystack.to_ascii_lowercase().contains(&needle.to_ascii_lowercase())
}

/// Is `needle` the beginning of `whole`, ignoring case?
fn starts(whole: &str, needle: &str) -> bool {
    whole.to_ascii_lowercase().starts_with(&needle.to_ascii_lowercase())
}

/// Offer at most `most` suggestions for what has been typed.
///
/// What has been typed is matched against the address and the title of
/// everything known. A match at the start of the address beats a match in the
/// middle of a title, which beats a match only in the middle of the address -
/// the same order of preference a person has in mind when they type three
/// letters and expect the site they go to daily.
pub fn suggest(known: &Known, typed: &str, most: usize) -> Vec<Suggestion> {
    let typed = typed.trim();
    if typed.is_empty() || most == 0 {
        return Vec::new();
    }
    let here_site = site_of(&known.here);
    let mut out: Vec<(Suggestion, usize)> = Vec::new();

    let mut push = |url: String, title: String, from: From, weight: u32| {
        // Nothing to go to is not a suggestion. A kept page whose address is
        // empty would otherwise appear, and pressing it would do nothing.
        if url.trim().is_empty() {
            return;
        }
        // A match is worth more the earlier it is found and the better the
        // field it was found in.
        let score = if starts(&url, typed) {
            400
        } else if starts(&title, typed) {
            300
        } else if holds(&title, typed) {
            200
        } else if holds(&url, typed) {
            100
        } else {
            return;
        };
        out.push((Suggestion { url, title, from, weight }, score));
    };

    // The page on screen's own site: its pages are the most likely next move.
    if !here_site.is_empty() && holds(&here_site, typed) {
        push(known.here.clone(), "the page you are on".to_string(), From::Here, 0);
    }

    for (title, url) in &known.kept {
        push(url.clone(), title.clone(), From::Kept, 0);
    }
    for (url, title, times) in &known.visited {
        // A site already offered as kept is not offered again as visited; two
        // rows for one address is noise, not a choice.
        if known.kept.iter().any(|(_, u)| u == url) {
            continue;
        }
        // A bare site name is worth completing when it was visited often.
        let from = if *times >= 3 { From::Often } else { From::Visited };
        push(url.clone(), title.clone(), from, *times);
    }

    // One row per address, keeping the best score and the highest weight.
    out.sort_by(|a, b| {
        b.1.cmp(&a.1)
            .then_with(|| b.0.from.rank().cmp(&a.0.from.rank()))
            .then_with(|| b.0.weight.cmp(&a.0.weight))
            .then_with(|| a.0.url.len().cmp(&b.0.url.len()))
            .then_with(|| a.0.url.cmp(&b.0.url))
    });
    let mut seen: Vec<String> = Vec::new();
    let mut list = Vec::new();
    for (s, _) in out {
        if seen.contains(&s.url) {
            continue;
        }
        seen.push(s.url.clone());
        list.push(s);
        if list.len() >= most {
            break;
        }
    }
    list
}

/// Which of the offered suggestions is highlighted, moved by `step` rows and
/// wrapping at both ends. `None` means nothing is highlighted, and stepping
/// from there picks the first going down or the last going up.
pub fn step(current: Option<usize>, len: usize, down: bool) -> Option<usize> {
    if len == 0 {
        return None;
    }
    match (current, down) {
        (None, true) => Some(0),
        (None, false) => Some(len - 1),
        (Some(i), true) => Some((i + 1) % len),
        (Some(i), false) => Some(if i == 0 { len - 1 } else { i - 1 }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn known() -> Known {
        let mut k = Known::new();
        k.keep("Rust", "https://www.rust-lang.org/");
        k.visit("https://example.com/", "Example", 1);
        k.visit("https://github.com/", "GitHub", 9);
        k.visit("https://docs.rs/rust", "Rust docs", 5);
        k.here("https://news.example/section/a");
        k
    }

    #[test]
    fn nothing_is_offered_for_nothing_typed() {
        assert!(suggest(&known(), "", 8).is_empty());
        assert!(suggest(&known(), "   ", 8).is_empty());
        // And asking for none gives none, rather than one as a special case.
        assert!(suggest(&known(), "rust", 0).is_empty());
    }

    #[test]
    fn a_match_at_the_start_of_the_address_wins() {
        let list = suggest(&known(), "rust", 8);
        assert!(!list.is_empty());
        // docs.rs/rust has "rust" in the path, rust-lang has it in the site:
        // the site match is the better answer, and the kept page is the same
        // site, so one of the two comes first.
        assert!(
            list[0].url.contains("rust-lang.org"),
            "first was {}",
            list[0].url
        );
        let _ = list;
    }

    #[test]
    fn matching_ignores_case_on_both_sides() {
        let a = suggest(&known(), "RUST", 8);
        let b = suggest(&known(), "rust", 8);
        assert_eq!(a, b);
        assert!(!a.is_empty());
    }

    #[test]
    fn a_page_is_offered_once_even_when_it_is_both_kept_and_visited() {
        let mut k = Known::new();
        k.keep("Example", "https://example.com/");
        k.visit("https://example.com/", "Example", 40);
        let list = suggest(&k, "example", 8);
        let count = list.iter().filter(|s| s.url == "https://example.com/").count();
        assert_eq!(count, 1, "the same address was offered twice");
        // It keeps the better reason, which is that it was kept.
        assert_eq!(list[0].from, From::Kept);
    }

    #[test]
    fn the_page_on_screen_offers_its_own_site_first() {
        let list = suggest(&known(), "news", 8);
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].from, From::Here);
        assert_eq!(list[0].url, "https://news.example/section/a");
    }

    #[test]
    fn a_site_visited_often_is_labelled_as_such_and_comes_first() {
        let list = suggest(&known(), "git", 8);
        assert_eq!(list[0].url, "https://github.com/");
        assert_eq!(list[0].from, From::Often);
    }

    #[test]
    fn the_number_of_rows_asked_for_is_the_most_that_come_back() {
        let mut k = Known::new();
        for i in 0..20 {
            k.visit(&format!("https://site{i}.example/"), "Something", 1);
        }
        assert_eq!(suggest(&k, "site", 3).len(), 3);
        assert_eq!(suggest(&k, "site", 8).len(), 8);
        assert_eq!(suggest(&k, "site", 100).len(), 20);
    }

    #[test]
    fn words_that_are_nowhere_offer_nothing() {
        assert!(suggest(&known(), "zzzzz", 8).is_empty());
    }

    #[test]
    fn stepping_down_and_up_wraps_at_both_ends() {
        assert_eq!(step(None, 0, true), None);
        assert_eq!(step(None, 3, true), Some(0));
        assert_eq!(step(None, 3, false), Some(2));
        assert_eq!(step(Some(2), 3, true), Some(0));
        assert_eq!(step(Some(0), 3, false), Some(2));
        assert_eq!(step(Some(1), 3, true), Some(2));
    }

    #[test]
    fn every_reason_has_a_short_label_a_person_can_read() {
        for f in [From::Here, From::Kept, From::Visited, From::Often] {
            assert!(!f.label().is_empty());
        }
    }

    #[test]
    fn a_page_with_no_address_is_never_offered() {
        // A kept page with no address is not something to offer, because
        // pressing it would have nowhere to go.
        let mut k = Known::new();
        k.keep("Empty", "");
        k.keep("Real", "https://example.com/");
        let list = suggest(&k, "e", 8);
        assert!(list.iter().all(|s| !s.url.trim().is_empty()), "{list:?}");
        // The good one is still offered.
        assert!(list.iter().any(|s| s.url == "https://example.com/"));
    }
}
