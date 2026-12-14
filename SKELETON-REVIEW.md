# API skeleton review — `RequestInitiator`, `NetworkGate`, `RequestContext`

**Status:** for review, not for commit as code · **Date:** 2026-12-13
**Implements:** ADR-001 (`894cfbf`) · **Inspection snapshot:** `2b0fd65`

This is **not** a compilable patch. It is the shape of the interface plus the
findings from checking that shape against the real call sites. Read section 2
first: it is the reason this is a review and not a commit.

---

## 1. The interface

Signatures only. No bodies. Where a body would be needed to make the shape
work, the signature says so instead of pretending.

### 1.1 Provenance

```rust
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RequestInitiator {
    UserNavigation,
    PageNavigation,
    FormSubmission,
    Redirect,
    UserDownload,
    PageDownload,
}
```

`Copy` is correct **here** and wrong for the approval. Provenance is a fact
about a request; copying the fact is harmless. The permission is not a fact.

```rust
pub enum LocalAccessDecision {
    Allow,
    Deny { reason: DenyReason },
    NeedsConfirmation { destination: Destination },
}
```

`NeedsConfirmation` carries the exact destination, because ADR-001 §5.1.1 binds
the approval to it. It carries **no** `bool`, so a caller cannot short-circuit
the dialog.

### 1.1.1 What `Destination` has to be

A URL string is not precise enough. Two different strings can reach the same
host, and one string can reach two different hosts depending on DNS. The
approval therefore has to be bound to something that cannot drift:

```rust
/// The thing a person approved, identified so that a later request can prove
/// it is the same thing.
pub struct Destination {
    /// scheme + host + port, normalised. NOT a substring of the URL.
    authority: String,
    /// the resolved addresses that were on screen when the person agreed.
    /// A later hop resolving to a different address is a different destination.
    addresses: Vec<std::net::IpAddr>,
    /// the port is inside `authority`, repeated here because it is the
    /// part most often normalised away by accident.
    port: u16,
}
```

Why the resolved addresses are part of the identity:

- **DNS rebinding** — if the approval were bound to the *name*, the name could
  resolve inward the second time. Binding to the addresses that were approved
  means a different answer is a **different destination**, and the approval does
  not apply.
- **Redirect** — the new hop's authority is a different one, so a
  `Destination` comparison fails and the approval is not inherited.
- **Normalisation** — `0127.0.0.1`, `0x7f.1`, and `127.0.0.1` are the same host.
  Comparing strings would treat them as different destinations reachable by the
  same approval. Normalise the authority before it is stored, and compare the
  normalised form.

`Destination` must implement `PartialEq` over all three fields. Comparing
authority alone is the bug this section exists to prevent.

### 1.1.2 Resolution happens once, before the approval — not twice

An earlier draft said the approved set should be used to **filter a second
resolution**. That was defensible and it is the wrong design. Corrected:

```
resolve once
     |
     v
classify every address (normalised)
     |
     v
store the validated SocketAddr set
     |
     v
pending approval
     |
     v
approve
     |
     v
connect to THE SAME SocketAddr values
```

**No second lookup after an approval exists.** Filtering a fresh answer is a
fallback for a design that already re-resolved; the design should not re-resolve
at all.

Why this is stronger, in the terms that matter:

- **Rebinding between approval and connection becomes impossible**, not merely
  detectable. There is no new answer to disagree with the old one.
- **What the person saw is what is dialled.** The addresses that were classified
  and shown are the addresses in the connect loop, by identity, not by
  re-derivation.
- **It removes the class of bug where filtering and resolution disagree** —
  including the current code's own shape, where `net.rs:206` resolves and
  `net.rs:241` loops the same vector (correct today, fragile the moment a UI
  round-trip is inserted between them).

**This is compatible with TLS, and it was checked rather than assumed.** `SNI`
does not come from the resolved address: `net.rs:272` builds
`ServerName::try_from(target.host.clone())` from the **host string**. So the
socket can be opened at a stored `SocketAddr` while the handshake still names the
host. Certificate validation is unaffected.

**What this changes in the current code:** today `sockaddrs` is local to
`fetch_once` and the approval does not exist yet. With a pending approval, the
validated set must **outlive** `fetch_once` — it becomes part of the pending
entry and is moved into the dispatch. That is the structural change, and it is
larger than "add an enum": `net.rs` must accept addresses rather than resolve
them.

```rust
/// Resolve and classify. The only place a name becomes addresses.
pub fn resolve_validated(
    host: &str,
    port: u16,
) -> Result<Vec<std::net::SocketAddr>, Refusal>

/// Dial exactly these. Never resolves, never substitutes.
pub fn fetch_at(
    addresses: &[std::net::SocketAddr],
    host_for_sni: &str,
    /* ... */
) -> Result<FetchOutcome, Refusal>
```

`fetch_at` taking `host_for_sni` separately is the whole point: the address and
the name are different inputs with different trust, and separating them makes
that visible in the signature.

### 1.1.2.1 `fetch_at`'s contract, written down

A function that accepts addresses is only a boundary if its contract says what it
will not do. A signature alone is not a boundary — `fetch_once` could be called
from inside it and nothing in the type system would complain.

The contract, as obligations on the implementation:

| must | must not |
| --- | --- |
| dial **only** the `SocketAddr` values it was given | resolve anything — no `to_socket_addrs`, no `getaddrinfo` |
| use `host_for_sni` for SNI and `Host:` **only** | accept a hostname it could look up |
| fail when the address list is empty | fall back to `fetch_once` when the list "looks wrong" |
| return the addresses it actually dialled | substitute an address from a different source |
| take the address and the name as separate inputs | derive one from the other |

The three roles stay distinct and none is inferred from another:

```
Target                      the site's identity: host string, scheme, port,
                            the Host: and SNI that must be sent
        |
        v
Validated SocketAddr set    the numbers that were resolved, normalised,
                            classified, and will be dialled as-is
        |
        v
LocalApproval               a person's consent, bound to ONE Destination
                            (canonical authority + that set) and consumable once
```

**How to enforce "must not resolve" beyond a comment:** `fetch_at` takes
`&[SocketAddr]` and no `&str` that could be a host, which is already true above —
but the real guard is that `fetch_at` **must not call `Target::parse`**, because
`Target::parse` is what produces the host string that resolution needs. Keeping
`fetch_at` behind a `Target` that was parsed once, upstream, makes a second
resolution awkward rather than forbidden. That is honest: the type system does
not prevent it, and a test asserting "no resolution happened" needs the listener
approach from §3.1.4 to be meaningful at all.

**One thing to confirm when the toolchain exists:** `ToSocketAddrs` can return a
list that changes between calls, and holding `SocketAddr` values is stable —
that part is certain. What needs measuring is whether any address in a
multi-answer set is *stale* by the time a person answers a dialog (a minute is
enough for a CDN to rotate). The consequence is a failed connection and a retry,
not a security failure, but it should be a known cost, not a surprise.

### 1.1.3 The four questions, answered from `Target::parse`

The review asked four specific things. Every answer below comes from reading
`net.rs:301-331`, not from preference.

**Q1 — are `addresses` ordered or compared as a set?**

**Compared as a set. And there is no second set to filter — see 1.1.2.**

Order cannot be part of the identity: `to_socket_addrs` returns whatever the
resolver ordered, and two lookups of the same name may order them differently.
Comparing vectors would make the same destination occasionally compare unequal,
which fails `Destination` matching for no security reason. So: `HashSet<IpAddr>`,
normalised, order-free.

The stronger half is not filtering but **not re-resolving**: the validated
`SocketAddr` list is stored in the pending entry and dialled as-is after the
approval (1.1.2). Filtering a fresh answer would be the fallback; keeping the
original answer is the design.

**Q2 — is IPv4-mapped IPv6 printed to the same representation?**

**No, and there is no printing. That is the problem.**

`net.rs:217-228` converts `SocketAddr::V4` to a dotted string and calls
`blocked_number`, which parses it with `safety::Ipv4::parse`. `SocketAddr::V6`
matches `None` and is **dropped from the list entirely** — so the check has no
opinion about it rather than a permissive one. `::ffff:127.0.0.1` therefore never
reaches any IPv4 rule.

Two consequences for `Destination`:

- it must store `std::net::IpAddr`, not text, so mapped addresses are a real
  variant and not a string that needs re-parsing;
- classification must **unwrap** `::ffff:a.b.c.d` to IPv4 before applying the
  IPv4 ranges, and the *unwrapped* form is what belongs in the set. Two spellings
  of one address must not be two destinations.

Rather than trust "these two representations are equal", normalise once:

```rust
fn normalise(ip: IpAddr) -> IpAddr {
    match ip {
        IpAddr::V6(v6) => match v6.to_ipv4_mapped() {
            Some(v4) => IpAddr::V4(v4),   // ::ffff:127.0.0.1 -> 127.0.0.1
            None => ip,
        },
        v4 => v4,
    }
}
```

and store only normalised addresses. Then set membership is exact and the mapped
question cannot be got wrong at a call site.

**Q3 — does `authority` keep the original hostname or a canonical form?**

**Canonical, because `Target::parse` does not canonicalise anything and the
identity would otherwise be spoofable.**

`net.rs:301-331` does exactly three things to the host: `url.trim()`, lowercases
the *scheme* only, and strips `user:pass@`. The host is stored **verbatim** —
`host.to_string()` at `net.rs:322` and `:324`. So today:

- `HTTP://Example.COM/` and `http://example.com/` produce different `host` values;
- `0127.0.0.1`, `0x7f.1` and `127.0.0.1` are three different strings;
- a trailing dot (`example.com.`) is a fourth.

If `Destination.authority` were the verbatim host, then as soon as an approval is
compared across a round-trip, a differently-spelled spelling of the **same** host
is a different destination — and worse, the reverse direction is the dangerous
one: if any layer later normalises more aggressively than the comparison did, an
approval given for one spelling could match a request for another.

So `authority` is built from a **normalised** form: lowercase host, trailing dot
removed, IPv4 literals in canonical dotted-quad, IPv6 literals in their
compressed form, default port written explicitly. Store the canonical string, and
compare canonical strings.

**Q4 — is the approval bound to one address or to all verified addresses?**

**All of them, as a set.** Binding to one address would be wrong in the common
case: a name resolving to four addresses would need four approvals for one
destination, and the person approved "this site", not "the third A record".

Binding to the set has the property that matters: **a later resolution returning
an address outside the set is a different destination**, so the approval does
not apply and the request is refused rather than re-asked silently. This is the
DNS-rebinding case, and it is handled by the same rule.

### 1.1.3.1 A mixed set is its own decision — see ADR-002

The four questions above assume a set that is uniformly inside or uniformly
outside. A set with **both** is a separate decision and it was missing:

```
example.com → 93.184.216.34   public
            → 127.0.0.1       loopback
```

Today's code reduces the set to one boolean and then dials **the first address
that accepts**, in resolver order (`net.rs:241`, `fetcher.rs:287`). The check is a
set predicate; the connection is a sequence walk. They do not agree about which
addresses matter, and with an approval in the middle the disagreement becomes
exploitable.

**ADR-002 is accepted: a mixed set is refused.** Classification is per address,
the set carries its shape (`AllOutside` / `AllInside` / `Mixed`), and the dialog
shows the actual addresses rather than only the name.

Two of ADR-002's requirements land on this document's design:

- **shape, not a boolean.** `Destination` carries `SetShape`, so "mixed" is a
  value the approval logic matches on rather than something recomputed at a call
  site and lost.
- **cleanly separated paths.** `fetch_at` refusing must not re-enter a resolving
  path. The only resolution point is `resolve_validated` (§1.1.2), called **once
  per request**; `fetch_at` cannot reach it.

### 1.1.4 `Target` and `Destination` are different types with different jobs

The review is right that these were being blurred. Stated separately:

| | `Target` | `Destination` |
| --- | --- | --- |
| **is** | the current representation of an address, as parsed | an independent, normalised security identity |
| **holds** | `host: String` **verbatim**, `port`, path, `tls` | canonical authority, canonical port, normalised address **set** |
| **used for** | building the request, `Host:` header, SNI, routing | deciding whether an approval applies |
| **normalises?** | **no** — `trim`, lowercase scheme, strip `user:pass@` | **yes** — by construction |
| **trust** | low: it is what the person or page typed | high: it is what was verified |

**They are not merged and one does not replace the other.** `Target` can stay
verbatim, because it has to reproduce what was asked for — the `Host:` header
must be the host the site expects. `Destination` cannot stay verbatim, because
it is compared.

The dangerous middle is that **something must connect them**: the string in
`Target.host` eventually has to be identified as the same thing that
`Destination.authority` describes. Keeping them separate does not remove that
link, it just makes it explicit — and the link is:

```rust
fn try_from_resolved(
    target: &Target,
    resolved: &[SocketAddr],
) -> Result<Destination, DestinationError>;
```

**Fallible, as the review asked.** The earlier `Destination::from(..)` returning a
value was wrong for the same reason `from_typed_address` was wrong: a constructor
that cannot fail cannot refuse. It would have produced a `Destination` for an
empty set, and an empty set is not a destination.

What it must reject or normalise, and why each is not decoration:

| obligation | why |
| --- | --- |
| empty set → `Err` | an approval for nowhere is an approval that matches nothing, or worse, matches anything |
| de-duplicate addresses | the same address twice is not a stronger destination |
| deterministic set ordering | comparison is by set, but the stored form must have one representation so two equal destinations are equal *and* look equal |
| port agreement between `target.port` and every `SocketAddr.port()` | an address for a different port is a different destination; today nothing checks that they agree |
| `normalise_ip` **before** classification and before identity | `::ffff:127.0.0.1` and `127.0.0.1` must be one destination, and the mapped form must be classified by IPv4 rules |
| hostname normalisation, specified | lowercase, trailing dot removed, default port written explicitly, IDNA **not** applied (recorded as a limitation, §1.1.5) |

**What this means concretely, so it is not hand-waving:**

- **canonical hostname** — lowercase, trailing dot removed, IDNA is *not* touched
  (out of scope; a non-ASCII host is passed through unchanged and that is a known
  limitation to record, not to fix here);
- **port** — always explicit, never inferred, never `None` meaning "default";
- **IPv4 literal** — canonical dotted-quad, so `0x7f.1` and `0127.0.0.1` become
  `127.0.0.1`;
- **IPv6 literal** — compressed lowercase (`::1`, not `0:0:0:0:0:0:0:1`);
- **resolved addresses** — normalised (§1.1.3 Q2), stored as a set, and **not**
  used to spell the authority. The authority describes the *name*; the set
  describes *where it went*. Mixing them would make a certificate check and an
  approval check read the same value for different reasons.

**Do not fix `Target::parse` in this patch.** It is a separate change with its
own risk: normalising `Target.host` changes the `Host:` header sent to sites, and
that is a protocol-visible change. `Destination` normalises for its own
comparison, and the mismatch is recorded in 1.1.5 rather than papered over.

### 1.1.5 What this section does not fix

`Target::parse`'s lack of normalisation is a **pre-existing** issue, larger than
this ADR. `Destination` can normalise for its own comparison without `Target`
being fixed, but a request must ultimately be dialled through `Target`, and the
two must agree about what host they are talking to. Making `Target::parse`
canonicalise is a separate change and should be tracked, not smuggled into this
patch. If it is not done, `Destination` is correct but `Target` still holds a
verbatim string — an inconsistency to raise, not to paper over.

### 1.2 The approval is not copyable — this answers the warning

The review raised: *"just passing a copyable `RequestContext` does not guarantee
the approval is not used twice."* Correct, and it is the sharpest point in the
review. The answer is not a runtime flag:

```rust
/// Proof that a person approved this exact destination, once.
/// Deliberately not Clone, not Copy, not Default, not constructible outside
/// this module.
pub struct LocalApproval {
    destination: Destination,
    _private: (),
}
```

- no `Clone`, no `Copy` — a value cannot be duplicated;
- no public constructor — a caller cannot mint one;
- only `fn approve(d: Destination) -> LocalApproval` in the same module, called
  from the one place that shows the dialog;
- the request takes it **by value**, so using it consumes it.

### 1.2.1 Correction: "used twice is a compile error" was wrong

An earlier draft of this document claimed that using an approval twice would not
compile. **That claim was false and is withdrawn.**

```rust
let first  = admit(&mut ctx);   // Some(LocalApproval { .. }) — moved out
let second = admit(&mut ctx);   // None
```

This **compiles**. `Option::take()` leaves `None` behind; the second call returns
`None`. No borrow-checker error, no type error. The non-`Clone` property stops a
value from being *duplicated*, and nothing more. It was a real guarantee dressed
up as a stronger one, which is exactly the failure mode this project keeps
correcting.

The guarantee that actually holds, stated at its true strength:

| property | enforced by |
| --- | --- |
| the approval cannot be copied | no `Clone`/`Copy` — **compile time** |
| it moves by ownership | taken by value — **compile time** |
| it can be consumed only once | `Option::take` leaves `None` — **runtime, fails closed** |
| a second attempt gets nothing | `None` is not an approval; the caller must refuse — **runtime** |
| it cannot be minted by a caller | no public constructor — **compile time** |
| it cannot be reused across a redirect, a form or another request | fresh context per hop, no approval carried — **by construction** |

The important half is now explicit rather than implied: **the second use fails
closed because `None` is not a permission, and `admit` must treat `None` as
`Deny`, not as "no opinion".** That is a code constraint the patch has to honour
and a test has to prove — it is not something the type system gives us.

**What neither property enforces:** that the person was asked at all. A caller
can decline to show the dialog. That is a code-review property, not a
type-system one, and it should stop being described as if it were free.

```rust
pub struct RequestContext {
    pub initiator: RequestInitiator,
    approval: Option<LocalApproval>,   // private: only this module sets it
}
```

`RequestContext` is **not** `Clone` either. Cloning it would clone the approval
by hand and defeat the above. `Destination` is `Clone`; the approval is not.

### 1.3 One gate

```rust
/// Classify an address as reachable only from inside.
/// One implementation. Called from the navigation path and the download path.
pub fn address_is_local(addr: std::net::IpAddr) -> bool
```

Takes `std::net::IpAddr`, **not** the project's `safety::Ipv4` — see §2.4.
Treats `::ffff:a.b.c.d` by unwrapping to the IPv4 rules before classifying.

```rust
/// The whole decision, in one place, before any socket is opened.
/// Returns Err with the reason when the request must not be made.
pub fn admit(
    ctx: &mut RequestContext,
    addresses: &[std::net::SocketAddr],
) -> Result<Admitted, Refusal>
```

`&mut` because it **consumes** the approval: `ctx.approval.take()`. An approval
that was used is gone.

### 1.4 Redirect must re-evaluate, and cannot inherit

```rust
/// The initiator for the next hop. Never returns the caller's initiator.
/// A redirect is page-initiated by definition: the page chose the destination.
pub fn next_hop_initiator(_prev: RequestInitiator) -> RequestInitiator {
    RequestInitiator::Redirect
}
```

The `_prev` parameter is named with an underscore on purpose: the function
**must not read it**. Taking it as a parameter documents that the previous
initiator is deliberately ignored, so nobody later "fixes" it by inheriting.
The signature makes the rule visible.

```rust
pub fn fetch_all(
    url: &str,
    ctx: &mut RequestContext,
    limits: Limits,
) -> Result<FetchOutcome, Refusal>
```

`fetch_all` creates a **new** `RequestContext` per hop, with
`next_hop_initiator(..)` and **no approval**. An approval from the first hop is
consumed and cannot be carried forward.

### 1.5 Fetcher loses its setter

```rust
impl Fetcher {
    pub fn new(timeout_secs: u64) -> Fetcher;          // no allow_local field
    // set_allow_local: deleted, not implemented
}
```

Every download takes a `RequestContext`. `PageDownload` never carries an
approval, so it cannot reach a local address whatever a page claims.

---

## 2. Findings from checking the shape against the real call sites

These are the reason the skeleton is a review document. Each one changes what
the patch has to touch, and none of them were visible from the ADR alone.

### 2.1 There is a third gate, and it disagrees with the other two

The ADR names `net.rs:218` and `fetcher.rs:271`. There is a **third** predicate:
`safety::is_local` (`safety.rs:154`), which reads the **URL string** and has its
own IPv6 rules — `::1`, `::`, `fe80*`, `fc*`, `fd*`.

So the codebase has three implementations of "is this address local":

| predicate | input | IPv6 | used for |
| --- | --- | --- | --- |
| `net.rs:218` | resolved `SocketAddr` | **discards** | the navigation gate |
| `fetcher.rs:267` | resolved `SocketAddr` | **discards** | the download gate |
| `safety::is_local` | **URL text** | has rules | deciding `Reach` |

They can disagree, and the disagreement is exactly the bug: the string version
says `[::1]` is local, so `Reach::Local` is set, so the resolved-address gate is
switched off before it can run. **The gate that would have caught it was
disabled by the gate that could not.**

Consolidating to one `address_is_local` is not cleanup, it is the fix.

### 2.2 `safety::Ipv4` cannot represent IPv6 — extending it will not work

```rust
pub struct Ipv4(pub u8, pub u8, pub u8, pub u8);   // safety.rs:30
```

Four octets. There is no way to hold `::1` in it, and `Ipv4::parse` parses
dotted-quad only. The ADR's "one policy for both families" therefore cannot be
implemented by widening this struct — the type has to be replaced by
`std::net::IpAddr` in the new gate, with the existing `is_private` ranges kept
as the IPv4 half.

`opaque` detail worth keeping: the existing ranges already cover `169.254/16`
(cloud metadata) and `100.64/10` (CGNAT), and accept `0x` hex octets. That logic
is good and should move, not be rewritten.

### 2.3 `Ask.allow_local` is a public field on a `Clone + Default` struct

```rust
#[derive(Clone, Debug, Default)]
pub struct Ask { pub allow_local: bool, /* ... */ }   // net.rs:47
```

Any caller can write `Ask { allow_local: true, ..Default::default() }`. Nothing
stops them. The field is not "used only by the navigation path" — it is public,
and `Ask::default()` gives a fully-formed request with the field set falsely.

`allow_local` must be **removed from `Ask`**, not made private, because `Ask` is
handed to a worker thread by value. The decision has to be made before the
thread is spawned, in `admit`, against a `RequestContext`.

### 2.4 `Reach` is `Copy` — the same defect as the `bool`

```rust
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reach { Public, Local }   // page.rs:192
```

Copying a `Reach::Local` around is exactly the information-loss the ADR
describes: it is provenance reduced to one bit, and it is `Copy`, so it spreads
silently. This is the user's warning in concrete form — **`Reach` itself is the
copyable context** they were worried about, and it already exists.

### 2.5 A registered preference that nothing reads

```rust
p.register("network.allow_local_network", false);   // prefs.rs:283
```

`grep -rn allow_local_network src/` returns **that line only**. The setting is
registered — so it appears in the settings UI and in the profile file — and
**no code reads it.** A person can change it and nothing happens.

A dead control that looks like a security setting is worse than no control: it
invites people to believe local access is configurable when it is not. The
`admit` function creates a natural home for it, or it should be removed. Either
way it cannot be left as is.

### 2.6 ADR-001 §5.1.1 cannot be implemented as a drop-in

Option B needs a confirmation shown to the person. The current dispatch:

```rust
// page.rs:264
std::thread::spawn(move || {
    let request = net::Ask { .., allow_local: reach == Reach::Local, .. };
    let outcome = net::ask(&url, &request);
```

`request_asking` is called from the UI thread (`app.rs:720`, `app.rs:3540`) but
immediately spawns. There is **no point in this pipeline where code can block on
a dialog** — blocking the UI thread inside `request_asking` would freeze the
window.

So Option B requires a **pending state** in `app.rs`: the navigation records
"awaiting confirmation for this destination" and returns; the dialog answers
later; then the request is dispatched with the approval. That is a state-machine
change in an `app.rs` that is already 3852 lines (S-06 in the security re-audit).

**This is a real cost of Option B, it was not in the ADR, and it should be seen
before the patch is written.** Option A needs none of it. The review chose B for
good reasons; this is what B costs.

---

### 2.7 One piece of good news

`Reach` does not reach any stored type. `grep -n Reach src/page.rs` gives ten
lines: the enum, its constructor, two parameters, and the one comparison that
sets `allow_local`. Outside `page.rs` there are exactly **two** references, both
`from_typed_address` (`app.rs:655`, `app.rs:3511`).

It is not on `Tab`, not on `Store`, not in `Prefs`, not written to the profile.
Deleting it is a change to three files and about a dozen lines, not a schema
migration. The same is true of the three gates: each is a handful of lines.

**The trust boundary is broken in a small, contained place.** That is why it is
worth fixing properly rather than patching the IPv6 arm.

### 2.8 `safety::is_local` has a second caller, and it is not an authorisation

`grep -rn "is_local(" src/` outside its own definition gives three real call
sites:

| caller | what it does with the answer |
| --- | --- |
| `page.rs:203` | **sets `Reach` — this is the authorisation use** |
| `main.rs:311-312` | the self-test asserting the predicate classifies addresses |
| `safety.rs:191, 205` | its own tests |

So `safety::is_local` has exactly **one** authorisation caller. The instruction
"remove its authority as an independent security decision, but review every
caller before deleting it" is satisfiable precisely: **the function survives as
a classifier, `page.rs:203` stops using it to decide, and the self-test keeps
testing it.**

`is_local` stays in `safety.rs`. It stops being consulted by anything that
grants a permission. That is a smaller change than deleting it, and it keeps a
tested predicate instead of removing tests along with a vulnerability.

## 3. The review's six conditions, checked

| condition | status |
| --- | --- |
| no leftover `allow_local: bool` that bypasses the new policy | **not yet possible** — `Ask.allow_local` (§2.3) must be deleted in the same patch, or the skeleton sits next to a live bypass |
| the approval cannot be reused by form, link or redirect | **partly by design, partly by code** — no `Clone`, taken via `&mut`, redirect builds a fresh context with no approval; but §1.2.1 shows a second `take()` merely returns `None`, so **`admit` must map `None` to `Deny`** and a test must prove it |
| the approval is not stored in tab, profile or disk | **satisfied** — `LocalApproval` has no serde, no field anywhere on `Tab`, `Store`, or `Prefs`; it lives on the stack of one dispatch |
| adding the signatures changes no security behaviour | **satisfied** — none of the above is compiled; nothing calls it |
| no claim that this compiles before trying | **this document makes no such claim** |
| the interfaces agree with the real call sites | **§2 is the answer, and five of eight points say: change the call sites first** |

The two that are not yet satisfiable are the two that matter, and they are the
argument for patching **`Ask` and the three gates together**, not in stages.

---

## 3.1 The pending-approval state machine (decision B)

`page.rs` must not open a dialog from a worker thread. The confirmation belongs
to the UI thread, which means `app.rs` needs a state between "asked" and "sent".
Sketched as states, not code:

```
                navigation / form / redirect hop
                              |
                              v
                    resolve addresses            (worker or UI, unchanged)
                              |
                              v
                     +------------------+
                     |   admit(ctx)     |   initiator decides *whether*,
                     +------------------+   gate decides *which addresses*
                        |            |
                   public            local
                        |            |
                        v            v
                    dispatch    +---------------------+
                                | PendingApproval     |
                                |  request_id         |
                                |  destination        |   <- 1.1.1
                                |  tab_id             |
                                +---------------------+
                                   |            |
                              Deny/close      Approve
                                   |            |
                                   v            v
                              cancelled    LocalApproval
                                                |
                                                v
                                          dispatch once
```

### 3.1.1 The five rules, and where each one lives

| rule | enforced by |
| --- | --- |
| closing the dialog is a refusal | the state has exactly two exits; "closed" takes the `Deny` edge, there is no third |
| switching tabs does not grant it | `PendingApproval` is keyed by `(tab_id, request_id)`; a different tab cannot match |
| bound to the original request and the exact destination | `Destination` (1.1.1) is compared, not trusted |
| no other worker can use it | `LocalApproval` is not `Clone` and is owned by the one dispatch |
| cancelling while pending must not later execute | the pending entry is **removed** on cancel; approve-after-cancel finds nothing and does nothing |

### 3.1.2 The one that is easy to get wrong

"Cancel while pending" and "approve just after cancel" are a race the UI can
produce with one click each. The rule that makes it safe is not a flag on the
approval: it is that **the pending entry is owned by the request and removed
when the request ends** — cancel, navigate away, tab closed, window closed. An
approve that arrives for a request id that is no longer pending finds no entry
and is discarded. It does not resurrect a cancelled request.

This also gives the answer to ADR-001 §5.1.3 ("in-flight local request is
cancelled when permission is withdrawn"): a pending approval *is* an in-flight
request, and it is cancelled by the same removal.

### 3.1.3 The test the review asked for is an integration test

Agreed, and the step list is the specification. It cannot be a unit test because
every step is a UI event:

| # | step | what it proves |
| --- | --- | --- |
| 1 | open a tab | baseline |
| 2 | start a request to a local address | the pending state is created |
| 3 | a pending approval exists | the dialog path was taken, not silently denied |
| 4 | **close the tab before approving** | the pending entry is owned by the tab |
| 5 | deliver the old approval | approval arrives for a request that is gone |
| 6 | **the request did not execute; the approval was refused** | removal wins over a late approval |

And the same six for **switching tabs** and for **cancelling the request**.

**What makes this hard to write:** it needs no live server. Step 5 is the whole
test, and it can be driven by constructing the pending entry and the stale
approval directly, then dispatching. That is still an integration test — it
exercises `app.rs`'s state, not one function — but it does not need a network,
which means it can run in CI.

**What must not be done:** asserting step 6 by checking a flag. The claim is
"the request did not execute", and the only honest proof is that **no connection
was attempted**.

### 3.1.4 Proving "zero connection attempts" needs a seam that does not exist

Checked, not assumed:

```
grep -rn connect_timeout src/
  src/fetcher.rs:287:  TcpStream::connect_timeout(sa, timeout)
  src/net.rs:241:      TcpStream::connect_timeout(&sa, timeout)
```

Two direct calls to the real socket API. `grep -n "trait \|Box<dyn" src/net.rs
src/fetcher.rs` finds **nothing**. There is no transport abstraction, no
injection point, no test double anywhere in the network layer.

So "count the connection attempts" is **not a test that can be written today.**
Something has to be introduced to count them, and the options are not
equivalent:

| option | what it proves | cost |
| --- | --- | --- |
| a `Counter` incremented before `connect_timeout` | the code reached the connect site | trivial, but a flag by another name — it proves the branch was taken, not that a syscall was not made |
| a `Transport` trait with a test double | no socket call was made, because the double was used instead | real seam, but it touches both call sites and every caller |
| a real listener on `127.0.0.1:0` counting accepted connections | **no connection arrived**, from the OS's point of view | needs a port and a thread; proves the strongest claim |

**Recommendation: the listener.** It is the only one of the three that proves
what the review asked for — that no connection occurred — without first
restructuring the network layer. It works because the test controls the address:
the pending request points at `127.0.0.1:<port the test chose>`, the tab closes,
the stale approval is delivered, and the test asserts `accept()` was never called
and the counter stayed zero.

It does have a limit that must be stated: it proves **no connection to that
listener**, not "no syscall anywhere". A request dispatched to a different
address would not be seen. It is a strong test of the intended property and not a
proof of total absence of network activity.

**A `Transport` trait is the better long-term answer** and it is what a serious
codebase would have. It is also a refactor of the network layer that should not
be bundled into a security-boundary fix, because a refactor done to make a test
pass is a refactor nobody reviewed. Track it separately.

**The listener test has to assert four things, not one.** "No connection arrived"
alone can pass for the wrong reason — a request rejected at parsing would also
produce zero connections:

| # | assertion | what it rules out |
| --- | --- | --- |
| 1 | the local address **reached classification** | the request was not rejected earlier for an unrelated reason |
| 2 | the request was **refused before connecting** | the refusal came after a socket was opened and closed |
| 3 | the listener **accepted nothing** | any connection actually happened |
| 4 | **no fallback path was taken** | the request silently went somewhere else instead of being refused |

Assertion 2 is the one that needs care: "refused before connecting" is only
provable if the refusal carries a distinct outcome the test can match, not a
generic failure string. That is a small API requirement on the refusal type and
it should be part of the patch, not discovered while writing the test.

Assertion 4 is the one that catches the real bug class: a `fetch_at` that falls
back to `fetch_once` "when something looks wrong" would satisfy 1–3 by refusing,
and would still be a hole on the path where the fallback succeeds.

### 3.1.5 What this costs in `app.rs`

`app.rs` is 3852 lines (S-06). This adds a state field, a match arm in the render
path, and removal points on cancel/navigate/close. It is small code in a large
file, and **it is the part of this work most likely to be got subtly wrong**,
because the bugs here are "an approval survived a tab close" rather than
"the gate returned the wrong bool".

That is worth saying out loud now: the gate is a predicate and can be unit
tested to death. The state machine cannot, and needs a test that closes a tab
while a dialog is open.

## 4. What I would change in the plan

The proposed order is
`ADR → skeleton → compile → implementation → security tests → integration`.
That order assumes the skeleton can land before the deletion.

**It cannot.** `Ask.allow_local` is public and reachable. Landing the new types
next to it leaves two authorities, and the old one is the one currently wired
up. Any code written in between would have to choose, and the safe choice is not
the obvious one.

### 4.1 The agreed order

| stage | content |
| --- | --- |
| 1 + 2 | delete the old gates and the bypass **and** land `RequestInitiator` + `admit` + `address_is_local`, **one atomic commit** |
| 3 | wire navigation, form and download to the one policy |
| 4 | the pending-approval state machine (§3.1) |
| 5 | tests: IPv4, IPv6, IPv4-mapped, link-local, redirect, form, download |
| 6 | compile + tests + integration verification |

Stages 1 and 2 share a commit because between them the tree does not build.
That is not a style preference: a state where the old gate is gone and the new
one is not there yet is the only state worse than today. **The working tree may
be broken mid-edit; the commit may not be.** If the work cannot be completed,
nothing is pushed.

`is_local` is **not** deleted — §2.8. It loses its authority, not its existence.
It was reviewed caller by caller before this was written, and it has exactly one
authorisation caller.

### 4.2 The claim that ends this phase

Nothing is merged until tests show, executably:

1. a form on a public page cannot reach `127.0.0.1`;
2. a form on a public page cannot reach `[::1]`;
3. a redirect does not inherit the approval, and a private target is refused;
4. a download has its own explicit policy and does not borrow navigation's.

---

## 4.3 Status of this document

The three reservations are answered:

1. **atomic commit** — accepted, §4.1. The tree may be broken; the commit may
   not be. If it cannot be finished, nothing is pushed.
2. **"used twice is a compile error"** — **the claim was wrong**, corrected in
   §1.2.1 with the guarantee restated at its real strength and `admit` required
   to fail closed on `None`.
3. **state machine** — designed in §3.1, with the five rules mapped to what
   enforces each, and the cancel/approve race named as the hard part.

Two things the review did not ask for and this document adds: `Destination`
must include the **resolved addresses** (§1.1.1), and `is_local` is reviewed
caller-by-caller and **kept as a classifier** rather than deleted (§2.8).

**This document is now the design. The implementation must follow it, not
re-interpret it.** If the code disagrees with a section here, that is a decision
to be raised, not silently resolved in the patch.

## 4.4 Two things the one-resolution decision changes about the plan

**1. The patch is larger than stage 2 implied.** `fetch_once` owns resolution,
classification and connection in one function (`net.rs:199-288`). Keeping the
validated set across a UI round-trip means `net.rs` must grow a `fetch_at` that
accepts addresses and never resolves. That is a change to the network layer's
shape, not a new enum beside the old one. Stages 1+2 stay atomic; the estimate
of their size goes up.

**2. `Cargo.toml` has no `rust-version`.** It declares `edition = "2021"` (line 4)
and nothing else. So "does this compile on the project's MSRV" has **no answer
today** — there is no MSRV to check against. `Ipv6Addr::to_ipv4_mapped` is stable
and old, so the example in §1.1.3 is very unlikely to be the problem; but
`rustls::pki_types::ServerName`, `builder_with_provider` and `aws_lc_rs` are
recent APIs in this codebase's dependencies, and without a declared floor nobody
can say what the floor is.

**This is a real gap and it is separate from the security work.** Pinning a
`rust-version` is a one-line change that decides what the project supports, and
it cannot be done by guessing. It should be recorded as its own item — and it is
exactly the kind of thing the toolchain gate would settle in a minute.

## 5. What this document does not establish

- **That any of it compiles.** Not asserted, not attempted. No toolchain here.
- **That `admit`'s signature survives contact with the TLS path.** Not read.
- **That §2.6 is the only place Option B costs extra.** `app.rs` was read around
  the two dispatch sites, not in full.
- **Anything about `blocked_number` staying.** It is the IPv4 half of the gate
  and its ranges are sound; whether it becomes `address_is_local`'s body or is
  folded into `safety` is a call for the patch, not this review.
