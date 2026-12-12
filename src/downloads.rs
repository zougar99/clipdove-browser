//! Files a page offers, and what happened to them.
//!
//! A browser has a downloads list: what was asked for, where it went, whether
//! it arrived, and how big it was. This keeps that list and the naming rules
//! that go with it - a name is cleaned of anything a file system dislikes, a
//! second copy of the same name gets " (2)" instead of overwriting the first,
//! and nothing is ever written outside the folder the person chose.

/// Where a download stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// Asked for, not started.
    Waiting,
    /// Bytes are arriving.
    Running,
    /// Arrived whole.
    Done,
    /// Stopped, with a reason kept in the row.
    Failed,
    /// Stopped by the person.
    Cancelled,
}

impl State {
    pub fn is_finished(self) -> bool {
        matches!(self, State::Done | State::Failed | State::Cancelled)
    }

    pub fn word(self) -> &'static str {
        match self {
            State::Waiting => "waiting",
            State::Running => "downloading",
            State::Done => "done",
            State::Failed => "failed",
            State::Cancelled => "cancelled",
        }
    }
}

/// One row of the list.
#[derive(Clone, Debug)]
pub struct Download {
    /// The address it came from, so the row can be clicked to see it again.
    pub url: String,
    /// The plain file name, never a path.
    pub file_name: String,
    /// Bytes received so far.
    pub received: u64,
    /// Bytes expected, when the site said. None means "it did not say".
    pub expected: Option<u64>,
    pub state: State,
    /// Why it stopped, when it did not arrive.
    pub reason: String,
    /// Seconds since the epoch it was asked for.
    pub started: u64,
}

impl Download {
    /// How far along, from 0.0 to 1.0. A download whose size the site never
    /// stated reports 0.0 until it finishes, rather than pretending.
    pub fn progress(&self) -> f32 {
        match self.expected {
            Some(0) | None => {
                if self.state == State::Done {
                    1.0
                } else {
                    0.0
                }
            }
            Some(total) => (self.received as f32 / total as f32).clamp(0.0, 1.0),
        }
    }

    /// A line for the screen: "3.2 MB of 9.8 MB".
    pub fn size_line(&self) -> String {
        match self.expected {
            Some(total) => format!("{} of {}", human_bytes(self.received), human_bytes(total)),
            None => human_bytes(self.received),
        }
    }
}

/// The downloads list.
#[derive(Clone, Debug, Default)]
pub struct Downloads {
    rows: Vec<Download>,
}

/// How many finished downloads are remembered.
pub const KEEP_FINISHED: usize = 200;

impl Downloads {
    pub fn new() -> Downloads {
        Downloads::default()
    }

    pub fn rows(&self) -> &[Download] {
        &self.rows
    }

    pub fn active_count(&self) -> usize {
        self.rows.iter().filter(|d| !d.state.is_finished()).count()
    }

    /// Add a download that has just been asked for.
    pub fn start(&mut self, url: &str, file_name: &str, expected: Option<u64>, started: u64) -> usize {
        self.rows.push(Download {
            url: url.to_string(),
            file_name: safe_file_name(file_name),
            received: 0,
            expected,
            state: State::Waiting,
            reason: String::new(),
            started,
        });
        self.rows.len() - 1
    }

    /// The size the site announced, learned once the answer is in. Kept
    /// apart from `start` because the request has to be made before the site
    /// can say how big the file is.
    pub fn expect(&mut self, i: usize, expected: Option<u64>) {
        if let Some(d) = self.rows.get_mut(i) {
            d.expected = expected;
        }
    }

    /// Put a stopped row back in the list as a new one, so picking a download
    /// up again is visible rather than a row that quietly starts moving.
    ///
    /// The old row stays, marked as it was: a download that was stopped and
    /// then picked up is two things that happened, and hiding the first would
    /// lose the reason the file is in two halves.
    pub fn restart(&mut self, i: usize) -> Option<usize> {
        let old = self.rows.get(i)?.clone();
        self.rows.push(Download {
            url: old.url,
            // The same name, because the part file on disk is that name: a
            // new name would make the resume start from nothing.
            file_name: old.file_name,
            received: 0,
            expected: old.expected,
            state: State::Waiting,
            reason: String::new(),
            started: crate::storage::now_secs(),
        });
        Some(self.rows.len() - 1)
    }

    /// Report progress on a row.
    pub fn advance(&mut self, i: usize, received: u64) {
        if let Some(d) = self.rows.get_mut(i) {
            if d.state == State::Waiting {
                d.state = State::Running;
            }
            if d.state == State::Running {
                d.received = received;
            }
        }
    }

    /// Mark a row as arrived. A download that arrived is trimmed if the list
    /// has grown past what is kept.
    pub fn finish(&mut self, i: usize, received: u64) {
        if let Some(d) = self.rows.get_mut(i) {
            d.state = State::Done;
            d.received = received;
            if d.expected.is_none() {
                d.expected = Some(received);
            }
        }
        self.trim();
    }

    pub fn fail(&mut self, i: usize, reason: &str) {
        if let Some(d) = self.rows.get_mut(i) {
            d.state = State::Failed;
            d.reason = reason.to_string();
        }
        self.trim();
    }

    pub fn cancel(&mut self, i: usize) {
        if let Some(d) = self.rows.get_mut(i) {
            if !d.state.is_finished() {
                d.state = State::Cancelled;
                d.reason = "you stopped it".to_string();
            }
        }
    }

    /// Forget the finished rows, keeping anything still running.
    pub fn clear_finished(&mut self) {
        self.rows.retain(|d| !d.state.is_finished());
    }

    /// Whether anything is still running, which is what keeps the window
    /// asking for repaints.
    pub fn any_running(&self) -> bool {
        self.rows.iter().any(|d| d.state == State::Running || d.state == State::Waiting)
    }

    fn trim(&mut self) {
        let finished = self.rows.iter().filter(|d| d.state.is_finished()).count();
        if finished <= KEEP_FINISHED {
            return;
        }
        let mut to_drop = finished - KEEP_FINISHED;
        self.rows.retain(|d| {
            if to_drop > 0 && d.state.is_finished() {
                to_drop -= 1;
                false
            } else {
                true
            }
        });
    }
}

/// Turn whatever the site called the file into a name that is safe to create.
///
/// Everything that is a path separator, a control code, or one of the
/// characters Windows refuses becomes a dash. Dots at the end are dropped
/// (Windows will not make the file), reserved device names get a dash in front,
/// and the whole thing is kept short enough for every file system.
pub fn safe_file_name(raw: &str) -> String {
    // Drop the query and the fragment first, so a name like
    // "a-b-c-d-e-f-g-h.txt" is not cut at its own '?' - there is none - and
    // "photo.png?w=800" still ends up as "photo.png".
    let without_query = raw.split(['?', '#']).next().unwrap_or("");
    // Then keep only the last part of whatever path came with it.
    let raw = without_query.rsplit(['/', '\\']).next().unwrap_or("");

    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        let bad = ch.is_control()
            || matches!(ch, '<' | '>' | ':' | '"' | '|' | '?' | '*' | '/' | '\\' | '\0');
        if bad {
            out.push('-');
        } else {
            out.push(ch);
        }
    }

    // Trim space and dots from both ends: Windows silently drops them, and a
    // name of only dots means "this folder".
    let trimmed = out.trim().trim_matches('.').trim();
    let mut name = trimmed.to_string();
    if name.is_empty() {
        name = "download".to_string();
    }

    // Windows refuses these names outright, with or without an extension.
    const RESERVED: [&str; 22] = [
        "con", "prn", "aux", "nul", "com1", "com2", "com3", "com4", "com5", "com6", "com7",
        "com8", "com9", "lpt1", "lpt2", "lpt3", "lpt4", "lpt5", "lpt6", "lpt7", "lpt8", "lpt9",
    ];
    let stem = name.split('.').next().unwrap_or("").to_ascii_lowercase();
    if RESERVED.contains(&stem.as_str()) {
        name = format!("_{name}");
    }

    // Keep the whole name under 150 characters, so a slightly longer folder
    // path still fits inside a file system's 255-byte limit.
    if name.chars().count() > 150 {
        let mut kept: String = name.chars().take(150).collect();
        while kept.ends_with('.') {
            kept.pop();
        }
        name = kept;
    }
    name
}

/// A name that does not already exist in `taken`, by adding " (2)", " (3)".
///
/// The extension stays at the end: `notes.txt` becomes `notes (2).txt`.
pub fn unique_name(wanted: &str, taken: &[String]) -> String {
    let wanted = safe_file_name(wanted);
    if !taken.iter().any(|t| t.eq_ignore_ascii_case(&wanted)) {
        return wanted;
    }
    let (stem, ext) = match wanted.rfind('.') {
        Some(dot) if dot > 0 => (&wanted[..dot], &wanted[dot..]),
        _ => (wanted.as_str(), ""),
    };
    let mut n = 2;
    loop {
        let candidate = format!("{stem} ({n}){ext}");
        if !taken.iter().any(|t| t.eq_ignore_ascii_case(&candidate)) {
            return candidate;
        }
        n += 1;
        if n > 9999 {
            // Give up on pretty numbering rather than loop for ever.
            return format!("{stem}-{}{ext}", taken.len() + 1);
        }
    }
}

/// Bytes said the way a person reads them.
pub fn human_bytes(n: u64) -> String {
    const KB: u64 = 1024;
    const MB: u64 = 1024 * KB;
    const GB: u64 = 1024 * MB;
    if n >= GB {
        format!("{:.1} GB", n as f64 / GB as f64)
    } else if n >= MB {
        format!("{:.1} MB", n as f64 / MB as f64)
    } else if n >= KB {
        format!("{:.0} KB", n as f64 / KB as f64)
    } else {
        format!("{n} bytes")
    }
}

/// A rough guess at a file's name from its address, for when the site does not
/// say. Returns "download" when the address has nothing name-like in it.
pub fn name_from_url(url: &str) -> String {
    // Strip the scheme, then the host: everything after the first '/' of the
    // path is the only part that can name a file. A bare host names nothing.
    let without_scheme = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
        .unwrap_or(url);
    let without_query = without_scheme.split(['?', '#']).next().unwrap_or("");
    let Some((_host, path)) = without_query.split_once('/') else {
        // No path at all: "https://example.com".
        return "download".to_string();
    };
    let last = path.rsplit('/').next().unwrap_or("");
    let name = safe_file_name(last);
    if name.is_empty() || name == "download" {
        "download".to_string()
    } else {
        name
    }
}

#[cfg(test)]
mod chunk_tests {
    use super::Chunked;

    #[test]
    fn a_chunked_body_comes_out_as_the_file_it_wraps() {
        let mut d = Chunked::new();
        let raw = b"7\r\nhello, \r\n6\r\nworld!\r\n0\r\n\r\n";
        assert_eq!(d.push(raw), b"hello, world!");
    }

    #[test]
    fn a_frame_split_across_two_reads_is_still_one_frame() {
        let mut d = Chunked::new();
        let mut out = Vec::new();
        // The length line arrives, then the bytes, then the terminator.
        out.extend_from_slice(&d.push(b"7\r\nhel"));
        out.extend_from_slice(&d.push(b"lo, "));
        out.extend_from_slice(&d.push(b"\r\n6\r\nworld!\r\n0\r\n\r\n"));
        assert_eq!(out, b"hello, world!");
    }

    #[test]
    fn a_chunk_extension_is_not_part_of_the_length() {
        let mut d = Chunked::new();
        // `5;name=value` means "five bytes", the rest is a note to a proxy.
        assert_eq!(d.push(b"5;name=value\r\nhello\r\n0\r\n\r\n"), b"hello");
    }

    #[test]
    fn an_uppercase_length_is_read() {
        let mut d = Chunked::new();
        assert_eq!(d.push(b"A\r\nabcdefghij\r\n0\r\n\r\n"), b"abcdefghij");
    }

    #[test]
    fn half_a_frame_at_the_end_is_not_handed_back() {
        let mut d = Chunked::new();
        assert_eq!(d.push(b"9\r\nshort"), b"".to_vec());
        // What is left is dropped: half a frame is not data.
        assert_eq!(d.finish(), b"".to_vec());
    }

    #[test]
    fn a_body_that_is_not_chunked_at_all_gives_nothing() {
        let mut d = Chunked::new();
        assert_eq!(d.push(b"just some bytes, no length line"), b"".to_vec());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_can_never_carry_a_path() {
        assert_eq!(safe_file_name("../../etc/passwd"), "passwd");
        assert_eq!(safe_file_name("/a/b/c/report.pdf"), "report.pdf");
        assert_eq!(safe_file_name("C:\\Users\\me\\file.txt"), "file.txt");
        assert_eq!(safe_file_name("what?file=name.zip"), "what");
        assert_eq!(safe_file_name("photo.png?w=800"), "photo.png");
        for raw in ["../../x", "/etc/x", "..\\..\\x"] {
            let n = safe_file_name(raw);
            assert!(!n.contains('/') && !n.contains('\\') && n != ".." && n != ".", "{raw} -> {n}");
        }
    }

    #[test]
    fn characters_a_file_system_refuses_become_dashes() {
        // '?' and '#' start a query/fragment in an address, so a name never
        // contains one; the rest are characters a file system refuses.
        assert_eq!(safe_file_name("a<b>c:d\"e|f*g.txt"), "a-b-c-d-e-f-g.txt");
        assert_eq!(safe_file_name("a<b>c:d\"e|f*g"), "a-b-c-d-e-f-g");
        assert_eq!(safe_file_name("tab\there.txt"), "tab-here.txt");
    }

    #[test]
    fn dots_and_spaces_at_the_ends_are_dropped() {
        assert_eq!(safe_file_name("  file.txt  "), "file.txt");
        assert_eq!(safe_file_name("file.txt..."), "file.txt");
        assert_eq!(safe_file_name("..."), "download");
        assert_eq!(safe_file_name(""), "download");
        assert_eq!(safe_file_name("   "), "download");
    }

    #[test]
    fn a_device_name_is_not_created() {
        assert_eq!(safe_file_name("CON"), "_CON");
        assert_eq!(safe_file_name("nul.txt"), "_nul.txt");
        assert_eq!(safe_file_name("com1.zip"), "_com1.zip");
        // A name that merely starts with one is fine.
        assert_eq!(safe_file_name("console.txt"), "console.txt");
    }

    #[test]
    fn a_very_long_name_is_shortened() {
        let long = "x".repeat(400) + ".txt";
        let n = safe_file_name(&long);
        assert!(n.chars().count() <= 150, "got {} characters", n.chars().count());
    }

    #[test]
    fn a_second_copy_of_a_name_gets_a_number_instead_of_overwriting() {
        let taken = vec!["notes.txt".to_string()];
        assert_eq!(unique_name("notes.txt", &taken), "notes (2).txt");
        let taken = vec!["notes.txt".to_string(), "notes (2).txt".to_string()];
        assert_eq!(unique_name("notes.txt", &taken), "notes (3).txt");
        // The extension stays at the end.
        let taken = vec!["a.b.c.zip".to_string()];
        assert_eq!(unique_name("a.b.c.zip", &taken), "a.b.c (2).zip");
        // A name with no extension still works.
        let taken = vec!["README".to_string()];
        assert_eq!(unique_name("README", &taken), "README (2)");
        // Nothing taken means nothing changes.
        assert_eq!(unique_name("fresh.png", &[]), "fresh.png");
    }

    #[test]
    fn the_comparison_ignores_case_so_windows_cannot_overwrite() {
        let taken = vec!["Photo.PNG".to_string()];
        assert_eq!(unique_name("photo.png", &taken), "photo (2).png");
    }

    #[test]
    fn a_download_list_reports_its_progress_honestly() {
        let mut d = Downloads::new();
        let i = d.start("https://example.com/big.zip", "big.zip", Some(1000), 1);
        assert_eq!(d.rows()[i].state, State::Waiting);
        assert_eq!(d.rows()[i].progress(), 0.0);

        d.advance(i, 250);
        assert_eq!(d.rows()[i].state, State::Running);
        assert_eq!(d.rows()[i].progress(), 0.25);
        assert_eq!(d.rows()[i].size_line(), "250 bytes of 1000 bytes");
        assert_eq!(d.active_count(), 1);
        assert!(d.any_running());

        d.finish(i, 1000);
        assert_eq!(d.rows()[i].state, State::Done);
        assert_eq!(d.rows()[i].progress(), 1.0);
        assert_eq!(d.active_count(), 0);
        assert!(!d.any_running());
    }

    #[test]
    fn a_download_whose_size_was_never_stated_does_not_invent_one() {
        let mut d = Downloads::new();
        let i = d.start("https://example.com/x", "x", None, 1);
        d.advance(i, 500);
        assert_eq!(d.rows()[i].progress(), 0.0, "unknown size must not read as done");
        d.finish(i, 500);
        assert_eq!(d.rows()[i].expected, Some(500));
        assert_eq!(d.rows()[i].progress(), 1.0);
    }

    #[test]
    fn a_finished_download_cannot_be_advanced_or_cancelled() {
        let mut d = Downloads::new();
        let i = d.start("https://example.com/x", "x", Some(10), 1);
        d.fail(i, "the site hung up");
        assert_eq!(d.rows()[i].state, State::Failed);
        assert_eq!(d.rows()[i].reason, "the site hung up");
        d.advance(i, 99);
        assert_eq!(d.rows()[i].received, 0);
        d.cancel(i);
        assert_eq!(d.rows()[i].state, State::Failed);
    }

    #[test]
    fn clearing_finished_rows_leaves_the_running_ones() {
        let mut d = Downloads::new();
        let a = d.start("https://e/1", "1", Some(1), 1);
        let b = d.start("https://e/2", "2", Some(1), 1);
        d.finish(a, 1);
        d.advance(b, 0);
        d.clear_finished();
        assert_eq!(d.rows().len(), 1);
        assert_eq!(d.rows()[0].file_name, "2");
    }

    #[test]
    fn the_list_does_not_grow_for_ever() {
        let mut d = Downloads::new();
        for _ in 0..(KEEP_FINISHED + 30) {
            let row = d.start("https://e/x", "x", Some(1), 1);
            d.finish(row, 1);
        }
        assert_eq!(d.rows().len(), KEEP_FINISHED);
    }

    #[test]
    fn sizes_read_the_way_a_person_says_them() {
        assert_eq!(human_bytes(512), "512 bytes");
        assert_eq!(human_bytes(2048), "2 KB");
        assert_eq!(human_bytes(3 * 1024 * 1024), "3.0 MB");
        assert_eq!(human_bytes(2 * 1024 * 1024 * 1024), "2.0 GB");
    }

    #[test]
    fn a_name_can_be_guessed_from_an_address() {
        assert_eq!(name_from_url("https://example.com/files/report.pdf"), "report.pdf");
        assert_eq!(name_from_url("https://example.com/"), "download");
        assert_eq!(name_from_url("https://example.com"), "download");
        assert_eq!(name_from_url("https://example.com/a.png?x=1"), "a.png");
    }
}

/// Reading a body the site sent in chunks.
///
/// `Transfer-Encoding: chunked` means the body arrives as a series of
/// `<hex length>\r\n<bytes>\r\n` frames, with a zero-length frame at the end.
/// A downloader that ignores this writes the frame headers into the file -
/// which is how a `.zip` arrives as a corrupt file that still looks the right
/// size.
///
/// This keeps what it has not yet been able to make sense of, so a frame
/// split across two socket reads is still read correctly.
#[derive(Clone, Debug, Default)]
pub struct Chunked {
    /// The bytes still waiting to be understood, from the last push.
    pending: Vec<u8>,
    done: bool,
}

impl Chunked {
    pub fn new() -> Chunked {
        Chunked::default()
    }

    /// Add what arrived, and return the bytes that are now whole.
    pub fn push(&mut self, fresh: &[u8]) -> Vec<u8> {
        if self.done {
            return Vec::new();
        }
        self.pending.extend_from_slice(fresh);
        let mut out = Vec::new();
        loop {
            // A frame starts with its length in hex, then CRLF.
            let Some(line_end) = find(&self.pending, b"\r\n") else { break };
            let line = String::from_utf8_lossy(&self.pending[..line_end]).to_string();
            let size_text = line.split(';').next().unwrap_or("").trim().to_string();
            let Ok(size) = usize::from_str_radix(&size_text, 16) else {
                // Not a length: the body is not what it claimed to be. Keep
                // nothing rather than write nonsense into the file.
                self.pending.clear();
                self.done = true;
                break;
            };
            if size == 0 {
                self.pending.clear();
                self.done = true;
                break;
            }
            let start = line_end + 2;
            if self.pending.len() < start + size + 2 {
                // The frame has not finished arriving.
                break;
            }
            out.extend_from_slice(&self.pending[start..start + size]);
            // Drop the frame and its trailing CRLF.
            self.pending.drain(..start + size + 2);
        }
        out
    }

    /// Anything left when the connection closed.
    ///
    /// A body that stopped mid-frame is *not* handed back as if it were whole:
    /// half a frame is not data, and writing it would put a fragment of the
    /// file's own framing into the file. The bytes are dropped and the caller
    /// sees a file shorter than it promised.
    pub fn finish(&mut self) -> Vec<u8> {
        self.pending.clear();
        self.done = true;
        Vec::new()
    }
}

fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || hay.len() < needle.len() {
        return None;
    }
    hay.windows(needle.len()).position(|w| w == needle)
}
