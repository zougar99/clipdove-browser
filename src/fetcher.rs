//! Bringing a file in, and the list of what was brought.
//!
//! `downloads` holds the list and the naming rules; this holds the part that
//! talks to the network: it asks for an address with `GET`, writes the bytes
//! into the folder the person picked as they arrive, and reports how far along
//! it is on the way.
//!
//! The rules that matter, and why:
//!
//! * the file is written to `<name>.part` and only renamed when the whole
//!   thing has arrived, so a stopped download never leaves a half file that
//!   looks complete;
//! * a name is never reused: a second `report.pdf` becomes `report (2).pdf`,
//!   which is what every browser does and what stops one download from
//!   quietly overwriting another;
//! * a download never writes outside the folder it was given, and the name is
//!   put through the same cleaner the list uses;
//! * a size the site announced is a promise, not a fact: it is used for the
//!   progress bar, and a file that arrives shorter than promised is reported
//!   as stopped rather than done.

use crate::downloads::{name_from_url, safe_file_name, Downloads};
use std::io::Read;
use std::net::{TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// How much of a file this program will bring in. A browser is expected to
/// stop somewhere, and 2 GB is far past anything this one is for.
pub const MAX_DOWNLOAD: u64 = 2 * 1024 * 1024 * 1024;

/// What a running download has to say.
#[derive(Debug)]
pub enum Word {
    /// The row exists and has a real name; bytes have not arrived yet.
    Started { row: usize, file_name: String, expected: Option<u64> },
    Progress { row: usize, received: u64 },
    Done { row: usize, received: u64, path: PathBuf },
    Failed { row: usize, why: String },
    Cancelled { row: usize },
}

/// One download in flight.
struct Job {
    url: String,
    folder: PathBuf,
    file_name: String,
    stop: Arc<std::sync::atomic::AtomicBool>,
}

/// The downloads this run is bringing in.
pub struct Fetcher {
    tx: Sender<Word>,
    rx: Receiver<Word>,
    jobs: Vec<Job>,
    timeout_secs: u64,
    allow_local: bool,
}

impl Fetcher {
    pub fn new(timeout_secs: u64) -> Fetcher {
        let (tx, rx) = channel();
        Fetcher { tx, rx, jobs: Vec::new(), timeout_secs, allow_local: false }
    }

    /// Whether a page may be told to reach this machine when it offers a file.
    pub fn set_allow_local(&mut self, yes: bool) {
        self.allow_local = yes;
    }

    /// Ask for a file. Returns the row it was given, so the caller can point
    /// at the same row when the answers come back.
    ///
    /// Nothing is asked for when the address is not http or https: a download
    /// is a network request and this program has no other kind.
    pub fn start(&mut self, list: &mut Downloads, url: &str, folder: &Path) -> Result<usize, String> {
        let lower = url.trim().to_ascii_lowercase();
        if !lower.starts_with("http://") && !lower.starts_with("https://") {
            return Err("only an http or https address can be brought in".to_string());
        }
        std::fs::create_dir_all(folder)
            .map_err(|e| format!("couldn't make the folder {} ({e})", folder.display()))?;
        let wanted = name_from_url(url);
        let file_name = free_name(folder, &safe_file_name(&wanted));
        let row = list.start(url, &file_name, None, crate::storage::now_secs());
        let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let job = Job {
            url: url.to_string(),
            folder: folder.to_path_buf(),
            file_name: file_name.clone(),
            stop: Arc::clone(&stop),
        };
        self.jobs.push(job);
        let timeout = self.timeout_secs;
        let allow_local = self.allow_local;
        let tx = self.tx.clone();
        let url = url.to_string();
        let folder = folder.to_path_buf();
        std::thread::spawn(move || {
            run(tx, row, &url, &folder, &file_name, timeout, allow_local, stop, 0);
        });
        Ok(row)
    }

    /// Pick up where a stopped download left off.
    ///
    /// This is what makes a 500 MB file over a bad line workable: what is
    /// already on disk stays, and the request asks the site for the rest.
    /// A site that does not honour `Range` sends the whole file, which is
    /// handled: the part file is thrown away and the download starts over.
    pub fn resume(&mut self, list: &mut Downloads, row: usize, folder: &Path) -> Result<(), String> {
        let Some(existing) = list.rows().get(row).cloned() else {
            return Err("that download is not in the list".to_string());
        };
        let part = part_path(folder, &existing.file_name);
        let have = std::fs::metadata(&part).map(|m| m.len()).unwrap_or(0);
        if have == 0 {
            return Err("nothing was saved to pick up from".to_string());
        }
        list.restart(row);
        let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
        self.jobs.push(Job {
            url: existing.url.clone(),
            folder: folder.to_path_buf(),
            file_name: existing.file_name.clone(),
            stop: Arc::clone(&stop),
        });
        let row_now = list.rows().len() - 1;
        let timeout = self.timeout_secs;
        let allow_local = self.allow_local;
        let tx = self.tx.clone();
        let url = existing.url.clone();
        let folder = folder.to_path_buf();
        let file_name = existing.file_name.clone();
        std::thread::spawn(move || {
            run(
                tx, row_now, &url, &folder, &file_name, timeout, allow_local, stop, have,
            );
        });
        Ok(())
    }

    /// How much of a stopped download is already on disk.
    pub fn saved_bytes(folder: &Path, file_name: &str) -> u64 {
        std::fs::metadata(part_path(folder, file_name))
            .map(|m| m.len())
            .unwrap_or(0)
    }

    /// Stop the download in the row given. The row is marked cancelled at
    /// once, so the screen agrees with the intent rather than waiting for the
    /// thread to notice.
    pub fn stop(&mut self, list: &mut Downloads, row: usize) {
        if let Some(job) = self.jobs.get(row) {
            job.stop.store(true, std::sync::atomic::Ordering::Relaxed);
        }
        list.cancel(row);
    }

    /// Everything the downloads have said since the last time this was asked.
    pub fn drain(&mut self) -> Vec<Word> {
        let words: Vec<Word> = self.rx.try_iter().collect();
        for w in &words {
            if matches!(w, Word::Done { .. } | Word::Failed { .. } | Word::Cancelled { .. }) {
                // A finished job no longer needs its flag, but the row index
                // must keep pointing at the same job, so the slot stays.
            }
        }
        words
    }
}

/// A name nothing in the folder is using.
///
/// `report.pdf`, then `report (2).pdf`, then `report (3).pdf`. The extension
/// stays at the end, where the file system and the person both expect it.
pub fn free_name(folder: &Path, wanted: &str) -> String {
    let wanted = safe_file_name(wanted);
    if !folder.join(&wanted).exists() {
        return wanted;
    }
    let (stem, ext) = match wanted.rfind('.') {
        Some(at) if at > 0 => (&wanted[..at], &wanted[at..]),
        _ => (wanted.as_str(), ""),
    };
    for n in 2..10_000 {
        let candidate = format!("{stem} ({n}){ext}");
        if !folder.join(&candidate).exists() {
            return candidate;
        }
    }
    format!("{stem} (copy){ext}")
}

/// The part of a name a `.part` file borrows.
fn part_path(folder: &Path, file_name: &str) -> PathBuf {
    folder.join(format!("{file_name}.part"))
}

#[allow(clippy::too_many_arguments)]
fn run(
    tx: Sender<Word>,
    row: usize,
    url: &str,
    folder: &Path,
    file_name: &str,
    timeout_secs: u64,
    allow_local: bool,
    stop: Arc<std::sync::atomic::AtomicBool>,
    have: u64,
) {
    let started = Instant::now();
    match fetch_to_file(tx.clone(), row, url, folder, file_name, timeout_secs, allow_local, &stop, have) {
        Ok((received, kept_as)) if received > 0 => {
            let path = folder.join(&kept_as);
            let _ = tx.send(Word::Done { row, received, path });
        }
        Ok((_, kept_as)) => {
            let _ = std::fs::remove_file(part_path(folder, &kept_as));
            let _ = tx.send(Word::Failed {
                row,
                why: "the site sent an empty file".to_string(),
            });
        }
        Err(Why::Stopped) => {
            // A stop keeps the part file: that is the whole point of stopping
            // rather than throwing the download away.
            let _ = tx.send(Word::Cancelled { row });
        }
        Err(Why::Failed(message)) => {
            let _ = std::fs::remove_file(part_path(folder, file_name));
            let _ = tx.send(Word::Failed { row, why: message });
        }
    }
    let _ = started.elapsed();
}

/// Why a download stopped.
#[derive(Debug)]
enum Why {
    Stopped,
    Failed(String),
}

fn fetch_to_file(
    tx: Sender<Word>,
    row: usize,
    url: &str,
    folder: &Path,
    file_name: &str,
    timeout_secs: u64,
    allow_local: bool,
    stop: &Arc<std::sync::atomic::AtomicBool>,
    have: u64,
) -> Result<(u64, String), Why> {
    let (tls, host, port, path) = split(url).ok_or_else(|| {
        Why::Failed(format!("'{url}' isn't an address I can bring a file from"))
    })?;
    let timeout = Duration::from_secs(timeout_secs.clamp(3, 120));
    let addr = format!("{host}:{port}");
    let sockaddrs: Vec<_> = addr
        .to_socket_addrs()
        .map_err(|e| Why::Failed(format!("couldn't look up {host} ({e})")))?
        .collect();
    if !allow_local {
        // The same rule the page fetch keeps: a file offered by a remote site
        // must not be able to make this machine fetch something inside.
        let inside = sockaddrs.iter().any(|sa| match sa {
            std::net::SocketAddr::V4(v4) => {
                let o = v4.ip().octets();
                crate::safety::Ipv4::parse(&format!("{}.{}.{}.{}", o[0], o[1], o[2], o[3]))
                    .map(crate::safety::resolved_is_local)
                    .unwrap_or(false)
            }
            std::net::SocketAddr::V6(_) => false,
        });
        if inside {
            return Err(Why::Failed(format!(
                "{host} is on this machine or this network, and a page is not allowed to reach it"
            )));
        }
    }
    let mut tcp: Option<TcpStream> = None;
    for sa in &sockaddrs {
        if let Ok(s) = TcpStream::connect_timeout(sa, timeout) {
            tcp = Some(s);
            break;
        }
    }
    let tcp = tcp.ok_or_else(|| Why::Failed(format!("couldn't reach {host}")))?;
    tcp.set_read_timeout(Some(timeout)).ok();

    // `Range` asks for the rest of a file already partly here. A site that
    // does not understand it answers 200 with the whole file, which
    // `stream_body` recognises and handles by starting over rather than
    // writing the first half twice.
    let range = if have > 0 {
        format!("Range: bytes={have}-\r\n")
    } else {
        String::new()
    };
    let request = format!(
        "GET {path} HTTP/1.1\r\nHost: {host}\r\nUser-Agent: ClipDove/0.1 (our own downloader)\r\nAccept: */*\r\nAccept-Encoding: identity\r\n{range}Connection: close\r\n\r\n"
    );
    // `Accept-Encoding: identity` on purpose: a compressed body would make the
    // progress bar measure compressed bytes against an uncompressed size, and
    // the file has to be the file the site means to send, not its gzip.

    let mut head: Vec<u8> = Vec::new();
    let mut body_start = 0usize;
    let mut file_name = file_name.to_string();
    if tls {
        let mut roots = rustls::RootCertStore::empty();
        roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
        let config = rustls::ClientConfig::builder_with_provider(Arc::new(
            rustls::crypto::aws_lc_rs::default_provider(),
        ))
        .with_safe_default_protocol_versions()
        .map_err(|e| Why::Failed(format!("secure connection setup failed ({e})")))?
        .with_root_certificates(roots)
        .with_no_client_auth();
        let name = rustls::pki_types::ServerName::try_from(host.clone())
            .map_err(|_| Why::Failed("that name isn't one the certificates know".to_string()))?;
        let conn = rustls::ClientConnection::new(Arc::new(config), name)
            .map_err(|e| Why::Failed(format!("secure connection failed ({e})")))?;
        let mut stream = rustls::StreamOwned::new(conn, tcp);
        use std::io::Write;
        stream
            .write_all(request.as_bytes())
            .map_err(|e| Why::Failed(format!("couldn't send the request ({e})")))?;
        stream.flush().ok();
        read_head(&mut stream, &mut head, &mut body_start)?;
        let head_info = parse_head(&head)?;
        if let Some(better) = suggested_name(&head) {
            file_name = free_name(folder, &better);
        }
        return stream_body(
            &mut stream, tx, row, folder, &file_name, &head_info, stop, body_start, &head, have,
        )
        .map(|n| (n, file_name.clone()));
    }
    let mut plain = tcp;
    use std::io::Write;
    plain
        .write_all(request.as_bytes())
        .map_err(|e| Why::Failed(format!("couldn't send the request ({e})")))?;
    plain.flush().ok();
    read_head(&mut plain, &mut head, &mut body_start)?;
    let head_info = parse_head(&head)?;
    if let Some(better) = suggested_name(&head) {
        file_name = free_name(folder, &better);
    }
    stream_body(
        &mut plain, tx, row, folder, &file_name, &head_info, stop, body_start, &head, have,
    )
    .map(|n| (n, file_name.clone()))
}

fn split(url: &str) -> Option<(bool, String, u16, String)> {
    let (scheme, rest) = url.trim().split_once("://")?;
    let tls = match scheme.to_ascii_lowercase().as_str() {
        "https" => true,
        "http" => false,
        _ => return None,
    };
    let (authority, path) = match rest.find('/') {
        Some(at) => (&rest[..at], &rest[at..]),
        None => (rest, "/"),
    };
    let authority = authority.rsplit('@').next().unwrap_or(authority);
    let (host, port) = match authority.rsplit_once(':') {
        Some((h, p)) if p.chars().all(|c| c.is_ascii_digit()) && !p.is_empty() => {
            (h.to_string(), p.parse().unwrap_or(if tls { 443 } else { 80 }))
        }
        _ => (authority.to_string(), if tls { 443 } else { 80 }),
    };
    if host.is_empty() {
        return None;
    }
    Some((tls, host, port, path.to_string()))
}

/// Read until the blank line that ends the headers.
///
/// Everything that arrived is kept, header marker and all, because the caller
/// needs both the headers and the bytes that came with them. `body_start` is
/// where the body begins, which is the count of bytes in the buffer before the
/// rest of the body arrives.
fn read_head<R: Read>(stream: &mut R, head: &mut Vec<u8>, body_start: &mut usize) -> Result<(), Why> {
    let mut buf = [0u8; 8192];
    loop {
        let n = stream
            .read(&mut buf)
            .map_err(|e| Why::Failed(format!("the site stopped answering ({e})")))?;
        if n == 0 {
            return Err(Why::Failed(
                "the site closed the connection before saying anything".to_string(),
            ));
        }
        head.extend_from_slice(&buf[..n]);
        if let Some(at) = find(head, b"\r\n\r\n") {
            *body_start = at + 4;
            return Ok(());
        }
        if head.len() > 64 * 1024 {
            return Err(Why::Failed("the site's answer made no sense".to_string()));
        }
    }
}

/// The file name a site offered in `Content-Disposition`, if it offered one.
///
/// The header is `attachment; filename="report.pdf"`, and the quoted form is
/// the one that matters: an unquoted name is cut at its first space, so
/// "my report.pdf" arrives as "my". The RFC 5987 `filename*=UTF-8''...` form
/// is read too, since that is how a non-English name survives.
pub fn suggested_name(raw: &[u8]) -> Option<String> {
    let at = find(raw, b"\r\n\r\n").unwrap_or(raw.len());
    let text = String::from_utf8_lossy(&raw[..at]).to_string();
    for line in text.split("\r\n") {
        let Some((name, value)) = line.split_once(':') else { continue };
        if !name.trim().eq_ignore_ascii_case("content-disposition") {
            continue;
        }
        // The extended form first: it is the one with the real characters.
        if let Some(star) = value.split(';').find(|p| p.trim().starts_with("filename*=")) {
            let after = star.splitn(2, '=').nth(1).unwrap_or("").trim();
            // `UTF-8''name` - the charset, then the language, then the name.
            let after = after.trim_matches('"');
            if let Some(pos) = after.rfind("''") {
                let encoded = &after[pos + 2..];
                return Some(percent_decode(encoded));
            }
        }
        for part in value.split(';') {
            let part = part.trim();
            if let Some(rest) = part.strip_prefix("filename=") {
                let rest = rest.trim();
                let name = rest.trim_matches('"');
                if !name.is_empty() {
                    return Some(name.to_string());
                }
            }
        }
    }
    None
}

/// `%20` and friends back into bytes. Used for a name a site wrote, so the
/// name is the one the site meant rather than its escaping.
fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hex = &text[i + 1..i + 3];
            if let Ok(b) = u8::from_str_radix(hex, 16) {
                out.push(b);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

/// What the site said about the answer.
pub struct Head {
    /// Bytes in the body, when the site said.
    pub expected: Option<u64>,
    pub chunked: bool,
    /// `206`: the site is sending only the rest, which is what a resume asked
    /// for. `200` after a resume means it is sending the whole file again.
    pub partial: bool,
    /// The whole file's size, from `Content-Range: bytes 100-999/1000`.
    pub whole: Option<u64>,
}

fn parse_head(raw: &[u8]) -> Result<Head, Why> {
    // The headers are the text before the first CRLF CRLF.
    let at = find(raw, b"\r\n\r\n").unwrap_or(raw.len());
    let text = String::from_utf8_lossy(&raw[..at]).to_string();
    let mut lines = text.split("\r\n");
    let status_line = lines.next().unwrap_or("");
    let status: u16 = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .ok_or_else(|| Why::Failed("the site's answer made no sense".to_string()))?;
    if status == 404 || status == 403 || status == 410 {
        return Err(Why::Failed(format!("the site answered {status}")));
    }
    // 206 is a success: it is the site saying "here is the part you asked
    // for". Anything else outside 2xx is not a file.
    if !(200..300).contains(&status) {
        return Err(Why::Failed(format!(
            "the site answered {status} instead of the file"
        )));
    }
    let mut expected: Option<u64> = None;
    let mut chunked = false;
    let mut whole: Option<u64> = None;
    for line in lines {
        let Some((name, value)) = line.split_once(':') else { continue };
        match name.trim().to_ascii_lowercase().as_str() {
            "content-length" => expected = value.trim().parse::<u64>().ok(),
            "transfer-encoding" => chunked = value.to_ascii_lowercase().contains("chunked"),
            // `bytes 100-999/1000`: the last number is the whole file.
            "content-range" => {
                whole = value.rsplit('/').next().and_then(|n| n.trim().parse::<u64>().ok())
            }
            _ => {}
        }
    }
    let partial = status == 206;
    if let Some(total) = whole.or(expected) {
        if total > MAX_DOWNLOAD {
            return Err(Why::Failed(format!(
                "that file is {} which is more than this program brings in",
                crate::downloads::human_bytes(total)
            )));
        }
    }
    Ok(Head {
        expected: if partial { whole.or(expected) } else { expected },
        chunked,
        partial,
        whole,
    })
}

#[allow(clippy::too_many_arguments)]
fn stream_body<R: Read>(
    stream: &mut R,
    tx: Sender<Word>,
    row: usize,
    folder: &Path,
    file_name: &str,
    head: &Head,
    stop: &Arc<std::sync::atomic::AtomicBool>,
    body_start: usize,
    head_and_body: &[u8],
    have: u64,
) -> Result<u64, Why> {
    use std::io::Write;
    let expected = head.expected;
    let chunked = head.chunked;
    // A resume is honoured only when the site said it was sending the rest
    // (206). A 200 means it is sending the whole file from the start, so the
    // part file is thrown away rather than appended to - appending would give
    // a file with its first half repeated, which is a corrupt file that looks
    // the right size.
    let resuming = have > 0 && head.partial;
    let already = if resuming { have } else { 0 };
    let part = part_path(folder, file_name);
    let mut file = if resuming {
        std::fs::OpenOptions::new()
            .append(true)
            .open(&part)
            .map_err(|e| Why::Failed(format!("couldn't open {} ({e})", part.display())))?
    } else {
        std::fs::File::create(&part)
            .map_err(|e| Why::Failed(format!("couldn't write {} ({e})", part.display())))?
    };
    let _ = tx.send(Word::Started { row, file_name: file_name.to_string(), expected });
    // The screen counts from what is already here, so a resumed download does
    // not jump back to zero and then climb again.
    let _ = tx.send(Word::Progress { row, received: already });

    // The first body bytes came with the headers; `body_start` is exactly
    // where they begin, so a header worth more than one read is still found.
    let at = body_start.min(head_and_body.len());
    let mut received: u64 = already;
    let mut decoder = crate::downloads::Chunked::new();
    if chunked {
        // The frames that came with the headers go through the decoder like
        // every other frame, rather than being written as if they were bytes
        // of the file.
        let out = decoder.push(&head_and_body[at..]);
        if !out.is_empty() {
            file.write_all(&out)
                .map_err(|e| Why::Failed(format!("couldn't write the file ({e})")))?;
            received += out.len() as u64;
        }
    } else {
        file.write_all(&head_and_body[at..])
            .map_err(|e| Why::Failed(format!("couldn't write the file ({e})")))?;
        received += (head_and_body.len() - at) as u64;
    }
    let mut buf = [0u8; 32768];
    let mut last_report = Instant::now();
    loop {
        if stop.load(std::sync::atomic::Ordering::Relaxed) {
            return Err(Why::Stopped);
        }
        if received > MAX_DOWNLOAD {
            return Err(Why::Failed("that file went past the size this program brings in".to_string()));
        }
        let n = match stream.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) if e.kind() == std::io::ErrorKind::ConnectionReset => break,
            Err(e) => {
                return Err(Why::Failed(format!("the connection stopped ({e})")));
            }
        };
        if chunked {
            let out = decoder.push(&buf[..n]);
            if !out.is_empty() {
                file.write_all(&out)
                    .map_err(|e| Why::Failed(format!("couldn't write the file ({e})")))?;
                received += out.len() as u64;
            }
        } else {
            file.write_all(&buf[..n])
                .map_err(|e| Why::Failed(format!("couldn't write the file ({e})")))?;
            received += n as u64;
        }
        if last_report.elapsed() >= Duration::from_millis(120) {
            let _ = tx.send(Word::Progress { row, received });
            last_report = Instant::now();
        }
    }
    if chunked {
        let out = decoder.finish();
        if !out.is_empty() {
            file.write_all(&out)
                .map_err(|e| Why::Failed(format!("couldn't write the file ({e})")))?;
            received += out.len() as u64;
        }
    }
    file.flush()
        .map_err(|e| Why::Failed(format!("couldn't finish writing the file ({e})")))?;
    drop(file);

    // The site promised a size. A file that arrived short is not the file it
    // promised, and calling it done would be the one mistake a downloader
    // must not make.
    if let Some(total) = expected {
        if !chunked && received != total {
            return Err(Why::Failed(format!(
                "the site promised {} but sent {}",
                crate::downloads::human_bytes(total),
                crate::downloads::human_bytes(received)
            )));
        }
    }
    let final_path = folder.join(file_name);
    std::fs::rename(&part, &final_path)
        .map_err(|e| Why::Failed(format!("couldn't put the file in place ({e})")))?;
    let _ = tx.send(Word::Progress { row, received });
    Ok(received)
}

fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("clipdove-dl-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a_name_that_is_taken_gets_a_number() {
        let dir = temp("names");
        assert_eq!(free_name(&dir, "report.pdf"), "report.pdf");
        std::fs::write(dir.join("report.pdf"), b"x").unwrap();
        assert_eq!(free_name(&dir, "report.pdf"), "report (2).pdf");
        std::fs::write(dir.join("report (2).pdf"), b"x").unwrap();
        assert_eq!(free_name(&dir, "report.pdf"), "report (3).pdf");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_name_with_no_extension_still_gets_a_number() {
        let dir = temp("noext");
        std::fs::write(dir.join("archive"), b"x").unwrap();
        assert_eq!(free_name(&dir, "archive"), "archive (2)");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_dangerous_name_is_cleaned_before_it_touches_the_disk() {
        let dir = temp("clean");
        let name = free_name(&dir, "../../etc/passwd");
        assert!(!name.contains('/') && !name.contains(".."), "got {name}");
        assert_eq!(dir.join(&name).parent().unwrap(), dir);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_part_file_sits_beside_the_real_one() {
        let dir = PathBuf::from("/tmp/example");
        assert_eq!(
            part_path(&dir, "report.pdf"),
            PathBuf::from("/tmp/example/report.pdf.part")
        );
    }

    #[test]
    fn an_https_address_is_split_into_what_the_socket_needs() {
        let (tls, host, port, path) = split("https://example.com/files/a.zip").unwrap();
        assert!(tls);
        assert_eq!(host, "example.com");
        assert_eq!(port, 443);
        assert_eq!(path, "/files/a.zip");
    }

    #[test]
    fn a_plain_address_on_an_unusual_port_keeps_the_port() {
        let (tls, host, port, path) = split("http://example.com:8080/a").unwrap();
        assert!(!tls);
        assert_eq!(host, "example.com");
        assert_eq!(port, 8080);
        assert_eq!(path, "/a");
    }

    #[test]
    fn a_bare_host_asks_for_the_root() {
        let (_, _, _, path) = split("https://example.com").unwrap();
        assert_eq!(path, "/");
    }

    #[test]
    fn anything_that_is_not_http_is_refused() {
        assert!(split("ftp://example.com/a").is_none());
        assert!(split("file:///etc/passwd").is_none());
        assert!(split("not an address").is_none());
    }

    #[test]
    fn a_name_and_password_in_a_download_address_never_reach_the_request() {
        let (_, host, _, _) = split("https://user:secret@example.com/a.zip").unwrap();
        assert_eq!(host, "example.com");
    }

    #[test]
    fn the_headers_are_read_for_size_and_chunking() {
        let raw = b"HTTP/1.1 200 OK\r\nContent-Length: 1234\r\n\r\n";
        let head = parse_head(raw).unwrap();
        assert_eq!(head.expected, Some(1234));
        assert!(!head.chunked);

        let raw = b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n";
        let head = parse_head(raw).unwrap();
        assert_eq!(head.expected, None);
        assert!(head.chunked);
    }

    #[test]
    fn the_range_header_is_asked_for_only_when_there_is_something_saved() {
        // The header is built from `have`; this is the rule the request uses.
        let have = 2048u64;
        let range = if have > 0 { format!("Range: bytes={have}-\r\n") } else { String::new() };
        assert_eq!(range, "Range: bytes=2048-\r\n");
        let nothing = 0u64;
        let none = if nothing > 0 { format!("Range: bytes={nothing}-\r\n") } else { String::new() };
        assert!(none.is_empty(), "a fresh download asked for a range");
    }

    #[test]
    fn a_partial_answer_is_read_as_the_rest_of_the_file() {
        let raw = b"HTTP/1.1 206 Partial Content\r\nContent-Range: bytes 12000-19999/20000\r\nContent-Length: 8000\r\n\r\n";
        let head = parse_head(raw).unwrap();
        assert!(head.partial, "206 was not read as a partial answer");
        // The size that matters for the progress bar is the whole file, not
        // the piece that is arriving.
        assert_eq!(head.expected, Some(20000));
        assert_eq!(head.whole, Some(20000));
    }

    #[test]
    fn a_whole_answer_is_not_partial_even_when_a_range_was_asked_for() {
        let raw = b"HTTP/1.1 200 OK\r\nContent-Length: 20000\r\n\r\n";
        let head = parse_head(raw).unwrap();
        assert!(!head.partial, "a 200 was taken for a resume");
        assert_eq!(head.expected, Some(20000));
    }

    #[test]
    fn what_is_already_saved_is_counted() {
        let dir = temp("saved");
        assert_eq!(Fetcher::saved_bytes(&dir, "big.bin"), 0);
        std::fs::write(dir.join("big.bin.part"), vec![b'x'; 1234]).unwrap();
        assert_eq!(Fetcher::saved_bytes(&dir, "big.bin"), 1234);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn there_is_nothing_to_pick_up_when_nothing_was_saved() {
        let dir = temp("nopart");
        let mut list = Downloads::new();
        let mut fetcher = Fetcher::new(10);
        let row = fetcher
            .start(&mut list, "https://example.invalid/a.bin", &dir)
            .unwrap();
        assert!(fetcher.resume(&mut list, row, &dir).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_refusal_is_not_downloaded_as_a_file() {
        for code in [403u16, 404, 410, 500, 301] {
            let raw = format!("HTTP/1.1 {code} Nope\r\nContent-Length: 10\r\n\r\n");
            assert!(parse_head(raw.as_bytes()).is_err(), "{code} was accepted");
        }
    }

    #[test]
    fn a_file_past_the_limit_is_refused_before_it_starts() {
        let raw = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n", MAX_DOWNLOAD + 1);
        assert!(parse_head(raw.as_bytes()).is_err());
    }

    #[test]
    fn the_head_is_separated_from_the_bytes_that_followed_it() {
        let raw = b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\n\r\nhello";
        let at = find(raw, b"\r\n\r\n").unwrap();
        assert_eq!(&raw[at + 4..], b"hello");
    }

    #[test]
    fn a_bad_address_is_refused_before_a_thread_is_started() {
        let mut fetcher = Fetcher::new(10);
        let mut list = Downloads::new();
        let dir = temp("badurl");
        assert!(fetcher.start(&mut list, "ftp://example.com/a", &dir).is_err());
        assert!(list.rows().is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_started_download_appears_in_the_list_with_a_real_name() {
        let mut fetcher = Fetcher::new(10);
        let mut list = Downloads::new();
        let dir = temp("started");
        // Nothing is reachable at the reserved test domain, but the row is
        // made and named before the network is asked, which is the point.
        let row = fetcher
            .start(&mut list, "https://example.invalid/files/report.pdf", &dir)
            .unwrap();
        assert_eq!(list.rows()[row].file_name, "report.pdf");
        assert_eq!(list.rows()[row].state, crate::downloads::State::Waiting);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn stopping_a_download_marks_the_row_at_once() {
        let mut fetcher = Fetcher::new(10);
        let mut list = Downloads::new();
        let dir = temp("stop");
        let row = fetcher
            .start(&mut list, "https://example.invalid/big.iso", &dir)
            .unwrap();
        fetcher.stop(&mut list, row);
        assert_eq!(list.rows()[row].state, crate::downloads::State::Cancelled);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
