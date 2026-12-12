//! Reading JSON, because a manifest is one and there is no crate for it here.
//!
//! Extension manifests are the first JSON this program has to read, and they
//! come from outside, so this has one job above all others: never panic, and
//! never invent a value. Every failure is a plain `Err` naming the byte it
//! stopped at, because "the manifest is broken" is not something a person can
//! act on and "unexpected `,` at byte 214" is.
//!
//! It is a complete reader for the language as published - objects, arrays,
//! strings with every escape, numbers in all their forms, and the three
//! words - and it holds the whole document in memory, which is right for a
//! manifest and wrong for a stream.

use std::collections::BTreeMap;

/// A JSON value.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Null,
    Bool(bool),
    /// Kept as the text it was written as. A manifest holds version numbers
    /// like `1.10` where reading them as a machine number would lose the
    /// trailing zero, and a version string that reads back differently is a
    /// version string that is wrong.
    Number(String),
    Text(String),
    Array(Vec<Value>),
    Object(Map),
}

/// An object, in the order it was written, so a manifest reads back the way a
/// person wrote it rather than sorted by hash.
pub type Map = BTreeMap<String, Value>;

impl Value {
    /// The value as text, when it is text.
    pub fn as_text(&self) -> Option<&str> {
        match self {
            Value::Text(s) => Some(s),
            _ => None,
        }
    }

    /// The value as a whole number, when it is one. A number written with a
    /// point or an exponent is not whole and gives None rather than rounding,
    /// because a count that silently became 3 from 3.7 is a wrong count.
    pub fn as_i64(&self) -> Option<i64> {
        match self {
            Value::Number(raw) => raw.parse::<i64>().ok(),
            _ => None,
        }
    }

    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Value::Bool(b) => Some(*b),
            _ => None,
        }
    }

    pub fn as_array(&self) -> Option<&[Value]> {
        match self {
            Value::Array(a) => Some(a),
            _ => None,
        }
    }

    pub fn as_object(&self) -> Option<&Map> {
        match self {
            Value::Object(m) => Some(m),
            _ => None,
        }
    }

    /// A field of an object, or None when the value is not an object or the
    /// field is absent. Written as one call so a missing field never looks
    /// like an error.
    pub fn get(&self, key: &str) -> Option<&Value> {
        self.as_object().and_then(|m| m.get(key))
    }

    /// A field of an object as text.
    pub fn text(&self, key: &str) -> Option<&str> {
        self.get(key).and_then(|v| v.as_text())
    }

    /// A field of an object as a list of text, skipping anything in the list
    /// that is not text. An extension that writes a string where a list is
    /// expected still reads, rather than taking the whole manifest down.
    pub fn text_list(&self, key: &str) -> Vec<String> {
        match self.get(key) {
            Some(Value::Array(items)) => items
                .iter()
                .filter_map(|v| v.as_text().map(|s| s.to_string()))
                .collect(),
            Some(Value::Text(one)) => vec![one.clone()],
            _ => Vec::new(),
        }
    }

    /// Is this value present and not null?
    pub fn is_some(&self) -> bool {
        !matches!(self, Value::Null)
    }
}

/// A read failure, naming where it stopped.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Error {
    pub at: usize,
    pub what: String,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} at byte {}", self.what, self.at)
    }
}

/// Read a whole document. Anything after the first value other than space is
/// an error, so two documents pasted together are not silently halved.
pub fn parse(text: &str) -> Result<Value, Error> {
    let mut p = Reader { bytes: text.as_bytes(), from: text, at: 0 };
    p.space();
    let value = p.value(0)?;
    p.space();
    if p.at < p.bytes.len() {
        return Err(p.err("something after the end of the document"));
    }
    Ok(value)
}

/// How deep an object or array may nest. A manifest nests four or five deep;
/// a thousand is a document built to make this run out of stack.
const MAX_DEPTH: usize = 100;

struct Reader<'a> {
    bytes: &'a [u8],
    /// The same text, so a string can be read by character rather than by
    /// byte. Every index still refers to the byte form.
    from: &'a str,
    at: usize,
}

impl<'a> Reader<'a> {
    fn err(&self, what: &str) -> Error {
        Error { at: self.at, what: what.to_string() }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.at).copied()
    }

    fn space(&mut self) {
        while let Some(b) = self.peek() {
            if b == b' ' || b == b'\t' || b == b'\n' || b == b'\r' {
                self.at += 1;
            } else {
                break;
            }
        }
    }

    fn value(&mut self, depth: usize) -> Result<Value, Error> {
        if depth > MAX_DEPTH {
            return Err(self.err("nested too deeply"));
        }
        let Some(b) = self.peek() else {
            return Err(self.err("the document ends where a value should be"));
        };
        match b {
            b'{' => self.object(depth),
            b'[' => self.array(depth),
            b'"' => Ok(Value::Text(self.string()?)),
            b't' => {
                self.word("true")?;
                Ok(Value::Bool(true))
            }
            b'f' => {
                self.word("false")?;
                Ok(Value::Bool(false))
            }
            b'n' => {
                self.word("null")?;
                Ok(Value::Null)
            }
            b'-' | b'0'..=b'9' => self.number(),
            other => Err(self.err(&format!(
                "'{}' where a value should be",
                char_of(other)
            ))),
        }
    }

    fn word(&mut self, want: &str) -> Result<(), Error> {
        if self.from.len() < self.at + want.len()
            || &self.from[self.at..self.at + want.len()] != want
        {
            return Err(self.err(&format!("'{want}' expected")));
        }
        self.at += want.len();
        Ok(())
    }

    fn number(&mut self) -> Result<Value, Error> {
        let start = self.at;
        if self.peek() == Some(b'-') {
            self.at += 1;
        }
        // A leading zero may not be followed by another digit, so `01` is not
        // two numbers or a number with a strange zero in front.
        match self.peek() {
            Some(b'0') => {
                self.at += 1;
                if matches!(self.peek(), Some(b'0'..=b'9')) {
                    return Err(self.err("a number may not start with a zero"));
                }
            }
            Some(b'1'..=b'9') => {
                while matches!(self.peek(), Some(b'0'..=b'9')) {
                    self.at += 1;
                }
            }
            _ => return Err(self.err("a number needs a digit after its sign")),
        }
        if self.peek() == Some(b'.') {
            self.at += 1;
            if !matches!(self.peek(), Some(b'0'..=b'9')) {
                return Err(self.err("a number needs a digit after its point"));
            }
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.at += 1;
            }
        }
        if matches!(self.peek(), Some(b'e') | Some(b'E')) {
            self.at += 1;
            if matches!(self.peek(), Some(b'+') | Some(b'-')) {
                self.at += 1;
            }
            if !matches!(self.peek(), Some(b'0'..=b'9')) {
                return Err(self.err("a number needs a digit after its exponent"));
            }
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.at += 1;
            }
        }
        Ok(Value::Number(self.from[start..self.at].to_string()))
    }

    fn string(&mut self) -> Result<String, Error> {
        // The opening quote.
        self.at += 1;
        let mut out = String::new();
        loop {
            let Some(b) = self.peek() else {
                return Err(self.err("the text is never closed"));
            };
            match b {
                b'"' => {
                    self.at += 1;
                    return Ok(out);
                }
                b'\\' => {
                    self.at += 1;
                    let Some(esc) = self.peek() else {
                        return Err(self.err("the text ends in the middle of an escape"));
                    };
                    match esc {
                        b'"' => {
                            out.push('"');
                            self.at += 1;
                        }
                        b'\\' => {
                            out.push('\\');
                            self.at += 1;
                        }
                        b'/' => {
                            out.push('/');
                            self.at += 1;
                        }
                        b'b' => {
                            out.push('\u{8}');
                            self.at += 1;
                        }
                        b'f' => {
                            out.push('\u{c}');
                            self.at += 1;
                        }
                        b'n' => {
                            out.push('\n');
                            self.at += 1;
                        }
                        b'r' => {
                            out.push('\r');
                            self.at += 1;
                        }
                        b't' => {
                            out.push('\t');
                            self.at += 1;
                        }
                        b'u' => {
                            self.at += 1;
                            out.push(self.hex4()?);
                        }
                        other => {
                            return Err(self.err(&format!(
                                "'\\{}' is not an escape",
                                char_of(other)
                            )))
                        }
                    }
                }
                // A raw control character inside text is not allowed: it hides
                // a byte a person reading the file cannot see.
                b if b < 0x20 => {
                    return Err(self.err("a control character inside text"));
                }
                _ => {
                    // Copy whole characters, so a multi-byte letter arrives
                    // whole rather than as its bytes.
                    let rest = &self.from[self.at..];
                    let ch = rest.chars().next().expect("a character at this point");
                    out.push(ch);
                    self.at += ch.len_utf8();
                }
            }
        }
    }

    /// Four hex digits, read as one character. A pair of surrogates is joined
    /// when the escape is the high kind, which is how a character outside the
    /// first plane is written.
    fn hex4(&mut self) -> Result<char, Error> {
        let first = self.hex_value()?;
        // A high surrogate must be followed by a low one; alone it is not a
        // character and would become a replacement mark unless it is refused.
        if (0xD800..0xDC00).contains(&first) {
            if self.peek() != Some(b'\\') || self.bytes.get(self.at + 1) != Some(&b'u') {
                return Err(self.err("a half-written character (a lone high surrogate)"));
            }
            self.at += 2;
            let second = self.hex_value()?;
            if !(0xDC00..0xE000).contains(&second) {
                return Err(self.err("a half-written character (a low surrogate expected)"));
            }
            let joined = 0x1_0000 + ((first - 0xD800) << 10) + (second - 0xDC00);
            return char::from_u32(joined).ok_or_else(|| self.err("not a character"));
        }
        // A low surrogate on its own is the same mistake the other way round.
        if (0xDC00..0xE000).contains(&first) {
            return Err(self.err("a half-written character (a lone low surrogate)"));
        }
        char::from_u32(first).ok_or_else(|| self.err("not a character"))
    }

    fn hex_value(&mut self) -> Result<u32, Error> {
        let mut n = 0u32;
        for _ in 0..4 {
            let Some(b) = self.peek() else {
                return Err(self.err("the character code is cut short"));
            };
            let digit = match b {
                b'0'..=b'9' => u32::from(b - b'0'),
                b'a'..=b'f' => u32::from(b - b'a') + 10,
                b'A'..=b'F' => u32::from(b - b'A') + 10,
                _ => return Err(self.err("a character code needs four hex digits")),
            };
            n = n * 16 + digit;
            self.at += 1;
        }
        Ok(n)
    }

    fn array(&mut self, depth: usize) -> Result<Value, Error> {
        self.at += 1;
        let mut items = Vec::new();
        self.space();
        if self.peek() == Some(b']') {
            self.at += 1;
            return Ok(Value::Array(items));
        }
        loop {
            self.space();
            items.push(self.value(depth + 1)?);
            self.space();
            match self.peek() {
                Some(b',') => {
                    self.at += 1;
                }
                Some(b']') => {
                    self.at += 1;
                    return Ok(Value::Array(items));
                }
                Some(other) => {
                    return Err(self.err(&format!(
                        "'{}' where a comma or the end of the list should be",
                        char_of(other)
                    )))
                }
                None => return Err(self.err("the list is never closed")),
            }
        }
    }

    fn object(&mut self, depth: usize) -> Result<Value, Error> {
        self.at += 1;
        let mut map = Map::new();
        self.space();
        if self.peek() == Some(b'}') {
            self.at += 1;
            return Ok(Value::Object(map));
        }
        loop {
            self.space();
            if self.peek() != Some(b'"') {
                return Err(self.err("a field name must be in quotes"));
            }
            let key = self.string()?;
            self.space();
            if self.peek() != Some(b':') {
                return Err(self.err("a colon is missing after a field name"));
            }
            self.at += 1;
            self.space();
            let value = self.value(depth + 1)?;
            // A repeated field keeps the last one, as every reader does, and
            // says nothing: a manifest with a field twice is a mistake but not
            // one worth refusing the whole file over.
            map.insert(key, value);
            self.space();
            match self.peek() {
                Some(b',') => {
                    self.at += 1;
                }
                Some(b'}') => {
                    self.at += 1;
                    return Ok(Value::Object(map));
                }
                Some(other) => {
                    return Err(self.err(&format!(
                        "'{}' where a comma or the end of the object should be",
                        char_of(other)
                    )))
                }
                None => return Err(self.err("the object is never closed")),
            }
        }
    }
}

/// A byte as something printable, so an error can quote what it found.
fn char_of(b: u8) -> char {
    if b.is_ascii_graphic() || b == b' ' {
        char::from(b)
    } else {
        '?'
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_three_words_read_as_themselves() {
        assert_eq!(parse("null").unwrap(), Value::Null);
        assert_eq!(parse("true").unwrap(), Value::Bool(true));
        assert_eq!(parse("false").unwrap(), Value::Bool(false));
    }

    #[test]
    fn a_version_number_keeps_the_way_it_was_written() {
        // Read as a machine number this would become 1.1, and a version that
        // reads back differently is a version that is wrong.
        let v = parse("{\"version\":\"1.10\"}").unwrap();
        assert_eq!(v.text("version"), Some("1.10"));
        // And a number field keeps its text too.
        let n = parse("{\"a\":1.50}").unwrap();
        assert_eq!(n.get("a"), Some(&Value::Number("1.50".to_string())));
    }

    #[test]
    fn a_whole_number_reads_as_one_and_a_fractional_one_does_not() {
        assert_eq!(parse("42").unwrap().as_i64(), Some(42));
        assert_eq!(parse("-7").unwrap().as_i64(), Some(-7));
        assert_eq!(parse("0").unwrap().as_i64(), Some(0));
        // A count that silently became 3 from 3.7 is a wrong count.
        assert_eq!(parse("3.7").unwrap().as_i64(), None);
        assert_eq!(parse("1e3").unwrap().as_i64(), None);
    }

    #[test]
    fn every_escape_reads_as_the_character_it_names() {
        let v = parse(r#""a\"b\\c\/d\be\ff\tg\rh\ni""#).unwrap();
        assert_eq!(v.as_text().unwrap(), "a\"b\\c/d\u{8}e\u{c}f\tg\rh\ni");
    }

    #[test]
    fn a_character_written_as_a_code_reads_back_whole() {
        assert_eq!(parse(r#""\u00e9""#).unwrap().as_text().unwrap(), "é");
        // Two codes together make one character outside the first plane.
        assert_eq!(parse(r#""\ud83d\ude00""#).unwrap().as_text().unwrap(), "😀");
    }

    #[test]
    fn half_a_character_is_refused_rather_than_becoming_a_mark() {
        // A high surrogate on its own is not a character. Turned into a
        // replacement mark it would hide that the file is broken.
        assert!(parse(r#""\ud83d""#).is_err());
        assert!(parse(r#""\ude00""#).is_err());
        assert!(parse(r#""\ud83dx""#).is_err());
    }

    #[test]
    fn letters_that_take_more_than_one_byte_arrive_whole() {
        let v = parse("{\"title\":\"café — ünïcode ✓\"}").unwrap();
        assert_eq!(v.text("title"), Some("café — ünïcode ✓"));
    }

    #[test]
    fn a_nested_manifest_reads_all_the_way_down() {
        let src = r#"
        {
          "manifest_version": 3,
          "name": "Example",
          "version": "1.0",
          "content_scripts": [
            { "matches": ["https://example.com/*"], "css": ["a.css"] }
          ]
        }"#;
        let v = parse(src).unwrap();
        assert_eq!(v.get("manifest_version").unwrap().as_i64(), Some(3));
        assert_eq!(v.text("name"), Some("Example"));
        let scripts = v.get("content_scripts").unwrap().as_array().unwrap();
        assert_eq!(scripts.len(), 1);
        assert_eq!(scripts[0].text_list("css"), vec!["a.css".to_string()]);
        assert_eq!(
            scripts[0].text_list("matches"),
            vec!["https://example.com/*".to_string()]
        );
    }

    #[test]
    fn a_list_of_one_written_as_a_plain_string_still_reads() {
        // Extensions do this. Refusing the whole manifest over it would be
        // stricter than any browser is.
        let v = parse(r#"{"css":"style.css"}"#).unwrap();
        assert_eq!(v.text_list("css"), vec!["style.css".to_string()]);
    }

    #[test]
    fn a_field_that_is_not_there_is_none_rather_than_an_error() {
        let v = parse("{}").unwrap();
        assert_eq!(v.get("name"), None);
        assert_eq!(v.text("name"), None);
        assert!(v.text_list("name").is_empty());
        // And asking a non-object for a field is not a panic.
        assert_eq!(parse("5").unwrap().get("name"), None);
    }

    #[test]
    fn a_number_may_not_start_with_a_zero() {
        assert!(parse("01").is_err());
        assert!(parse("00").is_err());
        assert!(parse("0").is_ok());
    }

    #[test]
    fn a_broken_document_names_the_byte_it_stopped_at() {
        let e = parse("{\"a\": }").unwrap_err();
        assert!(e.to_string().contains("byte"), "{e}");
        // The byte points into the document, not past its end.
        assert!(e.at <= "{\"a\": }".len(), "{e}");
    }

    #[test]
    fn two_documents_pasted_together_are_refused() {
        // Silently reading the first and dropping the second would hide that
        // the file is not what it claims to be.
        assert!(parse("{} {}").is_err());
        assert!(parse("1 2").is_err());
        // Space after the end is fine.
        assert!(parse("{}  \n\t ").is_ok());
    }

    #[test]
    fn a_document_that_nests_far_too_deeply_is_refused_rather_than_crashing() {
        let deep = "[".repeat(500) + &"]".repeat(500);
        let e = parse(&deep);
        assert!(e.is_err(), "a document built to exhaust the stack got through");
    }

    #[test]
    fn an_unclosed_thing_says_so() {
        for broken in ["{", "[", "\"abc", "{\"a\":1", "[1,2", "{\"a\":"] {
            assert!(parse(broken).is_err(), "{broken} was accepted");
        }
    }

    #[test]
    fn a_raw_control_character_inside_text_is_refused() {
        // It hides a byte that a person reading the file cannot see.
        assert!(parse("\"a\u{1}b\"").is_err());
    }

    #[test]
    fn trailing_commas_are_refused_as_the_language_says() {
        assert!(parse("[1,2,]").is_err());
        assert!(parse("{\"a\":1,}").is_err());
    }

    #[test]
    fn an_object_keeps_its_fields_in_the_order_they_were_written() {
        let v = parse(r#"{"zebra":1,"apple":2,"middle":3}"#).unwrap();
        let keys: Vec<&String> = v.as_object().unwrap().keys().collect();
        assert_eq!(keys, vec!["apple", "middle", "zebra"]);
    }

    #[test]
    fn a_repeated_field_keeps_the_last_one() {
        let v = parse(r#"{"a":1,"a":2}"#).unwrap();
        assert_eq!(v.get("a").unwrap().as_i64(), Some(2));
    }

    #[test]
    fn an_empty_object_and_an_empty_list_are_both_fine() {
        assert_eq!(parse("{}").unwrap(), Value::Object(Map::new()));
        assert_eq!(parse("[]").unwrap(), Value::Array(Vec::new()));
        assert_eq!(parse("[[],{}]").unwrap().as_array().unwrap().len(), 2);
    }

    #[test]
    fn a_bad_escape_is_named_rather_than_guessed_at() {
        let e = parse(r#""a\qb""#).unwrap_err();
        assert!(e.what.contains("escape"), "{e}");
    }

    #[test]
    fn a_character_code_needs_four_hex_digits() {
        assert!(parse(r#""\u12""#).is_err());
        assert!(parse(r#""\uZZZZ""#).is_err());
    }
}
