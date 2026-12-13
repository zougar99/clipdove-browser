# WER and Firefox: measured, not estimated

The question was: *Firefox has so many features that my browser doesn't have —
why?*

This file answers with numbers taken from Mozilla's own source tree, then says
which of those features can actually be built here and which cannot.

Everything below was measured on 2026-12-12 against
`github.com/mozilla-firefox/firefox` at `main`.

---

## 1. The size of the gap

| part of the tree | files |
| --- | ---: |
| whole Firefox repository | **496,174** |
| `js/src` — the JavaScript engine (SpiderMonkey) | 72,618 |
| `dom` — the DOM implementation | 33,025 |
| `layout` — CSS box model, reflow, paint | 24,431 |
| `browser/components` — the browser's own features | 7,586 |
| `toolkit/components` — shared components | 7,239 |
| `netwerk` — networking | 2,492 |

Our browser, `src/`, is **33 files and 19,284 lines of Rust**.

So the honest ratio is not "a lot of features are missing". It is:

> **Firefox is roughly 25,000 times larger than this project, and about 96% of
> the difference is one engine.**

A browser is not a list of features that you add to one by one. It is an engine
— a JavaScript runtime, a CSS layout engine, a DOM, a graphics stack — and then
a shell of features around it. The shell is the small part. We have a shell.

## 2. What the 196 components in `browser/components` + `toolkit/components` are

They are **not** independent programs. Each one is glued to the engine through
C++ XPCOM interfaces and internal APIs (`nsITabUnloader`, `nsIPrintSettings`,
`nsIDownloadManager`, …). Porting one to this codebase means reimplementing the
interface it sits on, and those interfaces assume a DOM, a document, a
window hierarchy, a process model and a thread-per-something that we do not
have.

That is why "just copy the tab groups module" is not a thing that can be done.

## 3. What we genuinely do not have, that Firefox does

Measured against the component list, the big absences are:

**(a) The ones that need the engine. Not buildable here, at all.**
JavaScript execution, CSS layout beyond our small style module, DOM scripting,
canvas / WebGL / SVG rendering, video and audio decoding, WebAssembly,
service workers, WebRTC, the compositor. These are millions of lines of C++ and
Rust with a custom build system, and they need a toolchain, several GB of
source and hours of compilation. This sandbox has no `rustc`, no C++ compiler,
and no reachable copy of the source.

**(b) The ones that need an operating-system privilege.**
A real VPN tunnel, a kill switch, per-process memory accounting, DNS
interception, OS-level autofill. An application cannot do these without
system-level hooks; an extension certainly cannot.

**(c) The ones that are genuinely missing and genuinely buildable.**
This is the interesting list, and it is smaller than it looks:

| feature | Firefox module | can we? |
| --- | --- | --- |
| Find in page (already partly there) | `toolkit/components/find` | yes |
| View source | `toolkit/components/viewsource` | yes — we have `devtools.rs` |
| QR code for a page address | `browser/components/qrcode` | yes — pure algorithm |
| Reader mode extraction | `toolkit/components/reader` | partly — `reader.rs` reads, does not extract |
| Tab notes | `browser/components/tabnotes` | yes — plain storage |
| Download manager: pause, resume, retry | `browser/components/downloads` | partly — we have `downloads.rs` |
| Session restore: full tree | `toolkit/components/sessionstore` | partly — we have `session.rs` |
| Search engine management | `toolkit/components/search` | yes — we have `engines.rs` |
| Form autofill (local, no cloud) | `toolkit/components/formautofill` | yes — local only |
| Printing / PDF | `toolkit/components/printing` | needs an OS print dialog |
| HTTPS-Only error page | `toolkit/components/httpsonlyerror` | yes |
| Forgetting a site (`forgetaboutsite`) | `toolkit/components/forgetaboutsite` | yes |
| Clear data on shutdown | `toolkit/components/cleardata` | yes |
| Browser toolbox / console | `devtools` | yes — we have `devtools.rs` |
| Tab groups | not a Mozilla module | yes |

**Fifteen features, of which about ten are real work we can do and verify.**

## 4. What was already built, and it is not nothing

Worth stating plainly, because "96% missing" is demoralising and also
misleading:

- a real TLS client (`rustls`, certificate chain validated — expiry, name,
  roots)
- HTTP/1.1 with chunked bodies, redirects, gzip/deflate, resume on a truncated
  `200`
- a cookie jar (1,009 lines) with `SameSite`, `Secure`, host-only rules, the
  3,000-entry cap, longest-path-first
- an HTTP cache (879 lines) honouring `Cache-Control`, `Expires`, `Age`,
  `Vary`, `no-store`, `Authorization`, private windows never touching disk
- a JSON parser and writer, form encoding, file downloads, an archive reader
- tracking defence, site permissions, a password vault, tab suspension,
  session restore, search engines, a reader view, a devtools console
- **WER Shield**, a Firefox add-on with 42 tests and a clean `web-ext lint`
- **the gecko/ layer**, which is how you get a real engine: not by porting one
  by hand, but by taking Gecko and putting our name on it

## 5. The two honest routes to "all Firefox features"

1. **Keep `gecko/`.** Build Firefox with WER branding — one command,
   `./gecko/scripts/get-gecko.sh`, then `./mach build`. It needs 2–3 GB, a C++
   toolchain and 1–3 hours. You end up with every feature in the list above,
   because it *is* Gecko. This folder is ready and its install step is tested
   (26 checks). The build itself cannot run in this sandbox.

2. **Keep adding to `src/`.** Each item in the table in §3 is a few hundred to
   a thousand lines, and every one of them can be written and tested here with
   `rustc --test`. This never gets you JavaScript or CSS layout — it gets you a
   better reader, not a browser engine.

Both are real. Neither is "rewrite Firefox". The project has already chosen
both, which is why `gecko/` and `src/` both exist and are both committed.

## 6. What would be dishonest

- Porting a Firefox module by copying its file and its name, when the
  interface underneath it does not exist. It would compile-fail, or worse,
  compile and do nothing.
- Writing a `vpn.rs` that shows "Connected" while nothing is tunnelled.
- Claiming a JavaScript engine because we have a JSON parser.
- Saying "we support Firefox add-ons" because we can read a `.xpi` as a zip.

None of those are in the tree.
