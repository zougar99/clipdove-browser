# Firefox ↔ WER/ClipDove: feature-by-feature, verified

**Date:** 2026-12-12 · **HEAD:** `bef88ea` · **Mode:** read-only, nothing changed.

The comparison you proposed. One rule throughout: **every row is checked
against a file or a line, not against a README.** Where I could not check, the
row says so.

Column meanings:

- **Mozilla module** — verified present via the GitHub API today.
- **Ours** — verified by line count, function list, or test count in `src/`.
- **Where it belongs** — `Reader`, `Gecko`, `wer` (extension), or `shared`.
- **Effort** — S/M/L/XL, from the amount of new logic, not from hope.

---

## 0. Three corrections to the arriving report

Worth stating first, because a table built on wrong rows is worse than no table.

**a. Download management is not missing.** The report lists it among Firefox
features WER lacks. `src/downloads.rs` is **623 lines with 20 `#[test]`s**:
queue, active count, progress, size line, start/stop, finished state. The
*advanced* parts are missing (pause/resume polish, hash, categories), the
feature is not. Corrected below.

**b. `addons.rs` does more than read.** The report says it "reads extension
info". It is **800 lines**: `read_manifest` (a real MV2/MV3 manifest parser),
`pattern_matches`, `applies_to`, `install`, `note_refused`, plus permission
modelling. What it does not do is **execute** anything — which is the accurate
statement, and a different one.

**c. `vault.rs` being "not an encrypted vault" is the module's own first
paragraph.** `vault.rs:12`: *"What it is not: an encrypted vault."* The report
presents this as a discovery. It is a documented limit, and the audit already
recorded it as S-03 (weak hash, not plaintext storage).

**d. Sidebar exists.** 89 references, `Panel` enum with 14 variants
(`app.rs:14–38`). It is a *panel* system, not a draggable sidebar — the report's
"advanced sidebar missing" is fair for *advanced*, wrong for *missing*.

---

## 1. The engine — the row that decides everything

| | Firefox | Reader (`src/`) | WER (`gecko/`) |
| --- | --- | --- | --- |
| JS engine | SpiderMonkey, `js/src` (72,618 files) | **no** | yes, inherited |
| DOM | `dom` (33,025 files) | **no** | yes |
| CSS layout | `layout` (24,431 files) | **no** (522-line subset in `style.rs`) | yes |
| Canvas / WebGL | yes | **no** | yes |
| Media | yes | **no** | yes |
| WASM | yes | **no** | yes |
| Service Workers | yes | **no** | yes |

**This is not a gap to close in `src/`.** It is why `gecko/` exists. Nothing in
this document proposes writing an engine.

---

## 2. Feature table

### Core browsing

| feature | Mozilla module (verified) | ours | where | effort |
| --- | --- | --- | --- | --- |
| Page loading | `netwerk` | ✅ `net.rs` 679 L | Reader | — |
| Tabs + back/forward | `browser/components/tabbrowser` | ✅ `page.rs` 561 L, `window.rs` 363 L | Reader | — |
| Session restore | `browser/components/sessionstore` ✓ | ⚠️ `session.rs` 254 L, 9 tests — **tabs only**, no form data, no scroll | Reader | S |
| Find in page | `toolkit/components/find` ✓ | ⚠️ `page.rs` has find/jump; no counter UI | Reader | S |
| View source | `toolkit/components/viewsource` ✓ | ❌ | Reader | S |
| Devtools | `devtools/` | ⚠️ `devtools.rs` 429 L — console + request log, **no DOM inspector** | Reader | M (limit) |
| Bookmarks/history | `browser/components/places` ✓ | ✅ `storage.rs` | Reader | — |
| Search engines | `toolkit/components/search` ✓ | ✅ `engines.rs` 186 L | Reader | — |
| Reader mode | `toolkit/components/reader` ✓ | ⚠️ `reader.rs` 302 L, 13 tests — **sets typography on all pages**; does not *extract* an article | Reader | M |
| Print / PDF | `toolkit/components/printing`, `pdfjs` ✓ | ❌ | Reader: no print system | L |
| Zoom | — | ✅ | Reader | — |

### Security & privacy

| feature | Mozilla module | ours | where | effort |
| --- | --- | --- | --- | --- |
| TLS with validation | NSS | ✅ `net.rs:262`, roots via webpki | Reader | — |
| Cookie jar | `netwerk/cookie` | ✅ `cookies.rs` 1,009 L, 29 tests | Reader | — |
| HTTP cache | `netwerk/cache2` | ✅ `cache.rs` 879 L, 19 tests | Reader | — |
| Tracker blocking | `toolkit/components/antitracking` ✓ | ⚠️ `tracking.rs` 376 L — **20-host blocklist**; Firefox uses a remote **tracker database** (`url-classifier` ✓) | both | L to match |
| Fingerprinting protection | `resistfingerprinting` ✓ | ❌ Reader; ✅ inherited in Gecko via prefs | Gecko | — |
| HTTPS-Only | `httpsonlyerror` ✓ | ❌ | Reader | S |
| Password manager | `toolkit/components/passwordmgr` ✓ | ⚠️ `vault.rs` — **fingerprint, not a keychain** (S-03) | Reader | M |
| Site permissions | `browser/components/permissions` ✓ | ✅ `permissions.rs` 438 L, 14 tests | Reader | — |
| Forget about site | `forgetaboutsite` ✓ | ❌ | Reader | S |
| Clear on shutdown | `cleardata` ✓ | ❌ | Reader | S |
| WER Shield | — | ✅ `wer/` 42 tests, lint clean | extension | — |

### Data, recovery, migration

| feature | Mozilla module | ours | where | effort |
| --- | --- | --- | --- | --- |
| Backup / restore | `browser/components/backup` ✓ (note: **not** under `toolkit/`) | ❌ | Reader | M |
| Profile portability | — | ⚠️ `portable.rs` 382 L — **ClipDove→ClipDove only** | Reader | — |
| Import from Firefox/Chrome | (Mozilla has a migration component) | ❌ | Reader | M (via exports) |
| Storage inspection | `toolkit/components/` storage tools | ❌ | Reader | M |

### Extensions

| feature | Mozilla module | ours | where | effort |
| --- | --- | --- | --- | --- |
| Manifest parsing | `toolkit/components/extensions` ✓ | ✅ `addons.rs` 800 L, 25 tests — MV2 **and** MV3 | Reader | — |
| Permission model | same | ✅ `applies_to`, `pattern_matches`, all-sites flag | Reader | — |
| **Execute** extensions | same | ❌ — and should stay ❌ in `src/` | Gecko | — |
| Extension manager UI | `browser/components/extensions` | ⚠️ panel exists, no enable/disable runtime | Gecko | — |

### Downloads & files

| feature | Mozilla module | ours | where | effort |
| --- | --- | --- | --- | --- |
| Download queue + progress | `browser/components/downloads` ✓ | ✅ `downloads.rs` 623 L, 20 tests | Reader | — |
| Resume / retry | same | ⚠️ `fetcher.rs` 871 L — resume on truncated 200, `Range` | Reader | — |
| Pause, hash, categories, duplicate detection | same | ❌ | Reader | M |
| Archive / zip | — | ✅ `archive.rs` 535 L, 11 tests, **with a size cap** | Reader | — |

### Not present anywhere

| feature | Mozilla module | ours | where | effort | why |
| --- | --- | --- | --- | --- | --- |
| QR code | `qrcode` in **both** `browser/` and `toolkit/` ✓ | ❌ | Reader | S | pure algorithm, no deps |
| Form autofill | `toolkit/components/formautofill` ✓ — **not** under `browser/` | ❌ | Reader (local only) | L | needs field heuristics |
| Translations | `translations` in both ✓ | ❌ | Gecko | — | needs models; not a Reader feature |
| AI assistant | `browser/components/ai`, `genai` ✓ | ❌ | extension or Gecko | XL | provider + privacy design |
| Tab groups | **no `tabgroups` dir** — lives inside `tabbrowser` | ❌ | Gecko | M | version-dependent API |
| Split view | — | ❌ (the 124 `split\|pane` hits are the `Panel` enum) | Gecko | M | — |
| Screenshots | `browser/components/screenshots` ✓ | ⚠️ 14 refs — internal capture for `--screenshot`, **not** a tool | Reader | S | — |
| Sync / Accounts | disabled in WER prefs by choice | ❌ | — | — | deliberate |
| Device connect | — | ❌ | — | XL | LAN listener + pairing; security review first |

Legend: ✅ present and tested · ⚠️ present but limited (reason given) · ❌ absent

---

## 3. The four stages, kept apart

The report's best paragraph is this one, and it should be a standing rule:

| stage | status |
| --- | --- |
| Branding install verified | ✅ **done** — run against a real `mozilla-firefox/firefox` checkout; `branding-common.mozbuild` resolved |
| Gecko build verified | ❌ never run — no C++ toolchain, no 2–3 GB source here |
| WER runtime verified | ❌ never run |
| Release installer verified | ❌ never run |

`gecko/README.md` and `AUDIT.md` both say this. Nothing in the repo claims
otherwise. The four rows must stay four rows.

---

## 4. The update problem — agree, and it is the top item

Your highest-priority finding is correct and I would rank it first among the
Gecko work. The facts:

- `gecko/mozconfig/*` sets `--disable-updater`: no built-in updater.
- `pref/firefox-branding.js` sets `app.update.auto false`, `app.update.enabled false`.
- `gecko/README.md`: *"WER does not run an update server. Builds are updated by building again."*

That is honest and it is **not a security posture** — it is the absence of one.
A browser that never updates is a browser whose Gecko ages into known CVEs.
This is correctly outside the Rust fixes, and it cannot be solved by a pref.

What a real answer looks like, in order of increasing effort:

1. **Pinned upstream + a documented rebuild cadence.** Track the exact Firefox
   tag; write down "rebuild within N days of a Gecko security advisory". Cheap,
   and it is a *process*, which is what is missing.
2. **Reproducible build** so a rebuild can be verified against the last one.
3. **A signed release channel** (even if it is just GitHub Releases with signed
   artifacts) so users can obtain an update without cloning.
4. Re-enable `app.update` only once (3) exists — an updater pointed at nothing
   is worse than none.

**Recommendation: do not ship a WER build to anyone until (1) and (3) exist.**
That is a release decision, not a code task, and it belongs to you.

---

## 5. Where the report's advice and mine agree, and where they differ

**Agree, strongly:** do not rebuild JS/DOM/CSS in Rust. Put features in Gecko
where Gecko provides them. Keep the Reader a Reader.

**Differ — the Reader is not a lesser product.** The report says the Reader
"should not present itself as a full browser". Correct. But it is also the only
part of this project that **can be tested today** — 342 unit tests, 103
self-test assertions, no toolchain needed, 4 crates. Every one of the four Rust
security defects found so far (S-01 decompression, S-02 cookie permissions,
S-04 IPv6, S-05 atomic writes) is in the Reader and none of them would be found
or fixed in a Gecko fork, because Gecko already solves all four. The Reader is
where this project can still *prove* things.

**Differ — priority order.** The report puts "Extension Manager" at P1 for Gecko.
I would put it below the update system and below finishing the four P0 security
fixes. An extension manager on a browser that cannot receive security updates is
polish on a foundation that is missing.

---

## 6. Proposed order (mine)

| # | item | why here |
| --- | --- | --- |
| 0 | CI green on Linux + Windows | nothing else can be marked done without it |
| 1 | S-01 decompression refusal | remote-triggerable, ~10 lines, any page |
| 2 | F-01 IPv6 SSRF | proven exploit; ship with Rust tests |
| 3 | S-02 profile permissions | plaintext cookies + no mode bits |
| 4 | S-05 atomic writes | nine `fs::write`, data loss on crash |
| 5 | F-03 image caps, F-02 one TLS config, F-04 `keepalive.rs` | small, confirmed |
| 6 | **Update process (Gecko)** | the report's #1; a process, needs you |
| 7 | Reader features: view-source, QR, HTTPS-Only, forget-site, clear-on-shutdown | S each, all testable |
| 8 | Backup/restore, then Reader's recovery | after S-05 |
| 9 | Gecko build verification on a real machine | needs a toolchain, not this sandbox |
| 10 | Everything else | — |

---

## 7. What is still unverified

- Every Rust claim: **no `rustc`**, `index.crates.io` blocked (see
  `CARGO-VERIFICATION.md`).
- The Gecko build, the runtime, and any installer: never run.
- `--locked`: unverifiable here.
- Tab groups / split view API surface: not checked against the exact Mozilla
  tag `gecko/mozconfig` targets.

## 8. One thing I would not build from this table

**Translations.** `toolkit/components/translations` ships language models and a
quality pipeline. A Reader version would be a worse copy of a hard thing, and an
extension version already exists in the ecosystem. Mark it **no**, rather than
P2.
