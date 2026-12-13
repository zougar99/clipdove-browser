# ADR-001: Local network access and the trust boundary

**Status:** Proposed · **Date:** 2026-12-13 · **Inspection snapshot:** `2b0fd65`
**Supersedes:** nothing · **Blocks:** any patch touching `Reach`, `allow_local`,
`blocked_number`, or the fetch gates.

---

## 1. The problem

The program decides whether a request may reach the local machine or the local
network. That decision is made in three places that do not agree, and the input
that feeds it is not always trustworthy.

### 1.1 The rule as written

`app.rs:653-654`, above the only call on the navigation path:

```rust
// Whether this address may reach the machine it runs on. Only an
// address the person typed can; a link followed from a page cannot.
let reach = page::Reach::from_typed_address(&url);
```

This is the intended rule, and it is correct. The implementation does not hold
it.

### 1.2 Where the rule is broken

`Reach::from_typed_address` (`page.rs:202`) decides purely from the **string**:

```rust
if crate::safety::is_local(url) { Reach::Local } else { Reach::Public }
```

It has no way to know where the string came from, and it is asked to decide for
addresses that no person typed:

| caller | where the address comes from | correct? |
| --- | --- | --- |
| `app.rs:655` | the address bar, or a link the person clicked | a click is a gesture, not a typed address — already questionable |
| `app.rs:3511` | **a form's `action`, chosen by the page** | **no** |

`send_to` reaches `app.rs:3511` from `app.rs:3377` when a form is submitted:

```rust
if let Some((action, method)) = send_form {
    self.send_to(a, action, method);
}
```

### 1.3 The verified chain

1. A page contains `<form action="http://127.0.0.1:8080/admin">`.
2. The person presses submit. The gesture is theirs; the destination is not.
3. `app.rs:3511` → `from_typed_address("http://127.0.0.1:8080/admin")`.
4. `safety.rs:155` → `Ipv4(127,0,0,1).is_private()` → `true`.
5. `Reach::Local` → `app.rs:3541` → `page.rs` → `allow_local: true`.
6. `net.rs:217` — `if !allow_local { ... }` — **the whole gate is skipped**.
7. The request leaves for loopback.

No other check covers this: `blocked_request` (`app.rs:1389`) matches hostnames
against a **tracker** blocklist and returns `None` for an empty site. It is not
a local-address check.

### 1.4 A second, independent gap

Both copies of the gate discard every IPv6 address:

- `net.rs:225` — `std::net::SocketAddr::V6(_) => None`
- `fetcher.rs:278` — `std::net::SocketAddr::V6(_) => false`

Two implementations, same omission, neither aware of the other. `safety.rs:157`
asserts in a comment that "every IPv6 request is refused by the fetcher";
nothing in `net.rs` enforces that. That claim is **unverified** and must not be
cited as mitigation.

### 1.5 Redirects do not re-decide

`net.rs:126-145`, `fetch_all`:

```rust
let mut current = url.trim().to_string();
for _ in 0..=redirects_allowed {
    let outcome = fetch_once(&current, timeout_secs, allow_local, request)?;
    // ...
    current = next;
}
```

`allow_local` is fixed by the caller and passed unchanged to every hop. A page
that answered a permitted request can send the next hop anywhere, including
inward, and no decision is taken on the new address. The check happens **once,
before the first request** — `app.rs:653` says so explicitly ("The check runs
here, once, before anything goes out").

### 1.6 The download path is safe by accident

`Fetcher` holds `allow_local: bool`, initialised `false` at
`fetcher.rs:65` and only changeable through `set_allow_local`
(`fetcher.rs:69`). **`set_allow_local` has no callers anywhere in `src/`**
(`grep -rn set_allow_local src/` returns the definition only).

So downloads can never reach local addresses — **but not because anyone decided
that. Because the setter was never wired up.** This is the same pattern the
project has already been burned by: a limit that exists as an unused function.
It must be an explicit policy, not a side effect of dead code.

---

## 2. Decision

**Local access must follow the origin of the request, not the shape of the
address.**

A boolean derived from a URL string cannot express this. The decision needs to
be made where the request is created, by a value that records *who asked*.

### 2.1 The rule

| origin of the request | local access |
| --- | --- |
| the person typed the address and pressed Enter | **allowed, with the existing refusal message shown when it is a private address they typed deliberately** |
| a link clicked inside a page | **denied** |
| a form `action` on any page | **denied** |
| a redirect (`3xx`) from a remote site | **denied** |
| a download started by a page | **denied** |
| a download the person started from a typed address | **allowed only through the same typed entry point**, never through a page-supplied URL |

Note on the first row: "typed" does **not** mean "silently allowed". A typed
private address is still an unusual act. The current behaviour already refuses
and asks the person to type it deliberately; that is the acceptable model, and
it must remain.

### 2.2 Naming

`Reach::from_typed_address` is the wrong shape — a name that describes an input
where a decision belongs. Replace it with an explicit origin:

```
Origin::Typed          // came from the address bar
Origin::Link           // came from a document
Origin::Form           // came from a submitted form
Origin::Redirect       // came from a 3xx Location header
Origin::Download { by_person: bool }
```

and one function that maps **origin** to permission, with no access to the URL
string for the purpose of deciding. Whether an address is private becomes an
input to the refusal *message*, not to the permission.

### 2.3 One gate, not two

`net.rs:218` and `fetcher.rs:271` are the same rule written twice. They must
become one function, so a gap cannot exist in one and not the other. Any patch
that fixes only one of them has not fixed the vulnerability.

### 2.4 Both families, one policy

IPv4 and IPv6 must be checked by the same predicate, applied to the **resolved**
addresses:

- IPv4: loopback `127/8`, private `10/8`, `172.16/12`, `192.168/16`,
  link-local `169.254/16`, `0.0.0.0/8`, CGNAT `100.64/10`
- IPv6: loopback `::1`, unspecified `::`, unique-local `fc00::/7`,
  link-local `fe80::/10`
- **IPv4-mapped IPv6** `::ffff:a.b.c.d` — must be unwrapped and checked as IPv4.
  This is the case most often missed and it is the one that defeats an
  IPv6-only fix.

### 2.5 Re-check on every hop

A redirect is a new request. The decision must be re-taken for the new address,
not inherited. The same applies to any internal re-request (retry, resume,
`Range` continuation).

### 2.6 Resolution must not be repeated

DNS rebinding works by answering the check with a public address and the
connection with a private one. Therefore:

- resolve once,
- check the resolved addresses,
- connect to **one of those same addresses**, not to the name again.

The current code does this correctly inside a single `fetch_once` — it collects
`sockaddrs`, checks them, then iterates `TcpStream::connect_timeout` over the
same list. **That part is right and must be preserved.** The gap is that a
redirect starts a fresh `fetch_once`, which resolves again.

---

## 3. Consequences

**Accepted:**

- A form on a page can no longer reach a local service. Some local tooling that
  relies on a web page posting to `127.0.0.1` will stop working. That is the
  point; there is no exemption list in this ADR.
- A `3xx` to a private address is refused rather than followed.
- `set_allow_local` either gets a deliberate call site with a stated policy, or
  it is deleted. Leaving it unused is not an option — the ADR depends on it
  being a decision.

**Rejected alternatives:**

- *"Just fix `V6(_) => None`."* Insufficient: the IPv4 form path stays open, and
  the redirect path stays open.
- *"Check the URL string instead of the resolved address."* Insufficient: `::ffff:127.0.0.1`
  and any name that resolves inward defeat string matching.
- *"Block all private addresses unconditionally."* Rejected: a person typing
  `http://192.168.1.1/` on their own LAN is legitimate and is how routers are
  configured.

---

## 4. Acceptance criteria, before any patch is called a fix

A patch is not accepted until **all** of the following exist as executable
tests that fail on today's code:

1. `Reach`/`Origin` is not derived from a page-supplied address on the form,
   link, redirect or page-download paths.
2. IPv4 loopback, private and link-local are refused when the origin is a page.
3. IPv6 `::1`, `fc00::/7`, `fe80::/10` are refused when the origin is a page.
4. **IPv4-mapped IPv6** `::ffff:127.0.0.1` is refused.
5. A redirect to a private address is refused, and the refusal happens **before
   connecting**.
6. A foreign page submitting a form to a local service produces **no network
   traffic** — asserted by attempting the connection and observing the refusal,
   not by inspecting a return value alone.
7. A typed private address still works, so the fix has not simply removed the
   feature.
8. Both gates share one implementation; a test asserting the shared function
   exists and is used by both call sites.

Tests 2–6 **cannot pass on the current code**, which is what makes them
acceptance tests rather than descriptions.

---

## 5. What this ADR does not claim

- **That the vulnerability has been exploited.** Reading the code proves the
  path exists. It does not prove reachability in a running build; no build
  exists in the environment where this was written.
- **That IPv6 is reachable in practice.** An earlier draft used a Python
  `getaddrinfo` measurement to argue it was not. That was the wrong evidence —
  Python's resolver is not Rust's `ToSocketAddrs`, and Rust can parse `[::1]:80`
  directly with no DNS path. The question is open.
- **Anything about `Cargo.lock` or CI.** Separate problem, see
  `CI-VERIFICATION.md`.

## 6. Open question that must be answered before coding

**Does the refusal belong at the gate or at the origin?** This ADR puts it at
the origin, because a boolean cannot carry provenance. But the gate is where
the resolved address is known, and IPv4-mapped unwrapping has to happen there.
The clean split is: **origin decides *whether* local access is permitted at all;
the gate decides *which* addresses are local, for both families, in one place.**
That split needs to be agreed before anyone writes it, because the two
alternatives produce very different patches.
