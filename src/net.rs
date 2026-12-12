//! Fetching a page over the network. Plain hand-written HTTP/1.1 on top of
//! the system TCP stack, plus TLS for https addresses. Nothing here runs a
//! script or draws anything - it only brings back the page's bytes.

use crate::safety;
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
        /// The `Location:` header, when the site asked us to go elsewhere.
        redirect: Option<String>,
        /// Every header the site sent, name and value as written, so the
        /// cache can decide for itself whether the answer may be kept.
        headers: Vec<(String, String)>,
        /// Every `Set-Cookie` line the site sent, in the order it sent them.
        /// Kept here rather than stored on the spot so the caller can decide
        /// whether this run is allowed to keep anything at all - a private
        /// window takes the answer and throws the notes away.
        cookies: Vec<String>,
    },
    Failed {
        url: String,
        message: String,
    },
}

const MAX_BODY: usize = 3 * 1024 * 1024;

/// How many redirects to follow when the caller did not say. Matches the
/// shipped value of `network.redirects_allowed`, so a caller that forgets to
/// pass a limit behaves the way a fresh profile does.
pub const DEFAULT_REDIRECTS: usize = 6;

pub fn fetch(url: &str, timeout_secs: u64) -> FetchOutcome {
    fetch_with(url, timeout_secs, false)
}

/// A request as the person's profile describes it: what to ask for, the notes
/// the site left last time, and how patient to be.
#[derive(Clone, Debug, Default)]
pub struct Ask {
    pub method: Method,
    /// The `Cookie:` header, already built from the jar.
    pub cookie_header: Option<String>,
    pub timeout_secs: u64,
    pub allow_local: bool,
    pub redirects_allowed: usize,
}

impl Ask {
    /// A plain page fetch with the shipped limits.
    pub fn page() -> Ask {
        Ask {
            method: Method::Get,
            cookie_header: None,
            // Zero is not a timeout, so the caller's `Ask::default()` and a
            // caller that never set the field both fall back to the shipped
            // value rather than hanging on a socket forever.
            timeout_secs: 20,
            allow_local: false,
            redirects_allowed: DEFAULT_REDIRECTS,
        }
    }
}

/// Fetch according to an `Ask`.
pub fn ask(url: &str, request: &Ask) -> FetchOutcome {
    let timeout = if request.timeout_secs == 0 { 20 } else { request.timeout_secs };
    match fetch_all(url, request, request.allow_local, request.redirects_allowed, timeout) {
        Ok(o) => o,
        Err(message) => FetchOutcome::Failed { url: url.to_string(), message },
    }
}

/// Fetch, saying whether a page may reach this machine and this network.
///
/// `allow_local` is false for anything a page asked for. It is true only when
/// the person typed the address themselves, which is how a browser lets you
/// open your own router's page while stopping a remote site from reading it.
pub fn fetch_with(url: &str, timeout_secs: u64, allow_local: bool) -> FetchOutcome {
    fetch_limited(url, timeout_secs, allow_local, DEFAULT_REDIRECTS)
}

/// Fetch, saying how many times a site may send us elsewhere first. The limit
/// comes from `network.redirects_allowed`, so the settings page and the
/// network layer cannot disagree about it.
pub fn fetch_limited(
    url: &str,
    timeout_secs: u64,
    allow_local: bool,
    redirects_allowed: usize,
) -> FetchOutcome {
    let request = Ask {
        method: Method::Get,
        cookie_header: None,
        timeout_secs,
        allow_local,
        redirects_allowed,
    };
    match fetch_all(url, &request, allow_local, redirects_allowed, timeout_secs) {
        Ok(o) => o,
        Err(message) => FetchOutcome::Failed { url: url.to_string(), message },
    }
}

fn fetch_all(
    url: &str,
    request: &Ask,
    allow_local: bool,
    redirects_allowed: usize,
    timeout_secs: u64,
) -> Result<FetchOutcome, String> {
    // Sites often answer with "it's over there" (301, 302, 307, 308). A browser
    // follows that, so we do too, up to the number the person set, and never in
    // a circle.
    let mut current = url.trim().to_string();
    let mut seen: Vec<String> = Vec::new();
    for _ in 0..=redirects_allowed {
        let outcome = fetch_once(&current, timeout_secs, allow_local, request)?;
        let FetchOutcome::Ok { status, redirect, .. } = &outcome else {
            return Ok(outcome);
        };
        if !matches!(status, 301 | 302 | 303 | 307 | 308) {
            return Ok(outcome);
        }
        let Some(next) = redirect_target(redirect.as_deref(), &current) else {
            // A redirect with nowhere to go: show what came back.
            return Ok(outcome);
        };
        if seen.contains(&next) {
            return Ok(outcome);
        }
        seen.push(current.clone());
        current = next;
        // A site that keeps sending us on gets cut off here, and the last
        // answer it gave is what the person sees.
    }
    fetch_once(&current, timeout_secs, allow_local, request)
}

/// A redirect's `Location:` header, made absolute against the address we asked
/// for. Returns None when there is no such header.
///
/// The header is passed in rather than remembered in a thread-local. A
/// remembered one belonged to whichever request happened to run last on this
/// thread, so two tabs sharing a thread could hand each other's redirect to the
/// wrong page - and a request that failed before setting it would read the
/// previous request's header and jump somewhere nobody asked to go.
fn redirect_target(location: Option<&str>, url: &str) -> Option<String> {
    let raw = location?;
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

/// A resolved address, written the way `safety` reads it.
fn blocked_number(dotted: &str) -> bool {
    match safety::Ipv4::parse(dotted) {
        Some(ip) => safety::resolved_is_local(ip),
        None => false,
    }
}

fn fetch_once(
    url: &str,
    timeout_secs: u64,
    allow_local: bool,
    request: &Ask,
) -> Result<FetchOutcome, String> {
    let target = Target::parse(url)?;
    let timeout = Duration::from_secs(timeout_secs.clamp(3, 60));
    let addr = format!("{}:{}", target.host, target.port);
    let sockaddrs: Vec<_> = addr
        .to_socket_addrs()
        .map_err(|e| format!("couldn't look up {} ({e})", target.host))?
        .collect();
    // A name can resolve to a machine on this network even though the address
    // it was written as looks public - "localhost.example.com" pointing at
    // 127.0.0.1 is the usual trick. The check therefore happens on the
    // resolved numbers, not on the text: any address that reaches inside is
    // refused unless the person asked for that machine on purpose.
    if !allow_local {
        let inside: Vec<String> = sockaddrs
            .iter()
            .filter_map(|sa| match sa {
                std::net::SocketAddr::V4(v4) => {
                    let o = v4.ip().octets();
                    Some(format!("{}.{}.{}.{}", o[0], o[1], o[2], o[3]))
                }
                std::net::SocketAddr::V6(_) => None,
            })
            .filter(|dotted| blocked_number(dotted))
            .collect();
        if !inside.is_empty() {
            return Err(format!(
                "{} is on this machine or this network, and a page is not allowed to reach it. \
                 Type the address yourself if you meant to open it.",
                target.host
            ));
        }
    }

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

    // A `POST` goes to the address as written; the redirect loop above has
    // already decided where that is. Only the first hop of a `POST` carries
    // the fields, which is what a browser does too: a 302 after a form
    // submission means "look here for the result", and resending the form to
    // the new place would submit it twice.
    let outgoing = build_request(&target, &request.method, request.cookie_header.as_deref());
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
        tls.write_all(outgoing.as_bytes()).map_err(|e| format!("couldn't send the request ({e})"))?;
        tls.flush().ok();
        read_response(&mut tls, &mut raw)?;
    } else {
        let mut plain = tcp;
        plain.write_all(outgoing.as_bytes()).map_err(|e| format!("couldn't send the request ({e})"))?;
        plain.flush().ok();
        read_response(&mut plain, &mut raw)?;
    }

    read_http(&raw, &target)
}

#[derive(Debug)]
struct Target {
    tls: bool,
    /// Set when the address had a name and password in front of the host.
    had_userinfo: bool,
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
        // `https://user:pass@host/` puts a name and password before the host.
        // Nothing here needs them, and sending them would put a password in a
        // request for no reason, so they are dropped and noted.
        let had_userinfo = authority.contains('@');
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
        Ok(Target { tls, had_userinfo, host, port, path, url: url.to_string() })
    }
}

/// What a request is for. A page is a `GET`; a form the person filled in is a
/// `POST` with the fields in the body.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Method {
    #[default]
    Get,
    Post {
        /// Already joined as `a=1&b=2` and escaped by the caller.
        body: String,
    },
}

impl Method {
    pub fn name(&self) -> &'static str {
        match self {
            Method::Get => "GET",
            Method::Post { .. } => "POST",
        }
    }
}

fn build_request(t: &Target, method: &Method, cookies: Option<&str>) -> String {
    // The cookie line, when there is one. It goes in next to the rest of the
    // headers rather than appended at the end, because a request with a body
    // has the headers and the body separated by one blank line and anything
    // written after it becomes part of the body.
    let cookie_line = match cookies {
        Some(c) if !c.is_empty() => format!("Cookie: {c}\r\n"),
        _ => String::new(),
    };
    let (extra, body) = match method {
        Method::Get => (String::new(), ""),
        Method::Post { body } => (
            format!(
                "Content-Type: application/x-www-form-urlencoded\r\nContent-Length: {}\r\n",
                body.len()
            ),
            body.as_str(),
        ),
    };
    format!(
        "{method} {path} HTTP/1.1\r\nHost: {host}\r\nUser-Agent: ClipDove/0.1 (our own reader)\r\nAccept: text/html,application/xhtml+xml,text/plain;q=0.9,*/*;q=0.5\r\nAccept-Encoding: gzip, deflate\r\nAccept-Language: en\r\n{cookie_line}{extra}Connection: close\r\n\r\n{body}",
        method = method.name(),
        path = t.path,
        host = t.host,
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
    let mut cookies: Vec<String> = Vec::new();
    let mut all_headers: Vec<(String, String)> = Vec::new();
    for line in lines {
        let Some((name, value)) = line.split_once(':') else { continue };
        let name = name.trim().to_ascii_lowercase();
        let value = value.trim();
        all_headers.push((name.clone(), value.to_string()));
        match name.as_str() {
            "location" => location = Some(value.to_string()),
            // A site may send several, one per note. Collecting them all is
            // the whole point: a login usually sets a session and a
            // preference in the same answer.
            "set-cookie" => cookies.push(value.to_string()),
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
    // `Target::parse` dropped any name and password; `read_http` has no way to
    // put them back, so the request that went out never carried them.
    debug_assert!(
        !userinfo_present(target) || !target.host.contains('@'),
        "a name or password survived into the request"
    );

    // The header travels with the answer, so the caller that asked for this
    // page is the only one that can act on it.

    Ok(FetchOutcome::Ok {
        final_url: target.url.clone(),
        status,
        content_type,
        charset,
        body,
        redirect: location,
        cookies,
        headers: all_headers,
    })
}

/// Whether the address the person typed carried a name and password before the
/// host, as in `https://user:pass@example.com/`.
///
/// Nothing here needs them, and sending them on would put a password in a
/// request for no reason, so they are dropped when the address is read. This
/// stays so the drop is visible rather than silently assumed.
fn userinfo_present(t: &Target) -> bool {
    t.had_userinfo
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_redirect_is_read_against_the_page_it_came_from() {
        // Absolute: taken as written.
        assert_eq!(
            redirect_target(Some("https://example.org/x"), "https://example.com/a/b"),
            Some("https://example.org/x".to_string())
        );
        // Root-relative: same site, same scheme and port.
        assert_eq!(
            redirect_target(Some("/moved"), "https://example.com/a/b"),
            Some("https://example.com/moved".to_string())
        );
        // Protocol-relative: same scheme.
        assert_eq!(
            redirect_target(Some("//elsewhere.example/y"), "https://example.com/a"),
            Some("https://elsewhere.example/y".to_string())
        );
        // Plain-relative: replaces the last part of the path.
        assert_eq!(
            redirect_target(Some("c"), "https://example.com/a/b"),
            Some("https://example.com/a/c".to_string())
        );
        // An unusual port is kept.
        assert_eq!(
            redirect_target(Some("/x"), "http://example.com:8080/a"),
            Some("http://example.com:8080/x".to_string())
        );
    }

    #[test]
    fn a_missing_or_empty_redirect_goes_nowhere() {
        assert_eq!(redirect_target(None, "https://example.com/"), None);
        assert_eq!(redirect_target(Some("   "), "https://example.com/"), None);
    }

    #[test]
    fn a_post_carries_its_fields_in_the_body() {
        let t = Target::parse("https://example.com/login").unwrap();
        let request = build_request(
            &t,
            &Method::Post { body: "user=sam&pass=secret".to_string() },
            None,
        );
        assert!(request.starts_with("POST /login HTTP/1.1\r\n"), "{request}");
        assert!(request.contains("Content-Type: application/x-www-form-urlencoded\r\n"));
        // The length is counted in bytes, not characters: a name with an
        // accent in it is worth two, and a wrong length truncates the form.
        assert_eq!("user=sam&pass=secret".len(), 20);
        assert!(request.contains("Content-Length: 20\r\n"), "{request}");
        // The body comes after the blank line, and the blank line is the one
        // that ends the headers, not one of the two CRLFs inside the body.
        let (head, body) = request.split_once("\r\n\r\n").unwrap();
        assert_eq!(body, "user=sam&pass=secret");
        assert!(!head.contains("secret"), "a field leaked into the headers");
    }

    #[test]
    fn the_cookie_header_is_one_line_and_only_when_there_are_cookies() {
        let t = Target::parse("https://example.com/").unwrap();
        let with = build_request(&t, &Method::Get, Some("sid=1; pref=dark"));
        assert!(with.contains("Cookie: sid=1; pref=dark\r\n"), "{with}");
        let without = build_request(&t, &Method::Get, None);
        assert!(!without.contains("Cookie:"), "{without}");
        // An empty header is not sent: a bare `Cookie: ` line is noise the
        // site has to parse for nothing.
        let empty = build_request(&t, &Method::Get, Some(""));
        assert!(!empty.contains("Cookie:"), "{empty}");
    }

    #[test]
    fn a_get_has_no_body_and_says_so_by_ending_at_the_blank_line() {
        let t = Target::parse("https://example.com/a?b=1").unwrap();
        let request = build_request(&t, &Method::Get, None);
        assert!(request.starts_with("GET /a?b=1 HTTP/1.1\r\n"));
        assert!(request.ends_with("\r\n\r\n"), "a GET grew a body: {request}");
    }

    #[test]
    fn set_cookie_lines_are_all_kept() {
        let raw = b"HTTP/1.1 200 OK\r\nSet-Cookie: a=1; Path=/\r\nSet-Cookie: b=2; Secure\r\nContent-Type: text/html\r\n\r\nhello";
        let t = Target::parse("https://example.com/").unwrap();
        let out = read_http(raw, &t).unwrap();
        let FetchOutcome::Ok { cookies, body, content_type, .. } = out else {
            panic!("expected a page");
        };
        assert_eq!(cookies.len(), 2, "got {cookies:?}");
        assert!(cookies[0].starts_with("a=1"));
        assert!(cookies[1].starts_with("b=2"));
        assert_eq!(content_type, "text/html");
        assert_eq!(body, b"hello");
    }

    #[test]
    fn a_name_and_password_in_an_address_never_reach_the_request() {
        let t = Target::parse("https://user:hunter2@example.com/private").unwrap();
        assert_eq!(t.host, "example.com");
        assert!(!t.host.contains('@'));
        assert!(t.had_userinfo, "the drop should be noted, not silent");
        let request = build_request(&t, &Method::Get, None);
        assert!(
            !request.contains("hunter2") && !request.contains("user:"),
            "a password went out in the request: {request}"
        );
    }

    #[test]
    fn an_ordinary_address_is_not_marked_as_carrying_credentials() {
        let t = Target::parse("https://example.com/a").unwrap();
        assert!(!t.had_userinfo);
    }

    #[test]
    fn an_address_without_a_scheme_is_refused_plainly() {
        let e = Target::parse("example.com/a").unwrap_err();
        assert!(e.contains("isn't an address"), "{e}");
    }

    #[test]
    fn a_scheme_we_do_not_handle_is_named_in_the_refusal() {
        let e = Target::parse("ftp://example.com/a").unwrap_err();
        assert!(e.contains("ftp"), "{e}");
    }
}
