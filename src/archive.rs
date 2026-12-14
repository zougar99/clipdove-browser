//! Reading a zip, because every extension is one.
//!
//! Firefox ships an extension as `.xpi` and Chrome as `.crx`; both are a zip
//! with a different name on the front of it (a `.crx` has a short header
//! before the zip starts). To install one, this program has to get
//! `manifest.json` and the stylesheets out of that archive without a crate for
//! it.
//!
//! The reader is deliberately small and deliberately suspicious. An archive
//! from outside is exactly the kind of file that is built to make a reader
//! misbehave, so:
//!
//! * Nothing is believed from the header that the data can contradict. A size
//!   that claims a gigabyte is refused before anything is allocated.
//! * A name that could climb out of the folder - `../`, an absolute path, a
//!   Windows drive - is refused, not cleaned up. A silently renamed file is a
//!   file whose name in the panel is a lie.
//! * Only the two compression methods a zip may use for an extension are
//!   handled: stored and deflated. Anything else is refused by number rather
//!   than guessed at.
//!
//! It reads the archive whole into memory. An extension is small; a file that
//! is not small is refused at `MAX_ARCHIVE` rather than streamed.

use std::collections::BTreeMap;

/// The largest archive this will look at. A browser extension is measured in
/// kilobytes; ten megabytes is already far past generous.
pub const MAX_ARCHIVE: usize = 10 * 1024 * 1024;

/// The largest a single file in an archive may be once unpacked. This is the
/// guard against a small archive that expands without end, which is the
/// oldest trick there is.
pub const MAX_FILE: usize = 8 * 1024 * 1024;

/// Why an archive was refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Error {
    pub why: String,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.why)
    }
}

fn fail<T>(why: impl Into<String>) -> Result<T, Error> {
    Err(Error { why: why.into() })
}

/// A file in the archive, named and with its bytes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub bytes: Vec<u8>,
}

impl Entry {
    /// The bytes as text, when they are text. A file that is not valid text is
    /// not something to show half of.
    pub fn text(&self) -> Option<String> {
        if self.bytes.is_empty() {
            return Some(String::new());
        }
        String::from_utf8(self.bytes.clone()).ok()
    }
}

/// Everything in the archive, by name.
#[derive(Clone, Debug, Default)]
pub struct Archive {
    entries: BTreeMap<String, Entry>,
}

impl Archive {
    /// Read an archive. The bytes are the whole file as it was written, header
    /// and all.
    pub fn read(bytes: &[u8]) -> Result<Archive, Error> {
        if bytes.len() > MAX_ARCHIVE {
            return fail(format!(
                "the archive is {} bytes, and this will look at no more than {MAX_ARCHIVE}",
                bytes.len()
            ));
        }
        let zip_start = skip_crx_header(bytes)?;
        let zip = &bytes[zip_start..];
        if zip.len() < 22 {
            return fail("the file is too short to be an archive");
        }

        // The directory at the end says where every file is. Reading it first
        // is what lets a name be checked before a byte of the file is read.
        let dir = find_directory(zip)?;
        let mut archive = Archive::default();
        let mut at = dir.start;
        let end = dir.start + dir.size;
        if end > zip.len() {
            return fail("the list of files points past the end of the archive");
        }
        let mut seen = 0usize;
        while at + 46 <= end && seen < dir.count {
            if &zip[at..at + 4] != b"PK\x01\x02" {
                return fail("the list of files is damaged");
            }
            let method = u16::from_le_bytes([zip[at + 10], zip[at + 11]]);
            let packed = u32::from_le_bytes([zip[at + 20], zip[at + 21], zip[at + 22], zip[at + 23]]) as usize;
            let unpacked = u32::from_le_bytes([zip[at + 24], zip[at + 25], zip[at + 26], zip[at + 27]]) as usize;
            let name_len = u16::from_le_bytes([zip[at + 28], zip[at + 29]]) as usize;
            let extra_len = u16::from_le_bytes([zip[at + 30], zip[at + 31]]) as usize;
            let comment_len = u16::from_le_bytes([zip[at + 32], zip[at + 33]]) as usize;
            let local = u32::from_le_bytes([zip[at + 42], zip[at + 43], zip[at + 44], zip[at + 45]]) as usize;
            if at + 46 + name_len > end {
                return fail("a file name in the list runs past the list");
            }
            let name = String::from_utf8_lossy(&zip[at + 46..at + 46 + name_len]).to_string();
            at += 46 + name_len + extra_len + comment_len;

            // A folder. Nothing to unpack, and nothing to remember.
            if name.ends_with('/') {
                continue;
            }
            let safe = safe_name(&name)?;
            if unpacked > MAX_FILE {
                return fail(format!(
                    "{safe} says it unpacks to {unpacked} bytes, past the {MAX_FILE} this will allow"
                ));
            }
            let bytes = take_file(zip, local, method, packed, unpacked, &safe)?;
            archive
                .entries
                .insert(safe.clone(), Entry { name: safe, bytes });
            seen += 1;
        }
        if archive.entries.is_empty() {
            return fail("the archive holds no files");
        }
        Ok(archive)
    }

    /// One file by name.
    pub fn get(&self, name: &str) -> Option<&Entry> {
        self.entries.get(name)
    }

    /// The `manifest.json`, which every extension has at its root.
    pub fn manifest(&self) -> Result<String, Error> {
        let entry = self
            .get("manifest.json")
            .ok_or_else(|| Error { why: "the archive has no manifest.json at its root".to_string() })?;
        entry
            .text()
            .ok_or_else(|| Error { why: "manifest.json is not text this can read".to_string() })
    }

    pub fn names(&self) -> Vec<&str> {
        self.entries.keys().map(|s| s.as_str()).collect()
    }

    pub fn count(&self) -> usize {
        self.entries.len()
    }
}

/// A `.crx` has a short header before the zip starts. Find where the zip does.
fn skip_crx_header(bytes: &[u8]) -> Result<usize, Error> {
    if bytes.len() >= 4 && &bytes[..4] == b"PK\x03\x04" {
        return Ok(0);
    }
    if bytes.len() >= 12 && &bytes[..4] == b"Cr24" {
        // Version 2 puts the lengths as two 32-bit numbers; version 3 puts one
        // 32-bit length. Both then have a signature, then the zip.
        let format = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);
        let header = match format {
            2 => {
                let key = u32::from_le_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]) as usize;
                let sig = u32::from_le_bytes([bytes[12], bytes[13], bytes[14], bytes[15]]) as usize;
                16usize.saturating_add(key).saturating_add(sig)
            }
            3 => {
                let sig = u32::from_le_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]) as usize;
                12usize.saturating_add(sig)
            }
            other => return fail(format!("this .crx says it is version {other}, which this does not read")),
        };
        if header + 4 > bytes.len() {
            return fail("the .crx header runs past the end of the file");
        }
        if &bytes[header..header + 4] != b"PK\x03\x04" {
            return fail("there is no archive after the .crx header");
        }
        return Ok(header);
    }
    fail("this file is not a zip, a .xpi, or a .crx")
}

struct Directory {
    start: usize,
    size: usize,
    count: usize,
}

/// Find the list of files, which is at the end and ends with its own address.
fn find_directory(zip: &[u8]) -> Result<Directory, Error> {
    // The end record is 22 bytes plus a comment of up to 65,535.
    let lowest = zip.len().saturating_sub(22 + 65_535);
    let mut at = zip.len() - 22;
    loop {
        if &zip[at..at + 4] == b"PK\x05\x06" {
            let count = u16::from_le_bytes([zip[at + 10], zip[at + 11]]) as usize;
            let size = u32::from_le_bytes([zip[at + 12], zip[at + 13], zip[at + 14], zip[at + 15]]) as usize;
            let start = u32::from_le_bytes([zip[at + 16], zip[at + 17], zip[at + 18], zip[at + 19]]) as usize;
            if start.saturating_add(size) > zip.len() {
                return fail("the list of files points outside the archive");
            }
            return Ok(Directory { start, size, count });
        }
        if at == lowest {
            break;
        }
        at -= 1;
    }
    fail("the archive has no list of files at its end")
}

/// Read one file's bytes out of the archive.
fn take_file(
    zip: &[u8],
    local: usize,
    method: u16,
    packed: usize,
    unpacked: usize,
    name: &str,
) -> Result<Vec<u8>, Error> {
    if local + 30 > zip.len() {
        return fail(format!("{name} points past the end of the archive"));
    }
    if &zip[local..local + 4] != b"PK\x03\x04" {
        return fail(format!("{name} does not start where the list says it does"));
    }
    let name_len = u16::from_le_bytes([zip[local + 26], zip[local + 27]]) as usize;
    let extra_len = u16::from_le_bytes([zip[local + 28], zip[local + 29]]) as usize;
    let start = local + 30 + name_len + extra_len;
    let end = start.saturating_add(packed);
    if end > zip.len() {
        return fail(format!("{name} runs past the end of the archive"));
    }
    let raw = &zip[start..end];

    match method {
        // Stored: the bytes are the file.
        0 => {
            if raw.len() != unpacked {
                return fail(format!(
                    "{name} says it is {unpacked} bytes but holds {}",
                    raw.len()
                ));
            }
            Ok(raw.to_vec())
        }
        // Deflated: the usual way.
        8 => {
            let out = inflate(raw).ok_or_else(|| Error {
                why: format!("{name} could not be unpacked; the archive may be damaged"),
            })?;
            // The size the list gave must be the size that came out. A
            // difference means the archive is lying, and a lie about size is
            // how an archive makes a reader allocate without end.
            if out.len() != unpacked {
                return fail(format!(
                    "{name} unpacks to {} bytes but the list says {unpacked}",
                    out.len()
                ));
            }
            Ok(out)
        }
        other => fail(format!(
            "{name} is packed with method {other}, and this reads only stored and deflated files"
        )),
    }
}

/// Inflate a raw deflate stream.
fn inflate(data: &[u8]) -> Option<Vec<u8>> {
    use std::io::Read;
    let mut out = Vec::new();
    // The stream inside a zip has no zlib wrapper, so the raw decoder is the
    // one that reads it.
    let mut d = flate2::read::DeflateDecoder::new(data);
    let mut buf = [0u8; 8192];
    loop {
        match d.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                out.extend_from_slice(&buf[..n]);
                // Stop before the output can pass what a single file may be,
                // whatever the list claimed.
                if out.len() > MAX_FILE {
                    return None;
                }
            }
            Err(_) => return None,
        }
    }
    Some(out)
}

/// A name that cannot climb out of the folder it is unpacked into.
///
/// Refused rather than cleaned: a name that was silently changed is a name the
/// panel would show wrongly, and an archive that tries this is not one to keep.
fn safe_name(name: &str) -> Result<String, Error> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return fail("the archive holds a file with no name");
    }
    // A backslash is a separator on Windows, so a name with one can climb out
    // on that system even though it looks harmless here.
    if trimmed.contains('\\') {
        return fail(format!("{trimmed} has a backslash in its name"));
    }
    if trimmed.starts_with('/') {
        return fail(format!("{trimmed} is named as though from the top of the disk"));
    }
    // A drive letter: `C:` and the like.
    let bytes = trimmed.as_bytes();
    if bytes.len() >= 2 && bytes[1] == b':' && bytes[0].is_ascii_alphabetic() {
        return fail(format!("{trimmed} is named as though it has a drive"));
    }
    for piece in trimmed.split('/') {
        if piece == ".." {
            return fail(format!("{trimmed} climbs out of the folder it belongs in"));
        }
        if piece == "." || piece.is_empty() {
            return fail(format!("{trimmed} has an empty part in its name"));
        }
    }
    Ok(trimmed.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Build a stored (uncompressed) zip, so the tests have a real archive
    /// without needing a compressor.
    fn stored_zip(files: &[(&str, &str)]) -> Vec<u8> {
        let mut out: Vec<u8> = Vec::new();
        let mut dir: Vec<u8> = Vec::new();
        for (name, body) in files {
            let local = out.len();
            out.extend_from_slice(b"PK\x03\x04");
            out.extend_from_slice(&20u16.to_le_bytes()); // version
            out.extend_from_slice(&0u16.to_le_bytes()); // flags
            out.extend_from_slice(&0u16.to_le_bytes()); // stored
            out.extend_from_slice(&0u16.to_le_bytes()); // time
            out.extend_from_slice(&0u16.to_le_bytes()); // date
            out.extend_from_slice(&crc32(body.as_bytes()).to_le_bytes());
            out.extend_from_slice(&(body.len() as u32).to_le_bytes());
            out.extend_from_slice(&(body.len() as u32).to_le_bytes());
            out.extend_from_slice(&(name.len() as u16).to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes()); // extra
            out.extend_from_slice(name.as_bytes());
            out.extend_from_slice(body.as_bytes());

            dir.extend_from_slice(b"PK\x01\x02");
            dir.extend_from_slice(&20u16.to_le_bytes()); // made by
            dir.extend_from_slice(&20u16.to_le_bytes()); // version
            dir.extend_from_slice(&0u16.to_le_bytes()); // flags
            dir.extend_from_slice(&0u16.to_le_bytes()); // stored
            dir.extend_from_slice(&0u16.to_le_bytes()); // time
            dir.extend_from_slice(&0u16.to_le_bytes()); // date
            dir.extend_from_slice(&crc32(body.as_bytes()).to_le_bytes());
            dir.extend_from_slice(&(body.len() as u32).to_le_bytes());
            dir.extend_from_slice(&(body.len() as u32).to_le_bytes());
            dir.extend_from_slice(&(name.len() as u16).to_le_bytes());
            dir.extend_from_slice(&0u16.to_le_bytes()); // extra
            dir.extend_from_slice(&0u16.to_le_bytes()); // comment
            dir.extend_from_slice(&0u16.to_le_bytes()); // disk
            dir.extend_from_slice(&0u16.to_le_bytes()); // inside
            dir.extend_from_slice(&0u32.to_le_bytes()); // attrs outside
            dir.extend_from_slice(&(local as u32).to_le_bytes());
            dir.extend_from_slice(name.as_bytes());
        }
        let dir_start = out.len();
        out.extend_from_slice(&dir);
        out.extend_from_slice(b"PK\x05\x06");
        out.extend_from_slice(&0u16.to_le_bytes()); // disk
        out.extend_from_slice(&0u16.to_le_bytes()); // where the list starts
        out.extend_from_slice(&(files.len() as u16).to_le_bytes());
        out.extend_from_slice(&(files.len() as u16).to_le_bytes());
        out.extend_from_slice(&(dir.len() as u32).to_le_bytes());
        out.extend_from_slice(&(dir_start as u32).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes()); // comment
        out
    }

    /// The CRC is not checked by the reader; this is only here so a built
    /// archive is not obviously wrong to something else that looks.
    fn crc32(data: &[u8]) -> u32 {
        let mut c = 0xFFFF_FFFFu32;
        for b in data {
            c ^= u32::from(*b);
            for _ in 0..8 {
                c = if c & 1 == 1 { (c >> 1) ^ 0xEDB8_8320 } else { c >> 1 };
            }
        }
        !c
    }

    #[test]
    fn a_real_archive_reads_and_hands_back_its_manifest() {
        let zip = stored_zip(&[
            ("manifest.json", r#"{"manifest_version":3,"name":"X","version":"1.0"}"#),
            ("style.css", "body { color: red; }"),
        ]);
        let a = Archive::read(&zip).unwrap();
        assert_eq!(a.count(), 2);
        let manifest = a.manifest().unwrap();
        assert!(manifest.contains("\"name\":\"X\""), "{manifest}");
        assert_eq!(a.get("style.css").unwrap().text().unwrap(), "body { color: red; }");
    }

    #[test]
    fn an_archive_with_no_manifest_says_so_rather_than_guessing() {
        let zip = stored_zip(&[("readme.txt", "hello")]);
        let a = Archive::read(&zip).unwrap();
        let e = a.manifest().unwrap_err();
        assert!(e.why.contains("manifest.json"), "{e}");
    }

    #[test]
    fn a_file_that_is_not_an_archive_is_refused() {
        for not_a_zip in [&b""[..], b"hello", b"PK\x03\x04 but cut short"] {
            assert!(Archive::read(not_a_zip).is_err());
        }
    }

    #[test]
    fn a_crx_header_is_stepped_over() {
        let zip = stored_zip(&[("manifest.json", "{}")]);
        // Build a version-3 .crx: magic, version, signature length, signature.
        let mut crx = Vec::new();
        crx.extend_from_slice(b"Cr24");
        crx.extend_from_slice(&3u32.to_le_bytes());
        crx.extend_from_slice(&4u32.to_le_bytes()); // signature length
        crx.extend_from_slice(&[0, 0, 0, 0]); // the signature itself
        crx.extend_from_slice(&zip);
        let a = Archive::read(&crx).unwrap();
        assert_eq!(a.count(), 1);
    }

    #[test]
    fn a_crx_with_no_archive_after_the_header_is_refused() {
        let mut crx = Vec::new();
        crx.extend_from_slice(b"Cr24");
        crx.extend_from_slice(&3u32.to_le_bytes());
        crx.extend_from_slice(&4u32.to_le_bytes());
        crx.extend_from_slice(&[0, 0, 0, 0]);
        // A header promising a signature that is not there is caught at the
        // header, which is the more useful place to say it.
        let e = Archive::read(&crx).unwrap_err();
        assert!(e.why.contains("header") || e.why.contains("no archive"), "{e}");
    }

    #[test]
    fn a_name_that_climbs_out_of_the_folder_is_refused_not_cleaned() {
        // Cleaning the name would mean the panel shows a file that is not the
        // one in the archive, which is worse than refusing.
        for bad in [
            "../../etc/passwd",
            "/etc/passwd",
            "C:/Windows/x",
            "a\\b",
            "a//b",
            "a/./b",
        ] {
            let zip = stored_zip(&[("manifest.json", "{}"), (bad, "x")]);
            let e = Archive::read(&zip);
            assert!(e.is_err(), "{bad} was accepted");
        }
    }

    #[test]
    fn an_ordinary_name_with_a_folder_is_fine() {
        let zip = stored_zip(&[("manifest.json", "{}"), ("css/theme.css", "x")]);
        let a = Archive::read(&zip).unwrap();
        assert!(a.get("css/theme.css").is_some());
    }

    #[test]
    fn an_archive_that_is_too_large_is_refused_before_it_is_read() {
        // A file made of nothing but one big header claim.
        let fake = vec![0u8; MAX_ARCHIVE + 1];
        let e = Archive::read(&fake).unwrap_err();
        assert!(e.why.contains("bytes"), "{e}");
    }

    #[test]
    fn a_file_that_claims_a_size_past_the_limit_is_refused() {
        // Build the list by hand with a size that is not what is there.
        let mut zip = stored_zip(&[("manifest.json", "{}")]);
        // Find the directory entry and inflate the size field.
        let at = find_last(&zip, b"PK\x01\x02").expect("a directory entry");
        zip[at + 24..at + 28].copy_from_slice(&((MAX_FILE + 1) as u32).to_le_bytes());
        let e = Archive::read(&zip);
        assert!(e.is_err(), "a claimed gigabyte got through");
    }

    fn find_last(hay: &[u8], needle: &[u8]) -> Option<usize> {
        hay.windows(needle.len()).rposition(|w| w == needle)
    }

    #[test]
    fn the_names_are_listed_in_order() {
        let zip = stored_zip(&[("b.css", "1"), ("manifest.json", "{}"), ("a.js", "2")]);
        let a = Archive::read(&zip).unwrap();
        assert_eq!(a.names(), vec!["a.js", "b.css", "manifest.json"]);
    }

    #[test]
    fn a_manifest_that_is_not_text_is_refused_rather_than_half_read() {
        let zip = stored_zip(&[("manifest.json", "ab")]);
        let a = Archive::read(&zip).unwrap();
        // Valid here, because two letters are valid text. The point is that
        // a file with invalid bytes does not give half a string.
        assert!(a.manifest().is_ok());
        let mut broken = Archive::default();
        broken.entries.insert(
            "manifest.json".to_string(),
            Entry { name: "manifest.json".to_string(), bytes: vec![0xff, 0xfe] },
        );
        assert!(broken.manifest().is_err());
    }
}
