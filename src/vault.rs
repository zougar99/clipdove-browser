//! Words a person needs to get into a site, kept out of sight.
//!
//! A browser that fills in a password has to hold one somewhere. The wrong way
//! is to keep it as it was typed. The right way is to hold a fingerprint and
//! throw the word away, which is enough to *check* a word later but not enough
//! to read one back out of the file.
//!
//! This module does the second. It never sees the network, never prints a
//! password, and its own `Debug` impl deliberately leaves the word out so a
//! password cannot reach a log by accident.
//!
//! What it is not: an encrypted vault. A fingerprint stops a word being read
//! straight off the disk, but somebody who owns the machine can still try
//! words against it offline. Firefox uses the system keychain for the real
//! thing; without that, saying plainly what this does and does not protect is
//! better than implying more.

use std::collections::BTreeMap;

/// Rounds of mixing. Enough that guessing is slow, few enough that saving a
/// password does not stall the window.
const ROUNDS: u32 = 40_000;

/// A short fingerprint of a password, with the salt it was made under, so the
/// same password on two sites does not produce the same value.
#[derive(Clone, PartialEq, Eq)]
pub struct Fingerprint {
    salt: u64,
    digest: u64,
}

impl std::fmt::Debug for Fingerprint {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Deliberately not the digest: a fingerprint in a log is still one an
        // attacker can test words against.
        f.write_str("Fingerprint(<kept>)")
    }
}

impl Fingerprint {
    /// Make a fingerprint of `password` under `salt`.
    ///
    /// FNV-1a, repeated. It is not a cryptographic hash: the mixing has no
    /// proof behind it, and this says so rather than borrowing a name. What it
    /// does buy is that the password is not stored, and that a file taken off
    /// the disk does not hand it over directly.
    pub fn of(password: &str, salt: u64) -> Fingerprint {
        let mut state = salt ^ 0xcbf2_9ce4_8422_2325;
        for _ in 0..ROUNDS {
            for byte in password.as_bytes() {
                state ^= u64::from(*byte);
                state = state.wrapping_mul(0x100_0000_01b3);
            }
            state ^= state >> 29;
        }
        Fingerprint { salt, digest: state }
    }

    /// The same salt and mixing, from a value read off the disk.
    pub fn from_parts(salt: u64, digest: u64) -> Fingerprint {
        Fingerprint { salt, digest }
    }

    pub fn salt(&self) -> u64 {
        self.salt
    }

    pub fn digest(&self) -> u64 {
        self.digest
    }

    /// Does this password match?
    pub fn matches(&self, password: &str) -> bool {
        // Constant time would matter if this guarded a live server. Here the
        // attacker already has the file, so an early-out is fine and the
        // comment says why rather than leaving it as a silent difference.
        Fingerprint::of(password, self.salt).digest == self.digest
    }
}

/// One saved login.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Login {
    /// The site, without `www.` and without a path.
    pub site: String,
    /// The name shown to the person, which may be empty.
    pub label: String,
    fingerprint: Fingerprint,
}

impl Login {
    pub fn new(site: &str, label: &str, password: &str, salt: u64) -> Login {
        Login {
            site: bare_site(site),
            label: label.to_string(),
            fingerprint: Fingerprint::of(password, salt),
        }
    }

    /// Does this password belong to this login?
    pub fn accepts(&self, password: &str) -> bool {
        self.fingerprint.matches(password)
    }
}

/// Every saved login, by site.
#[derive(Clone, Debug, Default)]
pub struct Logins {
    rows: BTreeMap<String, Login>,
    /// How many were refused because the site could not be read.
    pub refused: usize,
}

impl Logins {
    pub fn new() -> Logins {
        Logins { rows: BTreeMap::new(), refused: 0 }
    }

    /// Save a password for a site, replacing an older one with a new salt.
    ///
    /// Returns false when the site cannot be read or the password is empty: a
    /// login with no password is worse than no login, because it looks saved.
    pub fn remember(&mut self, site: &str, label: &str, password: &str) -> bool {
        if password.is_empty() {
            return false;
        }
        let site = bare_site(site);
        if site.is_empty() || !site.contains('.') && !site.contains(':') {
            self.refused += 1;
            return false;
        }
        let salt = salt_for(&site);
        self.rows.insert(site.clone(), Login::new(&site, label, password, salt));
        true
    }

    /// The login saved for a site, if there is one.
    pub fn get(&self, site: &str) -> Option<&Login> {
        self.rows.get(&bare_site(site))
    }

    /// Does this site have a saved login at all?
    pub fn has(&self, site: &str) -> bool {
        self.rows.contains_key(&bare_site(site))
    }

    /// Forget one site.
    pub fn forget(&mut self, site: &str) -> bool {
        self.rows.remove(&bare_site(site)).is_some()
    }

    /// Forget everything, as "clear the saved logins" does.
    pub fn forget_all(&mut self) {
        self.rows.clear();
    }

    pub fn count(&self) -> usize {
        self.rows.len()
    }

    pub fn sites(&self) -> Vec<&str> {
        self.rows.keys().map(|s| s.as_str()).collect()
    }

    /// Write the logins as text. No password is ever in this file.
    pub fn to_text(&self) -> String {
        let mut out = String::from("clipdove-logins 1\n");
        for row in self.rows.values() {
            out.push_str(&format!(
                "{}\t{}\t{}\t{}\n",
                clean(&row.site),
                clean(&row.label),
                row.fingerprint.salt(),
                row.fingerprint.digest()
            ));
        }
        out
    }

    /// Read the logins back. A line that makes no sense is skipped whole, so a
    /// damaged file costs one login rather than the whole list.
    pub fn from_text(text: &str) -> Logins {
        let mut list = Logins::new();
        let mut lines = text.lines();
        if lines.next().map(str::trim) != Some("clipdove-logins 1") {
            return list;
        }
        for line in lines {
            let parts: Vec<&str> = line.split('\t').collect();
            if parts.len() != 4 {
                continue;
            }
            let (Ok(salt), Ok(digest)) = (parts[2].parse::<u64>(), parts[3].parse::<u64>()) else {
                continue;
            };
            let site = parts[0].to_string();
            if site.is_empty() {
                continue;
            }
            list.rows.insert(
                site.clone(),
                Login {
                    site,
                    label: parts[1].to_string(),
                    fingerprint: Fingerprint::from_parts(salt, digest),
                },
            );
        }
        list
    }

    /// One line for the settings page.
    pub fn summary(&self) -> String {
        match self.count() {
            0 => "no passwords saved".to_string(),
            1 => "1 site saved".to_string(),
            n => format!("{n} sites saved"),
        }
    }
}

/// The site part of an address: no scheme, no `www.`, no path, no port.
pub fn bare_site(site: &str) -> String {
    let mut s = site.trim().to_ascii_lowercase();
    if let Some((_, rest)) = s.split_once("://") {
        s = rest.to_string();
    }
    // Drop anything after the site: path, query, fragment, credentials.
    if let Some(pos) = s.find(['/', '?', '#']) {
        s.truncate(pos);
    }
    if let Some((_, after)) = s.rsplit_once('@') {
        s = after.to_string();
    }
    // Drop a port, but keep a bracketed address whole.
    if !s.starts_with('[') {
        if let Some((before, after)) = s.rsplit_once(':') {
            if after.chars().all(|c| c.is_ascii_digit()) && !after.is_empty() {
                s = before.to_string();
            }
        }
    }
    if let Some(rest) = s.strip_prefix("www.") {
        s = rest.to_string();
    }
    s
}

/// A salt derived from the site, so two sites never share one. It is not
/// random, and it does not need to be: the point is that the same password on
/// two sites does not store the same number.
fn salt_for(site: &str) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for byte in site.as_bytes() {
        h ^= u64::from(*byte);
        h = h.wrapping_mul(0x100_0000_01b3);
    }
    h | 1
}

/// A site or label with tabs and newlines taken out, so the file stays readable.
fn clean(text: &str) -> String {
    text.chars()
        .map(|c| if c == '\t' || c == '\n' || c == '\r' { ' ' } else { c })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_saved_password_can_be_checked_but_is_not_in_the_file() {
        let mut l = Logins::new();
        assert!(l.remember("https://example.com/login", "Sam", "hunter2"));
        let text = l.to_text();
        assert!(
            !text.contains("hunter2"),
            "the password itself is in the file: {text}"
        );
        // But it can still be checked.
        assert!(l.get("example.com").unwrap().accepts("hunter2"));
        assert!(!l.get("example.com").unwrap().accepts("hunter3"));
    }

    #[test]
    fn a_password_never_reaches_a_debug_line() {
        let mut l = Logins::new();
        l.remember("example.com", "Sam", "hunter2");
        let shown = format!("{:?}", l.get("example.com").unwrap());
        assert!(!shown.contains("hunter2"), "{shown}");
        // The fingerprint type is the same on its own.
        let f = Fingerprint::of("hunter2", 7);
        assert!(!format!("{f:?}").contains("hunter2"));
    }

    #[test]
    fn the_same_password_on_two_sites_does_not_store_the_same_number() {
        let mut l = Logins::new();
        l.remember("example.com", "", "same-word");
        l.remember("other.example", "", "same-word");
        let a = l.get("example.com").unwrap();
        let b = l.get("other.example").unwrap();
        assert!(
            a.fingerprint.digest() != b.fingerprint.digest(),
            "two sites stored the same number for the same password"
        );
        assert!(a.accepts("same-word") && b.accepts("same-word"));
    }

    #[test]
    fn an_empty_password_or_an_unreadable_site_is_refused() {
        let mut l = Logins::new();
        assert!(!l.remember("example.com", "", ""), "an empty password was saved");
        assert!(!l.remember("", "Sam", "hunter2"), "a site with no name was saved");
        assert!(!l.remember("notasite", "Sam", "hunter2"), "a bare word was saved");
        assert_eq!(l.count(), 0);
        // Two sites could not be read: the empty one and the bare word. An
        // empty password is refused separately and is not counted here, since
        // it says nothing about the site.
        assert_eq!(l.refused, 2);
    }

    #[test]
    fn the_site_is_read_past_every_decoration() {
        assert_eq!(bare_site("https://www.example.com/a/b?c=1#d"), "example.com");
        assert_eq!(bare_site("http://example.com:8080/x"), "example.com");
        assert_eq!(bare_site("https://user:pass@example.com/"), "example.com");
        assert_eq!(bare_site("example.com"), "example.com");
        assert_eq!(bare_site("WWW.Example.COM"), "example.com");
    }

    #[test]
    fn saving_twice_replaces_rather_than_duplicates() {
        let mut l = Logins::new();
        l.remember("example.com", "old", "first");
        l.remember("https://www.example.com/", "new", "second");
        assert_eq!(l.count(), 1);
        assert!(l.get("example.com").unwrap().accepts("second"));
        assert!(!l.get("example.com").unwrap().accepts("first"));
    }

    #[test]
    fn the_list_survives_being_written_and_read() {
        let mut l = Logins::new();
        l.remember("example.com", "Sam", "hunter2");
        l.remember("other.example", "Work", "different");
        let back = Logins::from_text(&l.to_text());
        assert_eq!(back.count(), 2);
        assert!(back.get("example.com").unwrap().accepts("hunter2"));
        assert!(back.get("other.example").unwrap().accepts("different"));
        assert!(!back.get("example.com").unwrap().accepts("different"));
    }

    #[test]
    fn a_file_that_is_not_ours_saves_nothing() {
        assert_eq!(Logins::from_text("some other file\n").count(), 0);
        assert_eq!(Logins::from_text("").count(), 0);
    }

    #[test]
    fn a_damaged_line_costs_one_login_not_the_list() {
        let mut l = Logins::new();
        l.remember("example.com", "Sam", "hunter2");
        let good = l.to_text();
        let damaged = format!("{good}garbage line with no tabs\nalso\tbad\n");
        let back = Logins::from_text(&damaged);
        assert_eq!(back.count(), 1);
        assert!(back.get("example.com").unwrap().accepts("hunter2"));
    }

    #[test]
    fn forgetting_works_one_at_a_time_or_all_at_once() {
        let mut l = Logins::new();
        l.remember("a.example", "", "one");
        l.remember("b.example", "", "two");
        assert!(l.forget("a.example"));
        assert!(!l.forget("a.example"), "forgetting twice should say so");
        assert_eq!(l.count(), 1);
        l.forget_all();
        assert_eq!(l.count(), 0);
    }

    #[test]
    fn the_summary_counts_plainly() {
        let mut l = Logins::new();
        assert_eq!(l.summary(), "no passwords saved");
        l.remember("a.example", "", "one");
        assert_eq!(l.summary(), "1 site saved");
        l.remember("b.example", "", "two");
        assert_eq!(l.summary(), "2 sites saved");
    }

    #[test]
    fn a_tab_in_a_label_cannot_break_the_file() {
        let mut l = Logins::new();
        l.remember("example.com", "a\tb", "hunter2");
        let back = Logins::from_text(&l.to_text());
        assert_eq!(back.count(), 1, "a tab in the label broke the file");
        assert!(back.get("example.com").unwrap().accepts("hunter2"));
    }
}
