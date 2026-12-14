# ADR-002: A mixed resolution set is denied, not approved

**Status:** **Accepted — Option C** · **Date:** 2026-12-13 · **Decision date:** 2026-12-13
**Depends on:** ADR-001, `SKELETON-REVIEW.md` §1.1.2
**Blocks:** the `Destination` / approval identity in stages 1–2

---

## 1. The case

A name resolves to more than one address, and the addresses disagree about
whether they are inside:

```
example.com  →  93.184.216.34    public
             →  127.0.0.1        loopback
```

This is not hypothetical. It is the standard shape of an attacker-controlled DNS
answer, it is what a rebinding service returns, and it can happen by accident on
a network with a split-horizon resolver.

Both gates already look at "is this set mixed" in one sense — they refuse if **any**
address is inside — but only when local access is not permitted. The open question
is what an **approval** means for such a set.

---

## 2. What the code does today

`net.rs:218-235` and `fetcher.rs:269-283` reduce the set to one boolean:

```rust
let inside: Vec<String> = sockaddrs.iter().filter(..).filter(..blocked_number).collect();
if !inside.is_empty() { return Err(...) }
```

`fetcher.rs:273` does the same with `.any(..)`.

Then, **whichever of the two paths was taken**, the connection loop is:

```rust
for sa in sockaddrs {
    match TcpStream::connect_timeout(&sa, timeout) {
        Ok(s) => { stream = Some(s); break; }
        Err(e) => last_err = e.to_string(),
    }
}
```

**First address that accepts wins, in resolver order.** The checking step and the
connecting step do not agree about which addresses matter, because one is a set
predicate and the other is a sequence walk.

Consequence, and it is the one worth stating out loud:

> If local access is permitted and the set is mixed, the browser connects to
> whichever address answers first. If DNS ordered the loopback address first, the
> connection goes to loopback — and the person approved *"example.com"*, which
> they believe is a public site.

Today this is only reachable for a **typed** address, because `allow_local` is
false everywhere else. That is why it is not already a live vulnerability. It
becomes one the moment approvals make local access reachable from a dialog,
because a dialog that says "example.com wants to reach your network" is a dialog
people will accept.

---

## 3. The options

### Option A — allow the whole set

Approve once, connect to any address in the set, exactly as today's loop does.

- **For:** simplest; matches "the set is the destination".
- **Against:** the person approves a name and reaches their own machine. The
  approval is bound to the set, and the set contains the thing they did not mean.
  The dialog would have to say "this site may reach 127.0.0.1", which is not a
  confirmation, it is a warning nobody can act on.

### Option B — allow only the inside addresses

Approve, then connect only to the inside ones; drop the public ones.

- **For:** the person gets the local service they asked for.
- **Against:** this *inverts* the meaning of the dialog. A name that resolves
  inside stops being a public site and becomes a local one. An attacker's name
  that returns one public address and one loopback address would be approved for
  loopback access **by a person who thinks they are opening a website.** This is
  the worst option and it must be named so nobody proposes it as a compromise.

### Option C — deny the set, tell the person what was seen (**accepted**)

*Selected over A and B. The normative rule is §3.1 below.*

A set containing both inside and outside addresses is **refused**. The refusal
names the addresses:

> `example.com` resolved to two addresses, one of them on this network
> (`127.0.0.1`). A site name that partly points inside is not opened.

- **For:** unambiguous. A mixed set has no legitimate interpretation that a
  browser can act on: the site is either a public site or a local service, and it
  is claiming to be both. Refusing needs no new permission concept and cannot be
  approved by mistake.
- **Against:** a split-horizon resolver that returns a public and a private
  address for one name stops working. That is a real cost and it is the cost of
  not being spoofable.

**Decision: Option C.** It is the only one where the confirmation's meaning
survives. Options A and B both require a dialog that says something the person
cannot reasonably evaluate, and B grants the attacker exactly what they wanted.

**This is a product decision, taken knowingly.** Option C disables some
split-horizon and internal-network configurations. That cost is accepted and
stated here rather than discovered later as a regression report.

### 3.1 The normative rule

> **Mixed DNS Resolution Policy**
>
> If a hostname resolves to a set containing both public and local/private
> addresses, the entire destination is rejected.
>
> No address from that set may be connected to.
>
> The browser must not:
>
> - silently discard local addresses and connect to public ones;
> - silently discard public addresses and connect to local ones;
> - ask for approval to authorize the mixed set;
> - retry through `fetch_once` or another less restrictive path.
>
> The user receives an explicit error explaining that DNS returned a mixture of
> public and local addresses.
>
> A new request may perform a fresh resolution, but the rejected resolution set
> must never be reused.

### 3.2 Two things the rule requires that are easy to read past

**1. Classification happens on the whole set before any connection.** Not
"check an address, connect, then discover the next one is local". The set is
classified as a set; only then does a decision exist at all. The current code
already resolves the whole set first (`net.rs:206`), and that property must be
preserved — it is the difference between a policy and a race.

**2. A refusal is never a retry trigger.** Any failure in `fetch_at` or in set
validation stays a refusal. It must not return to a path that resolves again and
tries once more, because that path is exactly the "less restrictive" exit the
rule forbids.

### 3.3 Mixed is refused silently-but-explicitly; AllLocal may still ask

These are different cases and must not be collapsed:

| set shape | what happens |
| --- | --- |
| `Mixed` | **refused, no dialog.** The approval would have no honest destination to describe, so there is nothing to ask about. |
| `AllInside` | follows the normal approval path (ADR-001 §5.1.1) — a dialog naming the address |
| `AllOutside` | proceeds normally, no dialog |

The reason a mixed set is refused rather than asked about is worth stating:
**a confirmation has to name a destination the person can picture.** "This name
points at both `93.184.216.34` and `127.0.0.1`" is not a destination, it is a
report of an anomaly. Asking permission for it would teach people to accept it.

---

## 4. What this decision does *not* change

The same-address set rule stands (ADR-001 §5.1.1, `SKELETON-REVIEW` §1.1.2): after
an approval, the connection is dialled at the **validated `SocketAddr` values**,
with no second resolution. Option C only decides whether such a set may be
approved at all.

A **uniformly inside** set — `localhost` resolving to `127.0.0.1` and `::1` — is
not mixed. It is a local destination, and it follows the normal approval path
with every address shown.

A **uniformly outside** set is the ordinary case and is unaffected.

---

## 5. The dialog, if Option C is taken

The dialog must show the addresses, not only the name. Concretely:

- the name as typed or clicked,
- **the actual addresses that will be dialled**,
- which of them are inside.

A dialog that says "open example.com?" while the connection could reach loopback
is a permission prompt that hides the thing being permitted. `SKELETON-REVIEW`
§1.1.2 already stores the addresses; the dialog has to surface them, or storing
them was decoration.

---

## 6. Classification must be per address, not per set

Independently of which option is chosen, classification is per address:

```rust
enum SetShape { AllOutside, AllInside, Mixed }
```

computed by classifying **every** address independently and counting. A single
`bool` has already collapsed this once (`SKELETON-REVIEW` §2.4); a set shape is
the smallest type that cannot lose the distinction.

`Destination` should carry the shape, so the approval records what was approved
rather than leaving it to be recomputed at the call site.

---

## 7. Acceptance tests this decision requires

1. A name resolving to `{public, 127.0.0.1}` is **refused** before any connection,
   and the refusal names both addresses.
2. A name resolving to `{public, ::1}` is refused the same way.
3. A name resolving to `{public, ::ffff:127.0.0.1}` is refused the same way —
   normalisation happens before the shape is computed, so the mapped form is not
   a separate case.
4. A name resolving to `{127.0.0.1, ::1}` is **not** mixed, and follows the
   ordinary local approval.
5. A name resolving to `{}` — an empty set — produces no approval at all
   (`Destination::try_from_resolved` returns `Err`).
6. After an approval of a uniform set, the connect loop dials only the validated
   addresses, in one pass, with no resolution.
7. The rejected set is **not reused**: a subsequent request performs a fresh
   resolution rather than retrying the refused addresses.
8. A failed `fetch_at` returns a refusal and does **not** re-enter a resolving
   path — asserted by the connection counter staying at zero (§3.2 rule 2).
9. A mixed set produces **no approval prompt at all**, as distinct from a prompt
   that is then refused.

Tests 1–3 cannot pass on today's code and are the definition of done for this
decision.

---

## 8. Why this is an ADR and not a comment

The rule "refuse a mixed set" is a **product** decision about what a person is
allowed to approve, not an implementation detail. It decides:

- whether split-horizon DNS works,
- what the confirmation text can honestly say,
- whether an attacker-controlled name can obtain a local approval.

Recorded separately so the patch implements a decision instead of inventing one.
