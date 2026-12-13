# Three findings, checked against the source

**Date:** 2026-12-13 · **Inspection performed at:** `f6107fd` · No patch written. This
is inspection only. (The commit that adds this file is later; the snapshot
inspected is this one, stated so the two are not confused.)

Each finding is classified as **Confirmed**, **Needs verification**, or **Not a
vulnerability**, with the lines that decide it.

---

## F-01 — IPv6 is not checked at all · **Confirmed**

### The code

`src/net.rs:218-231`, the SSRF gate:

```rust
let inside: Vec<String> = sockaddrs
    .iter()
    .filter_map(|sa| match sa {
        std::net::SocketAddr::V4(v4) => { /* check the four numbers */ }
        std::net::SocketAddr::V6(_) => None,   // <-- every IPv6 dropped
    })
    .filter(|dotted| blocked_number(dotted))
    .collect();
if !inside.is_empty() { return Err(/* refused */); }
```

`.filter_map` returns `None` for every IPv6 address. `None` is **discarded**, not
refused — so no IPv6 address is ever added to `inside`, and `inside` stays empty,
and the gate passes.

`src/net.rs:301-332` `Target::parse` also does not reject IPv6. It splits on
`:` when the right-hand side is all digits, so `[::1]:80` yields host `[::1]`.

### Why this is not mitigated by name resolution

`safety.rs:157` claims:

```rust
// Every IPv6 request is refused by the fetcher, but the ones that
// name this machine are called out as inside so the reason is right.
```

**That comment is wrong, and it is the load-bearing assumption.** Measured in
this sandbox:

```
socket.getaddrinfo('[::1]', 80)           -> Errno -2, Name or service not known
socket.getaddrinfo('::1',   80)           -> ['::1']
```

`to_socket_addrs` on the string `[::1]:80` fails to resolve, so the fetch errors
out before reaching `TcpStream::connect`. **On the path as written, bracketed
IPv6 fails at lookup, not at the gate.** That is what keeps this from being an
open door today — and it is *the resolver's behaviour*, not a check the code
performs.

### Why it is still Confirmed and not "not a vulnerability"

- The gate is **written** to ignore IPv6. Nothing in `net.rs` enforces the
  comment's claim.
- The protection depends on `getaddrinfo` rejecting the bracketed literal. That
  is platform-dependent, not a property this code controls.
- Any change that makes the host string resolve — unbracketing, an IPv6 literal
  without brackets, a resolver that accepts brackets — reaches
  `TcpStream::connect` with **no local-address check at all**.
- The existing test at `safety.rs:187` asserts `is_local("http://[::1]/")` is
  true. It passes. It tests `safety.rs`, which is **not** the function the
  fetcher calls to decide — `net.rs` uses `blocked_number`, not `is_local`. The
  test gives false confidence about the gate it does not exercise.

**Verdict: the gate does not check IPv6. Confirmed by reading the branch.** The
question "can it be reached in practice" is a **separate** question this
inspection does not answer, and it is the one a test must settle.

---

## F-02 — `keepalive.rs` is not linked into the build · **Confirmed**

`src/main.rs:14-44` declares 30 modules. `keepalive` is not one of them:

```
$ for f in src/*.rs; do grep -q "^mod $(basename $f .rs);" src/main.rs || echo missing; done
keepalive.rs — missing
```

So `src/keepalive.rs` — 9,650 bytes, 10 `#[test]`s, a real connection-reuse
implementation with documented rules — **is never compiled**. Consequences:

- its 10 tests never run, in CI or locally;
- its code contributes nothing to the binary;
- the test count the project quotes includes tests that cannot execute.

This is not a security hole. It is a **counting error**, and it means any claim
of the form "N tests" is inflated by ten.

---

## F-03 — the quoted test count is not a verified count · **Confirmed**

`342` is the number of `#[test]` attributes in `src/`. It is **not** the number
of tests that ran, because:

- CI has never reached the test step — every run stops at `Metadata` (see
  `CI-VERIFICATION.md`);
- `keepalive.rs`'s 10 tests are not compiled at all (F-02).

So the honest statement is: **342 declared, 0 executed in CI, and 10 of those
declarations are in a file the compiler never sees.** A verified number cannot
be produced from this sandbox — there is no `rustc`.

---

## F-01 addendum — the gate has two layers, and both ignore IPv6

Following the call chain up from `net.rs` shows the same flaw twice.

**Layer 1** — `net.rs:218-231`, shown above. `V6(_) => None`, discarded.

**Layer 2** — `fetcher.rs:271-281`, the download path, a separate copy of the
same check:

```rust
let inside = sockaddrs.iter().any(|sa| match sa {
    std::net::SocketAddr::V4(v4) => { /* check */ }
    std::net::SocketAddr::V6(_) => false,   // <-- same hole, separate code
});
```

Two independent implementations, same omission. Fixing one would not fix the
other, which is itself worth knowing before anyone writes a patch.

**And `page.rs:202-207` decides whether to allow local addresses at all:**

```rust
pub fn from_typed_address(url: &str) -> Reach {
    if crate::safety::is_local(url) { Reach::Local } else { Reach::Public }
}
```

`page.rs:266` then passes `allow_local: reach == Reach::Local` into the fetch.
So for `http://[::1]/`:

1. `is_local` → `Host::Bracketed("::1")` → the bracketed branch at
   `safety.rs:159-161` → **`true`** (`addr == "::1"`).
2. `Reach::Local`, `allow_local = true`.
3. `fetch_once` skips the entire `if !allow_local` block.

**So a bracketed `[::1]` disables the gate by its own doing** — not because the
gate was checked and passed, but because the code classified it as "the person
typed this themselves". A link in a page is not a person typing.

That is a stronger statement than the first version of this finding, and it
comes from reading the chain rather than the single function. It also explains
why the `safety.rs` test passes while the gate is unprotected: the test asserts
`is_local` is true, and `is_local` being true is precisely what turns the gate
off.

## F-01 escalation — a form action is treated as if the person typed it

The addendum above ends at `page.rs`. Following it one level further shows the
trust boundary itself is broken, not just the IPv6 branch.

**The design intent is written in the code**, `app.rs:653-654`:

```rust
// Whether this address may reach the machine it runs on. Only an
// address the person typed can; a link followed from a page cannot.
let reach = page::Reach::from_typed_address(&url);
```

**Two callers pass through that same function** — `grep -rn from_typed_address`:

| line | what the address is |
| --- | --- |
| `app.rs:655` | an address the person typed or a link they clicked |
| `app.rs:3511` | **`send_to()`, where the address is a form's `action`** |

`send_to` is called from `app.rs:3377`, inside the render path, when a form is
submitted:

```rust
if let Some((action, method)) = send_form {
    let a = self.active;
    self.send_to(a, action, method);
}
```

`action` comes from the parsed document — **chosen by the page, not by the
person.** It is then handed to `Reach::from_typed_address`, a function whose
whole contract is "decide from what was typed".

### The full chain, all of it verified by reading

1. A page contains `<form action="http://127.0.0.1:8080/admin">`.
2. The person presses submit. That is a user gesture, but the *destination* is
   the page's choice.
3. `app.rs:3511` → `from_typed_address("http://127.0.0.1:8080/admin")`.
4. `safety.rs:155` → `Ipv4(127,0,0,1).is_private()` → `true`.
5. `Reach::Local`, and at `app.rs:3541` that is passed as `reach`.
6. `page.rs` maps `Reach::Local` to `allow_local: true`.
7. `net.rs:217` — `if !allow_local { ... }` — **the entire local-address gate is
   skipped**, and the request goes out to loopback.

Nothing else on this path checks the destination: `blocked_request` at
`app.rs:1389` is a **tracker** check, it matches hostnames against a blocklist,
and it returns `None` for an empty site — it is not a local-address check and
does not duplicate the gate.

**This is a design flaw, not a wrong comment.** The comment states the correct
rule; the form path violates it. IPv4 loopback is reachable this way; the IPv6
half of F-01 is an additional gap on top of the same broken boundary.

### The correction to my own earlier reasoning

I offered a Python `getaddrinfo` measurement as evidence that IPv6 is
unreachable in practice. **That was the wrong kind of evidence**, and it must
not be relied on:

- Python's `socket.getaddrinfo` is not Rust's `ToSocketAddrs`.
- Rust can parse `[::1]:80` directly as a `SocketAddr` without any DNS path,
  which would bypass the resolution failure I measured entirely.
- A measurement of a different language's resolver says nothing about this
  program's behaviour.

So the earlier "what stops it today is getaddrinfo" is **downgraded to
unverified**. It may be true; it is not established, and it should never have
been written as a mitigation.

What stands is the reading of the code: the gate discards every IPv6 address,
by two independent copies, and the trust boundary is broken on the form path.

## Classification

| finding | verdict | what would upgrade it |
| --- | --- | --- |
| F-01 IPv6 in both gates | **Confirmed design flaw** — two copies of the check discard every IPv6 address | a Rust test driving `fetch_once`, not `is_local` |
| F-01 form action treated as typed | **Confirmed design flaw** — `send_to` calls `from_typed_address` on a page-chosen address | a test where a foreign page submits to `127.0.0.1` and asserts refusal |
| F-02 `keepalive.rs` unlinked | **Confirmed build omission** — 10 tests outside compilation | none needed; `grep` settles it |
| F-03 the 342 figure | **Confirmed reporting issue** — declarations, not passing tests | a real `cargo test` run |

F-03 is a measurement correction, not a vulnerability. F-02 wastes tests, it does
not expose anything.

## What this inspection does not establish

- Whether F-01 is reachable through a real page. That needs a running build and
  a test that drives `fetch_once`, neither of which exists here.
- Any count of passing tests.
- Anything about `Cargo.lock`. Still blocked; see `CI-VERIFICATION.md`.

## What would settle F-01

A Rust test that calls the gate with `::1`, `::ffff:127.0.0.1`, `fd00::1`,
`fe80::1` and asserts each is refused — **and that fails today**. It has to drive
the same function the fetcher uses, not `is_local`. Writing it is cheap; running
it needs a toolchain that does not exist in this environment.
