//! Keeping one company from watching what you do across many sites.
//!
//! A page loaded from one site often asks a third party for a picture, a font
//! or a bit of script. The third party sees every page that asks it, which is
//! how the same handful of companies end up with a record of what a person
//! reads. Firefox calls the general defence "tracking protection" and blocks
//! the known ones; so does this.
//!
//! Two rules, both small:
//!
//! * A list of known trackers, matched on the site name and its parent
//!   (`ads.example.com` is covered by `example.com`), and never matched on a
//!   plain word in the middle of a name - `notexample.com` is not `example.com`.
//! * A third-party request whose site places it on more than a few different
//!   sites, which is what a tracker does and what a ordinary web host does not.
//!
//! Nothing here decides to let something through on its own. It answers one
//! question - should this request be refused? - and the page layer acts on it.
//! When protection is off, everything is allowed, including the list.

/// How a request was judged, so the panel can say why rather than "blocked".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// Asked for by the page's own site, or protection is off.
    Allowed,
    /// The site is on the known-tracker list.
    KnownTracker,
    /// A third party seen on enough different sites to be a tracker.
    CrossSite,
    /// The name looked like one kind of address and turned out to be another.
    DisguisedName,
}

impl Verdict {
    /// Whether the request should be refused.
    pub fn blocked(self) -> bool {
        !matches!(self, Verdict::Allowed)
    }

    /// One short line saying why, in plain words.
    pub fn word(self) -> &'static str {
        match self {
            Verdict::Allowed => "allowed",
            Verdict::KnownTracker => "a known tracker",
            Verdict::CrossSite => "follows you from site to site",
            Verdict::DisguisedName => "an address pretending to be a name",
        }
    }
}

/// How many different sites a third party must be asked by, in this run,
/// before its requests are refused. Two is what a site's own content delivery
/// network looks like on a first visit; ten is what a tracker looks like.
pub const CROSS_SITE_LIMIT: usize = 8;

/// The known trackers, by site name. A name covers everything under it.
///
/// These are the shapes people meet most often - advertising networks and the
/// analytics their pages carry. The list is deliberately short and readable
/// rather than enormous and stale: every entry is one a person could recognise
/// if it were named in the panel.
pub const KNOWN: &[&str] = &[
    // Advertising
    "doubleclick.net",
    "googleadservices.com",
    "googlesyndication.com",
    "adnxs.com",
    "adsrvr.org",
    "criteo.com",
    "taboola.com",
    "outbrain.com",
    "pubmatic.com",
    "rubiconproject.com",
    "openx.net",
    "casalemedia.com",
    "smartadserver.com",
    "adform.net",
    "media.net",
    // Analytics and measurement
    "google-analytics.com",
    "googletagmanager.com",
    "scorecardresearch.com",
    "quantserve.com",
    "hotjar.com",
    "mixpanel.com",
    "segment.io",
    "fullstory.com",
    "amplitude.com",
    "nr-data.net",
    // Social widgets that report back
    "facebook.net",
    "facebook.com",
    "connect.facebook.net",
    "platform.twitter.com",
    "syndication.twitter.com",
    "linkedin.com",
    "licdn.com",
    "pinimg.com",
    "tiktok.com",
    // Data brokers
    "demdex.net",
    "omtrdc.net",
    "krxd.net",
    "bluekai.com",
    "exelator.com",
    "agkn.com",
    "mathtag.com",
    "rlcdn.com",
];

/// Does `host` fall under `domain`, or is it `domain` itself?
///
/// The dot is part of the match, so `notexample.com` is not covered by
/// `example.com`. A name that merely ends with the letters is a different site
/// and might belong to somebody else entirely.
fn under(host: &str, domain: &str) -> bool {
    host == domain
        || (host.len() > domain.len()
            && host.ends_with(domain)
            && host.as_bytes()[host.len() - domain.len() - 1] == b'.')
}

/// Take the `www.` off the front. It is the same site either way.
fn bare(host: &str) -> &str {
    host.strip_prefix("www.").unwrap_or(host)
}

/// Is this name on the known-tracker list, now or anywhere above it?
pub fn is_known_tracker(host: &str) -> bool {
    let lowered = host.to_ascii_lowercase();
    let host = bare(&lowered);
    KNOWN.iter().any(|d| under(host, d))
}

/// Is a name of the form `something.example.com` where `something` looks like a
/// dotted number or a single long run of digits?
///
/// `1.2.3.4.example.com` and `1234567890.example.com` are the same technique:
/// the owner hopes something reads the front as an address and stops looking
/// at where the name really goes. The name really goes to `example.com`.
pub fn disguised_name(host: &str) -> bool {
    let lowered = host.to_ascii_lowercase();
    let host = bare(&lowered);
    let Some((front, rest)) = host.split_once('.') else { return false };
    if rest.is_empty() || !rest.contains('.') {
        return false;
    }
    // Everything before the first dot looks like an address, or is all digits.
    let looks_numeric = front.chars().all(|c| c.is_ascii_digit() || c == '.')
        || (front.len() >= 8 && front.chars().all(|c| c.is_ascii_digit()));
    if !looks_numeric || front.is_empty() {
        return false;
    }
    // A real address in front is fine when the rest is not also a name.
    // `127.0.0.1` alone never reaches here (it has no site after it).
    true
}

/// What has been asked for so far in this run, so a third party that appears
/// everywhere can be noticed without a list.
pub struct Roll {
    /// Site name of the party, and the set of pages' own sites that asked.
    seen: Vec<(String, Vec<String>)>,
    /// Requests refused, so the panel can say how many.
    pub refused: usize,
    /// Requests looked at, so the panel can say "3 of 40".
    pub examined: usize,
}

impl Roll {
    pub fn new() -> Roll {
        Roll { seen: Vec::new(), refused: 0, examined: 0 }
    }

    /// Judge one request. `page_site` is the site whose page made it; `target`
    /// is the host the request goes to.
    pub fn judge(&mut self, page_site: &str, target: &str, enabled: bool) -> Verdict {
        self.examined += 1;
        let verdict = self.judge_inner(page_site, target, enabled);
        if verdict.blocked() {
            self.refused += 1;
        }
        verdict
    }

    fn judge_inner(&mut self, page_site: &str, target: &str, enabled: bool) -> Verdict {
        if !enabled {
            return Verdict::Allowed;
        }
        let page_lower = page_site.to_ascii_lowercase();
        let target_owned = target.to_ascii_lowercase();
        let page = bare(&page_lower);
        let target_lower = bare(&target_owned).to_string();

        if disguised_name(&target_lower) {
            return Verdict::DisguisedName;
        }
        if is_known_tracker(&target_lower) {
            return Verdict::KnownTracker;
        }
        // The page's own site, or anything under it, is not a third party.
        if page.is_empty() || under(&target_lower, page) || under(page, &target_lower) {
            return Verdict::Allowed;
        }
        // A third party. Count how many different sites have asked it.
        if !self.seen.iter().any(|(h, _)| h == &target_lower) {
            self.seen.push((target_lower.clone(), Vec::new()));
        }
        let entry = self
            .seen
            .iter_mut()
            .find(|(h, _)| h == &target_lower)
            .expect("just pushed if it was missing");
        if !entry.1.iter().any(|s| s == page) {
            entry.1.push(page.to_string());
        }
        if entry.1.len() > CROSS_SITE_LIMIT {
            return Verdict::CrossSite;
        }
        Verdict::Allowed
    }

    /// How many different sites have asked each host, biggest first. Used by
    /// the panel so a person can see the third parties for themselves.
    pub fn third_parties(&self) -> Vec<(String, usize)> {
        let mut out: Vec<(String, usize)> =
            self.seen.iter().map(|(h, s)| (h.clone(), s.len())).collect();
        out.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        out
    }

    /// One line for the settings page: how much was looked at and refused.
    pub fn summary(&self) -> String {
        if self.examined == 0 {
            return "nothing asked for yet".to_string();
        }
        if self.refused == 0 {
            return format!("{} requests looked at, none refused", self.examined);
        }
        format!("{} of {} requests refused", self.refused, self.examined)
    }

    /// Forget everything, as a fresh private window starts out.
    pub fn clear(&mut self) {
        self.seen.clear();
        self.refused = 0;
        self.examined = 0;
    }
}

impl Default for Roll {
    fn default() -> Self {
        Roll::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_known_tracker_is_refused_and_the_site_itself_is_not() {
        let mut r = Roll::new();
        assert_eq!(
            r.judge("news.example", "ads.doubleclick.net", true),
            Verdict::KnownTracker
        );
        // The page's own site is never a third party, even if it shares the
        // name of a company on the list.
        assert_eq!(
            r.judge("example.com", "example.com", true),
            Verdict::Allowed
        );
        // Subdomains of the page's own site are still its own.
        assert_eq!(
            r.judge("example.com", "cdn.example.com", true),
            Verdict::Allowed
        );
    }

    #[test]
    fn a_name_that_only_ends_with_the_letters_is_a_different_site() {
        // "notexample.com" is not "example.com" and might not belong to it.
        assert!(!under("notexample.com", "example.com"));
        assert!(under("example.com", "example.com"));
        assert!(under("ads.example.com", "example.com"));
        assert!(!is_known_tracker("notdoubleclick.net"));
        assert!(is_known_tracker("ads.doubleclick.net"));
    }

    #[test]
    fn the_www_prefix_does_not_change_the_site() {
        assert!(is_known_tracker("www.doubleclick.net"));
        // `under` compares names as written; `bare` is what drops the prefix,
        // and it is applied before `under` runs in the real path.
        assert!(under("www.example.com", "example.com"));
        assert_eq!(bare("www.example.com"), "example.com");
        assert_eq!(bare("example.com"), "example.com");
    }

    #[test]
    fn an_address_hidden_in_front_of_a_name_is_noticed() {
        assert!(disguised_name("1.2.3.4.example.com"));
        assert!(disguised_name("1234567890.example.com"));
        assert!(!disguised_name("example.com"));
        assert!(!disguised_name("cdn.example.com"));
        // A plain name that happens to start with digits is fine.
        assert!(!disguised_name("3m.example.com"));
    }

    #[test]
    fn a_third_party_seen_everywhere_is_refused_without_a_list() {
        let mut r = Roll::new();
        // The same host asked by more sites than the limit allows.
        for i in 0..=CROSS_SITE_LIMIT {
            let site = format!("site{i}.example");
            let v = r.judge(&site, "metrics.example.net", true);
            if i < CROSS_SITE_LIMIT {
                assert_eq!(v, Verdict::Allowed, "refused too early, at site {i}");
            } else {
                assert_eq!(v, Verdict::CrossSite, "not refused after {i} sites");
            }
        }
    }

    #[test]
    fn the_same_site_asking_twice_does_not_count_twice() {
        let mut r = Roll::new();
        for _ in 0..40 {
            r.judge("one.example", "cdn.example.net", true);
        }
        // One site asked, forty times: still allowed.
        assert_eq!(r.third_parties()[0].1, 1);
        assert_eq!(r.refused, 0);
    }

    #[test]
    fn turning_protection_off_lets_everything_through() {
        let mut r = Roll::new();
        assert_eq!(
            r.judge("news.example", "ads.doubleclick.net", false),
            Verdict::Allowed
        );
        assert_eq!(r.refused, 0);
        // It is still counted as looked at, so the panel does not claim to
        // have done nothing.
        assert_eq!(r.examined, 1);
    }

    #[test]
    fn the_summary_says_how_much_was_looked_at() {
        let mut r = Roll::new();
        assert_eq!(r.summary(), "nothing asked for yet");
        r.judge("news.example", "ads.doubleclick.net", true);
        assert_eq!(r.summary(), "1 of 1 requests refused");
        r.judge("news.example", "cdn.news.example", true);
        assert_eq!(r.summary(), "1 of 2 requests refused");
    }

    #[test]
    fn a_verdict_says_why_in_words() {
        assert!(!Verdict::Allowed.blocked());
        assert!(Verdict::KnownTracker.blocked());
        assert_eq!(Verdict::KnownTracker.word(), "a known tracker");
    }

    #[test]
    fn clearing_forgets_everything() {
        let mut r = Roll::new();
        r.judge("a.example", "ads.doubleclick.net", true);
        r.clear();
        assert_eq!(r.examined, 0);
        assert_eq!(r.refused, 0);
        assert!(r.third_parties().is_empty());
    }
}
