//! How a page is allowed to open a window, and how its address is shown.
//!
//! Two small jobs that a browser does in front of the person all day:
//!
//! * A page that can open windows at will can put one in front of what
//!   somebody is reading, and can open eleven in a row. Firefox blocks the
//!   second one automatically; so does this. The first is allowed, because a
//!   page that legitimately opens one is common and stopping it would be
//!   worse than a single window nobody wanted.
//! * An address says a lot by how it is written: which site, whether it is
//!   secure, and whether a long string of subdomains is hiding where it goes.
//!   `showing` decides which part is worth showing whole.

/// Why a page's attempt to open a window was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Popup {
    /// The first one, from a click. Allowed.
    Allowed,
    /// Opened with nobody waiting: refused.
    NotFromClick,
    /// Too many already: refused.
    TooMany,
    /// The page is a private window's, where nothing extra is opened.
    NotInPrivate,
}

impl Popup {
    pub fn refused(self) -> bool {
        !matches!(self, Popup::Allowed)
    }

    pub fn word(self) -> &'static str {
        match self {
            Popup::Allowed => "allowed",
            Popup::NotFromClick => "opened without a click",
            Popup::TooMany => "too many already",
            Popup::NotInPrivate => "not in a private window",
        }
    }
}

/// How many windows a page may open before the rest are refused. Firefox uses
/// this number too, and it means the common single-window case keeps working.
pub const MAX_OPEN: u32 = 1;

/// What has been opened by the page on screen, so the second one is refused.
#[derive(Clone, Debug, Default)]
pub struct Gate {
    opened: u32,
    /// How many were refused, so the panel can say so rather than look broken.
    pub refused: u32,
}

impl Gate {
    pub fn new() -> Gate {
        Gate::default()
    }

    /// A page asks to open a window. `from_click` says whether a person's
    /// click caused it, and `private` says whether this is a private window.
    pub fn ask(&mut self, from_click: bool, private: bool) -> Popup {
        let verdict = if private {
            Popup::NotInPrivate
        } else if !from_click {
            Popup::NotFromClick
        } else if self.opened >= MAX_OPEN {
            Popup::TooMany
        } else {
            self.opened += 1;
            Popup::Allowed
        };
        if verdict.refused() {
            self.refused += 1;
        }
        verdict
    }

    /// Whether the page may be told it can open one, so the click that would
    /// be refused never looks like it worked.
    pub fn may_open(&self, private: bool) -> bool {
        !private && self.opened < MAX_OPEN
    }

    /// Forget for a fresh page or a reload.
    pub fn reset(&mut self) {
        self.opened = 0;
    }

    pub fn opened(&self) -> u32 {
        self.opened
    }

    pub fn summary(&self) -> String {
        if self.refused == 0 {
            return "no window refused".to_string();
        }
        match self.refused {
            1 => "1 window refused".to_string(),
            n => format!("{n} windows refused"),
        }
    }
}

/// How an address should be written in the bar, and why.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shown {
    /// The part worth showing whole: the site, and the last piece of the path
    /// when there is one worth naming.
    pub main: String,
    /// The rest of the site name, shown dim, or empty when there is none.
    pub dim: String,
    /// Whether the connection is the secure kind.
    pub secure: bool,
    /// Set when the name is long enough to hide where it really goes.
    pub suspicious: bool,
}

/// Decide how to write an address.
///
/// The site is what matters, so it stays whole and everything under it is
/// allowed to be quiet. When there are several pieces in front of the name -
/// `example.com.login.secure.example.net` - the front can say anything at all,
/// and somebody reading quickly will believe the wrong part. Those are flagged.
///
/// The rule is crude on purpose. A real check would compare the front against
/// a list of names people trust, which is a list that goes stale. Counting
/// pieces catches the shape of the trick without pretending to know every
/// company, and it leaves ordinary names like `a.b.example.com` alone.
pub fn showing(url: &str) -> Shown {
    let trimmed = url.trim();
    let secure = trimmed.starts_with("https://") || trimmed.starts_with("bwc://");
    let without_scheme = trimmed
        .split_once("://")
        .map(|(_, rest)| rest)
        .unwrap_or(trimmed);
    let (authority, rest) = match without_scheme.find(['/', '?', '#']) {
        Some(pos) => (&without_scheme[..pos], &without_scheme[pos..]),
        None => (without_scheme, ""),
    };
    let host = authority
        .rsplit_once('@')
        .map(|(_, h)| h)
        .unwrap_or(authority);
    let host = host.rsplit_once(':').map(|(h, p)| {
        if p.chars().all(|c| c.is_ascii_digit()) && !p.is_empty() {
            h
        } else {
            host
        }
    }).unwrap_or(host);

    let pieces: Vec<&str> = host.split('.').filter(|p| !p.is_empty()).collect();
    let site_pieces = site_length(&pieces);
    let suspicious =
        !trimmed.starts_with("bwc://") && pieces.len().saturating_sub(site_pieces) > 2;

    // The site is its last pieces; one more in front is the usual `www`.
    // Everything in front of that is dim, so the eye lands on the part that
    // decides where the page really came from.
    let (dim, main_site) = if pieces.len() > site_pieces {
        let split = pieces.len() - site_pieces;
        (pieces[..split].join("."), pieces[split..].join("."))
    } else {
        (String::new(), host.to_string())
    };

    // A path's last piece is worth naming when it is a word, not when it is a
    // long number or a single slash.
    let tail = rest
        .split(['?', '#'])
        .next()
        .unwrap_or("")
        .trim_end_matches('/')
        .rsplit('/')
        .next()
        .unwrap_or("");
    let main = if tail.is_empty() {
        main_site
    } else {
        format!("{main_site}/{tail}")
    };

    Shown { main, dim, secure, suspicious }
}

/// How many pieces at the end of a name make up the site itself.
///
/// Usually two: `example.com`. Some countries put a second level under the
/// country - `example.co.uk`, `example.com.au`, `example.org.br` - and there
/// the site is three pieces. Getting this wrong makes `co.uk` look like a
/// site of its own, which is the same mistake the disguise trick relies on,
/// so the short list is worth having.
fn site_length(pieces: &[&str]) -> usize {
    const SECOND_LEVEL: &[&str] = &[
        "co", "com", "org", "net", "ac", "gov", "edu", "or", "ne", "go", "gob", "mil", "sch",
    ];
    if pieces.len() >= 3 {
        let country = pieces[pieces.len() - 1];
        let second = pieces[pieces.len() - 2];
        // A two-letter ending is a country; a known word in front of it means
        // the site is both of them together.
        if country.len() == 2 && SECOND_LEVEL.contains(&second) {
            return 3;
        }
    }
    2.min(pieces.len())
}

/// One short line for the status bar: the site, and whether it is secure, in
/// words rather than a padlock picture.
pub fn connection_line(url: &str) -> String {
    let s = showing(url);
    if url.trim_start().starts_with("bwc://") {
        return "this program's own page".to_string();
    }
    if s.suspicious {
        return format!("{} - the front of this name is not the site", s.main);
    }
    if s.secure {
        "a secure connection".to_string()
    } else if url.trim_start().starts_with("http://") {
        "not a secure connection - anyone on the way can read this".to_string()
    } else {
        "nothing loaded yet".to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_window_from_a_click_is_allowed_and_the_second_is_not() {
        let mut g = Gate::new();
        assert_eq!(g.ask(true, false), Popup::Allowed);
        assert_eq!(g.ask(true, false), Popup::TooMany);
        assert_eq!(g.refused, 1);
    }

    #[test]
    fn a_window_with_nobody_waiting_is_refused() {
        let mut g = Gate::new();
        assert_eq!(g.ask(false, false), Popup::NotFromClick);
        assert!(g.ask(false, false).refused());
        assert_eq!(g.opened(), 0, "a refused window was counted as opened");
    }

    #[test]
    fn a_private_window_opens_nothing_extra() {
        let mut g = Gate::new();
        assert_eq!(g.ask(true, true), Popup::NotInPrivate);
        assert!(!g.may_open(true));
        // And it does not become a normal window's count.
        assert_eq!(g.opened(), 0);
    }

    #[test]
    fn a_reload_forgets_the_count() {
        let mut g = Gate::new();
        g.ask(true, false);
        g.reset();
        assert_eq!(g.ask(true, false), Popup::Allowed);
    }

    #[test]
    fn may_open_agrees_with_what_a_click_would_get() {
        let mut g = Gate::new();
        assert!(g.may_open(false));
        g.ask(true, false);
        assert!(!g.may_open(false));
        assert!(!g.may_open(true));
    }

    #[test]
    fn the_summary_counts_plainly() {
        let mut g = Gate::new();
        assert_eq!(g.summary(), "no window refused");
        g.ask(false, false);
        assert_eq!(g.summary(), "1 window refused");
        g.ask(false, false);
        assert_eq!(g.summary(), "2 windows refused");
    }

    #[test]
    fn a_secure_address_is_read_as_secure_and_a_plain_one_is_not() {
        assert!(showing("https://example.com/a").secure);
        assert!(!showing("http://example.com/a").secure);
        assert!(showing("bwc://settings").secure);
    }

    #[test]
    fn the_site_stays_whole_and_everything_under_it_is_quiet() {
        let s = showing("https://www.example.com/a/b");
        assert_eq!(s.main, "example.com/b");
        assert_eq!(s.dim, "www");
        assert!(!s.suspicious);
    }

    #[test]
    fn a_plain_site_has_nothing_dim_in_front_of_it() {
        let s = showing("https://example.com/");
        assert_eq!(s.main, "example.com");
        assert_eq!(s.dim, "");
    }

    #[test]
    fn a_long_chain_in_front_of_a_name_is_flagged() {
        // The trick: a name that reads like a site but is not the site.
        let s = showing("https://example.com.login.secure.example.net/a");
        assert!(s.suspicious);
        assert_eq!(s.main, "example.net/a");
        assert!(connection_line("https://example.com.login.secure.example.net/a")
            .contains("not the site"));
    }

    #[test]
    fn a_site_under_a_country_ending_keeps_its_whole_name() {
        let s = showing("https://www.example.co.uk/a");
        assert_eq!(s.main, "example.co.uk/a");
        assert_eq!(s.dim, "www");
        // The country ending is not a site of its own.
        assert_eq!(showing("https://example.co.uk/").main, "example.co.uk");
    }

    #[test]
    fn an_ordinary_address_is_not_flagged() {
        // Two pieces in front of a name is ordinary - `www`, a `cdn`, a
        // language - and must not be mistaken for a disguise.
        for url in [
            "https://example.com/",
            "https://www.example.com/a",
            "https://a.b.example.com/",
            "https://en.gb.example.co.uk/",
            "https://en.example.co.uk/",
        ] {
            assert!(!showing(url).suspicious, "{url} was flagged");
        }
    }

    #[test]
    fn a_name_and_password_in_front_of_the_site_is_not_shown() {
        let s = showing("https://user:pass@example.com/a");
        assert_eq!(s.main, "example.com/a");
        assert!(!s.main.contains("user") && !s.main.contains("pass"));
    }

    #[test]
    fn a_port_is_not_part_of_the_site_name_shown() {
        assert_eq!(showing("http://example.com:8080/x").main, "example.com/x");
    }

    #[test]
    fn a_plain_address_says_so_in_words_rather_than_a_picture() {
        assert!(connection_line("http://example.com/").contains("not a secure"));
        assert_eq!(connection_line("https://example.com/"), "a secure connection");
        assert_eq!(connection_line("bwc://home"), "this program's own page");
    }

    #[test]
    fn nothing_loaded_says_so() {
        assert_eq!(connection_line(""), "nothing loaded yet");
    }
}
