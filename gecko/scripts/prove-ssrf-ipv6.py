#!/usr/bin/env python3
"""Prove or disprove F-01: does a URL the reader accepts actually reach ::1?

This is not a rewrite of the browser. It is a line-by-line transcription of the
exact functions that decide, taken from src/net.rs, followed by a real socket
connection to a real listener. Where Rust and Python differ (sockaddr
representation) the difference is spelled out at the point it matters.

Transcribed:
    Target::parse          net.rs:303-330
    blocked_number         net.rs:192-197
    safety::Ipv4::parse    safety.rs  (impl of parse)
    safety::resolved_is_local  safety.rs:167-169
    safety::Ipv4::is_private   safety.rs:64-79
    the filter_map at       net.rs:218-240
    the connect loop at     net.rs:241-255

Run:  python3 gecko/scripts/prove-ssrf-ipv6.py
Exit: 0 if the bypass is NOT reproducible (good), 2 if it IS (bad).
"""
import socket
import struct
import sys
import threading
import time

# ---------------------------------------------------------------- safety.rs:64
def is_private(dotted):
    """Transcription of Ipv4::is_private, safety.rs:64-79."""
    try:
        a, b, c, d = (int(x) for x in dotted.split("."))
        if not all(0 <= n <= 255 for n in (a, b, c, d)):
            return False
    except Exception:
        return False
    if a == 0: return True           # (0, _)
    if a == 10: return True          # (10, _)
    if a == 127: return True         # (127, _)
    if a == 169 and b == 254: return True   # (169, 254)  cloud metadata
    if a == 172 and 16 <= b <= 31: return True
    if a == 192 and b == 168: return True
    if a == 192 and b == 0: return True
    if a == 198 and b in (18, 19): return True
    if a == 100 and 64 <= b <= 127: return True
    if a == 255 and b == 255: return True
    return False

# ------------------------------------------------------------- net.rs:192-197
def ipv4_parse(dotted):
    """safety::Ipv4::parse — returns None when the text is not four dot parts."""
    parts = dotted.split(".")
    if len(parts) != 4:
        return None
    try:
        nums = [int(p) for p in parts]
    except Exception:
        return None
    if not all(0 <= n <= 255 for n in nums):
        return None
    return dotted

def blocked_number(dotted):
    """net.rs:192-197, verbatim."""
    parsed = ipv4_parse(dotted)
    if parsed is None:
        return False          # <-- "not local" for anything unparseable
    return is_private(parsed)

# --------------------------------------------------------------- net.rs:303
def target_parse(url):
    """Target::parse, net.rs:303-330. Returns (tls, host, port) or None."""
    url = url.strip()
    if "://" not in url:
        return None
    scheme, rest = url.split("://", 1)
    scheme = scheme.lower()
    if scheme == "https":
        tls = True
    elif scheme == "http":
        tls = False
    else:
        return None
    # authority ends at the first '/'
    idx = rest.find("/")
    if idx >= 0:
        authority, path = rest[:idx], rest[idx:]
    else:
        authority, path = rest, "/"
    # drop userinfo
    if "@" in authority:
        authority = authority.rsplit("@", 1)[-1]
    # split host:port on the LAST colon
    host, port = authority, (443 if tls else 80)
    if ":" in authority:
        h, p = authority.rsplit(":", 1)
        if p and p.isdigit():
            host, port = h, int(p)
    if not host:
        return None
    return (tls, host, port)

# -------------------------------------------------- net.rs:218-240 (the gate)
def ssrf_filter(sockaddrs):
    """The filter_map from net.rs:218-240.

    Rust's SocketAddr::V4 gives an Ipv4Addr whose .octets() are four numbers;
    that is exactly what this checks. SocketAddr::V6 maps to None, which the
    `.filter(blocked_number)` treats as "not inside" - i.e. allowed.
    """
    inside = []
    for family, addr, _port in sockaddrs:
        if family == socket.AF_INET:
            packed = (addr if isinstance(addr, bytes)
                      else socket.inet_pton(socket.AF_INET, addr))
            dotted = "%d.%d.%d.%d" % struct.unpack("!BBBB", packed)
            if blocked_number(dotted):
                inside.append(dotted)
        elif family == socket.AF_INET6:
            # net.rs:226  `std::net::SocketAddr::V6(_) => None`
            pass
    return inside

# ------------------------------------------- std::net::ToSocketAddrs for &str
def to_socket_addrs(host, port):
    """Rust's `format!("{host}:{port}").to_socket_addrs()`.

    This is the detail the first version of this script got wrong, and getting
    it wrong produced a false negative. Rust's `impl ToSocketAddrs for str`
    does this, in this order (library/std/src/net/addr.rs):

        if let Ok(addr) = self.parse() { return Ok(vec![addr]); }
        resolve_socket_addr(...)          // getaddrinfo

    `"[::1]:80".parse::<SocketAddr>()` SUCCEEDS in Rust - std's SocketAddr
    parser understands the bracketed form. Python's getaddrinfo does not, and
    refuses the bracketed text with "Name or service not known".

    So the browser does not go near DNS for `http://[::1]/`; it parses the
    string straight into SocketAddr::V6(::1) and then connects. The Python
    replica has to do the same or it tests the wrong program.
    """
    text = f"{host}:{port}"
    # Rust: parse as SocketAddr first.
    if text.startswith("["):
        end = text.find("]")
        if end > 0:
            inner = text[1:end]
            rest = text[end + 1:]
            if rest.startswith(":") and rest[1:].isdigit():
                try:
                    packed = socket.inet_pton(socket.AF_INET6, inner)
                    return [(socket.AF_INET6, packed, int(rest[1:]))]
                except OSError:
                    pass
    # Plain "a.b.c.d:p" form.
    if ":" in text:
        h, p = text.rsplit(":", 1)
        if p.isdigit() and h.count(".") == 3:
            try:
                packed = socket.inet_pton(socket.AF_INET, h)
                return [(socket.AF_INET, packed, int(p))]
            except OSError:
                pass
    # Falling through to getaddrinfo, exactly like Rust does.
    infos = socket.getaddrinfo(host, port, proto=socket.IPPROTO_TCP)
    return [(f, sa[0], sa[1]) for (f, _t, _p, _c, sa) in infos]


# --------------------------------------------------------- the whole pipeline
def would_fetch(url, allow_local=False):
    """What the reader would do for this URL, minus the TLS handshake."""
    t = target_parse(url)
    if t is None:
        return ("refused", "Target::parse rejected it")
    tls, host, port = t
    try:
        sockaddrs = to_socket_addrs(host, port)
    except Exception as e:
        return ("refused", f"name resolution failed: {e}")
    if not allow_local:
        inside = ssrf_filter(sockaddrs)
        if inside:
            return ("refused", f"blocked as local: {inside}")
    return ("allowed", (tls, host, port, [s[1] for s in sockaddrs]))


def main():
    results = []

    # ---- part 1: what the gate decides, per URL -------------------------
    print("=" * 72)
    print("PART 1 - what the SSRF gate decides (pure transcription of net.rs)")
    print("=" * 72)
    print(f"{'URL':38} {'gate':9} {'detail'}")
    print("-" * 72)
    cases = [
        "http://127.0.0.1/",
        "http://[::1]/",
        "http://[::ffff:127.0.0.1]/",
        "http://[fd00::1]/",
        "http://[fe80::1]/",
        "http://[2001:db8::1]/",
        "http://localhost/",
        "http://example.com/",
    ]
    for url in cases:
        verdict, detail = would_fetch(url)
        shown = detail if isinstance(detail, str) else f"connects to {detail[3]}"
        print(f"{url:38} {verdict:9} {shown[:40]}")
        results.append((url, verdict, detail))

    # ---- part 2: does it ACTUALLY connect? ------------------------------
    print()
    print("=" * 72)
    print("PART 2 - a real listener on ::1 and on ::ffff:127.0.0.1")
    print("=" * 72)

    reached = {}

    def serve(family, bind_addr, label, hits):
        srv = socket.socket(family, socket.SOCK_STREAM)
        srv.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
        srv.bind((bind_addr, 0))
        port = srv.getsockname()[1]
        srv.listen(4)
        srv.settimeout(6)
        hits[label] = {"port": port, "hit": False, "peer": None}
        try:
            while True:
                conn, peer = srv.accept()
                hits[label]["hit"] = True
                hits[label]["peer"] = peer[0]
                conn.sendall(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nOK")
                conn.close()
        except socket.timeout:
            pass
        finally:
            srv.close()

    hits = {}
    threads = [
        threading.Thread(target=serve, args=(socket.AF_INET6, "::1", "::1", hits), daemon=True),
        threading.Thread(target=serve, args=(socket.AF_INET6, "::ffff:127.0.0.1", "v4mapped", hits), daemon=True),
    ]
    for t in threads:
        t.start()
    time.sleep(0.4)

    for label in ("::1", "v4mapped"):
        if label not in hits:
            print(f"  {label}: listener did not start")
            continue
        port = hits[label]["port"]
        # The literal a page could put in an <img src> or a redirect.
        if label == "::1":
            url = f"http://[::1]:{port}/secret"
        else:
            url = f"http://[::ffff:127.0.0.1]:{port}/secret"

        verdict, detail = would_fetch(url)
        print()
        print(f"  URL a page would use:  {url}")
        print(f"  SSRF gate verdict:     {verdict.upper()}")
        if verdict == "allowed":
            tls, host, port2, addrs = detail
            print(f"  gate resolved to:      {addrs}")
            # Now do exactly what net.rs:241-255 does: connect_timeout.
            reached_it = False
            for packed in addrs:
                # net.rs:241-255: for each SocketAddr, connect_timeout.
                fam = socket.AF_INET6 if len(packed) == 16 else socket.AF_INET
                pretty = socket.inet_ntop(fam, packed)
                try:
                    c = socket.socket(fam, socket.SOCK_STREAM)
                    c.settimeout(3)
                    # AF_INET6 takes a 4-tuple in Python; Rust's SocketAddr
                    # carries (addr, port) only and connect_timeout fills the
                    # rest with 0. Same connection either way.
                    c.connect((pretty, port2, 0, 0) if fam == socket.AF_INET6
                              else (pretty, port2))
                    c.sendall(b"GET /secret HTTP/1.1\r\nHost: x\r\n\r\n")
                    data = c.recv(64)
                    c.close()
                    print(f"  ACTUAL CONNECT:        SUCCEEDED to [{pretty}]:{port2}")
                    print(f"  server answered:       {data[:24]!r}")
                    reached_it = True
                    break
                except Exception as e:
                    print(f"  connect to [{pretty}]:{port2} failed: {e}")
            if reached_it and hits[label]["hit"]:
                print(f"  listener saw a peer:   {hits[label]['peer']}")
                reached[label] = True
        time.sleep(0.3)

    # ---- part 3: the IPv4 control --------------------------------------
    print()
    print("=" * 72)
    print("PART 3 - control: the same attack over IPv4 must be BLOCKED")
    print("=" * 72)
    srv = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
    srv.bind(("127.0.0.1", 0))
    p4 = srv.getsockname()[1]
    srv.close()
    v, d = would_fetch(f"http://127.0.0.1:{p4}/secret")
    print(f"  http://127.0.0.1:{p4}/secret  ->  {v.upper()}: {d}")
    control_ok = v == "refused"

    # ---- verdict --------------------------------------------------------
    print()
    print("=" * 72)
    for label in ("::1", "v4mapped"):
        state = "REACHED" if reached.get(label) else "not reached"
        print(f"  {label:10} {state}")
    print(f"  IPv4 control: {'BLOCKED (correct)' if control_ok else 'also bypassed'}")
    print("=" * 72)

    if reached.get("::1") or reached.get("v4mapped"):
        print("\nF-01 is REPRODUCIBLE: a URL the reader accepts reached a socket")
        print("bound to a loopback address, and the SSRF gate said ALLOWED.")
        return 2
    print("\nF-01 is NOT reproducible in this environment.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
