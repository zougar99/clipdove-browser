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

Rust enforces this at compile time: after
`net::request(url, ctx_with(approval))` returns, `approval` has been moved and
any second use is a **compile error**, not a security bug found in testing.
That is stronger than anything a `bool` can offer and it costs nothing at
runtime.

**What it does not enforce, stated plainly:** it prevents reusing *one* approval
value. It does not prevent a caller from showing the dialog again. That is fine
— a second dialog is a second decision by the person, which is the whole point.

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

## 3. The review's six conditions, checked

| condition | status |
| --- | --- |
| no leftover `allow_local: bool` that bypasses the new policy | **not yet possible** — `Ask.allow_local` (§2.3) must be deleted in the same patch, or the skeleton sits next to a live bypass |
| the approval cannot be reused by form, link or redirect | **satisfied by design** — no `Clone`, consumed via `&mut`, redirect builds a fresh context with no approval |
| the approval is not stored in tab, profile or disk | **satisfied** — `LocalApproval` has no serde, no field anywhere on `Tab`, `Store`, or `Prefs`; it lives on the stack of one dispatch |
| adding the signatures changes no security behaviour | **satisfied** — none of the above is compiled; nothing calls it |
| no claim that this compiles before trying | **this document makes no such claim** |
| the interfaces agree with the real call sites | **§2 is the answer, and four of six points say: change the call sites first** |

The two that are not yet satisfiable are the two that matter, and they are the
argument for patching **`Ask` and the three gates together**, not in stages.

---

## 4. What I would change in the plan

The proposed order is
`ADR → skeleton → compile → implementation → security tests → integration`.
That order assumes the skeleton can land before the deletion.

**It cannot.** `Ask.allow_local` is public and reachable. Landing the new types
next to it leaves two authorities, and the old one is the one currently wired
up. Any code written in between would have to choose, and the safe choice is not
the obvious one.

Suggested revision:

1. **delete `Ask.allow_local`, delete `set_allow_local`, delete `Reach`** — the
   old authority goes first, and the code does not compile until replaced;
2. land `RequestInitiator` + `admit` + `address_is_local` — one gate, both
   families;
3. wire the three call sites (`app.rs:720`, `app.rs:3540`, `fetcher.rs:97`);
4. the `app.rs` pending state for Option B;
5. the eight acceptance tests from ADR-001 §4.

Steps 1 and 2 are one commit, because between them the code does not build.
That is not a style preference: a state where the old gate is gone and the new
one is not there yet is the only state worse than today.

---

## 5. What this document does not establish

- **That any of it compiles.** Not asserted, not attempted. No toolchain here.
- **That `admit`'s signature survives contact with the TLS path.** Not read.
- **That §2.6 is the only place Option B costs extra.** `app.rs` was read around
  the two dispatch sites, not in full.
- **Anything about `blocked_number` staying.** It is the IPv4 half of the gate
  and its ranges are sound; whether it becomes `address_is_local`'s body or is
  folded into `safety` is a call for the patch, not this review.
