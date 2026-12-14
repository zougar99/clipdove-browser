# ADR-001: Local network access and the trust boundary

**Status:** Accepted (decisions settled, see 5.1) · **Date:** 2026-12-13 · **Inspection snapshot:** `2b0fd65`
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

### 2.1 The policy table

This table is the **decided policy** (5.1). It is not a description of current
behaviour — current behaviour is section 1, and it differs.

| `RequestInitiator` | local network access |
| --- | --- |
| `UserNavigation` | **ask, then allow** — a confirmation, bound to that one destination and consumed by that one request (5.1.1) |
| `PageNavigation` | **deny** |
| `FormSubmission` | **deny** |
| `Redirect` | **re-evaluate**, never inherit. A redirect from a permitted request is a new request by a page, so it is `PageNavigation` for this purpose |
| `UserDownload` | **ask, same model** — its own confirmation, separate from navigation (5.1.4) |
| `PageDownload` | **deny** |

### 2.1.1 What `UserNavigation` and `UserDownload` actually mean

This is the part that must be settled before code, because "the person typed it"
is doing a lot of work in the table above and is easy to over-read.

**What counts as `UserNavigation`:** an address entered in the address bar and
confirmed by Enter. Nothing else. A click on a link is `PageNavigation` even
though a person performed it — the *destination* was chosen by the page, and the
destination is what this policy is about.

**Does `UserNavigation` grant local access directly?** **No — decided, see
5.1.1.** Typing an address is an act of navigation, not an authorisation, and
this ADR does not repeat one level up the mistake it is fixing one level down.

For the record, the alternative was considered and rejected:

- **Option A — typed means permitted.** A typed `http://192.168.1.1/` loads
  immediately. Convenient, and it is how a person configures a router. Rejected
  because it turns a social-engineering path ("paste this into your address
  bar") into a local-access grant.
- **Option B — typed means asked, not granted.** A typed private address
  produces an explicit confirmation, and only that confirmation permits the
  request. **Adopted.** The cost is friction on a legitimate action, and a
  dialog people may learn to dismiss — which is a real cost, and it is why the
  confirmation's wording is still open in section 6.

**`UserDownload`** is narrower than `UserNavigation`: only a download whose URL
came from the address bar. A download triggered by a page is `PageDownload` and
is denied, regardless of what the page's own UI claimed. A person clicking a
"download" button in a page **has not** initiated `UserDownload` — the page did.

### 2.2 Naming: `RequestInitiator`, not `Origin`

`Reach::from_typed_address` is the wrong shape — a name that describes an input
where a decision belongs. It is replaced by an explicit initiator:

```rust
enum RequestInitiator {
    UserNavigation,    // typed in the address bar and confirmed
    PageNavigation,    // a link inside a document
    FormSubmission,    // a form's action, chosen by the page
    Redirect,          // a 3xx Location header
    UserDownload,      // a download the person asked for by typed address
    PageDownload,      // a download a page triggered
}
```

**The name is `RequestInitiator` deliberately.** `Origin` is a defined term in
web security — scheme + host + port, the unit of same-origin policy. It means
something specific and different, and a security-critical type carrying that
name would invite exactly the wrong assumptions six months from now. This type
records **who asked**, not **where it points**.

A single policy function maps initiator to permission. It must **not** take the
URL as an argument, so no implementation can quietly reintroduce a decision from
the string. Whether an address is private becomes an input to the refusal
*message*, not to the permission.

### 2.2.1 Why an enum and not a `bool`

The current `allow_local: bool` collapses two separate decisions into one bit:

1. **who initiated this request** — person, page, form, redirect, download;
2. **whether that kind of initiator may reach the local network**.

A boolean cannot represent (1), so it silently answers (2) for every caller,
including callers that did not exist when the boolean was introduced. Every new
path inherits an answer it was never granted. That is how `send_to` acquired
local access without anyone deciding it should.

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

**Specifically for redirects:** a `3xx` arriving in answer to a
`UserNavigation` does **not** inherit `UserNavigation`'s permission. The next
hop is initiated by the page (`Redirect` → treated as page-initiated for this
policy). If the target is private, it is refused and the person sees the
redirect target in the refusal rather than being silently taken there.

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
- `set_allow_local` is **deleted**, not wired up. `Fetcher` starts denied and
  the only thing that can permit a local download is a `UserDownload`
  initiator reaching the central policy. A setter that takes a `bool` is the
  same defect in a different place: it lets any caller grant access without
  saying who asked. "It currently has no callers" is **not** a security
  property and this ADR does not rely on it.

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

1. `RequestInitiator` is not derived from a page-supplied address on the form,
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

## 5.1 Decisions: settled

These are no longer open. Each was a choice that changes the patch, and each is
now recorded so the first patch does not silently make it.

| # | decision | choice |
| --- | --- | --- |
| 1 | `UserNavigation` — grant or ask? | **B — ask, don't grant** |
| 2 | where the refusal lives | **split: initiator decides *whether*, the gate decides *which addresses*** |
| 3 | an already-open tab when the policy changes | **re-evaluate every new request; revoke in-flight local requests; do not close tabs** |
| 4 | how long an approval lasts | **one request only** — no persistence in the first version |

### 5.1.1 Decision 1 — `UserNavigation` is ask, not grant

- A public address proceeds normally. No change.
- A **local or private** address typed into the address bar produces an explicit
  confirmation, and only that confirmation permits the request.
- The confirmation is **bound to that destination**. It is not a general
  permission for that site, that origin, or local access in general.
- A link, a form, or a redirect may **not** consume that confirmation. An
  approval given for a navigation cannot be reused by anything the page asks
  for afterwards.

### 5.1.2 Decision 2 — split the two questions

- **`RequestInitiator` decides *whether* local access may be requested at all.**
  It has no access to the URL for this purpose.
- **The network gate decides *whether the destination is local***, for IPv4 and
  IPv6 and IPv4-mapped IPv6, and applies the decision **before connecting**.
- There is **one gate**. `net.rs:218` and `fetcher.rs:271` are two
  implementations today and must become one call. Two implementations are how
  the same gap appeared twice.

Stated as one line: **the initiator answers "may you ask?"; the gate answers
"is this address local?"** Neither alone is a decision, and neither may be
bypassed by the other.

### 5.1.3 Decision 3 — policy changes and open tabs

- An open tab **stays open**. Nothing is closed, and no data is cleared, without
  an explicit request from the person.
- Every **new** request — navigation, form, redirect hop — is evaluated against
  the **current** policy.
- A request **already in flight** toward a local address is **cancelled** if the
  permission is withdrawn. It is not allowed to finish on an old approval.
- An approval obtained under an old policy is **never** reused after the policy
  changes. It is not cached, inherited, or consulted.

### 5.1.4 Decision 4 — approval lives for one request

The confirmation in decision 1 is consumed by exactly the request it was given
for.

**What is deliberately not built in the first version:**

- no per-site allowlist,
- no "always allow this host" checkbox,
- no remembered decision across sessions,
- no permission stored per tab.

Each of those turns a confirmation into a standing grant, and a standing grant
is the thing this ADR exists to prevent. If a per-host allowlist is wanted
later, it needs its own ADR, its own storage design, and its own review — not a
checkbox added while fixing a trust boundary.

This also means the first version cannot be made more convenient by widening the
approval. Convenience is the pressure that produces standing grants.

## 5.2 Amended by ADR-002

One case in §2.4 was underspecified here and is now decided: a resolution set
containing **both** public and local addresses is **refused entirely**, with no
approval prompt. See `ADR-002-mixed-resolution-sets.md`.

§2.4 says "IPv4 and IPv6 must be checked by the same predicate, applied to the
resolved addresses". ADR-002 adds that the result is not a boolean over the set
but a **shape** — `AllOutside` / `AllInside` / `Mixed` — because a boolean is
exactly what lost this distinction the first time.

Nothing else in ADR-001 changes. §5.1.1's `UserNavigation` still asks; it just
cannot be reached by a mixed set.

## 6. What is still genuinely open

Two things, both smaller than the decisions above, neither blocking:

1. **The confirmation's wording and placement.** Required content: the literal
   address, that it is on the local network, and that it will be opened once.
   A dialog people dismiss without reading is a permission model in name only.
2. **Whether `PageDownload` should ever be permitted** to a public address that
   redirects inward — the redirect rule already covers it, but a download
   following redirects is a path worth naming explicitly when the code exists.

Neither changes the architecture. Both should be settled while writing the
patch, not before it.
