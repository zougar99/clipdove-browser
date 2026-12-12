//! A very small part of CSS, enough for what an extension adds.
//!
//! An extension's stylesheet is written for a browser that lays pages out.
//! This one turns a page into blocks of text and draws those, so most of CSS
//! has nothing to act on: `display: grid` and `position: sticky` describe a
//! layout that does not exist here. What *does* act on something is colour,
//! size, spacing and width, because the drawn text has those.
//!
//! So this reads the declarations that land on the drawn text and ignores the
//! rest - not silently, but deliberately, and the panel says so. Guessing at a
//! `grid` rule would be worse than dropping it: a page that half-applied a
//! layout reads as broken rather than as plain.

/// The values this knows how to apply.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Rules {
    /// Text colour, as the three numbers egui draws with.
    pub color: Option<(u8, u8, u8)>,
    /// Background colour, for a page that asks for dark.
    pub background: Option<(u8, u8, u8)>,
    /// Base size in points.
    pub size: Option<f32>,
    /// Line spacing as a multiple of the size.
    pub line_height: Option<f32>,
    /// The width the text is laid out in, in points.
    pub width: Option<f32>,
    /// Space between blocks, in points.
    pub spacing: Option<f32>,
    /// Set when a rule was read but its selector could not be used.
    pub ignored_selectors: usize,
    /// Set when a declaration was understood but has nothing to act on here.
    pub ignored_declarations: usize,
}

impl Rules {
    /// Would any of these change how the page looks?
    pub fn anything(&self) -> bool {
        self.color.is_some()
            || self.background.is_some()
            || self.size.is_some()
            || self.line_height.is_some()
            || self.width.is_some()
            || self.spacing.is_some()
    }

    /// One line for the panel, saying what was used and what was not.
    pub fn summary(&self) -> String {
        if !self.anything() {
            return if self.ignored_declarations > 0 {
                format!(
                    "nothing in it changes how text looks here; {} {} laid out a page, which this does not do",
                    self.ignored_declarations,
                    if self.ignored_declarations == 1 { "rule" } else { "rules" }
                )
            } else {
                "nothing in it changes how text looks here".to_string()
            };
        }
        let used: Vec<&str> = [
            self.color.map(|_| "colour"),
            self.background.map(|_| "background"),
            self.size.map(|_| "size"),
            self.line_height.map(|_| "line spacing"),
            self.width.map(|_| "width"),
            self.spacing.map(|_| "spacing"),
        ]
        .into_iter()
        .flatten()
        .collect();
        let mut line = format!("used: {}", used.join(", "));
        if self.ignored_declarations > 0 {
            line.push_str(&format!(
                "; {} other {} laid out a page, which this does not do",
                self.ignored_declarations,
                if self.ignored_declarations == 1 { "rule" } else { "rules" }
            ));
        }
        line
    }
}

/// Read a stylesheet and keep what can be applied.
///
/// Later rules win, as they do in CSS for rules of equal weight; there is no
/// weight here, so the file is read top to bottom and the last answer stays.
pub fn read(css: &str) -> Rules {
    let mut rules = Rules::default();
    // Comments first: they can contain anything, including braces.
    let css = strip_comments(css);
    for block in blocks(&css) {
        let (selector, body) = block;
        // Only a rule for the whole page or for the text is applied. A rule
        // for one element cannot be used, because the page has no elements
        // here, only blocks of words.
        let selector_ok = applies_everywhere(&selector);
        if !selector_ok {
            rules.ignored_selectors += 1;
            continue;
        }
        for decl in body.split(';') {
            let Some((name, value)) = decl.split_once(':') else { continue };
            let name = name.trim().to_ascii_lowercase();
            let value = value.trim();
            let before = rules.clone();
            match name.as_str() {
                "color" => {
                    if let Some(c) = color(value) {
                        rules.color = Some(c);
                    }
                }
                "background" | "background-color" => {
                    if let Some(c) = color(value) {
                        rules.background = Some(c);
                    }
                }
                "font-size" => {
                    if let Some(pt) = size_in_points(value) {
                        rules.size = Some(pt);
                    }
                }
                "line-height" => {
                    if let Some(m) = line_multiple(value) {
                        rules.line_height = Some(m);
                    }
                }
                "max-width" | "width" => {
                    if let Some(pt) = length_in_points(value) {
                        rules.width = Some(pt);
                    }
                }
                "margin" | "margin-bottom" | "padding" | "padding-bottom" => {
                    if let Some(pt) = length_in_points(value.split_whitespace().next().unwrap_or("")) {
                        rules.spacing = Some(pt);
                    }
                }
                // Everything else is a layout instruction, or something this
                // does not draw. Counted so the panel can say how much was
                // left out rather than leaving a person wondering why a
                // stylesheet did so little.
                _ => {
                    if is_known_layout_property(&name) {
                        rules.ignored_declarations += 1;
                    }
                }
            }
            // A declaration that was read but changed nothing is counted too.
            if before == rules && !is_known_layout_property(&name) && !name.is_empty() {
                rules.ignored_declarations += 1;
            }
        }
    }
    rules
}

/// Take `/* ... */` out. An unterminated comment runs to the end, which is what
/// a browser does.
fn strip_comments(css: &str) -> String {
    let mut out = String::with_capacity(css.len());
    let bytes = css.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if i + 1 < bytes.len() && bytes[i] == b'/' && bytes[i + 1] == b'*' {
            i += 2;
            while i + 1 < bytes.len() && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                i += 1;
            }
            i = (i + 2).min(bytes.len());
        } else {
            let ch = css[i..].chars().next().expect("a character");
            out.push(ch);
            i += ch.len_utf8();
        }
    }
    out
}

/// Split a stylesheet into selector and body. A nested block (`@media`) is
/// skipped rather than flattened, because flattening one would apply rules
/// that were meant for a condition this cannot check.
fn blocks(css: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut depth = 0usize;
    let mut at_start = 0usize;
    let mut open = None;
    for (i, ch) in css.char_indices() {
        match ch {
            '{' => {
                if depth == 0 {
                    open = Some(i);
                }
                depth += 1;
            }
            '}' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    if let Some(o) = open {
                        let selector = css[at_start..o].trim().to_string();
                        let body = css[o + 1..i].to_string();
                        if !selector.starts_with('@') {
                            out.push((selector, body));
                        }
                        at_start = i + 1;
                        open = None;
                    }
                }
            }
            _ => {}
        }
    }
    out
}

/// Can this rule be applied to the whole page?
///
/// Only the whole page and the text itself are things this program knows how
/// to change. `body`, `html`, `:root` and `*` cover everything; anything else
/// names an element that does not exist in a page made of blocks.
fn applies_everywhere(selector: &str) -> bool {
    if selector.trim().is_empty() {
        return false;
    }
    selector.split(',').all(|part| {
        let p = part.trim().to_ascii_lowercase();
        matches!(p.as_str(), "body" | "html" | ":root" | "*" | "body,*" | "html,body")
    })
}

/// Read a colour: `#abc`, `#aabbcc`, `rgb(1,2,3)`, or one of the few names.
fn color(value: &str) -> Option<(u8, u8, u8)> {
    let v = value.trim().to_ascii_lowercase();
    if let Some(hex) = v.strip_prefix('#') {
        return match hex.len() {
            3 => {
                let r = u8::from_str_radix(&hex[0..1].repeat(2), 16).ok()?;
                let g = u8::from_str_radix(&hex[1..2].repeat(2), 16).ok()?;
                let b = u8::from_str_radix(&hex[2..3].repeat(2), 16).ok()?;
                Some((r, g, b))
            }
            6 => {
                let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
                let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
                let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
                Some((r, g, b))
            }
            _ => None,
        };
    }
    if let Some(rest) = v.strip_prefix("rgb(").and_then(|r| r.strip_suffix(')')) {
        let parts: Vec<&str> = rest.split(',').map(str::trim).collect();
        if parts.len() != 3 {
            return None;
        }
        let n = |s: &str| s.parse::<u8>().ok();
        return Some((n(parts[0])?, n(parts[1])?, n(parts[2])?));
    }
    // A short list of names, because a stylesheet that says `white` should
    // not be dropped for want of a table with a thousand entries.
    match v.as_str() {
        "black" => Some((0, 0, 0)),
        "white" => Some((255, 255, 255)),
        "red" => Some((255, 0, 0)),
        "green" => Some((0, 128, 0)),
        "blue" => Some((0, 0, 255)),
        "gray" | "grey" => Some((128, 128, 128)),
        "yellow" => Some((255, 255, 0)),
        _ => None,
    }
}

/// A font size, in points. Pixels are taken as points, which is close enough
/// that a page designed at 16px reads at 16pt rather than at an unreadable
/// size or an enormous one.
fn size_in_points(value: &str) -> Option<f32> {
    let v = value.trim().to_ascii_lowercase();
    let n = |s: &str| s.trim().parse::<f32>().ok();
    if let Some(px) = v.strip_suffix("px") {
        return n(px).filter(|f| *f >= 4.0 && *f <= 90.0);
    }
    if let Some(pt) = v.strip_suffix("pt") {
        return n(pt).filter(|f| *f >= 3.0 && *f <= 70.0);
    }
    if let Some(rem) = v.strip_suffix("rem").or_else(|| v.strip_suffix("em")) {
        return n(rem).map(|f| f * 16.0).filter(|f| *f >= 4.0 && *f <= 90.0);
    }
    if let Some(pct) = v.strip_suffix('%') {
        return n(pct).map(|f| f / 100.0 * 16.0).filter(|f| *f >= 4.0 && *f <= 90.0);
    }
    match v.as_str() {
        "large" => Some(18.0),
        "larger" => Some(19.0),
        "small" => Some(13.0),
        "smaller" => Some(12.0),
        "medium" => Some(16.0),
        _ => None,
    }
}

/// A length in points, for width and spacing.
fn length_in_points(value: &str) -> Option<f32> {
    let v = value.trim().to_ascii_lowercase();
    if v == "none" || v == "auto" {
        return None;
    }
    let n = |s: &str| s.trim().parse::<f32>().ok();
    let points = if let Some(px) = v.strip_suffix("px") {
        n(px)
    } else if let Some(pt) = v.strip_suffix("pt") {
        n(pt)
    } else if let Some(em) = v.strip_suffix("em").or_else(|| v.strip_suffix("rem")) {
        n(em).map(|f| f * 16.0)
    } else {
        n(&v)
    }?;
    // A width or gap outside this range is not a page, it is a mistake or a
    // deliberate attempt to push everything off the screen.
    Some(points.clamp(0.0, 4000.0))
}

/// A line height as a multiple of the size.
fn line_multiple(value: &str) -> Option<f32> {
    let v = value.trim().to_ascii_lowercase();
    if let Some(px) = v.strip_suffix("px") {
        // A fixed line height is turned into a multiple of 16, the size the
        // text starts at, so it still means something when the size changes.
        let n = px.trim().parse::<f32>().ok()?;
        return Some((n / 16.0).clamp(1.0, 2.5));
    }
    let n = v.parse::<f32>().ok()?;
    Some(n.clamp(1.0, 2.5))
}

/// Is this a property that describes how a page is laid out, rather than how
/// text is drawn?
fn is_known_layout_property(name: &str) -> bool {
    matches!(
        name,
        "display"
            | "position"
            | "float"
            | "clear"
            | "flex"
            | "flex-direction"
            | "flex-wrap"
            | "align-items"
            | "justify-content"
            | "gap"
            | "row-gap"
            | "column-gap"
            | "margin"
            | "margin-top"
            | "margin-left"
            | "margin-right"
            | "padding"
            | "padding-top"
            | "padding-left"
            | "padding-right"
            | "line-clamp"
            | "order"
            | "aspect-ratio"
            | "grid"
            | "grid-template-columns"
            | "grid-template-rows"
            | "grid-area"
            | "top"
            | "left"
            | "right"
            | "bottom"
            | "z-index"
            | "overflow"
            | "overflow-x"
            | "overflow-y"
            | "transform"
            | "transition"
            | "animation"
            | "box-shadow"
            | "border"
            | "border-radius"
            | "cursor"
            | "opacity"
            | "visibility"
            | "pointer-events"
            | "content"
            | "filter"
            | "backdrop-filter"
            | "clip-path"
            | "will-change"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_colour_for_the_whole_page_is_read() {
        let r = read("body { color: #1a1a1f; background: #ffffff; }");
        assert_eq!(r.color, Some((0x1a, 0x1a, 0x1f)));
        assert_eq!(r.background, Some((0xff, 0xff, 0xff)));
        assert!(r.anything());
    }

    #[test]
    fn a_short_colour_and_a_named_one_are_both_read() {
        assert_eq!(read("body{color:#abc}").color, Some((0xaa, 0xbb, 0xcc)));
        assert_eq!(read("body{color:white}").color, Some((255, 255, 255)));
        assert_eq!(read("body{color:rgb(10, 20, 30)}").color, Some((10, 20, 30)));
    }

    #[test]
    fn a_size_in_pixels_points_or_a_multiple_are_all_read() {
        assert_eq!(read("body{font-size:18px}").size, Some(18.0));
        assert_eq!(read("body{font-size:14pt}").size, Some(14.0));
        assert_eq!(read("html{font-size:1.25rem}").size, Some(20.0));
    }

    #[test]
    fn a_size_that_would_make_text_unreadable_is_ignored() {
        // A stylesheet that sets 1px text is either broken or an attempt to
        // hide something, and neither is a thing to do.
        assert_eq!(read("body{font-size:1px}").size, None);
        assert_eq!(read("body{font-size:900px}").size, None);
    }

    #[test]
    fn a_line_height_is_turned_into_a_multiple() {
        assert_eq!(read("body{line-height:1.8}").line_height, Some(1.8));
        // A fixed height is read against the starting size.
        assert_eq!(read("body{line-height:24px}").line_height, Some(1.5));
        // A line height of zero would put every line on top of the last.
        assert_eq!(read("body{line-height:0.1}").line_height, Some(1.0));
    }

    #[test]
    fn a_width_is_kept_inside_a_range_a_page_can_use() {
        assert_eq!(read("body{max-width:700px}").width, Some(700.0));
        // A width of a million is not a page, it is an attempt to break one.
        assert_eq!(read("body{max-width:999999px}").width, Some(4000.0));
        // "auto" means the page decides, which is what it already does.
        assert_eq!(read("body{max-width:auto}").width, None);
    }

    #[test]
    fn a_layout_rule_is_counted_and_not_guessed_at() {
        let r = read("body { display: grid; position: sticky; gap: 4px; }");
        assert!(r.ignored_declarations >= 3, "{r:?}");
        // And it changed nothing about how text is drawn.
        assert!(!r.anything());
        assert!(r.summary().contains("laid out a page"), "{}", r.summary());
    }

    #[test]
    fn a_rule_for_one_element_is_skipped_whole_and_counted() {
        let r = read("h1 { color: red; } body { color: blue; }");
        // The h1 rule cannot be applied, so it does not colour the page.
        assert_eq!(r.color, Some((0, 0, 255)));
        assert_eq!(r.ignored_selectors, 1);
    }

    #[test]
    fn comments_are_taken_out_before_anything_is_read() {
        // A comment may hold a brace, which would otherwise unbalance the file.
        let r = read("/* } { color: red; } */ body { color: #010203; }");
        assert_eq!(r.color, Some((1, 2, 3)));
    }

    #[test]
    fn an_unterminated_comment_runs_to_the_end_as_a_browser_does() {
        let r = read("body { color: red; } /* this never ends");
        assert_eq!(r.color, Some((255, 0, 0)));
    }

    #[test]
    fn a_media_block_is_skipped_rather_than_flattened() {
        // Flattening it would apply rules meant for a condition this cannot
        // check, which is worse than not applying them.
        let r = read("@media print { body { color: red; } }");
        assert_eq!(r.color, None);
    }

    #[test]
    fn the_last_answer_for_a_rule_is_the_one_that_stays() {
        let r = read("body{color:#000} body{color:#fff}");
        assert_eq!(r.color, Some((255, 255, 255)));
    }

    #[test]
    fn a_stylesheet_this_cannot_use_says_so_plainly() {
        // An empty stylesheet says nothing changed and nothing was left out.
        let empty = read("");
        assert!(!empty.anything());
        assert_eq!(empty.summary(), "nothing in it changes how text looks here");
        // One that only describes a layout says nothing changed *and* how much
        // it left out, so a person is not left wondering why it did nothing.
        let r = read("body { display: flex; }");
        assert!(!r.anything());
        assert!(r.summary().starts_with("nothing in it changes how text looks here"), "{}", r.summary());
        assert!(r.summary().contains("laid out a page"), "{}", r.summary());
    }

    #[test]
    fn a_broken_stylesheet_does_not_panic() {
        for broken in ["{", "}", "body{", "body}", "", ":::", "@", "body{color:}"] {
            let _ = read(broken);
        }
    }

    #[test]
    fn a_colour_that_is_not_one_is_left_alone() {
        assert_eq!(read("body{color:notacolour}").color, None);
        assert_eq!(read("body{color:#12345}").color, None);
        assert_eq!(read("body{color:rgb(1,2)}").color, None);
    }

    #[test]
    fn the_summary_lists_what_was_used() {
        let r = read("body { color: #fff; font-size: 18px; max-width: 700px; }");
        let s = r.summary();
        assert!(s.contains("colour"), "{s}");
        assert!(s.contains("size"), "{s}");
        assert!(s.contains("width"), "{s}");
    }
}
