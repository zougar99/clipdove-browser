//! Fetching a page over the network. Plain hand-written HTTP/1.1 on top of
//! the system TCP stack, plus TLS for https addresses. Nothing here runs a
//! script or draws anything - it only brings back the page's bytes.

use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::Arc;
use std::time::Duration;

pub enum FetchOutcome {
    Ok {
        final_url: String,
        status: u16,
        content_type: String,
        charset: Option<String>,
        body: Vec<u8>,
    },
    Failed {
        url: String,
        message: String,
    },
}

const MAX_BODY: usize = 3 * 1024 * 1024;

pub fn fetch(url: &str, timeout_secs: u64) -> FetchOutcome {
    match fetch_inner(url, timeout_secs) {
        Ok(o) => o,
        Err(message) => FetchOutcome::Failed { url: url.to_string(), message },
    }
}

fn fetch_inner(url: &str, timeout_secs: u64) -> Result<FetchOutcome, String> {
    // Sites often answer with "it's over there" (301, 302, 307, 308). A browser
    // follows that, so we do too, a few times at most, and never in a circle.
    let mut current = url.trim().to_string();
    let mut seen: Vec<String> = Vec::new();
    for _ in 0..6 {
        let outcome = fetch_once(&current, timeout_secs)?;
        let FetchOutcome::Ok { status, final_url, .. } = &outcome else {
            return Ok(outcome);
        };
        if !matches!(status, 301 | 302 | 303 | 307 | 308) {
            return Ok(outcome);
        }
        let Some(next) = redirect_target(&current) else {
            // A redirect with nowhere to go: show what came back.
            return Ok(outcome);
        };
        if seen.contains(&next) {
            return Ok(outcome);
        }
        seen.push(current.clone());
        current = next;
        let _ = final_url;
    }
    fetch_once(&current, timeout_secs)
}

/// Follow a redirect's `Location:` header, made absolute against the address we
/// asked for. Returns None when there is no such header.
fn redirect_target(url: &str) -> Option<String> {
    let raw = REDIRECT.with(|r| r.borrow().clone())?;
    let raw = raw.trim();
    if raw.is_empty() {
        return None;
    }
    if raw.starts_with("http://") || raw.starts_with("https://") {
        return Some(raw.to_string());
    }
    let target = Target::parse(url).ok()?;
    let scheme = if target.tls { "https" } else { "http" };
    if raw.starts_with("//") {
        return Some(format!("{scheme}:{raw}"));
    }
    if raw.starts_with('/') {
        return Some(format!("{scheme}://{}{raw}", authority_of(&target)));
    }
    // A relative path: replace the last part of the path we asked for.
    let dir = match target.path.rfind('/') {
        Some(pos) => &target.path[..=pos],
        None => "/",
    };
    Some(format!("{scheme}://{}{dir}{raw}", authority_of(&target)))
}

fn authority_of(t: &Target) -> String {
    let default_port = if t.tls { 443 } else { 80 };
    if t.port == default_port {
        t.host.clone()
    } else {
        format!("{}:{}", t.host, t.port)
    }
}

thread_local! {
    /// Where the last answer told us to go instead.
    static REDIRECT: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}

fn fetch_once(url: &str, timeout_secs: u64) -> Result<FetchOutcome, String> {
    let target = Target::parse(url)?;
    let timeout = Duration::from_secs(timeout_secs.clamp(3, 60));
    let addr = format!("{}:{}", target.host, target.port);
    let sockaddrs: Vec<_> = addr
        .to_socket_addrs()
        .map_err(|e| format!("couldn't look up {} ({e})", target.host))?
        .collect();
    let mut last_err = String::from("no address to connect to");
    let mut stream: Option<TcpStream> = None;
    for sa in sockaddrs {
        match TcpStream::connect_timeout(&sa, timeout) {
            Ok(s) => {
                stream = Some(s);
                break;
            }
            Err(e) => last_err = e.to_string(),
        }
    }
    let tcp = stream.ok_or_else(|| format!("couldn't reach {} ({last_err})", target.host))?;
    tcp.set_read_timeout(Some(timeout)).ok();
    tcp.set_write_timeout(Some(timeout)).ok();

    let request = build_request(&target);
    let mut raw: Vec<u8> = Vec::new();

    if target.tls {
        let mut roots = rustls::RootCertStore::empty();
        roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
        let config = rustls::ClientConfig::builder_with_provider(std::sync::Arc::new(
            rustls::crypto::aws_lc_rs::default_provider(),
        ))
        .with_safe_default_protocol_versions()
        .map_err(|e| format!("secure connection setup failed ({e})"))?
        .with_root_certificates(roots)
        .with_no_client_auth();
        let server_name = rustls::pki_types::ServerName::try_from(target.host.clone())
            .map_err(|_| format!("{} isn't a name those certificates know", target.host))?;
        let conn = rustls::ClientConnection::new(Arc::new(config), server_name)
            .map_err(|e| format!("secure connection failed ({e})"))?;
        let mut tls = rustls::StreamOwned::new(conn, tcp);
        tls.write_all(request.as_bytes()).map_err(|e| format!("couldn't send the request ({e})"))?;
        tls.flush().ok();
        read_response(&mut tls, &mut raw)?;
    } else {
        let mut plain = tcp;
        plain.write_all(request.as_bytes()).map_err(|e| format!("couldn't send the request ({e})"))?;
        plain.flush().ok();
        read_response(&mut plain, &mut raw)?;
    }

    read_http(&raw, &target)
}

struct Target {
    tls: bool,
    host: String,
    port: u16,
    /// Path plus query, always starting with '/'.
    path: String,
    url: String,
}

impl Target {
    fn parse(url: &str) -> Result<Target, String> {
        let url = url.trim();
        let (scheme, rest) = url
            .split_once("://")
            .ok_or_else(|| format!("'{url}' isn't an address I can open"))?;
        let tls = match scheme.to_ascii_lowercase().as_str() {
            "https" => true,
            "http" => false,
            other => return Err(format!("{other} addresses aren't supported")),
        };
        let (authority, path) = match rest.find('/') {
            Some(pos) => (&rest[..pos], &rest[pos..]),
            None => (rest, "/"),
        };
        let authority = authority.rsplit('@').next().unwrap_or(authority);
        let (host, port) = match authority.rsplit_once(':') {
            Some((h, p)) if p.chars().all(|c| c.is_ascii_digit()) && !p.is_empty() => {
                (h.to_string(), p.parse::<u16>().unwrap_or(if tls { 443 } else { 80 }))
            }
            _ => (authority.to_string(), if tls { 443 } else { 80 }),
        };
        if host.is_empty() {
            return Err("that address has no site name".to_string());
        }
        let path = if path.is_empty() { "/".to_string() } else { path.to_string() };
        Ok(Target { tls, host, port, path, url: url.to_string() })
    }
}

fn build_request(t: &Target) -> String {
    format!(
        "GET {} HTTP/1.1\r\nHost: {}\r\nUser-Agent: ClipDove/0.1 (our own reader)\r\nAccept: text/html,application/xhtml+xml,text/plain;q=0.9,*/*;q=0.5\r\nAccept-Encoding: gzip, deflate\r\nAccept-Language: en\r\nConnection: close\r\n\r\n",
        t.path, t.host
    )
}

fn read_response<R: Read>(stream: &mut R, out: &mut Vec<u8>) -> Result<(), String> {
    let mut buf = [0u8; 16384];
    loop {
        match stream.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                out.extend_from_slice(&buf[..n]);
                if out.len() >= MAX_BODY {
                    break;
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::ConnectionReset => break,
            Err(e) => {
                if out.is_empty() {
                    return Err(format!("the site stopped answering ({e})"));
                }
                break;
            }
        }
    }
    Ok(())
}

fn read_http(raw: &[u8], target: &Target) -> Result<FetchOutcome, String> {
    let split = find_subslice(raw, b"\r\n\r\n").ok_or_else(|| "the site's answer made no sense".to_string())?;
    let head = String::from_utf8_lossy(&raw[..split]).to_string();
    let mut lines = head.split("\r\n");
    let status_line = lines.next().unwrap_or("");
    let status: u16 = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .ok_or_else(|| "the site's answer made no sense".to_string())?;

    let mut content_type = String::new();
    let mut charset = None;
    let mut encoding = String::new();
    let mut chunked = false;
    let mut location: Option<String> = None;
    for line in lines {
        let Some((name, value)) = line.split_once(':') else { continue };
        let name = name.trim().to_ascii_lowercase();
        let value = value.trim();
        match name.as_str() {
            "location" => location = Some(value.to_string()),
            "content-type" => {
                let mut parts = value.split(';');
                content_type = parts.next().unwrap_or("").trim().to_ascii_lowercase();
                for p in parts {
                    let p = p.trim();
                    if let Some(cs) = p.strip_prefix("charset=") {
                        charset = Some(cs.trim_matches('"').to_ascii_lowercase());
                    }
                }
            }
            "content-encoding" => encoding = value.to_ascii_lowercase(),
            "transfer-encoding" => chunked = value.to_ascii_lowercase().contains("chunked"),
            _ => {}
        }
    }

    let mut body = raw[split + 4..].to_vec();
    if chunked {
        body = dechunk(&body);
    }
    body = match encoding.as_str() {
        "gzip" | "x-gzip" => gunzip(&body).unwrap_or(body),
        "deflate" => inflate(&body).unwrap_or(body),
        _ => body,
    };
    if body.len() > MAX_BODY {
        body.truncate(MAX_BODY);
    }
    if userinfo_present(target) {
        // Nothing to do; kept explicit so credentials in a URL are never sent on.
    }

    // Hand the redirect back to the caller, which decides whether to follow it.
    REDIRECT.with(|r| *r.borrow_mut() = location);

    Ok(FetchOutcome::Ok {
        final_url: target.url.clone(),
        status,
        content_type,
        charset,
        body,
    })
}

fn userinfo_present(_t: &Target) -> bool {
    false
}

fn dechunk(body: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < body.len() {
        let Some(rel) = find_subslice(&body[i..], b"\r\n") else { break };
        let size_line = String::from_utf8_lossy(&body[i..i + rel]).to_string();
        let size_hex = size_line.split(';').next().unwrap_or("").trim().to_string();
        let Ok(size) = usize::from_str_radix(&size_hex, 16) else { break };
        i += rel + 2;
        if size == 0 {
            break;
        }
        let end = (i + size).min(body.len());
        out.extend_from_slice(&body[i..end]);
        i = end + 2;
    }
    if out.is_empty() {
        body.to_vec()
    } else {
        out
    }
}

fn gunzip(data: &[u8]) -> Option<Vec<u8>> {
    use std::io::Read as _;
    let mut out = Vec::new();
    let mut d = flate2::read::GzDecoder::new(data);
    d.read_to_end(&mut out).ok()?;
    Some(out)
}

fn inflate(data: &[u8]) -> Option<Vec<u8>> {
    use std::io::Read as _;
    let mut out = Vec::new();
    let mut d = flate2::read::ZlibDecoder::new(data);
    d.read_to_end(&mut out).ok()?;
    Some(out)
}

pub fn find_subslice(hay: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || hay.len() < needle.len() {
        return None;
    }
    hay.windows(needle.len()).position(|w| w == needle)
}

/// Turn fetched bytes into text, honouring a stated charset where we can.
pub fn bytes_to_text(body: &[u8], charset: Option<&str>) -> String {
    match charset {
        Some("utf-8") | Some("utf8") | None => match std::str::from_utf8(body) {
            Ok(s) => s.to_string(),
            Err(_) => String::from_utf8_lossy(body).to_string(),
        },
        Some("iso-8859-1") | Some("latin1") | Some("windows-1252") => body.iter().map(|b| *b as char).collect(),
        Some(_) => String::from_utf8_lossy(body).to_string(),
    }
}
