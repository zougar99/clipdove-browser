//! The page model: a document is a list of blocks, each holding styled text
//! runs. Everything the window shows - built-in pages and fetched web pages -
//! is turned into this shape first, so one renderer draws them all.

#[derive(Clone, Debug, PartialEq)]
pub struct Span {
    pub text: String,
    pub bold: bool,
    pub italic: bool,
    pub code: bool,
    pub link: Option<String>,
}

impl Span {
    pub fn text(text: impl Into<String>) -> Self {
        Span { text: text.into(), bold: false, italic: false, code: false, link: None }
    }
    pub fn bold(text: impl Into<String>) -> Self {
        Span { text: text.into(), bold: true, italic: false, code: false, link: None }
    }
    pub fn italic(text: impl Into<String>) -> Self {
        Span { text: text.into(), bold: false, italic: true, code: false, link: None }
    }
    pub fn link(text: impl Into<String>, href: impl Into<String>) -> Self {
        Span { text: text.into(), bold: false, italic: false, code: false, link: Some(href.into()) }
    }
    pub fn with_bold(mut self, on: bool) -> Self {
        self.bold = on;
        self
    }
    pub fn with_italic(mut self, on: bool) -> Self {
        self.italic = on;
        self
    }
    pub fn with_code(mut self, on: bool) -> Self {
        self.code = on;
        self
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Block {
    Heading(u8, Vec<Span>),
    Paragraph(Vec<Span>),
    /// A list row: the marker (a bullet or a number) and its text.
    Item { marker: String, spans: Vec<Span>, depth: u8 },
    Quote(Vec<Span>),
    Pre(String),
    Rule,
    /// A picture we can't draw, described by its alternative text.
    Picture(String),
}

impl Block {
    pub fn spans(&self) -> Option<&[Span]> {
        match self {
            Block::Heading(_, s) | Block::Paragraph(s) | Block::Quote(s) | Block::Item { spans: s, .. } => {
                Some(s.as_slice())
            }
            _ => None,
        }
    }
    pub fn plain(&self) -> String {
        match self {
            Block::Pre(t) => t.clone(),
            Block::Picture(t) => t.clone(),
            Block::Rule => String::new(),
            other => other
                .spans()
                .map(|s| s.iter().map(|x| x.text.as_str()).collect::<Vec<_>>().join(""))
                .unwrap_or_default(),
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Document {
    pub title: String,
    pub url: String,
    pub blocks: Vec<Block>,
    /// Words that describe how the page arrived (an error, a trimmed page...).
    pub notice: Option<String>,
}

impl Document {
    pub fn plain_text(&self) -> String {
        self.blocks.iter().map(|b| b.plain()).collect::<Vec<_>>().join(" ")
    }

    /// How many times the needle appears, counted block by block.
    ///
    /// Counting per block, with the same rule `block_of_match` uses, is what
    /// keeps "3 of 5" honest: a match is only counted if the window can
    /// actually scroll to it. Counting over the whole joined text would add
    /// matches that span two blocks and then cannot be pointed at, which is
    /// how a find bar ends up saying there are five and jumping to three.
    pub fn count_matches(&self, needle: &str, match_case: bool) -> usize {
        if needle.is_empty() {
            return 0;
        }
        let needle_cmp = if match_case { needle.to_string() } else { needle.to_lowercase() };
        self.blocks
            .iter()
            .map(|b| {
                let plain = b.plain();
                let hay = if match_case { plain } else { plain.to_lowercase() };
                hay.matches(&needle_cmp).count()
            })
            .sum()
    }

    /// Which block holds the n-th match (so the window can scroll to it).
    ///
    /// Counted with the same rule as `count_matches`, so the two can never
    /// disagree about how many matches there are.
    pub fn block_of_match(&self, needle: &str, n: usize, match_case: bool) -> Option<usize> {
        let needle_cmp = if match_case { needle.to_string() } else { needle.to_lowercase() };
        if needle_cmp.is_empty() {
            return None;
        }
        let mut seen = 0usize;
        for (i, b) in self.blocks.iter().enumerate() {
            let plain = b.plain();
            let hay = if match_case { plain } else { plain.to_lowercase() };
            let hits = hay.matches(&needle_cmp).count();
            if hits == 0 {
                continue;
            }
            if n < seen + hits {
                return Some(i);
            }
            seen += hits;
        }
        None
    }

    /// Every link on the page, in order - used by the status bar and the
    /// "links on this page" list.
    pub fn links(&self) -> Vec<(String, String)> {
        let mut out = Vec::new();
        for b in &self.blocks {
            if let Some(spans) = b.spans() {
                for s in spans {
                    if let Some(h) = &s.link {
                        if !s.text.trim().is_empty() {
                            out.push((s.text.clone(), h.clone()));
                        }
                    }
                }
            }
        }
        out
    }
}

/// Split a run of spans into word tokens, so long paragraphs wrap properly
/// while keeping each word's own style and link.
#[derive(Clone)]
pub struct Token {
    pub text: String,
    pub bold: bool,
    pub italic: bool,
    pub code: bool,
    pub link: Option<String>,
    pub trailing_space: bool,
}

pub fn tokenize(spans: &[Span]) -> Vec<Token> {
    let mut out: Vec<Token> = Vec::new();
    for span in spans {
        let mut first = true;
        for part in split_keep_spaces(&span.text) {
            if part.trim().is_empty() {
                if let Some(last) = out.last_mut() {
                    last.trailing_space = true;
                }
                continue;
            }
            out.push(Token {
                text: part.to_string(),
                bold: span.bold,
                italic: span.italic,
                code: span.code,
                link: span.link.clone(),
                trailing_space: false,
            });
            first = false;
        }
        let _ = first;
    }
    out
}

fn split_keep_spaces(text: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut start = 0usize;
    let mut in_space = false;
    for (i, ch) in text.char_indices() {
        let space = ch.is_whitespace();
        if i == 0 {
            in_space = space;
            continue;
        }
        if space != in_space {
            parts.push(&text[start..i]);
            start = i;
            in_space = space;
        }
    }
    if start < text.len() {
        parts.push(&text[start..]);
    }
    parts
}

#[cfg(test)]
mod tests {
    use super::*;

    fn doc(title: &str) -> Document {
        let html = format!(
            "<html><head><title>{title}</title></head><body>{}</body></html>",
            (0..40).map(|i| format!("<p>Paragraph number {i}.</p>")).collect::<String>()
        );
        crate::htmltext::parse(&html, "https://example.com/", "?").doc
    }

    #[test]
    fn the_count_and_the_jump_agree() {
        let d = doc("Long");
        for needle in ["paragraph", "number 7", "no such words", "P"] {
            let total = d.count_matches(needle, false);
            // Every match the count claims must be reachable, and one past the
            // end must not be.
            for n in 0..total {
                assert!(
                    d.block_of_match(needle, n, false).is_some(),
                    "{needle}: match {n} of {total} cannot be reached"
                );
            }
            assert!(
                d.block_of_match(needle, total, false).is_none(),
                "{needle}: a match past the end of {total} was reachable"
            );
        }
    }

    #[test]
    fn a_needle_with_wide_characters_is_counted_the_same_way_twice() {
        // The old count advanced by characters while slicing by bytes, so a
        // needle like this one could land mid-character and panic, or count a
        // different number than the jump used.
        let html = "<p>café au lait</p><p>café noir</p><p>un café</p>";
        let d = crate::htmltext::parse(html, "https://example.com/", "?").doc;
        assert_eq!(d.count_matches("café", true), 3);
        assert_eq!(d.count_matches("café", false), 3);
        for n in 0..3 {
            assert!(d.block_of_match("café", n, true).is_some());
        }
        assert!(d.block_of_match("café", 3, true).is_none());
    }

    #[test]
    fn an_empty_needle_finds_nothing() {
        let d = doc("Long");
        assert_eq!(d.count_matches("", false), 0);
        assert!(d.block_of_match("", 0, false).is_none());
    }
}
