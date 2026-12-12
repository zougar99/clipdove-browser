//! Where a browser is allowed to go.
//!
//! A browser that will connect anywhere can be tricked into connecting
//! somewhere it should not: a page can link to `http://192.168.1.1/` and read
//! the router's own pages, or to `http://169.254.169.254/` and read the cloud
//! machine's secrets. Firefox blocks those "local network" requests when they
//! come from a public page, and so does this.
//!
//! The rule is small on purpose: an address on the machine itself or on a
//! private network is only opened when the person asked for it directly (typed
//! it, or it is one of our own pages). A link followed from a public page is
//! refused if it would reach inside.
//!
//! This module knows nothing about sockets. It answers one question - is this
//! host local? - and the fetcher asks it before dialling.

/// A host, taken apart enough to judge it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Host {
    /// A dotted number: 127.0.0.1, 10.0.0.5, 169.254.169.254.
    Address(Ipv4),
    /// A name: example.com, localhost, printer.local.
    Name(String),
    /// A bracketed address, which the fetcher does not speak: [::1].
    Bracketed(String),
}

/// An IPv4 address, kept as four numbers so the ranges can be read plainly.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ipv4(pub u8, pub u8, pub u8, pub u8);

impl Ipv4 {
    /// Read `a.b.c.d`. Returns None if it is not exactly four numbers.
    pub fn parse(text: &str) -> Option<Ipv4> {
        let mut parts = [0u8; 4];
        let mut count = 0;
        for piece in text.split('.') {
            if count == 4 {
                return None;
            }
            // A part may be a decimal number, or 0x hex like a browser accepts.
            let value = if let Some(hex) = piece.strip_prefix("0x").or_else(|| piece.strip_prefix("0X")) {
                u16::from_str_radix(hex, 16).ok()?
            } else {
                piece.parse::<u16>().ok()?
            };
            if value > 255 {
                return None;
            }
            parts[count] = value as u8;
            count += 1;
        }
        if count != 4 {
            return None;
        }
        Some(Ipv4(parts[0], parts[1], parts[2], parts[3]))
    }

    /// Ranges that are not "the public internet".
    ///
    /// These are the ones the IETF reserved for private use, plus the
    /// loopback, the link-local (where cloud metadata lives) and the
    /// unspecified address.
    pub fn is_private(&self) -> bool {
        let Ipv4(a, b, _, _) = *self;
        matches!(
            (a, b),
            (0, _)          // "this network", includes 0.0.0.0
            | (10, _)       // private
            | (127, _)      // loopback
            | (169, 254)    // link-local: cloud metadata is here
            | (172, 16..=31) // private
            | (192, 168)    // private
            | (192, 0)      // reserved for documentation/protocols
            | (198, 18..=19) // benchmarking
            | (100, 64..=127) // carrier-grade NAT
            | (255, 255)    // broadcast
        )
    }
}

/// Take a url's host apart. `url` is an absolute address like
/// `https://example.com:8443/path`. Returns None if there is no host.
pub fn host_of(url: &str) -> Option<Host> {
    let rest = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))?;

    // The host ends at the first path, query, fragment or the credentials' @.
    let end = rest
        .find(['/', '?', '#'])
        .unwrap_or(rest.len());
    let authority = &rest[..end];

    // Drop anything before an @ (user:password@host).
    let authority = match authority.rfind('@') {
        Some(at) => &authority[at + 1..],
        None => authority,
    };

    // A bracketed address is IPv6. It has colons inside it, so it is taken
    // apart before the port is looked for. The fetcher does not speak IPv6,
    // but a request for one must still be judged rather than quietly allowed.
    if let Some(rest) = authority.strip_prefix('[') {
        let close = rest.find(']')?;
        let addr = &rest[..close];
        if addr.is_empty() {
            return None;
        }
        return Some(Host::Bracketed(addr.to_ascii_lowercase()));
    }

    // Drop the port.
    let host = if let Some(colon) = authority.rfind(':') {
        &authority[..colon]
    } else {
        authority
    };
    let host = host.trim().trim_end_matches('.');
    if host.is_empty() {
        return None;
    }

    match Ipv4::parse(host) {
        Some(ip) => Some(Host::Address(ip)),
        None => Some(Host::Name(host.to_ascii_lowercase())),
    }
}

/// Names that always mean "this machine" or "this network".
fn name_is_local(name: &str) -> bool {
    let n = name.trim_end_matches('.');
    if n == "localhost" || n.ends_with(".localhost") {
        return true;
    }
    // A single word with no dot is resolved by some systems as a local name,
    // but it is also how intranet machines are named. Treat the well-known
    // ones as local and leave the rest alone; blocking every single word would
    // break ordinary intranet addresses a person typed on purpose.
    if !n.contains('.') {
        return matches!(n, "localhost" | "broadcasthost" | "local");
    }
    // mDNS: printer.local, nas.local.
    n.ends_with(".local") || n.ends_with(".internal") || n.ends_with(".home.arpa")
}

/// Whether an address points inside this machine or this private network.
///
/// A name that is not obviously local (example.com) answers false: it still
/// gets its lookup, and the lookup itself is what would have to be watched for
/// a name that resolves to a private number. That last step needs the resolved
/// address, which the fetcher has; see `host_is_local` in the caller's note.
pub fn is_local(url: &str) -> bool {
    match host_of(url) {
        Some(Host::Address(ip)) => ip.is_private(),
        Some(Host::Name(name)) => name_is_local(&name),
        // Every IPv6 request is refused by the fetcher, but the ones that
        // name this machine are called out as inside so the reason is right.
        Some(Host::Bracketed(addr)) => {
            addr == "::1" || addr == "::" || addr.starts_with("fe80") || addr.starts_with("fc") || addr.starts_with("fd")
        }
        None => false,
    }
}

/// Whether an address that a name resolved to is inside.
pub fn resolved_is_local(ip: Ipv4) -> bool {
    ip.is_private()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loopback_and_private_ranges_are_inside() {
        for url in [
            "http://127.0.0.1/",
            "http://127.0.0.1:8080/x",
            "https://localhost/",
            "http://192.168.1.1/",
            "http://10.0.0.1/",
            "http://172.16.0.1/",
            "http://172.31.255.255/",
            "http://169.254.169.254/latest/meta-data/",
            "http://0.0.0.0/",
            "http://[::1]/", // no IPv6 support: reported as a name, not a number
            "http://printer.local/",
            "http://nas.internal/",
        ] {
            assert!(is_local(url), "{url} should be inside");
        }
    }

    #[test]
    fn public_addresses_are_outside() {
        for url in [
            "https://example.com/",
            "https://www.google.com/search?q=x",
            "http://93.184.216.34/",
            "https://172.15.0.1/", // just below the private block
            "https://172.32.0.1/", // just above it
            "https://11.0.0.1/",
        ] {
            assert!(!is_local(url), "{url} should be outside");
        }
    }

    #[test]
    fn a_number_is_read_the_way_a_browser_reads_it() {
        assert_eq!(Ipv4::parse("1.2.3.4"), Some(Ipv4(1, 2, 3, 4)));
        assert_eq!(Ipv4::parse("0x7f.0.0.1"), Some(Ipv4(127, 0, 0, 1)));
        assert_eq!(Ipv4::parse("256.0.0.1"), None);
        assert_eq!(Ipv4::parse("1.2.3"), None);
        assert_eq!(Ipv4::parse("1.2.3.4.5"), None);
        assert_eq!(Ipv4::parse("example.com"), None);
    }

    #[test]
    fn the_host_is_read_past_a_port_and_credentials() {
        assert_eq!(
            host_of("https://user:pw@example.com:8443/a?b#c"),
            Some(Host::Name("example.com".into()))
        );
        assert_eq!(host_of("http://192.168.0.1/x"), Some(Host::Address(Ipv4(192, 168, 0, 1))));
        assert_eq!(host_of("https://EXAMPLE.com./"), Some(Host::Name("example.com".into())));
        assert_eq!(host_of("bwc://home"), None);
        assert_eq!(host_of("not a url"), None);
    }

    #[test]
    fn a_name_that_resolves_inside_is_caught_by_its_number() {
        // The fetcher asks this after the lookup, so a public name that points
        // at a private machine cannot get through.
        assert!(resolved_is_local(Ipv4(127, 0, 0, 1)));
        assert!(resolved_is_local(Ipv4(10, 1, 2, 3)));
        assert!(!resolved_is_local(Ipv4(93, 184, 216, 34)));
    }
}
