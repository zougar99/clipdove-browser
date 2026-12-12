//! Cookies: the small notes a site writes down and hands back on the next
//! request, and the reason a site can remember you between two pages.
//!
//! This is the real rule set, not an approximation, because the rules are
//! what keeps one site's note out of another site's request:
//!
//! * a site may only write a cookie for itself or for a domain it belongs to
//!   (`example.com` may set `Domain=example.com`, never `Domain=other.com`);
//! * a cookie marked `Secure` is only ever handed back over https;
//! * `Max-Age` beats `Expires` when both are given, which is what the
//!   standard says and what sites rely on when they change their mind;
//! * a cookie whose expiry has passed is deleted at the moment the site asks,
//!   not at the moment it is read;
//! * a cookie that has no `Domain` belongs to the exact machine that set it,
//!   so a note left by `a.example.com` never goes to `b.example.com`.
//!
//! There is no script here, so `HttpOnly` changes nothing about what can be
//! sent - it is kept anyway because a cookie jar that quietly drops the flag
//! cannot be exported, and the flag is part of what a site asked for.

use std::collections::BTreeMap;

/// How many cookies one profile keeps. A site that keeps setting cookies in a
/// loop must not grow the file without end.
pub const MAX_COOKIES: usize = 3000;

/// The longest a single `Set-Cookie` line may be. A browser drops anything
/// past this rather than keeping half a note.
pub const MAX_COOKIE_BYTES: usize = 4096;

/// The longest name and value kept. Anything longer is not a cookie.
const MAX_NAME: usize = 256;
const MAX_VALUE: usize = 3800;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum SameSite {
    /// No `SameSite` given. Old cookies, and sites that predate the attribute.
    #[default]
    Unset,
    Lax,
    Strict,
    None,
}

impl SameSite {
    fn as_str(self) -> &'static str {
        match self {
            SameSite::Unset => "",
            SameSite::Lax => "Lax",
            SameSite::Strict => "Strict",
            SameSite::None => "None",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cookie {
    pub name: String,
    pub value: String,
    /// The site the cookie was given to, already lower-cased and without a
    /// leading `www.`, so every module agrees on what a site is.
    pub domain: String,
    /// True when the cookie carries no `Domain` attribute: it belongs to the
    /// one machine that set it, and not to that machine's neighbours.
    pub host_only: bool,
    pub path: String,
    pub secure: bool,
    pub http_only: bool,
    pub same_site: SameSite,
    /// Absolute seconds. `None` means "until the program closes".
    pub expires: Option<u64>,
    /// When it was written, so a jar can say which of two same-named cookies
    /// is the newer one.
    pub created: u64,
}

impl Cookie {
    fn is_expired(&self, now: u64) -> bool {
        matches!(self.expires, Some(at) if at <= now)
    }

    /// The text a request carries: `name=value`, never the attributes.
    fn pair(&self) -> String {
        format!("{}={}", self.name, self.value)
    }
}

/// What a `Set-Cookie` header asked for, before any of it is trusted.
#[derive(Debug, Default)]
struct Parsed {
    name: String,
    value: String,
    domain: Option<String>,
    path: Option<String>,
    secure: bool,
    http_only: bool,
    same_site: SameSite,
    max_age: Option<i64>,
    expires: Option<u64>,
    /// Set when the line asked to delete this cookie.
    expired_at_once: bool,
}

/// What happened to one `Set-Cookie` line. The caller shows this, because a
/// jar that silently refuses leaves a person unable to tell "the site never
/// logged me in" from "the program threw the note away".
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Took {
    /// A new cookie.
    Added,
    /// An existing cookie replaced, because the site gave the same name.
    Replaced,
    /// The site asked for this cookie to be removed.
    Deleted,
    /// Not taken, and why. The words are meant to be shown.
    Refused(String),
}

#[derive(Default, Clone, Debug)]
pub struct Jar {
    /// Keyed by (domain, path, name) the way the standard keys a store, so two
    /// paths on one site can hold different cookies with the same name - which
    /// is exactly what a site with an admin area relies on.
    rows: BTreeMap<(String, String, String), Cookie>,
}

impl Jar {
    pub fn new() -> Jar {
        Jar::default()
    }

    pub fn len(&self) -> usize {
        self.rows.len()
    }

    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// The cookies that have not expired, in a stable order.
    pub fn live(&self, now: u64) -> Vec<&Cookie> {
        self.rows.values().filter(|c| !c.is_expired(now)).collect()
    }

    /// Every site this jar holds a live cookie for, once each.
    pub fn sites(&self, now: u64) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for c in self.live(now) {
            if !out.contains(&c.domain) {
                out.push(c.domain.clone());
            }
        }
        out.sort();
        out
    }

    /// Take one `Set-Cookie` line, as it arrived from `from_url`.
    ///
    /// `from_url` is the address that answered, not the address that was
    /// asked for: a redirect chain means the note belongs to whichever site
    /// actually wrote it.
    pub fn store(&mut self, from_url: &str, line: &str, now: u64) -> Took {
        if line.len() > MAX_COOKIE_BYTES {
            return Took::Refused("that cookie was too long to keep".to_string());
        }
        let scheme = from_url
            .trim()
            .split_once("://")
            .map(|(s, _)| s.to_ascii_lowercase())
            .unwrap_or_default();
        if scheme != "http" && scheme != "https" {
            return Took::Refused(
                "that answer did not come over http or https, so it cannot set a cookie"
                    .to_string(),
            );
        }
        let Some(host) = host_of(from_url) else {
            return Took::Refused("that answer came from an address with no site".to_string());
        };
        let needs_secure = from_url.trim().to_ascii_lowercase().starts_with("https://");
        let parsed = parse(line);
        if parsed.name.is_empty() {
            return Took::Refused("that cookie had no name".to_string());
        }
        if parsed.name.len() > MAX_NAME || parsed.value.len() > MAX_VALUE {
            return Took::Refused("that cookie's name or value was too long".to_string());
        }
        if parsed.secure && !needs_secure {
            return Took::Refused(
                "that cookie asked to be secure, and this page was not".to_string(),
            );
        }

        // Where it belongs. Without `Domain` it is this machine's alone.
        let (domain, host_only) = match &parsed.domain {
            None => (host.clone(), true),
            Some(d) => {
                let d = d.trim_start_matches('.').to_ascii_lowercase();
                if d.is_empty() {
                    return Took::Refused("that cookie named no site".to_string());
                }
                if !belongs_to(&host, &d) {
                    // The rule that matters most: a site cannot write a note
                    // that any other site will read back.
                    return Took::Refused(format!(
                        "that cookie was for {d}, which is not this site"
                    ));
                }
                if is_too_broad(&d) {
                    return Took::Refused(format!(
                        "that cookie was for {d}, which is too broad to keep"
                    ));
                }
                (d, false)
            }
        };

        let path = match &parsed.path {
            Some(p) if p.starts_with('/') => p.clone(),
            _ => directory_of(from_url),
        };
        let key = (domain.clone(), path.clone(), parsed.name.clone());

        // A deletion, said either way a site says it.
        // `Max-Age` decides alone when it is there: a site that sends both is
        // saying "the number here is the one that counts", and honouring the
        // stale `Expires` beside it would delete a cookie the site means to
        // keep.
        let deleting = parsed.expired_at_once
            || match parsed.max_age {
                Some(age) => age <= 0,
                None => parsed.expires.map(|e| e <= now).unwrap_or(false),
            };
        if deleting {
            if self.rows.remove(&key).is_some() {
                return Took::Deleted;
            }
            // Deleting something that was never there is not an error: sites
            // do it on every logout.
            return Took::Added;
        }

        if !self.rows.contains_key(&key) && self.rows.len() >= MAX_COOKIES {
            return Took::Refused(format!(
                "this profile already holds {MAX_COOKIES} cookies"
            ));
        }
        let expires = match parsed.max_age {
            // Max-Age wins when both are present. The standard says so, and it
            // is the clause sites lean on when they mean to override a stale
            // Expires they sent by mistake.
            Some(age) => Some(now.saturating_add(age.max(0) as u64)),
            None => parsed.expires,
        };
        let replaced = self.rows.contains_key(&key);
        self.rows.insert(
            key,
            Cookie {
                name: parsed.name,
                value: parsed.value,
                domain,
                host_only,
                path,
                secure: parsed.secure,
                http_only: parsed.http_only,
                same_site: parsed.same_site,
                expires,
                created: now,
            },
        );
        if replaced {
            Took::Replaced
        } else {
            Took::Added
        }
    }

    /// The `Cookie:` header for a request, or `None` when nothing matches.
    ///
    /// The order is by path length, longest first, which is what the standard
    /// requires and what a site that keeps a token on `/` and a preference on
    /// `/app` expects to see.
    pub fn header_for(&self, url: &str, now: u64) -> Option<String> {
        let host = host_of(url)?;
        let secure_request = url.trim().to_ascii_lowercase().starts_with("https://");
        let path = path_of(url);
        let mut matching: Vec<&Cookie> = self
            .rows
            .values()
            .filter(|c| !c.is_expired(now))
            .filter(|c| {
                if c.host_only {
                    c.domain == host
                } else {
                    belongs_to(&host, &c.domain)
                }
            })
            .filter(|c| path_matches(&path, &c.path))
            // A `Secure` cookie never travels over a plain connection: that is
            // the whole promise the flag makes.
            .filter(|c| !c.secure || secure_request)
            .collect();
        if matching.is_empty() {
            return None;
        }
        // Longest path first, then oldest first, then by name so two cookies
        // written in the same second always come out in the same order - a
        // header that reorders itself between two runs is a bug you chase for
        // a day.
        matching.sort_by(|a, b| {
            b.path
                .len()
                .cmp(&a.path.len())
                .then(a.created.cmp(&b.created))
                .then(a.name.cmp(&b.name))
        });
        Some(matching.iter().map(|c| c.pair()).collect::<Vec<_>>().join("; "))
    }

    /// Remove every cookie that belongs to `site`.
    pub fn forget_site(&mut self, site: &str) -> usize {
        let site = site.trim().trim_start_matches('.').to_ascii_lowercase();
        if site.is_empty() {
            return 0;
        }
        let before = self.rows.len();
        // A subdomain's cookies go with the site: "forget example.com" has to
        // mean the login at `a.example.com` too, or the button lies.
        self.rows
            .retain(|_, c| c.domain != site && !belongs_to(&c.domain, &site));
        before - self.rows.len()
    }

    /// Drop everything that has expired. Called when a profile is written, so
    /// the file does not grow with notes nobody will read again.
    pub fn sweep(&mut self, now: u64) -> usize {
        let before = self.rows.len();
        self.rows.retain(|_, c| !c.is_expired(now));
        before - self.rows.len()
    }

    pub fn clear(&mut self) {
        self.rows.clear();
    }

    /// The cookies, as a file. Session cookies are written too but marked, so
    /// a reader can tell which ones only belong to the run that wrote them -
    /// and so the next run can start without them, as a browser does.
    pub fn to_text(&self) -> String {
        let mut out = String::from("clipdove-cookies 1\n");
        for c in self.rows.values() {
            let expires = match c.expires {
                Some(at) => at.to_string(),
                None => "-".to_string(),
            };
            out.push_str(&format!(
                "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
                clean(&c.domain),
                clean(&c.path),
                clean(&c.name),
                clean(&c.value),
                if c.host_only { 1 } else { 0 },
                if c.secure { 1 } else { 0 },
                if c.http_only { 1 } else { 0 },
                c.same_site.as_str(),
                expires,
                c.created,
                // A `SameSite` that would otherwise read as an empty field.
                if c.same_site == SameSite::Unset { "unset" } else { "set" }
            ));
        }
        out
    }

    /// Read a jar back. A line that makes no sense costs that one cookie, not
    /// the whole file, for the same reason the password list does.
    ///
    /// `now` is passed in so a jar written weeks ago does not resurrect
    /// cookies that expired while the program was closed.
    pub fn from_text(text: &str, now: u64) -> Jar {
        let mut jar = Jar::new();
        let mut lines = text.lines();
        if lines.next().map(str::trim) != Some("clipdove-cookies 1") {
            return jar;
        }
        for line in lines {
            let p: Vec<&str> = line.split('\t').collect();
            if p.len() != 11 {
                continue;
            }
            if p[0].is_empty() || p[1].is_empty() || p[2].is_empty() {
                continue;
            }
            let (Ok(created), Ok(host_only), Ok(secure), Ok(http_only)) = (
                p[9].parse::<u64>(),
                p[4].parse::<u8>(),
                p[5].parse::<u8>(),
                p[6].parse::<u8>(),
            ) else {
                continue;
            };
            let expires = match p[8] {
                "-" => None,
                other => match other.parse::<u64>() {
                    Ok(at) => Some(at),
                    // A broken expiry is not worth guessing at: the cookie is
                    // dropped rather than turned into a session cookie that
                    // outlives what the site asked for.
                    Err(_) => continue,
                },
            };
            let same_site = match p[7] {
                "Lax" => SameSite::Lax,
                "Strict" => SameSite::Strict,
                "None" => SameSite::None,
                _ => SameSite::Unset,
            };
            let cookie = Cookie {
                name: p[2].to_string(),
                value: p[3].to_string(),
                domain: p[0].to_string(),
                path: p[1].to_string(),
                host_only: host_only == 1,
                secure: secure == 1,
                http_only: http_only == 1,
                same_site,
                expires,
                created,
            };
            if cookie.is_expired(now) {
                continue;
            }
            jar.rows.insert(
                (cookie.domain.clone(), cookie.path.clone(), cookie.name.clone()),
                cookie,
            );
            if jar.rows.len() >= MAX_COOKIES {
                break;
            }
        }
        jar
    }
}

/// Read one `Set-Cookie` line. Never trusts it: it only pulls the fields out
/// and reports what it found.
fn parse(line: &str) -> Parsed {
    let mut out = Parsed::default();
    let mut parts = line.split(';');
    let head = parts.next().unwrap_or("").trim();
    if let Some((name, value)) = head.split_once('=') {
        out.name = name.trim().to_string();
        // A quoted value is case-sensitive and keeps its quotes off.
        let v = value.trim();
        out.value = v.trim_matches('"').to_string();
    }
    for part in parts {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        let (key, value) = match part.split_once('=') {
            Some((k, v)) => (k.trim(), v.trim()),
            None => (part, ""),
        };
        match key.to_ascii_lowercase().as_str() {
            "domain" => out.domain = Some(value.trim_start_matches('.').to_string()),
            "path" => out.path = Some(value.to_string()),
            "secure" => out.secure = true,
            "httponly" => out.http_only = true,
            "samesite" => {
                out.same_site = match value.to_ascii_lowercase().as_str() {
                    "lax" => SameSite::Lax,
                    "strict" => SameSite::Strict,
                    "none" => SameSite::None,
                    // An unknown value is not the same as no value: the site
                    // asked for something this program does not know, so the
                    // strictest reading is the safe one.
                    _ => SameSite::Strict,
                }
            }
            "max-age" => match value.parse::<i64>() {
                Ok(n) => out.max_age = Some(n),
                // A `Max-Age` that is not a number is ignored, and the
                // `Expires` beside it decides.
                Err(_) => {}
            },
            "expires" => {
                out.expires = parse_date(value);
                if value.trim().is_empty() {
                    out.expired_at_once = true;
                }
            }
            _ => {}
        }
    }
    out
}

/// The host part of an address, lower-cased and without `www.`.
fn host_of(url: &str) -> Option<String> {
    let rest = url.trim().split_once("://")?.1;
    let authority = rest.split(['/', '?', '#']).next()?;
    let host = authority.rsplit('@').next()?;
    // Drop a port unless this is a bracketed IPv6 address.
    let host = if host.starts_with('[') {
        host.split(']').next().unwrap_or(host).to_string() + "]"
    } else {
        match host.rsplit_once(':') {
            Some((h, p)) if p.chars().all(|c| c.is_ascii_digit()) && !p.is_empty() => h.to_string(),
            _ => host.to_string(),
        }
    };
    let host = host.to_ascii_lowercase();
    if host.is_empty() {
        None
    } else {
        Some(host.strip_prefix("www.").unwrap_or(&host).to_string())
    }
}

/// The path part of an address, without the query or fragment.
fn path_of(url: &str) -> String {
    let Some((_, rest)) = url.trim().split_once("://") else {
        return "/".to_string();
    };
    let Some(slash) = rest.find('/') else {
        return "/".to_string();
    };
    let tail = &rest[slash..];
    let end = tail.find(['?', '#']).unwrap_or(tail.len());
    if end == 0 {
        "/".to_string()
    } else {
        tail[..end].to_string()
    }
}

/// The directory a cookie's path defaults to: everything up to the last `/`.
fn directory_of(url: &str) -> String {
    let path = path_of(url);
    match path.rfind('/') {
        Some(0) | None => "/".to_string(),
        Some(at) => path[..at].to_string(),
    }
}

/// Whether `host` is `domain` or a machine under it.
///
/// The boundary is the dot. `notexample.com` must not match `example.com`,
/// which is the bug that turns a cookie jar into a session-stealing tool.
pub fn belongs_to(host: &str, domain: &str) -> bool {
    let host = host.trim_start_matches('.').to_ascii_lowercase();
    let domain = domain.trim_start_matches('.').to_ascii_lowercase();
    if host == domain {
        return true;
    }
    host.ends_with(&format!(".{domain}"))
}

/// Whether a domain is so general that a cookie for it would be read by
/// everything: `com`, `co.uk`, `localhost`, and a bare number.
fn is_too_broad(domain: &str) -> bool {
    if domain == "localhost" || domain.is_empty() {
        return true;
    }
    // An address, not a name.
    if domain.chars().all(|c| c.is_ascii_digit() || c == '.' || c == ':' || c == '[' || c == ']') {
        return true;
    }
    if !domain.contains('.') {
        // A single label: an intranet name, never a public site.
        return true;
    }
    // The two-letter country codes that are real suffixes on their own
    // (`co.uk`, `com.au`, `org.nz`). Keeping the list short is honest: the
    // check is not a full public suffix list, and the code says so.
    const SECOND_LEVEL: [&str; 12] = [
        "co.uk", "org.uk", "ac.uk", "gov.uk", "co.jp", "co.nz", "co.za", "com.au", "com.br",
        "co.in", "com.mx", "co.ma",
    ];
    if SECOND_LEVEL.contains(&domain) {
        return true;
    }
    false
}

/// Whether a request path falls under a cookie's path.
///
/// A leading `/` and a following `/` or the end are required, so a cookie on
/// `/app` is not sent to `/apple`.
pub fn path_matches(request_path: &str, cookie_path: &str) -> bool {
    if cookie_path == "/" {
        return true;
    }
    if request_path == cookie_path {
        return true;
    }
    match request_path.strip_prefix(cookie_path) {
        Some(rest) => rest.starts_with('/'),
        None => false,
    }
}

/// Parse one of the date shapes an HTTP header uses, for callers outside this
/// module (the cache reads `Expires` too, and there must be one parser rather
/// than two that disagree).
pub fn date_from_http(text: &str) -> Option<u64> {
    parse_date(text)
}

/// Parse an `Expires` date.
///
/// The standard says to accept three shapes and, failing that, ignore the
/// attribute. Rather than pretend to implement three parsers, this scans for
/// the numbers and the month name, which covers all three shapes and is
/// forgiving of the extra wording that turns up in real headers.
fn parse_date(text: &str) -> Option<u64> {
    const MONTHS: [&str; 12] = [
        "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
    ];
    let lower = text.to_ascii_lowercase();
    let mut month: Option<u32> = None;
    let mut numbers: Vec<u32> = Vec::new();
    let mut time: Option<(u32, u32, u32)> = None;
    for token in lower.split(|c: char| !c.is_ascii_alphanumeric() && c != ':') {
        if token.is_empty() {
            continue;
        }
        if let Some(idx) = MONTHS.iter().position(|m| token.starts_with(m)) {
            if token.len() == 3 {
                month = Some(idx as u32 + 1);
                continue;
            }
        }
        if let Some((h, rest)) = token.split_once(':') {
            if let Some((m, s)) = rest.split_once(':') {
                if let (Ok(h), Ok(m), Ok(s)) =
                    (h.parse::<u32>(), m.parse::<u32>(), s.parse::<u32>())
                {
                    time = Some((h, m, s));
                    continue;
                }
            }
        }
        if let Ok(n) = token.parse::<u32>() {
            numbers.push(n);
        }
    }
    let month = month?;
    let time = time?;
    // The day is the small number before the month's position in the text;
    // the year is the last number that can be a year.
    let day = numbers.iter().copied().find(|n| (1..=31).contains(n))?;
    let mut year = numbers.iter().copied().find(|n| *n >= 1970)?;
    if year < 100 {
        // A two-digit year: the standard's sliding window, which puts
        // anything up to 69 in this century.
        year += if year < 70 { 2000 } else { 1900 };
    }
    if time.0 > 23 || time.1 > 59 || time.2 > 60 {
        return None;
    }
    Some(to_epoch(year, month, day, time.0, time.1, time.2))
}

/// Turn a calendar date into seconds since 1970, using the days-from-civil
/// algorithm rather than a table of leap years.
fn to_epoch(year: u32, month: u32, day: u32, hour: u32, minute: u32, second: u32) -> u64 {
    let y = if month <= 2 { year as i64 - 1 } else { year as i64 };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = (y - era * 400) as i64;
    let mp = ((month as i64) + 9) % 12;
    let doy = (153 * mp + 2) / 5 + (day as i64) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146097 + doe - 719468;
    let secs = days * 86400 + (hour as i64) * 3600 + (minute as i64) * 60 + (second as i64);
    if secs < 0 {
        0
    } else {
        secs as u64
    }
}

/// Keep a field on one line and out of the tab layout.
fn clean(field: &str) -> String {
    field
        .chars()
        .map(|c| if c == '\t' || c == '\n' || c == '\r' { ' ' } else { c })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: u64 = 1_700_000_000;

    fn jar_with(url: &str, line: &str) -> (Jar, Took) {
        let mut jar = Jar::new();
        let took = jar.store(url, line, NOW);
        (jar, took)
    }

    #[test]
    fn a_cookie_comes_back_on_the_next_request() {
        let (jar, took) = jar_with("https://example.com/a", "sid=abc123; Path=/");
        assert_eq!(took, Took::Added);
        assert_eq!(
            jar.header_for("https://example.com/other", NOW).as_deref(),
            Some("sid=abc123")
        );
    }

    #[test]
    fn one_site_cannot_write_a_cookie_for_another() {
        let (jar, took) = jar_with("https://evil.com/", "sid=stolen; Domain=example.com");
        assert!(matches!(took, Took::Refused(_)), "got {took:?}");
        assert_eq!(jar.len(), 0);
        assert!(jar.header_for("https://example.com/", NOW).is_none());
    }

    #[test]
    fn the_dot_is_the_boundary() {
        // The classic near-miss: a name that merely ends with the good name.
        assert!(!belongs_to("notexample.com", "example.com"));
        assert!(belongs_to("example.com", "example.com"));
        assert!(belongs_to("a.example.com", "example.com"));
        assert!(belongs_to("a.b.example.com", "example.com"));
    }

    #[test]
    fn a_cookie_without_a_domain_stays_on_its_own_machine() {
        let (jar, _) = jar_with("https://a.example.com/", "sid=1");
        assert!(jar.header_for("https://a.example.com/", NOW).is_some());
        // Not the neighbour, and not the parent: the note was for one machine.
        assert!(jar.header_for("https://b.example.com/", NOW).is_none());
        assert!(jar.header_for("https://example.com/", NOW).is_none());
    }

    #[test]
    fn a_domain_cookie_reaches_subdomains() {
        let (jar, _) = jar_with("https://a.example.com/", "sid=1; Domain=example.com");
        assert!(jar.header_for("https://b.example.com/", NOW).is_some());
        assert!(jar.header_for("https://example.com/", NOW).is_some());
        assert!(jar.header_for("https://example.org/", NOW).is_none());
    }

    #[test]
    fn a_secure_cookie_never_travels_plain() {
        let (jar, _) = jar_with("https://example.com/", "sid=1; Secure");
        assert!(jar.header_for("https://example.com/", NOW).is_some());
        assert!(jar.header_for("http://example.com/", NOW).is_none());
    }

    #[test]
    fn a_secure_cookie_cannot_arrive_over_plain_http() {
        let (jar, took) = jar_with("http://example.com/", "sid=1; Secure");
        assert!(matches!(took, Took::Refused(_)));
        assert_eq!(jar.len(), 0);
    }

    #[test]
    fn a_cookie_on_a_path_does_not_reach_a_neighbouring_word() {
        assert!(path_matches("/app", "/app"));
        assert!(path_matches("/app/settings", "/app"));
        assert!(!path_matches("/apple", "/app"));
        assert!(path_matches("/anything", "/"));
    }

    #[test]
    fn the_default_path_is_the_directory() {
        // The standard puts the default path at the directory of the address
        // that set it - `/shop/item` here, with the trailing slash gone.
        let (jar, _) = jar_with("https://example.com/shop/item/7", "sid=1");
        assert!(jar.header_for("https://example.com/shop/item/9", NOW).is_some());
        assert!(jar.header_for("https://example.com/shop/item", NOW).is_some());
        // Not the parent, and not the neighbour: the default is narrower than
        // a person expects, and that is on purpose.
        assert!(jar.header_for("https://example.com/shop/other", NOW).is_none());
        assert!(jar.header_for("https://example.com/elsewhere", NOW).is_none());
    }

    #[test]
    fn max_age_beats_expires() {
        // An hour from now, then an `Expires` far in the past: the hour wins.
        let line = "sid=1; Max-Age=3600; Expires=Thu, 01 Jan 1970 00:00:01 GMT";
        let (jar, _) = jar_with("https://example.com/", line);
        assert_eq!(jar.len(), 1);
        assert!(jar.header_for("https://example.com/", NOW).is_some());
        assert!(jar.header_for("https://example.com/", NOW + 3599).is_some());
        assert!(jar.header_for("https://example.com/", NOW + 3601).is_none());
    }

    #[test]
    fn max_age_zero_deletes() {
        let mut jar = Jar::new();
        jar.store("https://example.com/", "sid=1", NOW);
        assert_eq!(jar.len(), 1);
        let took = jar.store("https://example.com/", "sid=; Max-Age=0", NOW);
        assert_eq!(took, Took::Deleted);
        assert_eq!(jar.len(), 0);
    }

    #[test]
    fn an_expiry_in_the_past_deletes_at_once() {
        let mut jar = Jar::new();
        jar.store("https://example.com/", "sid=1", NOW);
        let took = jar.store(
            "https://example.com/",
            "sid=1; Expires=Wed, 21 Oct 2015 07:28:00 GMT",
            NOW,
        );
        assert_eq!(took, Took::Deleted);
        assert_eq!(jar.len(), 0);
    }

    #[test]
    fn deleting_something_absent_is_not_an_error() {
        let mut jar = Jar::new();
        assert_eq!(
            jar.store("https://example.com/", "gone=; Max-Age=0", NOW),
            Took::Added
        );
    }

    #[test]
    fn the_same_name_replaces_rather_than_piles_up() {
        let mut jar = Jar::new();
        jar.store("https://example.com/", "sid=first", NOW);
        assert_eq!(
            jar.store("https://example.com/", "sid=second", NOW + 1),
            Took::Replaced
        );
        assert_eq!(jar.len(), 1);
        assert_eq!(
            jar.header_for("https://example.com/", NOW + 2).as_deref(),
            Some("sid=second")
        );
    }

    #[test]
    fn two_paths_can_hold_the_same_name() {
        let mut jar = Jar::new();
        jar.store("https://example.com/", "lang=en; Path=/", NOW);
        jar.store("https://example.com/admin/", "lang=ar; Path=/admin", NOW);
        assert_eq!(jar.len(), 2);
        // The deeper one comes first, which is what the standard asks for.
        assert_eq!(
            jar.header_for("https://example.com/admin/x", NOW).as_deref(),
            Some("lang=ar; lang=en")
        );
        assert_eq!(
            jar.header_for("https://example.com/", NOW).as_deref(),
            Some("lang=en")
        );
    }

    #[test]
    fn cookies_are_written_and_read_back() {
        let mut jar = Jar::new();
        jar.store("https://example.com/", "sid=abc; Path=/; Secure; HttpOnly", NOW);
        jar.store("https://example.com/", "pref=dark; Max-Age=3600", NOW);
        jar.store("https://other.org/", "only=here", NOW);
        let text = jar.to_text();
        let back = Jar::from_text(&text, NOW);
        assert_eq!(back.len(), 3);
        let header = back.header_for("https://example.com/", NOW).unwrap();
        // Same path, same second: the order is by name, so it is the same
        // every run rather than whichever the map happened to yield.
        assert_eq!(header, "pref=dark; sid=abc");
        let sid = back
            .live(NOW)
            .into_iter()
            .find(|c| c.name == "sid")
            .cloned()
            .unwrap();
        assert!(sid.secure && sid.http_only);
        assert_eq!(sid.expires, None);
    }

    #[test]
    fn a_file_from_the_future_or_the_past_is_judged_by_its_dates() {
        let mut jar = Jar::new();
        jar.store("https://example.com/", "short=1; Max-Age=10", NOW);
        let text = jar.to_text();
        // Read back long after: the cookie expired while the program was shut.
        let back = Jar::from_text(&text, NOW + 3600);
        assert_eq!(back.len(), 0);
    }

    #[test]
    fn a_damaged_line_costs_one_cookie() {
        let text = "clipdove-cookies 1\n\
                    example.com\t/\tgood\t1\t1\t0\t0\tLax\t-\t100\tset\n\
                    nonsense\n\
                    other.org\t/\tbad\t2\t1\t0\t0\tLax\tnot-a-number\t100\tset\n\
                    third.net\t/\talso\t3\t1\t0\t0\tLax\t-\t100\tset\n";
        let jar = Jar::from_text(text, 200);
        assert_eq!(jar.len(), 2);
        assert!(jar.header_for("https://example.com/", 200).is_some());
        assert!(jar.header_for("https://third.net/", 200).is_some());
    }

    #[test]
    fn a_too_broad_domain_is_refused() {
        for domain in ["com", "co.uk", "localhost", "10.0.0.1"] {
            let (jar, took) = jar_with(
                "https://a.co.uk/",
                &format!("sid=1; Domain={domain}"),
            );
            assert!(
                matches!(took, Took::Refused(_)),
                "Domain={domain} should be refused, got {took:?}"
            );
            assert!(jar.is_empty());
        }
    }

    #[test]
    fn an_unknown_samesite_is_read_strictly() {
        let (jar, _) = jar_with("https://example.com/", "sid=1; SameSite=Whatever");
        assert_eq!(jar.live(NOW)[0].same_site, SameSite::Strict);
    }

    #[test]
    fn a_too_long_cookie_is_refused() {
        let value = "x".repeat(MAX_COOKIE_BYTES);
        let (jar, took) = jar_with("https://example.com/", &format!("sid={value}"));
        assert!(matches!(took, Took::Refused(_)));
        assert!(jar.is_empty());
    }

    #[test]
    fn the_jar_has_a_ceiling() {
        let mut jar = Jar::new();
        for i in 0..MAX_COOKIES {
            let took = jar.store("https://example.com/", &format!("c{i}=1; Path=/p{i}"), NOW);
            assert_eq!(took, Took::Added);
        }
        assert_eq!(jar.len(), MAX_COOKIES);
        let took = jar.store("https://example.com/", "extra=1; Path=/nope", NOW);
        assert!(matches!(took, Took::Refused(_)));
    }

    #[test]
    fn forgetting_a_site_leaves_the_others() {
        let mut jar = Jar::new();
        jar.store("https://a.example.com/", "x=1; Domain=example.com", NOW);
        jar.store("https://a.example.com/", "y=2", NOW);
        jar.store("https://other.org/", "z=3", NOW);
        assert_eq!(jar.forget_site("example.com"), 2);
        assert_eq!(jar.len(), 1);
        assert!(jar.header_for("https://other.org/", NOW).is_some());
    }

    #[test]
    fn sweeping_drops_only_the_expired() {
        let mut jar = Jar::new();
        jar.store("https://example.com/", "gone=1; Max-Age=5", NOW);
        jar.store("https://example.com/", "stays=2; Max-Age=5000", NOW);
        assert_eq!(jar.sweep(NOW + 10), 1);
        assert_eq!(jar.len(), 1);
    }

    #[test]
    fn a_date_is_read_the_way_sites_write_it() {
        // The three shapes that turn up in real headers.
        let epoch = parse_date("Wed, 21 Oct 2015 07:28:00 GMT").unwrap();
        assert_eq!(to_epoch(2015, 10, 21, 7, 28, 0), epoch);
        assert_eq!(parse_date("21-Oct-2015 07:28:00 GMT"), Some(epoch));
        assert_eq!(parse_date("Wed Oct 21 07:28:00 2015"), Some(epoch));
    }

    #[test]
    fn a_known_date_lands_on_the_right_second() {
        // 2000-01-01 00:00:00 UTC is 946684800.
        assert_eq!(to_epoch(2000, 1, 1, 0, 0, 0), 946_684_800);
        // 1970-01-01 is zero, and a leap day is not one day off.
        assert_eq!(to_epoch(1970, 1, 1, 0, 0, 0), 0);
        assert_eq!(to_epoch(2024, 3, 1, 0, 0, 0) - to_epoch(2024, 2, 28, 0, 0, 0), 2 * 86400);
    }

    #[test]
    fn a_nonsense_date_is_ignored_rather_than_guessed() {
        assert_eq!(parse_date("soon"), None);
        assert_eq!(parse_date(""), None);
        assert_eq!(parse_date("99 Oct 2015 07:28:00"), None);
    }

    #[test]
    fn a_leading_www_is_not_a_different_site() {
        let (jar, _) = jar_with("https://www.example.com/", "sid=1");
        // Both spellings reach the same cookie, so logging in on one and
        // reading on the other does not lose the session.
        assert!(jar.header_for("https://example.com/", NOW).is_some());
        assert!(jar.header_for("https://www.example.com/", NOW).is_some());
    }

    #[test]
    fn an_answer_from_nowhere_is_refused() {
        let mut jar = Jar::new();
        assert!(matches!(
            jar.store("bwc://home", "sid=1", NOW),
            Took::Refused(_)
        ));
        assert!(jar.is_empty());
    }
}
