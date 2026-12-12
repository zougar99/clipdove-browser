//! A small HTML reader. It is not a web engine: it walks the tags, throws
//! away scripts and styles, keeps the visible text, headings, lists, links and
//! quotes, and resolves every link against the page's own address so clicking
//! one goes to the right place.

use crate::model::{Block, Document, Span};

pub struct ParseResult {
    pub doc: Document,
}

struct LinkTarget {
    href: String,
}

pub fn parse(html: &str, url: &str, fallback_title: &str) -> ParseResult {
    let mut cleaned = strip_invisible(html);
    // On a big page the first thing in the file is usually the site's own
    // menu. If the page marks its main part, start reading there.
    if cleaned.len() > 40_000 {
        let lower = cleaned.to_ascii_lowercase();
        let fence = ["<main", "<article", "role=\"main\"", "id=\"content\"", "id=\"mw-content-text\""]
            .iter()
            .filter_map(|m| lower.find(m))
            .min();
        if let Some(at) = fence {
            if at > 600 {
                cleaned = cleaned[at..].to_string();
            }
        }
    }
    let cleaned = cleaned;
    let title = extract_title(html).unwrap_or_else(|| fallback_title.to_string());

    let mut blocks: Vec<Block> = Vec::new();
    let mut inline: Vec<Span> = Vec::new();
    let mut current: String = String::new();
    let mut pending_space = false;

    // Styling state.
    let mut bold = 0i32;
    let mut italic = 0i32;
    let mut code = 0i32;
    let mut link: Option<LinkTarget> = None;
    // The block kind being filled.
    let mut pending_heading: Option<u8> = None;
    let mut pending_quote = false;
    let mut list_stack: Vec<ListKind> = Vec::new();
    let mut pending_item: Option<String> = None;
    let mut pre_text: Option<String> = None;
    // The form being filled, if the walker is inside one.
    let mut open_form: Option<(String, String, Vec<crate::model::Field>)> = None;
    // The last thing that read like a label, so a field with no `value` has
    // something to be called by. A page label is usually the text just
    // before its input.
    let mut last_text: String = String::new();

    let bytes = cleaned.as_bytes();
    let mut i = 0usize;

    while i < bytes.len() {
        let ch = cleaned[i..].chars().next().unwrap();
        if ch == '<' {
            // A tag or a comment.
            if cleaned[i..].starts_with("<!--") {
                if let Some(end) = cleaned[i..].find("-->") {
                    i += end + 3;
                    continue;
                }
                i += 3;
                continue;
            }
            let Some(close) = find_tag_end(&cleaned, i) else {
                i += 1;
                continue;
            };
            let raw = &cleaned[i + 1..close];
            i = close + 1;
            let raw = raw.trim();
            if raw.is_empty() || raw.starts_with('!') || raw.starts_with('?') {
                continue;
            }
            let closing = raw.starts_with('/');
            let body = raw.trim_start_matches('/').trim_end_matches('/');
            let mut it = body.splitn(2, char::is_whitespace);
            let name = it.next().unwrap_or("").to_ascii_lowercase();
            let attrs = it.next().unwrap_or("");

            match name.as_str() {
                "br" => {
                    flush(&mut inline, &mut current, &mut blocks, &mut pending_heading, &mut pending_quote, &mut pending_item);
                }
                "b" | "strong" => {
                    flush_run(&mut current, bold, italic, code, link.as_ref(), &mut inline);
                    if closing {
                        bold -= 1;
                    } else {
                        bold += 1;
                    }
                }
                "i" | "em" | "cite" => {
                    flush_run(&mut current, bold, italic, code, link.as_ref(), &mut inline);
                    if closing {
                        italic -= 1;
                    } else {
                        italic += 1;
                    }
                }
                "code" | "kbd" | "samp" => {
                    flush_run(&mut current, bold, italic, code, link.as_ref(), &mut inline);
                    if closing {
                        code -= 1;
                    } else {
                        code += 1;
                    }
                }
                "pre" => {
                    if closing {
                        if let Some(t) = pre_text.take() {
                            let trimmed = t.trim_matches('\n').to_string();
                            if !trimmed.trim().is_empty() {
                                blocks.push(Block::Pre(trimmed));
                            }
                        }
                    } else {
                        flush(&mut inline, &mut current, &mut blocks, &mut pending_heading, &mut pending_quote, &mut pending_item);
                        pre_text = Some(String::new());
                    }
                }
                "a" => {
                    flush_run(&mut current, bold, italic, code, link.as_ref(), &mut inline);
                    if closing {
                        link = None;
                    } else if let Some(href) = attr(attrs, "href") {
                        let href = decode_entities(&href);
                        let href = href.trim();
                        if !href.is_empty() && !href.starts_with("javascript:") && !href.starts_with('#') {
                            link = Some(LinkTarget { href: resolve_url(url, href) });
                        }
                    }
                }
                "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                    flush(&mut inline, &mut current, &mut blocks, &mut pending_heading, &mut pending_quote, &mut pending_item);
                    if closing {
                        pending_heading = None;
                    } else {
                        pending_heading = Some(name[1..].parse::<u8>().unwrap_or(2));
                        bold += 1;
                    }
                }
                "p" | "div" | "section" | "article" | "header" | "footer" | "main" | "figure" | "figcaption"
                | "tr" | "table" | "body" | "html" => {
                    flush(&mut inline, &mut current, &mut blocks, &mut pending_heading, &mut pending_quote, &mut pending_item);
                }
                "blockquote" => {
                    flush(&mut inline, &mut current, &mut blocks, &mut pending_heading, &mut pending_quote, &mut pending_item);
                    pending_quote = !closing;
                }
                "ul" | "ol" | "menu" => {
                    flush(&mut inline, &mut current, &mut blocks, &mut pending_heading, &mut pending_quote, &mut pending_item);
                    if closing {
                        list_stack.pop();
                    } else {
                        list_stack.push(if name == "ol" { ListKind::Ordered(0) } else { ListKind::Bullet });
                    }
                }
                "li" => {
                    flush(&mut inline, &mut current, &mut blocks, &mut pending_heading, &mut pending_quote, &mut pending_item);
                    if !closing {
                        let marker = match list_stack.last_mut() {
                            Some(ListKind::Ordered(n)) => {
                                *n += 1;
                                format!("{}.", n)
                            }
                            _ => "•".to_string(),
                        };
                        pending_item = Some(marker);
                    }
                }
                "hr" => {
                    flush(&mut inline, &mut current, &mut blocks, &mut pending_heading, &mut pending_quote, &mut pending_item);
                    blocks.push(Block::Rule);
                }
                "form" => {
                    flush(&mut inline, &mut current, &mut blocks, &mut pending_heading, &mut pending_quote, &mut pending_item);
                    if closing {
                        if let Some((action, method, fields)) = open_form.take() {
                            if !fields.is_empty() {
                                blocks.push(Block::Form(crate::model::Form {
                                    action,
                                    method,
                                    fields,
                                }));
                            }
                        }
                    } else {
                        // No `action` means "send it back to this page", which
                        // is how a site that posts to itself is written.
                        let raw = attr(attrs, "action").map(|a| decode_entities(&a)).unwrap_or_default();
                        let raw = if raw.trim().is_empty() { url.to_string() } else { raw };
                        let action = resolve_url(url, &raw);
                        let method = attr(attrs, "method")
                            .map(|m| m.trim().to_ascii_lowercase())
                            .unwrap_or_else(|| "get".to_string());
                        open_form = Some((action, method, Vec::new()));
                    }
                }
                "input" => {
                    if let Some((_, _, fields)) = open_form.as_mut() {
                        let kind = attr(attrs, "type")
                            .map(|t| t.trim().to_ascii_lowercase())
                            .unwrap_or_else(|| "text".to_string());
                        // These never carry a value a person can see or edit.
                        if matches!(
                            kind.as_str(),
                            "hidden" | "text" | "password" | "email" | "search" | "tel" | "url"
                                | "number" | "submit"
                        ) {
                            let name = attr(attrs, "name").unwrap_or_default();
                            let value = attr(attrs, "value").map(|v| decode_entities(&v)).unwrap_or_default();
                            let label = match attr(attrs, "aria-label").or_else(|| attr(attrs, "placeholder")) {
                                Some(l) => decode_entities(&l),
                                None => last_text.clone(),
                            };
                            fields.push(crate::model::Field { name, label, kind, value });
                        }
                    }
                }
                "textarea" => {
                    if let Some((_, _, fields)) = open_form.as_mut() {
                        let name = attr(attrs, "name").unwrap_or_default();
                        let label = match attr(attrs, "aria-label").or_else(|| attr(attrs, "placeholder")) {
                            Some(l) => decode_entities(&l),
                            None => last_text.clone(),
                        };
                        fields.push(crate::model::Field {
                            name,
                            label,
                            kind: "text".to_string(),
                            value: String::new(),
                        });
                    }
                }
                "img" => {
                    let alt = attr(attrs, "alt").map(|a| decode_entities(&a)).unwrap_or_default();
                    let alt = alt.trim();
                    if !alt.is_empty() {
                        flush(&mut inline, &mut current, &mut blocks, &mut pending_heading, &mut pending_quote, &mut pending_item);
                        blocks.push(Block::Picture(alt.to_string()));
                    }
                }
                "td" | "th" => {
                    push_text(&mut current, &mut pending_space, " ");
                    flush(&mut inline, &mut current, &mut blocks, &mut pending_heading, &mut pending_quote, &mut pending_item);
                }
                _ => {}
            }
            continue;
        }

        // Visible text.
        let next = cleaned[i..].chars().next().unwrap();
        if let Some(pre) = pre_text.as_mut() {
            pre.push(next);
            i += next.len_utf8();
            continue;
        }
        if next.is_whitespace() {
            pending_space = true;
            i += next.len_utf8();
            continue;
        }
        push_text(&mut current, &mut pending_space, &next.to_string());
        if next == ' ' || next == '\n' {
            // A word boundary: what came before it can be a field's label.
            if !current.trim().is_empty() {
                last_text = current.trim().to_string();
            }
        }
        i += next.len_utf8();
    }
    flush(&mut inline, &mut current, &mut blocks, &mut pending_heading, &mut pending_quote, &mut pending_item);

    if blocks.is_empty() {
        blocks.push(Block::Paragraph(vec![Span::text("This page had no readable text.")]));
    }

    ParseResult {
        doc: Document { title, url: url.to_string(), blocks, notice: None },
    }
}

enum ListKind {
    Bullet,
    Ordered(u32),
}

fn push_text(current: &mut String, pending_space: &mut bool, text: &str) {
    if *pending_space && !current.is_empty() {
        current.push(' ');
    }
    *pending_space = false;
    current.push_str(text);
}

/// Move whatever plain text is pending into the inline run list, keeping the
/// styling in force at this point.
fn flush_run(
    current: &mut String,
    bold: i32,
    italic: i32,
    code: i32,
    link: Option<&LinkTarget>,
    inline: &mut Vec<Span>,
) {
    if current.is_empty() {
        return;
    }
    let text = std::mem::take(current);
    let link_href = link.map(|l| l.href.clone());
    match inline.last_mut() {
        Some(last)
            if last.bold == (bold > 0)
                && last.italic == (italic > 0)
                && last.code == (code > 0)
                && last.link == link_href =>
        {
            last.text.push_str(&text);
        }
        _ => inline.push(Span {
            text,
            bold: bold > 0,
            italic: italic > 0,
            code: code > 0,
            link: link_href,
        }),
    }
}

/// End the current block: the pending run becomes the last span, then the
/// whole run list becomes one block of the kind in force.
fn flush(
    inline: &mut Vec<Span>,
    current: &mut String,
    blocks: &mut Vec<Block>,
    heading: &mut Option<u8>,
    quote: &mut bool,
    item: &mut Option<String>,
) {
    if !current.is_empty() {
        let text = std::mem::take(current);
        match inline.last_mut() {
            Some(last) => last.text.push_str(&text),
            None => inline.push(Span::text(text)),
        }
    }
    if inline.is_empty() {
        return;
    }
    let spans = std::mem::take(inline);
    if let Some(level) = *heading {
        blocks.push(Block::Heading(level, spans));
        return;
    }
    if let Some(marker) = item.take() {
        blocks.push(Block::Item { marker, spans, depth: 0 });
        return;
    }
    if *quote {
        blocks.push(Block::Quote(spans));
        return;
    }
    blocks.push(Block::Paragraph(spans));
}

/// Remove everything that isn't visible to a reader. Removing one region can
/// join two pieces of text so that a new tag appears, so this repeats until
/// the whole page has been looked at.
fn strip_invisible(html: &str) -> String {
    let mut current = html.to_string();
    for _ in 0..24 {
        let (next, changed) = strip_invisible_once(&current);
        current = next;
        if !changed {
            break;
        }
    }
    current
}

fn strip_invisible_once(html: &str) -> (String, bool) {
    let lower = html.to_ascii_lowercase();
    let mut out = String::with_capacity(html.len());
    let mut changed = false;
    let mut i = 0usize;
    while i < html.len() {
        let mut skipped = false;
        for tag in ["script", "style", "noscript", "svg", "template", "head"] {
            let open = format!("<{}", tag);
            if lower[i..].starts_with(&open) {
                let rest = &lower[i..];
                let head_end = rest.find('>').map(|e| e + 1).unwrap_or(rest.len());
                if rest[..head_end].trim_end().ends_with("/>") {
                    // An empty element such as <noscript />: drop just it.
                    out.push_str(&html[i + head_end..i + head_end]);
                    i += head_end;
                    changed = true;
                    skipped = true;
                    break;
                }
                let close = format!("</{}", tag);
                match lower[i..].find(&close) {
                    Some(rel) => {
                        let after = i + rel;
                        let end = lower[after..].find('>').map(|e| after + e + 1).unwrap_or(html.len());
                        i = end;
                        changed = true;
                        skipped = true;
                    }
                    None => {
                        // Never opened and never closed: leave it; a stray
                        // word in an attribute isn't worth destroying a page.
                        i += open.len();
                        skipped = true;
                    }
                }
                break;
            }
        }
        if skipped {
            continue;
        }
        let ch = html[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    (out, changed)
}

fn find_tag_end(s: &str, start: usize) -> Option<usize> {
    let mut quote: Option<char> = None;
    // Start after the opening '<', then the first '>' outside quotes ends it.
    for (off, ch) in s[start + 1..].char_indices() {
        match quote {
            Some(q) => {
                if ch == q {
                    quote = None;
                }
            }
            None => match ch {
                '"' | '\'' => quote = Some(ch),
                '>' => return Some(start + 1 + off),
                '<' => return None,
                _ => {}
            },
        }
    }
    None
}

fn extract_title(html: &str) -> Option<String> {
    let lower = html.to_ascii_lowercase();
    let start = lower.find("<title")?;
    let open_end = lower[start..].find('>')? + start + 1;
    let end = lower[open_end..].find("</title>")? + open_end;
    let title = decode_entities(&html[open_end..end]);
    let title = title.split_whitespace().collect::<Vec<_>>().join(" ");
    if title.is_empty() {
        None
    } else {
        Some(title)
    }
}

pub fn attr(attrs: &str, name: &str) -> Option<String> {
    let lower = attrs.to_ascii_lowercase();
    let mut from = 0usize;
    while let Some(pos) = lower[from..].find(name) {
        let at = from + pos;
        let before_ok = at == 0 || lower.as_bytes()[at - 1].is_ascii_whitespace();
        let after = at + name.len();
        if before_ok {
            let rest = &attrs[after..];
            let trimmed = rest.trim_start();
            if let Some(value) = trimmed.strip_prefix('=') {
                let v = value.trim_start();
                if let Some(quote) = v.chars().next().filter(|c| *c == '"' || *c == '\'') {
                    if let Some(end) = v[1..].find(quote) {
                        return Some(v[1..1 + end].to_string());
                    }
                } else {
                    let end = v.find(|c: char| c.is_whitespace()).unwrap_or(v.len());
                    return Some(v[..end].to_string());
                }
            }
        }
        from = after;
        if from >= lower.len() {
            break;
        }
    }
    None
}

pub fn decode_entities(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(pos) = rest.find('&') {
        out.push_str(&rest[..pos]);
        rest = &rest[pos..];
        let semi = rest.find(';').filter(|s| *s <= 10);
        let Some(semi) = semi else {
            out.push('&');
            rest = &rest[1..];
            continue;
        };
        let entity = &rest[1..semi];
        let decoded = match entity {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            "nbsp" => Some(' '),
            "hellip" => Some('…'),
            "mdash" => Some('—'),
            "ndash" => Some('–'),
            "copy" => Some('©'),
            "reg" => Some('®'),
            "trade" => Some('™'),
            "laquo" => Some('«'),
            "raquo" => Some('»'),
            "middot" => Some('·'),
            "bull" => Some('•'),
            "rsquo" | "lsquo" => Some('\''),
            "ldquo" | "rdquo" => Some('"'),
            "deg" => Some('°'),
            "eacute" => Some('é'),
            _ => None,
        };
        if let Some(ch) = decoded {
            out.push(ch);
            rest = &rest[semi + 1..];
            continue;
        }
        if let Some(num) = entity.strip_prefix("#x").or_else(|| entity.strip_prefix("#X")) {
            if let Ok(v) = u32::from_str_radix(num, 16) {
                if let Some(ch) = char::from_u32(v) {
                    out.push(ch);
                    rest = &rest[semi + 1..];
                    continue;
                }
            }
        }
        if let Some(num) = entity.strip_prefix('#') {
            if let Ok(v) = num.parse::<u32>() {
                if let Some(ch) = char::from_u32(v) {
                    out.push(ch);
                    rest = &rest[semi + 1..];
                    continue;
                }
            }
        }
        out.push('&');
        rest = &rest[1..];
    }
    out.push_str(rest);
    out
}

/// Turn a link found on a page into an absolute address.
pub fn resolve_url(base: &str, href: &str) -> String {
    let href = href.trim();
    if href.starts_with("http://") || href.starts_with("https://") || href.starts_with("bwc://") {
        return href.to_string();
    }
    if let Some(rest) = href.strip_prefix("//") {
        let scheme = base.split("://").next().unwrap_or("https");
        return format!("{scheme}://{rest}");
    }
    let (scheme, after_scheme) = match base.split_once("://") {
        Some((s, r)) => (s, r),
        None => return href.to_string(),
    };
    let (authority, path) = match after_scheme.find('/') {
        Some(pos) => (&after_scheme[..pos], &after_scheme[pos..]),
        None => (after_scheme, "/"),
    };
    if href.starts_with('/') {
        return format!("{scheme}://{authority}{href}");
    }
    // Relative to the current folder.
    let dir = match path.rfind('/') {
        Some(pos) => &path[..=pos],
        None => "/",
    };
    let mut segments: Vec<&str> = dir.split('/').collect();
    segments.pop();
    for part in href.split('/') {
        match part {
            "." | "" => {}
            ".." => {
                segments.pop();
            }
            other => segments.push(other),
        }
    }
    format!("{scheme}://{authority}/{}", segments.join("/"))
}

pub fn strip_tags_to_text(html: &str) -> String {
    let cleaned = strip_invisible(html);
    let mut out = String::new();
    let mut in_tag = false;
    for ch in cleaned.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => {
                in_tag = false;
                out.push(' ');
            }
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    decode_entities(&out).split_whitespace().collect::<Vec<_>>().join(" ")
}
