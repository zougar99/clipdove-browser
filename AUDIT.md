# ClipDove / WER — Phase 1 Repository Audit

**Date:** 2026-12-12
**Branch:** `arena/274db89f-clipdove-browser`
**Commit audited:** `be5fb99`
**Scope:** read-only. **No file was modified, no commit was made, no branch was
merged.** This report is the only artefact.

Every finding below is either **Confirmed** (read it in the source, quoted),
**Probable** (pattern present, needs a runtime check), or **Untested** (cannot
be checked in this sandbox — no Rust compiler). I have not upgraded any of those
three into a fourth category called "probably fine".

---

## A. Current architecture

There are **two products in one repository**, and almost every confusion about
this project comes from treating them as one.

```
clipdove-browser/
├── src/        33 Rust files, 19,284 lines  → a text-first web READER
│                                               (own HTTP/TLS, own HTML parser,
│                                                own renderer via egui)
├── wer/        15 files, 2,088 lines        → a Firefox WebExtension
│                                               ("WER Shield"), MV2
├── gecko/      78 files, 6.7 MB             → the fork layer that turns
│                                               Mozilla's Gecko into "WER"
└── *.md                                    → docs, gap analysis
```

### What each layer actually is

| layer | engine | can run scripts? | can lay out CSS? |
| --- | --- | --- | --- |
| `src/` | **none** — a hand-written parser + egui text renderer | **no** | **no** (a tiny `style.rs`, 522 lines) |
| `wer/` | **Firefox's** (it runs *inside* Firefox) | yes, but not its own | yes, but not its own |
| `gecko/` | **Gecko** | yes | yes |

This answers the most important audit question directly: **`src/` is not a
browser engine and was never one.** It is a reader. `gecko/` is the only path
in this repository to a real browser, and it is a *build configuration*, not
source code — it needs 2–3 GB of Mozilla source and a C++/Rust toolchain.

### Entry points

- `src/main.rs:56` — argument parsing; `--selftest` at `:134`
- `src/main.rs:14–44` — 30 modules declared. **`keepalive.rs` is not among them**
  (see F-04)
- `wer/manifest.json` — background scripts `lib/core.js` + `background.js`

### Dependency and supply-chain audit

`Cargo.toml` declares exactly **6 direct dependencies**, and the source uses
only 4 of them:

| crate | version | used where | verdict |
| --- | --- | --- | --- |
| `eframe` | 0.32 | `app.rs`, `devtools.rs`, `main.rs` | GPU/windowing; large tree |
| `egui` | 0.32 | same | UI |
| `image` | 0.25 (`png` only) | `app.rs:3844`, one call | **narrow feature set, good** |
| `flate2` | 1 | `net.rs:521,529`, `archive.rs:289` | gzip/deflate |
| `rustls` | 0.23 (`aws_lc_rs`, `tls12`) | `net.rs:262`, `fetcher.rs:315` | TLS |
| `webpki-roots` | 0.26 | same | root store |

`Cargo.lock` pins **317 packages** (transitive). No git dependencies, no path
dependencies, no build scripts of our own. That is a small and defensible
surface. **Risk accepted, not a finding.**

Two observations worth recording:

- `rustls` is configured with `aws_lc_rs` — a C library built from source. This
  is the one place our dependency graph has a native-code component, and it is
  the reason `cargo build` cannot work offline.
- No `serde`. All serialisation is hand-written (`json.rs`, `prefs.rs`,
  `storage.rs`). This removes a large attack surface and is a deliberate,
  defensible choice — but it means every parser is ours to test.

---

## B. Complete feature inventory

Verified by reading the code, not the UI.

### Working (logic present, most with tests)

| feature | file | tests |
| --- | --- | --- |
| HTTP/1.1 client, chunked, redirects, gzip | `net.rs` (679) | 10 |
| TLS with chain validation | `net.rs:262` | via selftest |
| Cookie jar (`SameSite`, host-only, cap 3000) | `cookies.rs` (1,009) | 29 |
| HTTP cache (`Cache-Control`, `Vary`, LRU) | `cache.rs` (879) | 19 |
| File downloader, resume, name sanitising | `fetcher.rs` (871) | 21 |
| Extension/XPI reader | `addons.rs` (800) | 25 |
| JSON parser/writer | `json.rs` (643) | 22 |
| Download manager | `downloads.rs` (623) | 20 |
| ZIP/gzip archive reader | `archive.rs` (535) | 11 |
| Preferences with validation | `prefs.rs` (476) | 10 |
| Site permissions | `permissions.rs` (438) | 14 |
| Password vault | `vault.rs` (402) | 12 |
| Portable profile | `portable.rs` (382) | 10 |
| Tracking defence | `tracking.rs` (376) | 10 |
| Tabs and windows | `window.rs` (363) | 16 |
| Profiles/accounts | `account.rs` (369) | 11 |
| Search suggestions | `suggest.rs` (319) | 11 |
| Reader settings | `reader.rs` (302) | 13 |
| Diagnostics (no addresses stored) | `diagnostics.rs` (278) | 10 |
| Session restore | `session.rs` (254) | 9 |
| SSRF / URL safety | `safety.rs` (239) | 5 |
| `about:config` | `about_config.rs` (229) | 11 |
| Key handling | `keys.rs` (215) | 8 |
| Search engines | `engines.rs` (186) | 6 |
| WER Shield add-on | `wer/` | 42 |
| Gecko branding layer | `gecko/` | 26 (install) |

### Present but **untested**

| file | lines | tests | risk |
| --- | --- | --- | --- |
| `app.rs` | 3,852 | **0** | the whole UI and event loop |
| `htmltext.rs` | 627 | **0** | **the HTML parser** |
| `page.rs` | 561 | **0** | **tab state and `Reach::from_typed_address`** |
| `storage.rs` | 323 | **0** | profile load/save |
| `devtools.rs` | 429 | **0** | console |
| `ui_doc.rs` | 371 | **0** | rendering |

`main.rs` runs a `--selftest` with 103 assertions that do exercise some of
these paths (`htmltext::parse` at `:201,237,240,870,906`). But `resolve_url`,
`decode_entities`, `attr`, and `page::Reach::from_typed_address` — the last of
which is where **SSRF is decided** according to `MECHANICS.md` — have **no
direct test at all**. See F-06.

### Exists only as configuration (no implementation)

- `gecko/` — every feature of Firefox, **available the moment someone runs
  `./mach build`**, and unavailable in this sandbox which has no toolchain.
  This is not fake; it is simply unbuilt.

### Does not exist, and cannot exist here

JavaScript execution, CSS layout, DOM, canvas/WebGL, media decoding,
WebAssembly, service workers, multiprocess isolation, hardware acceleration,
real VPN, per-process RAM accounting. Reasoning and measurements in
`GAP-ANALYSIS.md`.

---

## C. Security findings

### F-01 — **HIGH / Confirmed** — SSRF protection is bypassed by IPv6

**Where:** `src/net.rs:218–240`, with `src/net.rs:192–197` and
`src/safety.rs:167–169`.

The fetcher resolves a hostname and then checks the *resolved numbers* — this
is the correct design. But the check discards IPv6:

```rust
// src/net.rs:220-227
.filter_map(|sa| match sa {
    std::net::SocketAddr::V4(v4) => {
        let o = v4.ip().octets();
        Some(format!("{}.{}.{}.{}", o[0], o[1], o[2], o[3]))
    }
    std::net::SocketAddr::V6(_) => None,     // <-- always "not local"
})
```

`None` means *not filtered out*, i.e. **not considered inside**. Every IPv6
address is therefore treated as public.

The claim in `safety.rs:157–158` that "Every IPv6 request is refused by the
fetcher" **is not true**: `Target::parse` (`net.rs:303–330`) has no bracket
handling, so `http://[::1]/` produces `host = "[::1]"`. That is then passed to
`format!("{}:{}", host, port).to_socket_addrs()`, and glibc resolves it to
`::1` successfully. I simulated `Target::parse` on four addresses to confirm:

```
http://[::1]/                 -> host='[::1]'
http://[::ffff:7f00:1]/       -> host='[::ffff:7f00:1]'   (IPv4 loopback, v6-mapped)
http://[::ffff:127.0.0.1]/    -> host='[::ffff:127.0.0.1]'
http://[fd00::1]/             -> host='[fd00::1]'         (unique-local)
```

**Impact:** a page can fetch `http://[::1]:port/` and reach services bound to
`::1`. On a machine where `sshd`, a database, or a local admin panel listens on
IPv6 loopback, that is a direct local-service read. The v6-mapped form reaches
`127.0.0.1` on a dual-stack socket, which defeats the IPv4 check entirely.

**Also:** `safety::is_local` handles `Host::Bracketed` correctly for the *typed
address* path (`safety.rs:159–161`), so the two paths disagree — the typed-URL
check would call it inside, the fetch check calls it outside. That disagreement
is itself a smell.

**Fix:** map `SocketAddr::V6` through `to_ipv4_mapped()` and check that; for
non-mapped IPv6 check `is_loopback()`, `is_unique_local()` (`fc00::/7`),
`is_link_local()` (`fe80::/10`), and the unspecified address. Reject brackets in
`Target::parse` explicitly or handle them properly. Reuse one predicate from
`safety.rs` rather than two.

**Tests required:** `[::1]`, `[::ffff:127.0.0.1]`, `[fd00::1]`, `[fe80::1]`,
`[::]` all refused for page-initiated fetches; a public IPv6 still allowed.

**Severity rationale:** HIGH, not CRITICAL — there is no `unsafe`, no subprocess
and no certificate bypass (checked, §D), so this is a containment failure rather
than code execution.

### F-02 — **MEDIUM / Confirmed** — TLS configuration rebuilt on every request

**Where:** `src/net.rs:262` and `src/fetcher.rs:315` — **two copies** of the same
`ClientConfig` construction.

Every HTTPS request walks `webpki_roots::TLS_SERVER_ROOTS` (~150 roots) and
constructs a provider. This is a performance problem, but the real finding is
structural: **TLS policy now has two homes**. A future change — a proxy, a
custom store, a pinned root — must be made in both, and the day someone makes it
in one, the browser has two TLS behaviours.

**Fix:** one `OnceLock<Arc<ClientConfig>>` in `net.rs`, used by both.

### F-03 — **MEDIUM / Confirmed** — unbounded `with_capacity` from an image

**Where:** `src/app.rs:3840`

```rust
let mut buffer: Vec<u8> = Vec::with_capacity((w * h * 4) as usize);
```

`w` and `h` come from a decoded `egui::ColorImage`. There is **no dimension cap
anywhere in `app.rs`** (grep for `MAX_IMAGE`, `dimensions`: nothing). A
decompression bomb in a PNG the browser decodes can therefore allocate
`w*h*4` bytes before anything is checked. `w * h` is also `u32 * u32`, which
overflows in release mode.

**Fix:** cap `w`/`h` (e.g. 16384) and use `checked_mul`; refuse the image rather
than allocate.

### F-04 — **MEDIUM / Confirmed** — 266 lines of dead code shipped in the tree

**Where:** `src/keepalive.rs` exists, is listed in git, has 10 tests — and is
**not declared in `src/main.rs`**, which declares 30 modules at `:14–44`.

So `keepalive.rs` has never been compiled. Its 10 tests have never run. The
`342 tests` figure counts a file that the compiler does not see. It is also
untracked in the sense that the last tree-wide verification predates it.

**Fix:** either `mod keepalive;` and verify it compiles, or delete the file.
Shipping an uncompiled module is the exact "looks done, is not" shape this
project has been trying to avoid.

### F-05 — **LOW / Confirmed** — never `unsafe`, never a subprocess, never a bypass

Worth stating as a positive finding because these are the three that make
audits end badly:

- `grep unsafe src/*.rs` → **0 hits**
- `grep 'Command::new' src/*.rs` → **0 hits**
- `dangerous()`, `set_certificate_verifier`, `accept_invalid`,
  `VerifyServerCert::none` → **0 hits**

Certificate verification is genuinely on: `with_root_certificates(roots)` +
`with_no_client_auth()` (`net.rs:268–269`, `fetcher.rs:321–322`). The earlier
session note that "the TLS certificate check is not missing" is re-confirmed
here independently.

### F-06 — **MEDIUM / Confirmed** — SSRF decision point has no direct test

`MECHANICS.md` states SSRF is decided *only* in
`page::Reach::from_typed_address` (`page.rs:202`). It is called from
`app.rs:655, 3511` and from **nowhere in the test suite**. `page.rs` has 0
`#[test]`. Combined with F-01, the containment of local services rests on two
untested functions.

### F-07 — **LOW / Confirmed** — DNS resolution has no timeout

`src/net.rs:209` and `src/fetcher.rs:264` call `to_socket_addrs()`, a blocking
call with no timeout and no way to cancel. A hostile or broken resolver hangs
the calling thread indefinitely; the request timeout at `net.rs:207` is applied
to the socket, not to name resolution.

### F-08 — **LOW / Confirmed** — product identity still says ClipDove in the binary

`net.rs:376`: `User-Agent: ClipDove/0.1 (our own reader)`
`fetcher.rs:305`: `User-Agent: ClipDove/0.1 (our own downloader)`
**59** occurrences of "ClipDove" remain in `src/`. The Gecko layer and the
extension are WER; the Rust reader is still ClipDove. This is a naming decision,
not a bug, but it is inconsistent and the audit should not pretend otherwise.

### Findings that my own scanner reported and I **rejected** on inspection

Recorded because a rejected finding is evidence about the scanner.

The scanner flagged 15 `..` path components as HIGH path traversal. **All 15
were false positives.** Every one is either:

- a test asserting that `..` is *refused* — `archive.rs:471`,
  `main.rs:317–331`, `downloads.rs:396–403`, `fetcher.rs:697`; or
- a doc comment explaining the refusal — `archive.rs:15`, `account.rs:42`; or
- `htmltext.rs:602`, which implements browser URL resolution where popping a
  segment on `..` is the *correct* behaviour for a relative link.

`archive.rs:331` is the actual defence and it is correct:

```rust
for piece in trimmed.split('/') {
    if piece == ".." {
        return fail(format!("{trimmed} climbs out of the folder it belongs in"));
    }
```

A scanner that cannot tell a filter from a use of what it filters will cry wolf.
I kept the scan and recorded the corrections rather than tuning the pattern until
it was quiet.

---

## D. Performance findings

Measured from source and counts, not from a profiler — **there is no Rust
toolchain in this sandbox, so nothing here is a measurement of a running
program.** That distinction matters and I am not going to blur it.

### F-09 — TLS setup per request
See F-02. ~150 roots copied per HTTPS connection.

### F-10 — **Probable** — `app.rs` is one 3,852-line file with no tests
The event loop, the UI and the state transitions live together. This is the
file that will hurt most as features are added, and it is the file with zero
tests. Any Phase-4 work will be slowed by it.

### F-11 — **Confirmed** — one thread per fetch, blocking DNS
`to_socket_addrs()` (F-07) blocks; combined with per-request TLS setup, tab
count scales poorly. Not benchmarked.

### F-12 — No `#![deny(warnings)]`, but `#![allow(dead_code)]` at `main.rs:8`
The blanket `allow(dead_code)` is what let `keepalive.rs` sit unnoticed and what
would hide the next orphan. It also suppresses the compiler's own signal about
unused code across all 33 modules.

---

## E. Code quality findings

**Strengths — and these are real:**

- 342 `#[test]` functions across 21 of 33 modules, plus 103 `--selftest`
  assertions. Test names are sentences (`a_name_that_climbs_out_of_the_folder_is_refused_not_cleaned`).
- Module doc comments explain *why*, including the bugs that motivated the
  design (`net.rs` on the thread-local redirect bug: "two tabs sharing a thread
  could hand each other's redirect to the wrong page").
- The decision/presentation split is disciplined: `wer/lib/core.js` is pure,
  `background.js` only moves values, `ui/` only renders.
- Refusals over repairs: bad archive names, bad profile names and bad file names
  are **refused**, with a comment explaining that silently renaming would make
  the panel lie.
- No `unsafe`, no subprocess, no `unwrap()` on network data in the network
  modules (the 45 `unwrap()`s are in tests and in `Option`s proven non-empty).

**Weaknesses:**

- F-12: blanket `allow(dead_code)`.
- F-04: an uncompiled module in the tree.
- Six of 33 modules carry 5,563 lines with zero `#[test]`, including the HTML
  parser and the SSRF gate.
- Duplicated TLS construction (F-02) shows the absence of a "one place for
  policy" habit; the same risk exists for proxies and for DoH.
- Identity split (F-08): 59 "ClipDove" strings in a project now called WER.

---

## F. Missing features

Full table with feasibility in `GAP-ANALYSIS.md` §3. Summary:

**Not buildable here (needs the engine):** JS, layout, DOM, canvas, media,
WASM, service workers, site isolation, HW accel.

**Not buildable anywhere (needs OS privilege):** real VPN tunnel, kill switch,
per-process RAM/CPU, DNS interception.

**Buildable and missing (~10):** find-in-page polish, view-source,
QR code, reader extraction (extraction, not reading), tab notes, download
pause/resume, full session tree, autofill (local), HTTPS-Only error page,
forget-about-site, clear-on-shutdown, tab groups.

**Explicitly rejected:** uBlock Origin (user decision); any `vpn.rs` that shows
"Connected" without a tunnel; fingerprint shims over a canvas that does not
exist; empty settings sections.

---

## G. Build and compatibility findings

### F-13 — **CRITICAL (for delivery), not a code bug**

**`src/` cannot be built in this environment.** No `rustc`, no `cargo`. Verified
again this session: `pip download rustc-bin` fetches a 67 MB wheel whose
`rustc` binary needs `librustc_driver-4f6ebaf8368ebbbd.so`, which the wheel does
not contain. `static.rust-lang.org`, `deb.debian.org` and
`files.pythonhosted.org` are unreachable.

**Consequence:** every Rust figure in this report is static analysis. The last
confirmed green run (332/332 across 25 modules, `--selftest` 116/116, 0 errors
0 warnings) predates `keepalive.rs` and predates the current 33-module tree. I
will not restate it as current.

`gecko/` likewise cannot be built: no C++ compiler, no source (2–3 GB), Mach's
hosts blocked.

**What *was* verified this session:**
- `wer/`: `node --test` 42/42; `web-ext lint` 0 errors / 0 warnings / 0 notices
- `gecko/`: `check-branding.py` clean; `test-install.py` 26/26; the install was
  run against a **real** `mozilla-firefox/firefox` checkout and
  `browser/branding/wer/../branding-common.mozbuild` resolved to a file Mozilla
  ships.

### Compatibility
Windows / macOS / Linux: **unverified**. No build has run on any platform this
session. The project must not claim platform support until it has.

---

## H. Technical risks (ranked)

| # | risk | why it matters |
| --- | --- | --- |
| 1 | **No compiler in the environment** (F-13) | every future Rust change is unverifiable; this is the project's bottleneck, not a security bug |
| 2 | **F-01 IPv6 SSRF** | real containment failure, reachable from a page |
| 3 | **No auth/merge gate on a 128 MB patch cap** | large trees + no build = silent breakage |
| 4 | `app.rs` untested and monolithic (F-10) | every feature lands on top of it |
| 5 | Duplicated TLS policy (F-02) | two behaviours will diverge |
| 6 | Dead module in tree (F-04) | erodes the "everything here is real" property |
| 7 | Identity split ClipDove/WER (F-08) | 59 strings, and a User-Agent that names the old product |

---

## I. Recommended architecture

**Keep the three layers. They are correct.** Do not merge them.

```
        gecko/  ── the only path to a real engine (branding + prefs, tested install)
           │
   ─ ─ ─ ─ ┼ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─
           │
        wer/   ── the only thing that can run on a user's real browser today
           │
   ─ ─ ─ ─ ┼ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─
           │
        src/   ── the reader; a lab for logic that has no dependencies
```

Rules that follow from the audit:

1. **`src/` must never claim to be a browser engine.** Its value is that it is
   small, dependency-light (4 crates used) and testable.
2. **All security policy in `src/` lives in exactly one function per policy.**
   F-01 exists because one policy (is this address local?) has two
   implementations that disagree. F-02 is the same shape.
3. **`wer/` keeps the pure-core split.** It is the only layer where tests can
   run without a toolchain, and it should stay that way.
4. **`gecko/` stays a build configuration.** Do not add "features" there; add
   prefs and branding, and let Gecko supply the features.
5. **Nothing lands in `src/` that cannot be compiled.** If the compiler is
   absent, the honest output is a patch plus an explicit "not compiled", never a
   claim of green.

---

## J. Prioritized roadmap

The master prompt's order is right; I have only made the first two steps
concrete, because a roadmap that begins with "fix critical security" and does
not name the vulnerability is decoration.

**Phase 0 — restore the ability to verify (blocking).**
Without this, no later phase can be honestly marked done. Options, in order of
preference: obtain a `rustc` bundle matching `Cargo.lock`; or add a CI workflow
that builds and tests on a runner, and treat "CI green" as the gate; or, if
neither is possible, split `src/` changes into small patches each accompanied by
a written statement of what could not be run. **Recommendation: CI.** It is the
only one that also gives Windows/Linux coverage the acceptance criteria demand.

**Phase 1 — this audit.** Done. Awaiting approval.

**Phase 2 — the four confirmed defects, smallest diff first.**
1. F-04: delete or wire `keepalive.rs` (5 minutes, removes dead weight).
2. F-02: one `OnceLock<ClientConfig>` (small, removes a divergence hazard).
3. F-03: image dimension cap with `checked_mul` (small).
4. F-01: IPv6 in the local-address predicate, **with the five tests listed**.
   This is the only one that is a security fix and it must land with tests that
   fail before it and pass after.

**Phase 3 — close the test gap on the security path.** `page.rs` and
`htmltext.rs` get `#[test]` modules. Start with `Reach::from_typed_address`,
`resolve_url`, `decode_entities` — the untested functions that make decisions.

**Phase 4 — Gecko build.** Real deliverable, needs a machine with a toolchain.
`gecko/` is ready; the install step is verified against a real checkout.

**Phases 5–16 — as written in the master prompt**, with one standing rule:
a feature is complete when it has a test that fails without it. Where the test
cannot be run, it is labelled, not omitted.

---

## What I did not do

- Did not modify any file, make any commit, or merge any branch.
- Did not add a `vpn.rs`, a fingerprint module, or any UI for a feature that
  does not work.
- Did not restate the old "332/332 green" as current, because it is not.
- Did not fix F-01 even though I found it, because the instruction for Phase 1
  was audit only. It is one function and four tests, and I can land it as
  Phase 2 the moment you say go.
