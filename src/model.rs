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

    /// Whole-word-count based match count used by the find bar.
    pub fn count_matches(&self, needle: &str, match_case: bool) -> usize {
        if needle.is_empty() {
            return 0;
        }
        let hay = self.plain_text();
        let (hay, needle) = if match_case {
            (hay, needle.to_string())
        } else {
            (hay.to_lowercase(), needle.to_lowercase())
        };
        let mut n = 0usize;
        let mut from = 0usize;
        while let Some(pos) = hay[from..].find(&needle) {
            n += 1;
            from += pos + needle.chars().count().max(1);
            if from >= hay.len() {
                break;
            }
        }
        n
    }

    /// Which block holds the n-th match (so the window can scroll to it).
    pub fn block_of_match(&self, needle: &str, n: usize, match_case: bool) -> Option<usize> {
        let needle_cmp = if match_case { needle.to_string() } else { needle.to_lowercase() };
        if needle_cmp.is_empty() {
            return None;
        }
        let mut seen = 0usize;
        for (i, b) in self.blocks.iter().enumerate() {
            let plain = b.plain();
            let hay = if match_case { plain.clone() } else { plain.to_lowercase() };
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
