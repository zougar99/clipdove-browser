# 15 features: technical design against the real source

**Date:** 2026-12-12 · **Commit:** `be5fb99` · **Mode:** design only. No file
changed, nothing committed.

Design for the 15 requested features, checked line by line against what exists.
Where the arriving table said "partial", I went and read the module; three of the
fifteen classifications needed correcting and those corrections are marked.

The one structural decision, first, because every other answer depends on it:

> **Gecko is the product. `src/` is a reader. `wer/` is the piece that rides on
> somebody else's engine.** Ten of the fifteen features below are *reader*
> features that can also be shipped as a Gecko extension; four are Gecko-only;
> one is a shared service with two front ends.

---

## §1 — Verification of the incoming status table

| # | feature | incoming | **verified** | correction |
| --- | --- | --- | --- | --- |
| 1 | Website Studio | partial | **partial** | `devtools.rs` has 10 `pub fn` — request log, errors, body text. No DOM: the reader has no DOM to inspect |
| 2 | Recovery System | partial | **partial** | `session.rs` has `to_text`/restore for tabs only (`:76`). No snapshots, no integrity, no rollback |
| 3 | Command Palette | missing | **missing** | `keys.rs` is a shortcut *table*, 0 `Key::` matches — shortcuts are declared, dispatch is in `app.rs` |
| 4 | Offline Web Vault | partial | **partial** | `cache.rs` is an HTTP cache: 25 references to `Cache-Control`/`no-store`. It is **not** user-directed archiving and must not be reused as one |
| 5 | Developer API | limited | **limited** | `addons.rs` reads manifests and permissions; there is no runtime |
| 6 | Knowledge Graph | missing | **missing** | — |
| 7 | Website Inbox | missing | **missing** | `permissions.rs` holds grants, not events |
| 8 | Universal Clipboard | missing | **missing** | — |
| 9 | Smart Split View | missing | **missing** | **caught a miscount:** `app.rs` has 124 `split\|pane` hits, but they are the `Panel` enum (`app.rs:14–38`) — side panels, not panes side by side. No split view exists |
| 10 | Theme Studio | partial | **partial** | `style.rs` is a CSS-subset *parser*; the theme is hard-coded `Color32` in `app.rs`. There is no theme document |
| 11 | Profile Migration | partial | **partial** | `portable.rs` moves bookmarks + history + settings *between ClipDove profiles*. Importing a **Firefox/Chrome** profile does not exist |
| 12 | Media Command Center | Gecko-only | **Gecko-only** | the reader decodes no media; nothing to control |
| 13 | Local Device Connect | missing | **missing** | — |
| 14 | Website Change Alerts | missing | **missing** | — |
| 15 | Smart Link Preview | partial | **partial** | `window.rs` parses addresses; no hover, no metadata fetch |

**On the "partial" label itself:** in this codebase "partial" almost always
means *a text serialiser exists*, because every store here is a TSV file with
`to_text`/`from_text`. That is a real foundation for persistence and a **false**
foundation for the feature. `session.rs` having `to_text` does not make Recovery
"solved"; it makes the *storage* solved. I have scored the features on the
feature, not the serialiser.

---

## §2 — The two products, and what each feature can be

### Gecko-based WER (`gecko/`)

Everything in the list is possible; almost none of it should be *written*,
because Gecko already has it and the work is wiring plus prefs.

| feature | how it lands |
| --- | --- |
| Website Studio | Gecko DevTools (inspector/console/network/performance) + a report exporter |
| Media Command Center | Gecko Media Session API + a UI panel |
| Website Inbox | Gecko `notifications` + a panel that groups by origin |
| Split View | Gecko tab containers / `browser.tabs` split — needs Gecko version support, must be checked against the exact tag |
| Recovery | profile snapshot of `prefs.js`, `places.sqlite`, extensions — **not** a live-profile write |
| Change Alerts | needs a background JS component, not Rust |
| Device Connect | needs a signed extension + native messaging host |

### Rust reader (`src/`)

Can do, honestly: Command Palette, Theme Studio, Smart Link Preview (text
metadata), Offline Vault (text capture), Recovery (file snapshots), Migration
(parsing another browser's **exports**, not its live databases), Knowledge Graph
(local, on saved pages), Website Studio (limited: request/response/timing, no
DOM), Clipboard (OS clipboard history), Change Alerts (the reader already has a
correct fetcher).

Cannot do: Split View of *rendered pages* (it renders text; "two panes" is two
text columns — buildable but not what the name promises), Media Center, Website
Inbox of web notifications, Device Connect of tabs.

### Shared

Command palette **registry**, theme **document format**, backup **format**,
database, scheduler, notifications. One implementation, two front ends.

---

## §3 — Shared services (design first, because 8 features want them)

The spec asks for `src/core`, `src/services`, `src/features`. **Rejected as
written**, for one reason: `src/` is a flat `mod` tree with `#![allow(dead_code)]`
and **no compiler in this environment**. Introducing a three-level directory
tree as the *first* change means a large diff that cannot be compiled, which is
the single riskiest move available here (see `SECURITY-REAUDIT.md` §S-06).

Proposed instead — same boundaries, flat, so each step is one file:

```
src/core_events.rs      Event enum + a subscriber list. No async, no threads.
src/core_commands.rs    Command { id, title, when, action }. The palette reads it.
src/core_store.rs       One facade over storage.rs: typed get/put + migrations.
src/core_perms.rs       Thin wrapper on permissions.rs for the OTHER services.
src/sched.rs            Interval scheduling, driven by the existing event loop.
```

`app.rs` is then reduced by *moving* logic into these, one service per commit,
each with tests. That is the split the spec asked for, done in an order that can
be reviewed.

### Data layer: one file format, not SQLite

The spec proposes `rusqlite` + FTS5. **I recommend against it for now**, on three
grounds:

1. `rusqlite` binds SQLite's C sources. This project currently has **exactly one**
   native-code dependency (`aws_lc_rs` inside rustls) and its whole build story
   is already blocked by not having a compiler. Adding a C build is the difference
   between "builds on a laptop" and "needs a toolchain".
2. Five of the fifteen features need a *store*, one needs *search*. FTS5 buys
   the search. A B-tree over the existing TSV/JSON gives the store today.
3. Every store in this codebase already round-trips through `to_text`/`from_text`
   and is tested that way. Keeping that shape keeps 342 tests meaningful.

**Recommendation:** `core_store.rs` on top of the existing text format, with a
`Vault index` that is a sorted key file. Revisit SQLite only if a feature
demonstrably needs a query planner — and then measure it, not assume it.

`url` crate: **agree, but not yet.** `Target::parse` (`net.rs:303`) is the thing
one wrong absolute-vs-relative case breaks, and `url` is pure Rust with no C. It
is the highest-value single dependency in the list. It should land **with** the
S-04 IPv6 fix, because both are changes to the same address-handling code.

---

## §4 — The fifteen, one at a time

Each entry gives: what it is, where it lives, its API, its security rule, its
tests, and — the part that matters — **what it cannot do**.

---

### 01 · Website Studio — *Gecko: full · Reader: limited*

**Reader version (buildable now).** Widen `devtools.rs` from a request log into a
report: status, headers, timing, redirect chain, size, content-type, and the
security headers that are actually present. It already has the data; it lacks the
report shape.

```rust
pub struct PageReport { pub url: String, pub status: u16,
    pub headers: Vec<(String, String)>, pub timing: Timing,
    pub redirects: Vec<String>, pub bytes: usize,
    pub security: SecurityHeaders }
pub fn report_for(&self, tab: usize) -> Option<PageReport>;
pub fn export(&self, tab: usize, format: Format) -> String;
```

**Security rule, non-negotiable:** the exporter redacts
`Authorization`, `Cookie`, `Set-Cookie`, and any header whose name contains
`token`. A "report" is the most likely artefact to be pasted into a chat window.

**What it cannot do:** inspect the DOM, run a console, or measure paint timings —
there is no DOM and no paint. Saying otherwise would be the fake-UI failure this
project has been avoiding.

**Tests:** a page with `Set-Cookie` exports with the value replaced; a 3xx chain
keeps order; a header with a token is redacted; a 5 MB body is summarised not
embedded.

---

### 02 · Recovery System — *both products · P0*

**The real finding here is S-05.** There are nine `fs::write` calls with no temp
file and no `rename`, and the errors are discarded (`storage.rs:178–241`). A
"Recovery System" on top of non-atomic writes is a lifeboat bolted to a leaking
hull. **Fix the writes first** — that is ~40 lines and it is testable without a
compiler change of any kind.

Then:

```rust
pub struct Snapshot { pub id: String, pub at: u64, pub files: Vec<(String, u64, [u8;32])> }
pub fn create(dir: &Path) -> Result<Snapshot, Why>;   // copy + checksum each file
pub fn verify(dir: &Path, s: &Snapshot) -> Result<(), Why>;  // re-hash, compare
pub fn restore(dir: &Path, s: &Snapshot) -> Result<PathBuf, Why>; // stage → verify → rename
```

**Format:** a directory per snapshot holding copies + `manifest.tsv` of
`name\tsize\tsha256`. The project has **no crypto hash**; `blake3` or `sha2` is
the second dependency I would accept, and it is needed by both this and the
vault fix.

**Security:** never write into a live profile — stage into
`sibling.tmp/`, verify, then one `rename`. Exclude private-window data and the
`logins.tsv` **by default** (it is a secret file; see S-02/S-03).

**Tests:** a snapshot with one flipped byte fails `verify`; restore with a
corrupt staging directory leaves the original untouched; a crash between stage
and rename leaves a recoverable original.

---

### 03 · Command Palette — *shared · P1*

**Design:** the registry is data; the palette is a UI. `keys.rs` already holds a
shortcut table, so the palette's `when` clause can be that table's existence.

```rust
pub struct Command { pub id: &'static str, pub title: &'static str,
    pub group: Group, pub needs: Need, pub run: CommandId }
pub fn all() -> &'static [Command];
pub fn search(q: &str) -> Vec<&'static Command>;   // subsequence match, scored
```

**Security:** a command that destroys data (`forget_all`, `clear_history`,
`delete_snapshot`) carries `Needs::Confirm` and the runner refuses without it.
This is where plugin commands would attach later — and the reason `Needs` is a
field on the command, not a check inside each action.

**Tests:** subsequence search ranks `"clh"` below `"clear history"`; a
`Needs::Confirm` command returns `Refused` when run without a token; duplicate
ids are a startup assertion.

---

### 04 · Offline Web Vault — *reader-first, extension later · P1*

**Explicitly not `cache.rs`.** The cache obeys `Cache-Control: no-store`, drops
entries on eviction and never keeps `private` responses — all correct for a
cache and all *wrong* for "the person asked me to keep this". Keeping the two
separate is the main design decision.

```rust
pub struct SavedPage { pub id: String, pub url: String, pub title: String,
    pub at: u64, pub text: String, pub assets: Vec<Asset> }
pub fn save(url: &str, doc: &Document) -> Result<SavedPage, Why>;
pub fn search(vault: &Vault, q: &str) -> Vec<&SavedPage>;
```

**Security, the sharp edge:** a saved page is **untrusted HTML** that we later
render. It must go through the same sanitiser as a live page (`htmltext::parse`
already drops scripts — verify that, do not assume it) and the vault must
**never** store cookies or `Authorization`. Private windows must not write to it,
matching the existing rule in `cache.rs`.

**Bombs:** cap per-page bytes and per-vault bytes; a saved page is exactly the
kind of input that arrives hostile. See S-01 — the same ceiling applies.

**Tests:** a page with `<script>` stores with the script gone; `no-store` pages
are still savable *because the user asked* (and that difference is asserted); a
page over the cap is refused with a reason; deleting a page deletes its assets.

---

### 05 · Developer API — *Gecko only, realistically · P2*

**Honest answer: do not build a plugin runtime in `src/`.** WebExtensions exist,
are sandboxed, reviewed and already supported by the three browsers this project
can reach. `addons.rs` *reads* extensions; making the reader *execute* them means
writing a JS engine, which is the one thing this project exists to avoid.

**What is buildable now:** the `core_commands` registry exposed to extensions in
the Gecko build via `wer/` — i.e. the extension *is* the plugin SDK. That is
also what the user's own WER Shield already demonstrates.

**Tests:** none possible for a runtime that is not built. This feature should be
marked **deferred**, not "in progress".

---

### 06 · Knowledge Graph — *reader · P2*

Local, no network, on top of the Vault.

```rust
pub struct Entity { pub id: String, pub kind: Kind, pub label: String }
pub struct Edge { pub from: String, pub to: String, pub kind: Rel }
pub fn add_edge(g: &mut Graph, from: &str, to: &str, k: Rel) -> bool; // dedup
pub fn related(g: &Graph, id: &str, depth: u8) -> Vec<&Entity>;
```

**Security:** local-only. **No AI extraction by default** — the spec's own
"local-first" rule, and the reason: sending reading history to a provider is a
privacy decision the person must make explicitly.

**Tests:** cycles terminate (depth bound); duplicate edges collapse; deleting a
page removes its edges or orphans them *by explicit choice*.

---

### 07 · Website Inbox — *Gecko for web notifications, reader for app events*

```rust
pub struct Notice { pub id: u64, pub origin: String, pub title: String,
    pub body: String, pub at: u64, pub read: bool, pub priority: Priority }
```

**Security:** **spoofing is the whole problem.** A notification shows an origin;
that origin must come from the permission store, never from the payload. An
action inside a notification is `Needs::Confirm`.

**Tests:** an origin not in `permissions.rs` is rejected; a payload claiming a
different origin is stored under the real one; quiet hours suppress but still
store.

---

### 08 · Universal Clipboard — *reader + extension · P2*

**Security is the entire feature.** Design rules, not suggestions:

- Never capture while a password field has focus or a private window is active.
- A value matching a secret heuristic (long random, `Bearer `, `sk-`, `ghp_`)
  is stored **flagged** and expires in minutes unless pinned.
- Off by default. A person enabling clipboard history must be told, once, in
  plain words, that it will contain their passwords the first time they copy one
  and the filter is the only thing stopping that.

**Dependency:** `arboard` is the right call for OS integration — but check X11
vs Wayland behaviour before promising Linux support.

**Tests:** a password-shaped string is flagged; a private window cannot write; a
pinned entry survives expiry.

---

### 09 · Smart Split View — *Gecko only*

**Correction to the incoming table:** this is not "missing, P1, both products".
In the reader it would be two columns of text — buildable, and not the feature.
Real split view is Gecko's tab container. Mark it **Gecko-only, P2**.

---

### 10 · Theme Studio — *reader · P1, and the cheapest win*

The reader's colours are `Color32` literals in `app.rs`. Introducing a
**theme document** is a small, testable change with a visible payoff.

```rust
pub struct Theme { pub name: String, pub bg: [u8;3], pub fg: [u8;3],
    pub accent: [u8;3], pub link: [u8;3], pub selection: [u8;3] }
pub fn validate(t: &Theme) -> Vec<Problem>;   // contrast ratio, range
pub fn parse(text: &str) -> Result<Theme, Why>;  // TSV, like everything else
```

**Security:** a theme is data — no CSS, no script, no remote image. Contrast is
validated so a theme cannot render unreadable text (an accessibility rule, and
also a "the UI must not lie about being usable" rule).

**Tests:** a theme with 1.1:1 contrast fails validation with the ratio in the
message; unknown keys are refused; round-trip through `to_text` is lossless.

---

### 11 · Profile Migration — *reader · P1, and deceptively hard*

**Verified gap:** `portable.rs` moves *ClipDove → ClipDove*. Importing Firefox or
Chrome means parsing **files owned by other programs**:

- Firefox: `places.sqlite` (SQLite), `prefs.js` (JS-ish), `logins.json` (encrypted)
- Chrome: `Bookmarks` (JSON), `History` (SQLite), `Login Data` (SQLite, encrypted)

**That means SQLite, which I argued against in §3.** The resolution: read the
**exported** form instead. Both browsers export bookmarks as **HTML** and
passwords as **CSV**. Exporting is a documented, stable format; reading a live
`places.sqlite` requires the C library, works only when the browser is closed,
and copies a database we were not given permission to open.

**Recommendation:** **import from exports only**, and say so in the UI. This
removes the SQLite dependency entirely and it is the safer choice by a wide
margin.

**Security:** never import passwords by default; never import cookies at all; a
source path is read-only and the importer refuses anything outside the folder
the person picked (the `..` lessons from `archive.rs` apply unchanged).

**Tests:** a Firefox bookmark export imports with folders intact; a truncated
HTML file imports what it can and reports the rest; a path escaping the picker is
refused; a CSV password export is refused unless explicitly confirmed.

---

### 12 · Media Command Center — *Gecko only*

The reader has no decoder. Nothing to build in `src/`. In Gecko: Media Session
API + a panel. **Gecko-only, P2.**

---

### 13 · Local Device Connect — *deferred, P3*

**This is the most dangerous feature in the list**, and the honest answer is "not
yet, and not without a design review". A LAN listener, a pairing protocol and an
encrypted channel is three ways to get remote code execution into a browser.

If it is ever built: pairing requires a code shown on **both** devices, mutual
authentication with keys generated at pair time, no listener unless the person
enabled it, and the channel carries only text (tabs/bookmarks/notes) — never
credentials, never cookies, never file execution.

`rustls` is already here, which removes the excuse for a homemade cipher. **P3,
and blocked on Phase 0.**

---

### 14 · Website Change Alerts — *reader: yes, and it must reuse the safe fetcher*

```rust
pub struct Monitor { pub url: String, pub interval: u64, pub hash: [u8;32],
    pub last: u64, pub paused: bool }
pub fn check(m: &mut Monitor) -> Outcome;  // Same / Changed / Refused(Why)
```

**Security, and it is the whole feature:** a monitor is a **background request
the user did not personally trigger**, which makes it the perfect SSRF weapon.
It must go through `net::fetch_with(url, _, allow_local = false)` and therefore
is **blocked by S-04**. Change Alerts cannot ship before the IPv6 fix — it would
turn a per-request bypass into a repeating one.

Also: no cookies, no auth headers, `If-None-Match`/`If-Modified-Since` to be
polite, a per-host rate floor, and a response cap (S-01).

**Tests:** a redirect to `[::1]` is refused (this test is the S-04 test); a
304 is `Same`, not `Changed`; a 5 MB body is capped; the interval cannot be
faster than the floor.

---

### 15 · Smart Link Preview — *reader · P1*

Hover → fetch `<title>`, description, canonical domain, redirect destination,
HTTPS state, risk warnings. **Never render the page** — render a fixed-size text
card, which is also why it is safe.

**Security:** http/https only; `javascript:`/`file:`/`data:` refused; private
addresses refused (**depends on S-04**); no cookies sent; response cap; a short
TTL cache; a hover over link A cancelled when the pointer moves to B, so a rapid
sweep cannot queue twenty fetches.

**Tests:** `javascript:` yields nothing; a redirect chain shows the final origin;
a private IP is refused; moving quickly between links issues at most one request
per settled hover.

---

## §5 — Dependencies, judged

| dependency | verdict | reason |
| --- | --- | --- |
| `argon2` | **accept** | pure Rust, replaces the FNV fingerprint (S-03). Only real justification: a password helper with a non-crypto hash |
| `sha2` **or** `blake3` | **accept** | Recovery + Vault integrity. No C. `blake3` is faster, `sha2` is more conventional — pick one, not both |
| `url` | **accept, with S-04** | pure Rust; fixes a class of parsing bugs in `Target::parse`. Lands in the same commit as the IPv6 fix |
| `rusqlite` | **reject for now** | binds C sources; the build is already blocked. Migration moves to export-parsing (§11), which removes the need |
| `arboard` | **accept, conditionally** | clipboard is the feature; verify Wayland before claiming Linux |
| `zip` | **use what exists** | `archive.rs` already reads zip (535 lines, 11 tests). Extending it is cheaper than a new crate |
| `mdns-sd` | **reject** | only for #13, which is deferred. Adding it now is a dependency for a feature that will not ship |
| `notify` | **not needed** | file watching is not required by any of the fifteen |
| `egui`/`eframe` | **already present** | — |

**Net: three new crates**, all pure Rust, each tied to a specific defect or
feature. Not nine.

---

## §6 — Execution order, with the reason for the order

The spec's Phase 0 says "fix vulnerabilities, split `app.rs`". I would split that
in two, because one half is verifiable and the other is not.

**P0-a — security, each a small diff, highest reach first**
1. **S-01** decompression cap (`net.rs:519–524` + `:456`) — remote-triggerable, ~10 lines
2. **S-02** profile permissions `0700`/`0600` (`storage.rs`) — ~15 lines
3. **S-04** one IPv6-aware local-address predicate (`safety.rs` + `net.rs` + `fetcher.rs`) + the 5 tests
4. **S-05** atomic writes (`storage.rs`, 9 call sites) — reuses the `fetcher.rs:654` pattern
5. **S-08** delete or wire `keepalive.rs`

**P0-b — unblock verification**
No `rustc` here. Either CI on a runner, or every `src/` patch ships labelled
"not compiled". Without this, nothing above can be *proved* fixed, only written.

**P1 — foundation for the rest**
`core_commands` → Command Palette (#3) → Theme Studio (#10) → Link Preview (#15)
→ Recovery on top of the atomic writes (#2)

**P2 — data features**
Vault (#4) → Knowledge Graph (#6) → Migration from exports (#11) → Change Alerts
(#14, after S-04) → Website Studio report (#1)

**P3 — deferred, with reasons**
Media Center (#12, Gecko), Split View (#9, Gecko), Developer SDK (#5, in Gecko via
WebExtensions), Device Connect (#13, security review first), Website Inbox (#7,
needs Gecko for the web-notification half)

---

## §7 — Acceptance, restated as a test I can actually run

The spec's acceptance list is good. One addition, learned from `keepalive.rs`:

> **A feature is not "implemented" if its module is not reachable from `main.rs`.**
> `#![allow(dead_code)]` at `main.rs:8` hides exactly this, and 266 lines already
> went through that hole. Every new module gets a `mod` line in the same commit,
> and the reviewer checks that line before checking the tests.

---

## §8 — Assumptions, labelled

- **Partly verified, and it matters for #4:** `htmltext.rs:398` does strip
  `script`, `style`, `noscript`, `svg`, `template` and `head` by scanning for the
  close tag. That is a real removal, **but it is a string scan, not a parse**. The
  known bypass is a `</script` inside a string literal or a comment, which ends
  the skip early; and `strip_invisible_once` loops until nothing changes
  (`strip_invisible`), which is the defence against nesting. **There is no test
  for any of it** — `grep script src/main.rs` finds only example extension
  manifests. Before #4 (Offline Vault) stores and re-renders HTML, this needs its
  own tests; a saved page is untrusted input that outlives the visit.
- **Unverified:** every Rust claim above. No compiler. `AUDIT.md` §G.
- **Unverified:** Gecko's current split-view API surface and its version tag.
  Must be checked against the exact tag `gecko/mozconfig` targets before #9 is
  promised.
- **Verified this session:** all seven security claims in §1 of
  `SECURITY-REAUDIT.md`, with file and line; the fifteen status classifications in
  §1 above; and the `wer/` + `gecko/` figures already in `AUDIT.md`.

Nothing in this document was implemented. Awaiting approval.
