//! A page cache: the answer a site gave last time, kept so going Back - or
//! opening the same page twice - does not cost another round trip.
//!
//! What makes a cache correct is not that it remembers, but that it is willing
//! to forget. The rules here are the ones that matter:
//!
//! * only an answer that said it was complete and still good is kept; a page
//!   with `no-store`, `no-cache`, `private`, or an `Authorization`-guarded
//!   answer is not a page this program has any business keeping;
//! * an answer with no lifetime at all is not kept, rather than kept forever;
//! * `Cache-Control: max-age` beats `Expires`, and an `Age` header is counted
//!   out of the lifetime, because the answer may have been sitting on a proxy
//!   before it reached here;
//! * a `Vary` header means the answer belongs to the headers it was asked
//!   with, so one page cannot be handed out for a different question;
//! * a private window never touches a cache on disk at all.
//!
//! The cache is on disk, one file per entry, in the profile's own folder. That
//! is a deliberate choice: a page cache in memory only would be emptied by
//! each restart, which is exactly when a person notices going Back.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// How many entries the cache will hold before it starts dropping the least
/// recently used.
pub const MAX_ENTRIES: usize = 400;

/// The most one cached page may take. A page bigger than this is not worth
/// keeping: it would be re-downloaded slowly anyway, and it would push out
/// twenty small pages that are.
pub const MAX_ENTRY_BYTES: usize = 1_500_000;

/// The whole cache's budget.
pub const MAX_TOTAL_BYTES: usize = 32 * 1024 * 1024;

/// What a site said about keeping its answer.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Rules {
    /// Seconds the answer stays good, when it said.
    pub max_age: Option<u64>,
    /// The answer must not be kept at all.
    pub no_store: bool,
    /// The answer must be checked with the site before it is used.
    pub no_cache: bool,
    /// The answer was for one person and one request only.
    pub private: bool,
    /// The answer may only be kept by the browser itself, not a proxy. For
    /// this program that is the same as "keep it": there is no proxy.
    pub only_if_cached: bool,
    /// The headers this answer depends on. An empty list means "any request".
    pub vary: Vec<String>,
    /// How long the answer had already been alive when it arrived.
    pub age: u64,
}

impl Rules {
    /// Whether this answer may go in the cache at all.
    pub fn storable(&self) -> bool {
        if self.no_store || self.private || self.no_cache {
            return false;
        }
        // An answer with no lifetime is not kept: "keep it forever because the
        // site said nothing" is how a cache serves a page from last year.
        self.max_age.is_some()
    }

    /// Whether it is still good `elapsed` seconds after it arrived.
    pub fn fresh_for(&self, elapsed: u64) -> bool {
        match self.max_age {
            Some(life) => {
                let already = self.age.min(life);
                elapsed.saturating_add(already) < life
            }
            None => false,
        }
    }
}

/// Read the caching headers of one answer.
///
/// `headers` are the raw `Name: value` lines. Everything is lower-cased before
/// it is matched, because a site is allowed to write `Cache-Control` or
/// `cache-control` and mean the same thing.
pub fn rules_from(headers: &[(String, String)]) -> Rules {
    let mut rules = Rules::default();
    let mut expires: Option<u64> = None;
    let mut has_auth = false;
    for (name, value) in headers {
        let name = name.trim().to_ascii_lowercase();
        let value_trimmed = value.trim();
        match name.as_str() {
            "cache-control" => {
                for part in value_trimmed.split(',') {
                    let part = part.trim();
                    let (key, val) = match part.split_once('=') {
                        Some((k, v)) => (k.trim(), Some(v.trim().trim_matches('"'))),
                        None => (part, None),
                    };
                    match key.to_ascii_lowercase().as_str() {
                        "no-store" => rules.no_store = true,
                        "no-cache" => rules.no_cache = true,
                        "private" => rules.private = true,
                        "only-if-cached" => rules.only_if_cached = true,
                        "max-age" => {
                            rules.max_age = val.and_then(|v| v.parse::<u64>().ok());
                        }
                        _ => {}
                    }
                }
            }
            "expires" => expires = crate::cookies::date_from_http(value_trimmed),
            "date" => {
                // The `Age` calculation needs the moment the answer was
                // written, and `Date` is it.
            }
            "age" => rules.age = value_trimmed.parse::<u64>().unwrap_or(0),
            "vary" => {
                rules.vary = value_trimmed
                    .split(',')
                    .map(|v| v.trim().to_ascii_lowercase())
                    .filter(|v| !v.is_empty())
                    .collect();
            }
            "authorization" => has_auth = true,
            _ => {}
        }
    }
    // An answer to a request that carried a password must not be shared, and
    // this program has one store, so it must not be kept.
    if has_auth {
        rules.private = true;
    }
    // `Cache-Control` wins over `Expires`. Only when the answer gave no
    // lifetime at all does the older header get a say.
    if rules.max_age.is_none() && !rules.no_store && !rules.no_cache {
        if let Some(at) = expires {
            let now = now_secs();
            rules.max_age = Some(at.saturating_sub(now));
        }
    }
    rules
}

fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// One page the cache is holding.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub url: String,
    /// The address after any redirects: going Back has to land on the page
    /// that was actually shown, not the one that pointed at it.
    pub final_url: String,
    pub status: u16,
    pub content_type: String,
    pub charset: Option<String>,
    /// When it was stored, so freshness can be judged later.
    pub stored_at: u64,
    pub rules: Rules,
    pub body: Vec<u8>,
    /// The `Vary` values this answer was asked with, joined for comparison.
    pub varied_on: Vec<(String, String)>,
    /// Used for the least-recently-used order.
    pub last_used: u64,
}

impl Entry {
    /// Whether this answer may still be shown for a request made now.
    pub fn is_fresh(&self, now: u64) -> bool {
        let elapsed = now.saturating_sub(self.stored_at);
        // A clock that went backwards is not a reason to show a page forever.
        if now < self.stored_at {
            return false;
        }
        self.rules.fresh_for(elapsed)
    }

    /// Whether this answer was made for these request headers.
    pub fn matches_headers(&self, headers: &[(String, String)]) -> bool {
        for (name, value) in &self.varied_on {
            let asked = headers
                .iter()
                .find(|(n, _)| n.eq_ignore_ascii_case(name))
                .map(|(_, v)| v.as_str())
                .unwrap_or("");
            if asked != value {
                return false;
            }
        }
        true
    }

    fn bytes(&self) -> usize {
        self.body.len() + self.url.len() + self.final_url.len() + 200
    }
}

/// The cache itself.
#[derive(Default, Clone, Debug)]
pub struct Cache {
    entries: BTreeMap<String, Entry>,
    /// Whether this cache is allowed to reach the disk. A private window's
    /// cache is not, which is exactly how it keeps nothing.
    dir: Option<PathBuf>,
}

impl Cache {
    /// A cache in memory only: a private window's.
    pub fn in_memory() -> Cache {
        Cache { entries: BTreeMap::new(), dir: None }
    }

    /// A cache that reads and writes the given folder.
    pub fn on_disk(dir: PathBuf) -> Cache {
        let mut cache = Cache { entries: BTreeMap::new(), dir: Some(dir) };
        cache.load();
        cache
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn total_bytes(&self) -> usize {
        self.entries.values().map(|e| e.bytes()).sum()
    }

    /// An answer that may be shown without asking the site again.
    pub fn get(&self, url: &str, headers: &[(String, String)], now: u64) -> Option<&Entry> {
        let entry = self.entries.get(url)?;
        if !entry.is_fresh(now) || !entry.matches_headers(headers) {
            return None;
        }
        Some(entry)
    }

    /// An answer that is here but no longer good: useful to know, because a
    /// page that could be re-checked is not the same as one never seen.
    pub fn stale(&self, url: &str) -> Option<&Entry> {
        self.entries.get(url)
    }

    /// Keep an answer, if its own headers allow it.
    ///
    /// Returns whether it was kept, so the caller can say so rather than
    /// guess.
    pub fn put(
        &mut self,
        url: &str,
        final_url: &str,
        status: u16,
        content_type: &str,
        charset: Option<&str>,
        headers: Vec<(String, String)>,
        body: &[u8],
        now: u64,
    ) -> bool {
        let rules = rules_from(&headers);
        // Only a plain success is worth keeping. A 404 changes the moment the
        // site fixes its link, and a 500 changes the moment it comes back.
        if status != 200 && status != 203 && status != 304 {
            return false;
        }
        if !rules.storable() || body.is_empty() || body.len() > MAX_ENTRY_BYTES {
            return false;
        }
        let varied_on = rules
            .vary
            .iter()
            .filter(|v| v.as_str() != "*")
            .map(|name| {
                let value = headers
                    .iter()
                    .find(|(n, _)| n.eq_ignore_ascii_case(name))
                    .map(|(_, v)| v.clone())
                    .unwrap_or_default();
                (name.clone(), value)
            })
            .collect();
        // A `Vary: *` answer never matches anything, so keeping it would only
        // take up room for nothing.
        if rules.vary.iter().any(|v| v == "*") {
            return false;
        }
        let entry = Entry {
            url: url.to_string(),
            final_url: final_url.to_string(),
            status,
            content_type: content_type.to_string(),
            charset: charset.map(|c| c.to_string()),
            stored_at: now,
            rules,
            body: body.to_vec(),
            varied_on,
            last_used: now,
        };
        self.entries.insert(url.to_string(), entry);
        self.trim(now);
        self.write(url);
        true
    }

    /// Note that an entry was used, so the least recently used is the one that
    /// goes first.
    pub fn touch(&mut self, url: &str, now: u64) {
        if let Some(e) = self.entries.get_mut(url) {
            e.last_used = now;
        }
    }

    pub fn forget(&mut self, url: &str) -> bool {
        let gone = self.entries.remove(url).is_some();
        self.remove_file(url);
        gone
    }

    pub fn clear(&mut self) -> usize {
        let n = self.entries.len();
        self.entries.clear();
        if let Some(dir) = &self.dir {
            let _ = std::fs::remove_dir_all(dir);
            let _ = std::fs::create_dir_all(dir);
        }
        n
    }

    /// Drop what has gone stale, then what will not fit.
    pub fn trim(&mut self, now: u64) {
        let stale: Vec<String> = self
            .entries
            .iter()
            .filter(|(_, e)| !e.is_fresh(now))
            .map(|(k, _)| k.clone())
            .collect();
        for key in stale {
            self.remove_file(&key);
            self.entries.remove(&key);
        }
        while self.entries.len() > MAX_ENTRIES || self.total_bytes() > MAX_TOTAL_BYTES {
            let Some(oldest) = self
                .entries
                .iter()
                .min_by_key(|(_, e)| e.last_used)
                .map(|(k, _)| k.clone())
            else {
                break;
            };
            self.remove_file(&oldest);
            self.entries.remove(&oldest);
        }
    }

    /// The folder this cache lives in, when it has one.
    pub fn folder(&self) -> Option<&Path> {
        self.dir.as_deref()
    }

    // ---- disk ----

    fn file_for(dir: &Path, url: &str) -> PathBuf {
        // FNV-1a, written here rather than pulled in: the point is a stable
        // file name for an address, not a checksum anyone will verify.
        let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
        for b in url.as_bytes() {
            hash ^= *b as u64;
            hash = hash.wrapping_mul(0x100_0000_01b3);
        }
        dir.join(format!("{hash:016x}.entry"))
    }

    fn write(&self, url: &str) {
        let Some(dir) = &self.dir else { return };
        let Some(entry) = self.entries.get(url) else { return };
        std::fs::create_dir_all(dir).ok();
        let mut text = String::from("clipdove-cache 1\n");
        text.push_str(&format!("url\t{}\n", one_line(url)));
        text.push_str(&format!("final\t{}\n", one_line(&entry.final_url)));
        text.push_str(&format!("status\t{}\n", entry.status));
        text.push_str(&format!("type\t{}\n", one_line(&entry.content_type)));
        text.push_str(&format!("charset\t{}\n", one_line(entry.charset.as_deref().unwrap_or(""))));
        text.push_str(&format!("stored\t{}\n", entry.stored_at));
        text.push_str(&format!("max_age\t{}\n", entry.rules.max_age.unwrap_or(0)));
        text.push_str(&format!("age\t{}\n", entry.rules.age));
        text.push_str(&format!("used\t{}\n", entry.last_used));
        for (name, value) in &entry.varied_on {
            text.push_str(&format!("vary\t{}\t{}\n", one_line(name), one_line(value)));
        }
        text.push_str("body\n");
        // The body is bytes, so it is written after a marker rather than
        // escaped into a text field: a page is not text, and pretending it is
        // would mangle every image and every byte that is not valid UTF-8.
        let mut bytes = text.into_bytes();
        bytes.extend_from_slice(&entry.body);
        let _ = std::fs::write(Self::file_for(dir, url), bytes);
    }

    fn remove_file(&self, url: &str) {
        if let Some(dir) = &self.dir {
            let _ = std::fs::remove_file(Self::file_for(dir, url));
        }
    }

    fn load(&mut self) {
        let Some(dir) = self.dir.clone() else { return };
        let Ok(list) = std::fs::read_dir(&dir) else { return };
        let now = now_secs();
        for item in list.flatten() {
            let path = item.path();
            if path.extension().and_then(|e| e.to_str()) != Some("entry") {
                continue;
            }
            let Ok(bytes) = std::fs::read(&path) else { continue };
            let Some(entry) = parse_entry(&bytes) else {
                // A file this program cannot read is one it wrote and then
                // changed shape under: drop it rather than keep guessing.
                let _ = std::fs::remove_file(&path);
                continue;
            };
            if !entry.is_fresh(now) || entry.body.is_empty() {
                let _ = std::fs::remove_file(&path);
                continue;
            }
            self.entries.insert(entry.url.clone(), entry);
        }
        self.trim(now);
    }
}

fn one_line(text: &str) -> String {
    text.chars()
        .map(|c| if c == '\n' || c == '\r' || c == '\t' { ' ' } else { c })
        .collect()
}

fn parse_entry(bytes: &[u8]) -> Option<Entry> {
    let marker = b"body\n";
    let at = bytes
        .windows(marker.len())
        .position(|w| w == marker)?;
    let head = String::from_utf8_lossy(&bytes[..at]).to_string();
    let body = bytes[at + marker.len()..].to_vec();
    let mut lines = head.lines();
    if lines.next()? != "clipdove-cache 1" {
        return None;
    }
    let mut url = String::new();
    let mut final_url = String::new();
    let mut status = 0u16;
    let mut content_type = String::new();
    let mut charset: Option<String> = None;
    let mut stored_at = 0u64;
    let mut max_age: Option<u64> = None;
    let mut age = 0u64;
    let mut last_used = 0u64;
    let mut varied_on: Vec<(String, String)> = Vec::new();
    for line in lines {
        let Some((key, value)) = line.split_once('\t') else { continue };
        match key {
            "url" => url = value.to_string(),
            "final" => final_url = value.to_string(),
            "status" => status = value.parse().ok()?,
            "type" => content_type = value.to_string(),
            "charset" if !value.is_empty() => charset = Some(value.to_string()),
            "stored" => stored_at = value.parse().ok()?,
            "max_age" => {
                // Zero is written for "no lifetime", and an entry with none is
                // not kept: this is what makes stored files agree with the
                // rule `Rules::storable` applies at store time.
                let n: u64 = value.parse().ok()?;
                if n > 0 {
                    max_age = Some(n);
                }
            }
            "age" => age = value.parse().unwrap_or(0),
            "used" => last_used = value.parse().unwrap_or(stored_at),
            "vary" => {
                if let Some((name, v)) = value.split_once('\t') {
                    varied_on.push((name.to_string(), v.to_string()));
                }
            }
            _ => {}
        }
    }
    if url.is_empty() || status == 0 {
        return None;
    }
    Some(Entry {
        url,
        final_url,
        status,
        content_type,
        charset,
        stored_at,
        rules: Rules { max_age, age, ..Rules::default() },
        body,
        varied_on,
        last_used: if last_used == 0 { stored_at } else { last_used },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: u64 = 1_700_000_000;

    fn headers(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
        pairs.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect()
    }

    #[test]
    fn an_answer_with_a_lifetime_is_kept_and_goes_stale_on_time() {
        let mut cache = Cache::in_memory();
        let kept = cache.put(
            "https://example.com/a",
            "https://example.com/a",
            200,
            "text/html",
            None,
            headers(&[("Cache-Control", "max-age=60")]),
            b"<p>hello</p>",
            NOW,
        );
        assert!(kept);
        assert!(cache.get("https://example.com/a", &[], NOW + 30).is_some());
        assert!(cache.get("https://example.com/a", &[], NOW + 61).is_none());
    }

    #[test]
    fn an_answer_that_says_do_not_keep_it_is_not_kept() {
        for rule in ["no-store", "no-cache", "private"] {
            let mut cache = Cache::in_memory();
            let kept = cache.put(
                "https://example.com/a",
                "https://example.com/a",
                200,
                "text/html",
                None,
                headers(&[("Cache-Control", &format!("max-age=60, {rule}"))]),
                b"secret",
                NOW,
            );
            assert!(!kept, "{rule} should have stopped it being kept");
            assert!(cache.is_empty());
        }
    }

    #[test]
    fn an_answer_with_no_lifetime_is_not_kept_forever() {
        let mut cache = Cache::in_memory();
        let kept = cache.put(
            "https://example.com/a",
            "https://example.com/a",
            200,
            "text/html",
            None,
            headers(&[("Content-Type", "text/html")]),
            b"no lifetime",
            NOW,
        );
        assert!(!kept, "an answer with no lifetime was kept");
    }

    #[test]
    fn only_a_success_is_kept() {
        for status in [301, 404, 500] {
            let mut cache = Cache::in_memory();
            assert!(!cache.put(
                "https://example.com/a",
                "https://example.com/a",
                status,
                "text/html",
                None,
                headers(&[("Cache-Control", "max-age=600")]),
                b"body",
                NOW,
            ));
        }
    }

    #[test]
    fn cache_control_beats_expires() {
        let rules = rules_from(&headers(&[
            ("Cache-Control", "max-age=10"),
            ("Expires", "Wed, 21 Oct 2099 07:28:00 GMT"),
        ]));
        assert_eq!(rules.max_age, Some(10), "Expires won over Cache-Control");
    }

    #[test]
    fn age_counts_against_the_lifetime() {
        let rules = rules_from(&headers(&[("Cache-Control", "max-age=100"), ("Age", "90")]));
        assert_eq!(rules.age, 90);
        // Ten seconds left when it arrived, so it is stale after eleven.
        assert!(rules.fresh_for(5));
        assert!(!rules.fresh_for(11));
    }

    #[test]
    fn vary_means_the_answer_belongs_to_its_question() {
        let mut cache = Cache::in_memory();
        cache.put(
            "https://example.com/a",
            "https://example.com/a",
            200,
            "text/html",
            None,
            headers(&[("Cache-Control", "max-age=60"), ("Vary", "Accept-Language")]),
            b"in English",
            NOW,
        );
        let english = headers(&[("Accept-Language", "en")]);
        let arabic = headers(&[("Accept-Language", "ar")]);
        // The stored answer was asked for with no language header, so it only
        // matches a request with no language header.
        assert!(cache.get("https://example.com/a", &[], NOW).is_some());
        assert!(cache.get("https://example.com/a", &english, NOW).is_none());
        assert!(cache.get("https://example.com/a", &arabic, NOW).is_none());
    }

    #[test]
    fn vary_star_is_never_kept() {
        let mut cache = Cache::in_memory();
        assert!(!cache.put(
            "https://example.com/a",
            "https://example.com/a",
            200,
            "text/html",
            None,
            headers(&[("Cache-Control", "max-age=60"), ("Vary", "*")]),
            b"body",
            NOW,
        ));
    }

    #[test]
    fn an_answer_to_a_password_guarded_request_is_not_kept() {
        let mut cache = Cache::in_memory();
        assert!(!cache.put(
            "https://example.com/private",
            "https://example.com/private",
            200,
            "text/html",
            None,
            headers(&[("Cache-Control", "max-age=60"), ("Authorization", "Basic x")]),
            b"my account",
            NOW,
        ));
    }

    #[test]
    fn the_least_recently_used_goes_first() {
        let mut cache = Cache::in_memory();
        // A long lifetime on purpose: this test is about which entry is
        // dropped when the cache is full, not about going stale.
        let life = "max-age=1000000";
        for i in 0..MAX_ENTRIES {
            cache.put(
                &format!("https://example.com/{i}"),
                &format!("https://example.com/{i}"),
                200,
                "text/html",
                None,
                headers(&[("Cache-Control", life)]),
                b"x",
                NOW + i as u64,
            );
        }
        assert_eq!(cache.len(), MAX_ENTRIES);
        // One more, and the oldest is gone while the rest stay.
        cache.put(
            "https://example.com/new",
            "https://example.com/new",
            200,
            "text/html",
            None,
            headers(&[("Cache-Control", life)]),
            b"x",
            NOW + 1_000,
        );
        assert_eq!(cache.len(), MAX_ENTRIES);
        assert!(cache.get("https://example.com/0", &[], NOW + 1_000).is_none());
        assert!(cache.get("https://example.com/new", &[], NOW + 1_000).is_some());
    }

    #[test]
    fn touching_an_entry_moves_it_out_of_the_firing_line() {
        let mut cache = Cache::in_memory();
        let life = "max-age=1000000";
        for i in 0..MAX_ENTRIES {
            cache.put(
                &format!("https://example.com/{i}"),
                &format!("https://example.com/{i}"),
                200,
                "text/html",
                None,
                headers(&[("Cache-Control", life)]),
                b"x",
                NOW + i as u64,
            );
        }
        cache.touch("https://example.com/0", NOW + 5_000);
        cache.put(
            "https://example.com/new",
            "https://example.com/new",
            200,
            "text/html",
            None,
            headers(&[("Cache-Control", life)]),
            b"x",
            NOW + 6_000,
        );
        // Entry 0 was used, so entry 1 is now the oldest.
        assert!(cache.get("https://example.com/0", &[], NOW + 6_000).is_some());
        assert!(cache.get("https://example.com/1", &[], NOW + 6_000).is_none());
    }

    #[test]
    fn a_big_page_is_not_kept() {
        let mut cache = Cache::in_memory();
        let big = vec![b'x'; MAX_ENTRY_BYTES + 1];
        assert!(!cache.put(
            "https://example.com/big",
            "https://example.com/big",
            200,
            "text/html",
            None,
            headers(&[("Cache-Control", "max-age=600")]),
            &big,
            NOW,
        ));
    }

    #[test]
    fn an_empty_answer_is_not_kept() {
        let mut cache = Cache::in_memory();
        assert!(!cache.put(
            "https://example.com/empty",
            "https://example.com/empty",
            200,
            "text/html",
            None,
            headers(&[("Cache-Control", "max-age=600")]),
            b"",
            NOW,
        ));
    }

    #[test]
    fn an_entry_survives_being_written_and_read_again() {
        let dir = std::env::temp_dir().join(format!("clipdove-cache-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut cache = Cache::on_disk(dir.clone());
        cache.put(
            "https://example.com/a",
            "https://example.com/b",
            200,
            "text/html",
            Some("utf-8"),
            headers(&[("Cache-Control", "max-age=600")]),
            b"<p>kept</p>",
            now_secs(),
        );
        assert_eq!(cache.len(), 1);
        let again = Cache::on_disk(dir.clone());
        assert_eq!(again.len(), 1);
        let e = again.stale("https://example.com/a").expect("not read back");
        assert_eq!(e.body, b"<p>kept</p>");
        assert_eq!(e.final_url, "https://example.com/b");
        assert_eq!(e.charset.as_deref(), Some("utf-8"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_entry_written_with_no_lifetime_does_not_come_back() {
        let dir = std::env::temp_dir().join(format!("clipdove-cache-nolife-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        // Hand-written the way an older version might have left it.
        let head = "clipdove-cache 1\nurl\thttps://example.com/a\nfinal\thttps://example.com/a\n\
                    status\t200\ntype\ttext/html\nstored\t0\nmax_age\t0\nage\t0\nused\t0\nbody\n";
        let mut bytes = head.as_bytes().to_vec();
        bytes.extend_from_slice(b"stale");
        let name = Cache::file_for(&dir, "https://example.com/a");
        std::fs::write(&name, bytes).unwrap();
        let cache = Cache::on_disk(dir.clone());
        assert!(cache.is_empty(), "an entry with no lifetime came back");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_private_window_never_writes_anything() {
        let dir = std::env::temp_dir().join(format!("clipdove-cache-priv-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut cache = Cache::in_memory();
        assert!(cache.put(
            "https://example.com/a",
            "https://example.com/a",
            200,
            "text/html",
            None,
            headers(&[("Cache-Control", "max-age=600")]),
            b"page",
            NOW,
        ));
        assert_eq!(cache.len(), 1);
        // Nothing was written, because there was nowhere to write it.
        assert!(!dir.exists());
        assert!(cache.folder().is_none());
    }

    #[test]
    fn clearing_leaves_nothing_behind() {
        let dir = std::env::temp_dir().join(format!("clipdove-cache-clear-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut cache = Cache::on_disk(dir.clone());
        cache.put(
            "https://example.com/a",
            "https://example.com/a",
            200,
            "text/html",
            None,
            headers(&[("Cache-Control", "max-age=600")]),
            b"page",
            now_secs(),
        );
        assert_eq!(cache.clear(), 1);
        assert!(cache.is_empty());
        let again = Cache::on_disk(dir.clone());
        assert!(again.is_empty(), "something survived a clear");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_clock_that_goes_backwards_does_not_make_a_page_immortal() {
        let entry = Entry {
            url: "https://example.com/".to_string(),
            final_url: "https://example.com/".to_string(),
            status: 200,
            content_type: "text/html".to_string(),
            charset: None,
            stored_at: NOW,
            rules: Rules { max_age: Some(60), ..Rules::default() },
            body: b"x".to_vec(),
            varied_on: Vec::new(),
            last_used: NOW,
        };
        assert!(entry.is_fresh(NOW + 10));
        // The clock was set back an hour: the answer's age is unknowable, so
        // it is not shown as fresh.
        assert!(!entry.is_fresh(NOW - 3600));
    }

    #[test]
    fn a_stale_entry_is_still_findable_but_not_served() {
        let mut cache = Cache::in_memory();
        cache.put(
            "https://example.com/a",
            "https://example.com/a",
            200,
            "text/html",
            None,
            headers(&[("Cache-Control", "max-age=10")]),
            b"page",
            NOW,
        );
        assert!(cache.get("https://example.com/a", &[], NOW + 20).is_none());
        assert!(cache.stale("https://example.com/a").is_some());
    }
}
