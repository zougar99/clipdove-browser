//! Search engines, the way a browser keeps a list of them.
//!
//! Firefox ships a dozen engines and lets you pick a default and a separate
//! one for private windows. This is the same idea without the extra files: a
//! small table, a way to ask which engine is in force, and a way to read back
//! what a person chose between runs.
//!
//! Nothing here talks to the network. It only decides which address a search
//! should be sent to.

/// One search engine: what it is called, and where its words go.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Engine {
    /// The short name shown in the settings list.
    pub name: String,
    /// Where a search is sent. `%s` is replaced by the encoded words.
    pub template: String,
    /// Shown under the name to explain what the site is.
    pub note: &'static str,
}

impl Engine {
    pub fn new(name: &str, template: &str, note: &'static str) -> Engine {
        Engine { name: name.to_string(), template: template.to_string(), note }
    }

    /// The address a search for `words` goes to.
    pub fn url_for(&self, words: &str) -> String {
        self.template.replace("%s", &encode_query(words))
    }
}

/// Encode words for a query string: letters and digits stay, a space becomes
/// `+`, and anything else becomes `%XX`. Matches what sites expect from a
/// form, so `café au lait` becomes `caf%C3%A9+au+lait`.
pub fn encode_query(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for b in text.as_bytes() {
        match *b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*b as char)
            }
            b' ' => out.push('+'),
            other => out.push_str(&format!("%{other:02X}")),
        }
    }
    out
}

/// The engines we ship. The order is the order they appear in settings, and
/// the first one is the default for a brand-new profile.
///
/// Every address here is a plain search page that answers without scripts, so
/// it works in a browser that shows words rather than running scripts.
pub fn shipped() -> Vec<Engine> {
    vec![
        Engine::new(
            "DuckDuckGo",
            "https://duckduckgo.com/html/?q=%s",
            "Answers without tracking you.",
        ),
        Engine::new(
            "Wikipedia",
            "https://en.wikipedia.org/w/index.php?search=%s",
            "The free encyclopedia.",
        ),
        Engine::new(
            "Mojeek",
            "https://www.mojeek.com/search?q=%s",
            "Its own index, no personalisation.",
        ),
        Engine::new(
            "Startpage",
            "https://www.startpage.com/sp/search?query=%s",
            "Google's results, privately.",
        ),
        Engine::new(
            "Brave",
            "https://search.brave.com/search?q=%s",
            "Its own index.",
        ),
        Engine::new(
            "Bing",
            "https://www.bing.com/search?q=%s",
            "Microsoft's search.",
        ),
        Engine::new(
            "Google",
            "https://www.google.com/search?q=%s",
            "The biggest index; it does track.",
        ),
        Engine::new(
            "Searx",
            "https://searx.be/search?q=%s",
            "A public instance of a free metasearch.",
        ),
    ]
}

/// The name of the engine a brand-new profile starts on.
pub fn default_name() -> String {
    "DuckDuckGo".to_string()
}

/// Find an engine by name, ignoring case and surrounding space.
pub fn find(name: &str) -> Option<Engine> {
    let wanted = name.trim().to_ascii_lowercase();
    shipped()
        .into_iter()
        .find(|e| e.name.to_ascii_lowercase() == wanted)
}

/// The engine in force for a profile.
///
/// `chosen` is what the person picked. If that name is not one we ship - a
/// profile written by an older build, or a name typed by hand - the default is
/// used rather than leaving the address bar with nowhere to send words.
pub fn in_force(chosen: &str) -> Engine {
    if !chosen.trim().is_empty() {
        if let Some(e) = find(chosen) {
            return e;
        }
    }
    find(&default_name()).expect("the default engine is always shipped")
}

/// The address a set of words goes to under the engine in force.
pub fn search_url(chosen: &str, words: &str) -> String {
    in_force(chosen).url_for(words)
}

/// Whether a template is usable: it must be a real http(s) address and it must
/// say where the words go. A template without `%s` would drop the search.
pub fn template_is_usable(template: &str) -> bool {
    let t = template.trim();
    (t.starts_with("https://") || t.starts_with("http://")) && t.contains("%s")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_are_encoded_the_way_a_form_encodes_them() {
        assert_eq!(encode_query("hello world"), "hello+world");
        assert_eq!(encode_query("a&b=c"), "a%26b%3Dc");
        assert_eq!(encode_query("café"), "caf%C3%A9");
        assert_eq!(encode_query("100%"), "100%25");
    }

    #[test]
    fn a_search_lands_on_the_engine_that_was_chosen() {
        let url = search_url("Wikipedia", "rust language");
        assert_eq!(url, "https://en.wikipedia.org/w/index.php?search=rust+language");
    }

    #[test]
    fn an_unknown_engine_falls_back_to_the_default() {
        assert_eq!(in_force("not an engine").name, default_name());
        assert_eq!(in_force("").name, default_name());
        assert_eq!(in_force("   ").name, default_name());
    }

    #[test]
    fn the_name_is_matched_without_caring_about_case_or_space() {
        assert_eq!(find("  duckduckgo ").unwrap().name, "DuckDuckGo");
        assert_eq!(find("BING").unwrap().name, "Bing");
        assert!(find("nothing like this").is_none());
    }

    #[test]
    fn an_unusable_template_is_refused() {
        assert!(template_is_usable("https://example.com/?q=%s"));
        assert!(!template_is_usable("https://example.com/?q="));
        assert!(!template_is_usable("file:///etc/passwd"));
        assert!(!template_is_usable(""));
    }

    #[test]
    fn every_shipped_engine_has_a_usable_template() {
        for e in shipped() {
            assert!(template_is_usable(&e.template), "{} is not usable", e.name);
            assert!(!e.name.trim().is_empty());
        }
    }
}
